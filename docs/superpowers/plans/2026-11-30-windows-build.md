# Windows Build Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Tony The Cat build, test, and ship on Windows x64 (NSIS per-user installer + portable zip), verified on a local scripted Windows 11 VM and in GitHub Actions.

**Architecture:** Phase 0 builds a reproducible libvirt Windows 11 VM (`scripts/win-vm/`) reachable over SSH for build/test/screenshot. Phase 1 makes the Rust workspace compile and behave on Windows behind `cfg` seams (unix-only socket server, hidden child consoles, `PATHEXT`-aware tool resolver, Windows default shell, `sysinfo` telemetry **Adapter**, separator-agnostic frontend paths). Phase 2 adds Windows-only bundle config, a packaging script, and CI/release workflows.

**Tech Stack:** Rust 2024 workspace, Tauri v2, React 19 + Vitest, portable-pty (ConPTY), `sysinfo`, libvirt/QEMU/KVM, OVMF + swtpm, PowerShell 7, winget, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-30-windows-build-design.md`

## Global Constraints

- Branch: `feat/windows-build` off `main`. Do not start if `git status` shows uncommitted changes you did not make; ask the user to commit them first.
- Zero em dashes in code, copy, comments, docs.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`).
- Linux behavior must not change: `cargo test --workspace` and `cd apps/cockpit && pnpm test --run` stay green on Linux after every task; base `tauri.conf.json` keeps `"bundle": { "active": false, ... }`.
- Windows-only code lives behind `#[cfg(windows)]`; unix-only behind `#[cfg(unix)]`. No runtime `if cfg!(...)` branches for platform APIs that do not compile cross-platform.
- VM constants (single source: `scripts/win-vm/config.sh`): `VM_NAME=tony-win11`, `LIBVIRT_URI=qemu:///system`, `VM_VCPUS=8`, `VM_RAM_MB=12288`, `VM_DISK_GB=100`, `VM_DISK=/var/lib/libvirt/images/tony-win11.qcow2`, `VM_USER=tony`, `SSH_KEY=$HOME/.ssh/tony-win-vm`, `GUEST_SRC='C:\src\tony-the-cat'`.
- Windows targets: x64 only, Windows 10 22H2+ / 11. Installer `installMode: "currentUser"`, `webviewInstallMode: { "type": "downloadBootstrapper" }`.
- Pin every new dependency and GitHub Action to an exact version.
- Never claim Windows behavior without running it in the VM (`scripts/win-vm/vm.sh run ...`) or CI; paste the command output into the PR or ticket.

## Review Focus

1. Console windows flashing on Windows when telemetry polls `nvidia-smi` / `docker` or when the webpage preview calls `curl`: every non-PTY child spawn must use `CREATE_NO_WINDOW` (Task 4 test + Task 11 screenshot sequence).
2. File explorer "up" at a drive root (`C:\`) or a UNC path (`\\server\share\dir`) must stop at the root and never produce an empty string or `C:` (Task 8 tests).
3. User has `claude` installed only via npm (`%APPDATA%\npm\claude.cmd`) and no `HOME` variable: agent **Pane** must still find it (Task 5 test).
4. A Windows machine with no pwsh 7 installed: default shell must be Windows PowerShell, never an empty list or Git Bash (Task 6 test).
5. Running the portable exe from a folder with spaces (e.g. `C:\Users\Jane Doe\Downloads\Tony The Cat`) must launch and persist **Workspaces** to `%APPDATA%\tony-the-cat\workspaces.toml` (Task 11 smoke step).

---

## Phase 0: Windows VM

### Task 0 (HUMAN): Host prerequisites

Label `ready-for-human`. The agent prints these steps and waits for the user to confirm.

- [ ] **Step 1:** `sudo pacman -S --needed shellcheck` (needed by Task 1 lint).
- [ ] **Step 2:** `sudo systemctl enable --now libvirtd.socket` (or `virtqemud.socket virtnetworkd.socket virtstoraged.socket` if modular daemons are in use), then `sudo usermod -aG libvirt $USER`, then log out and back in.
- [ ] **Step 3:** `sudo virsh net-start default; sudo virsh net-autostart default`.
- [ ] **Step 4:** Download the Windows 11 Enterprise Evaluation x64 en-US ISO from https://www.microsoft.com/en-us/evalcenter/download-windows-11-enterprise to `~/VMs/iso/win11-eval.iso`.
- [ ] **Step 5 (verify):** `virsh -c qemu:///system list --all` runs without sudo; `ls -lh ~/VMs/iso/win11-eval.iso` shows ~5-6 GB.

### Task 1: VM creation script

**Files:**
- Create: `scripts/win-vm/config.sh`, `scripts/win-vm/create.sh`, `scripts/win-vm/autounattend.xml.tmpl`, `scripts/win-vm/test.sh`

**Interfaces:**
- Produces: `create.sh [--iso PATH] [--dry-run] [--force]`. Default ISO `~/VMs/iso/win11-eval.iso`. Downloads `virtio-win.iso` from `https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/stable-virtio/virtio-win.iso` to `~/VMs/iso/` if missing. Generates `SSH_KEY` (ed25519, no passphrase) if missing. Renders the template (substituting the SSH public key and a generated password written to `~/VMs/tony-win11.password`, mode 600) and builds an answer ISO with `xorriso`. Runs `virt-install` with: `--boot uefi,loader.secure=yes` using `/usr/share/edk2/x64/OVMF_CODE.secboot.4m.fd`, `--tpm backend.type=emulator,backend.version=2.0,model=tpm-crb`, virtio disk and net (`network=default`), `--graphics spice`, `--os-variant win11`, all three ISOs attached as CD-ROMs. Refuses to run if `VM_NAME` exists unless `--force` (which `virsh destroy` + `undefine --nvram --remove-all-storage` first, after printing what it will delete).
- Produces: `autounattend.xml.tmpl` that loads virtio storage + net drivers from the virtio ISO during windowsPE, creates local admin `tony`, skips OOBE and MS account, and in FirstLogonCommands: installs `OpenSSH.Server` capability, sets `sshd` to Automatic and starts it, opens firewall TCP 22, writes the public key to `C:\ProgramData\ssh\administrators_authorized_keys` with `icacls` restricted to Administrators and SYSTEM, sets `DefaultShell` registry to `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe` (Task 2 switches to pwsh).

- [ ] **Step 1: Write `test.sh`** that runs `shellcheck scripts/win-vm/*.sh` and `create.sh --dry-run --iso /dev/null`, asserting the dry-run output contains `--name tony-win11`, `--vcpus 8`, `--memory 12288`, `size=100`, `tpm-crb`, `loader.secure=yes`, and that the rendered XML in the dry-run temp dir passes `xmllint --noout` (skip with a warning if `xmllint` is absent).
- [ ] **Step 2: Run `bash scripts/win-vm/test.sh`**. Expected: FAIL (scripts missing).
- [ ] **Step 3: Implement `config.sh`, `create.sh`, and the template.** `--dry-run` prints the `virt-install` command and the rendered XML path without touching libvirt.
- [ ] **Step 4: Run `bash scripts/win-vm/test.sh`**. Expected: PASS.
- [ ] **Step 5: Real run** (requires Task 0): `scripts/win-vm/create.sh`. Expected: VM boots, installs unattended (20-40 min). Verify with `ssh -i ~/.ssh/tony-win-vm tony@$(virsh -c qemu:///system domifaddr tony-win11 | awk '/ipv4/{print $4}' | cut -d/ -f1) hostname`, which prints the guest hostname.
- [ ] **Step 6: Commit** `feat(win-vm): scripted unattended Windows 11 VM`.

### Task 2: Guest provisioning and `vm.sh` helper

**Files:**
- Create: `scripts/win-vm/provision.ps1`, `scripts/win-vm/vm.sh`
- Modify: `scripts/win-vm/test.sh`

**Interfaces:**
- Consumes: `config.sh`.
- Produces: `vm.sh <cmd>` with subcommands `start`, `stop` (ACPI shutdown, waits up to 120 s), `ip`, `ssh [args...]`, `provision` (copies `provision.ps1` and runs it), `sync` (`tar -czf - --exclude=target --exclude=node_modules --exclude=.git --exclude=dist -C <repo> . | ssh ... "tar -xzf - -C <GUEST_SRC>"` after creating the dir; guest `tar.exe` is bsdtar), `run "<pwsh command>"` (cd into `GUEST_SRC` first, propagates exit code), `screenshot [out.png]` (`virsh screenshot` then `magick` to PNG, default path `$TMPDIR/tony-win11-<timestamp>.png`, prints the path). SSH uses `-o StrictHostKeyChecking=accept-new -o UserKnownHostsFile=$HOME/.ssh/tony-win-vm.known_hosts`.
- Produces: `provision.ps1`, idempotent: `winget install --silent --accept-package-agreements --accept-source-agreements` for `Git.Git`, `Microsoft.PowerShell`, `Rustlang.Rustup`, `OpenJS.NodeJS.LTS`, and `Microsoft.VisualStudio.2022.BuildTools` with `--override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`; then `rustup default stable-x86_64-pc-windows-msvc`, `corepack enable`, `corepack prepare pnpm@latest --activate`; switches the sshd `DefaultShell` to `C:\Program Files\PowerShell\7\pwsh.exe`; prints tool versions.

- [ ] **Step 1: Extend `test.sh`** to shellcheck `vm.sh` and assert `vm.sh --help` lists all eight subcommands.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement `vm.sh` and `provision.ps1`.**
- [ ] **Step 4: Run `test.sh`.** Expected: PASS.
- [ ] **Step 5: Real run:** `vm.sh provision`, then `vm.sh run "rustc --version; cargo --version; node --version; pnpm --version; git --version"`. Expected: five version lines, exit 0. Run `vm.sh screenshot` and look at the PNG (desktop visible).
- [ ] **Step 6: Commit** `feat(win-vm): provisioning and vm.sh helper`.

## Phase 1: Workspace on Windows

Every task in this phase ends with the same two verifications: Linux `cargo test --workspace && (cd apps/cockpit && pnpm test --run)` green, and `scripts/win-vm/vm.sh sync && scripts/win-vm/vm.sh run "cargo test --workspace"` green (after Task 3).

### Task 3: Compile on Windows (gate unix-only code)

**Files:**
- Modify: `crates/tony-daemon/src/lib.rs`, `crates/tony-daemon/src/main.rs`, `crates/tony-daemon/tests/unix_socket.rs`, and any of `crates/tony-core/tests/tool_resolver.rs`, `crates/tony-core/tests/kitty_cli_port.rs`, `crates/tony-daemon/tests/telemetry_polling.rs`, `crates/tony-pty/tests/pty_registry.rs` that fail to compile or assume unix paths.

**Interfaces:**
- Produces: `tony_daemon::server` exists only on `cfg(unix)`. The `tony-daemon` binary on non-unix prints `tony-daemon server mode requires a Unix platform` to stderr and exits with code 2.

- [ ] **Step 1: Reproduce:** `vm.sh sync && vm.sh run "cargo test --workspace --no-run"`. Expected: FAIL with `unresolved import tokio::net::UnixListener` (record the exact errors).
- [ ] **Step 2: Gate** `pub mod server;` with `#[cfg(unix)]`; split `main.rs` into `#[cfg(unix)] fn main()` (existing body) and `#[cfg(not(unix))] fn main()`; add `#![cfg(unix)]` to unix-only test files; for tests that are portable except a hardcoded path, use `tempfile` or `cfg`-selected commands (follow the existing `#[cfg(windows)]` pattern in `pty_registry.rs:25-30`).
- [ ] **Step 3:** `vm.sh run "cargo test --workspace"`. Expected: compiles; record any failing tests. Failures caused by tasks 4-8 scope are left for those tasks and listed in the commit message; any other failure is fixed here.
- [ ] **Step 4:** Linux suite green.
- [ ] **Step 5: Commit** `fix(windows): gate unix socket server and unix-only tests`.

### Task 4: Hide child-process consoles

**Files:**
- Create: `crates/tony-core/src/process.rs`
- Modify: `crates/tony-core/src/lib.rs`, `crates/tony-core/src/kitty_cli.rs:31`, `apps/cockpit/src-tauri/src/web_proxy.rs:386`, `apps/cockpit/src-tauri/src/lib.rs:316,378`
- Test: `crates/tony-core/tests/process.rs`

**Interfaces:**
- Produces: `pub fn background_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command` in `tony_core::process`: returns `Command::new(program)` with, on Windows only, `std::os::windows::process::CommandExt::creation_flags(0x0800_0000)` (`CREATE_NO_WINDOW`). All four spawn sites use it. PTY spawns (portable-pty) are untouched.

- [ ] **Step 1: Test** `background_command_runs_and_captures_stdout`: on unix run `sh -c "echo ok"`, on windows run `cmd /C echo ok`; assert status success and trimmed stdout `"ok"`.
- [ ] **Step 2:** Run `cargo test -p tony-core --test process`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement** and replace the four `Command::new` sites.
- [ ] **Step 4:** Linux + VM test runs green.
- [ ] **Step 5: Commit** `fix(windows): spawn helper processes without console windows`.

### Task 5: Windows-aware tool resolver

**Files:**
- Modify: `crates/tony-core/src/tools.rs:47-80,190-200`
- Test: `crates/tony-core/tests/tool_resolver.rs` (new `#[cfg(windows)]` tests; keep existing unix tests under `#[cfg(unix)]`)

**Interfaces:**
- Produces (behavior of `SystemToolResolver`, signatures unchanged): home dir = env `HOME` if non-empty else `USERPROFILE`. On Windows, a candidate name without an extension is tried only with each `PATHEXT` extension (env value, default `.COM;.EXE;.BAT;.CMD`), in `PATHEXT` order, per search dir, never bare (npm drops an extensionless POSIX shell shim next to the `.cmd`); a name that already has an extension is tried as-is; any existing regular file counts as executable. Extra search dirs on Windows: `%APPDATA%\npm`, `%LOCALAPPDATA%\pnpm`, `<home>\.bun\bin`, `<home>\.cargo\bin`. Env lookups go through `explicit_env` when set so tests stay hermetic.

- [ ] **Step 1: Tests** (all `#[cfg(windows)]`, using `with_paths_and_env` and a `tempfile` dir):
  - `resolves_cmd_shim_via_pathext`: dir contains `claude.cmd`; env `PATHEXT=.COM;.EXE;.BAT;.CMD`; `resolve_binary(&["claude"])` ends with `claude.cmd`.
  - `ignores_extensionless_npm_shell_shim`: dir has `claude` (no extension) and `claude.cmd`; result ends with `claude.cmd`.
  - `prefers_exe_over_cmd_by_pathext_order`: dir has `codex.exe` and `codex.cmd`; result ends with `codex.exe`.
  - `uses_userprofile_when_home_missing`: env has `USERPROFILE=<tmp>` and no `HOME`; `<tmp>\.cargo\bin\rg.exe` exists; `resolve_binary(&["rg"])` finds it with empty explicit paths.
  - `finds_npm_global_shim_in_appdata`: env `APPDATA=<tmp>`, `<tmp>\npm\claude.cmd` exists; found.
- [ ] **Step 2:** `vm.sh run "cargo test -p tony-core --test tool_resolver"`. Expected: the five new tests FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** VM + Linux green.
- [ ] **Step 5: Commit** `feat(windows): PATHEXT and USERPROFILE aware tool resolution`.

### Task 6: Windows default shell

**Files:**
- Modify: `crates/tony-pty/src/lib.rs:42-90`
- Test: `crates/tony-pty/tests/pty_registry.rs` (or a new `crates/tony-pty/tests/shells.rs`)

**Interfaces:**
- Produces: `detect_available_shells` on Windows when `SHELL` is unset marks exactly one option `is_default = true`: first found of `pwsh`, `powershell`, `cmd`. Git Bash (`bash`) is listed if found, never default unless `SHELL` points to it. Unix behavior unchanged.

- [ ] **Step 1: Tests** (`#[cfg(windows)]`, `SystemToolResolver::with_paths_and_env` and empty `.exe` files):
  - `windows_defaults_to_pwsh_when_present`: dir has `pwsh.exe`, `powershell.exe`, `cmd.exe`, `bash.exe`; no `SHELL`; default id `"pwsh"`.
  - `windows_falls_back_to_windows_powershell`: dir has `powershell.exe`, `cmd.exe`, `bash.exe`; default id `"powershell"`.
  - `windows_never_defaults_to_git_bash`: dir has `bash.exe`, `cmd.exe`; default id `"cmd"`.
- [ ] **Step 2:** VM run. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** VM + Linux green.
- [ ] **Step 5: Commit** `feat(windows): default to PowerShell for new terminal Panes`.

### Task 7: Windows telemetry Adapter

**Files:**
- Modify: `Cargo.toml` (workspace dep `sysinfo = "<exact latest>"`), `crates/tony-daemon/Cargo.toml` (`[target.'cfg(windows)'.dependencies] sysinfo.workspace = true`), `crates/tony-daemon/src/adapters/mod.rs`, `apps/cockpit/src-tauri/src/lib.rs:15-30,457-460`
- Create: `crates/tony-daemon/src/adapters/sysinfo_stats.rs` (`#[cfg(windows)]`)
- Test: `crates/tony-daemon/tests/windows_adapters.rs` (`#![cfg(windows)]`)

**Interfaces:**
- Consumes: `tony_core::{TelemetryProvider, HostMetrics, ProcessMetrics, CompositeHostAdapters, HostAdapters}`, `LinuxGpuProbe`, `GpuProbe`, `DockerCliAdapter`.
- Produces: `pub struct SysinfoTelemetryProvider` implementing `TelemetryProvider` (holds `Mutex<sysinfo::System>` + `Mutex<sysinfo::Networks>` + a `Box<dyn GpuProbe>`; network rates computed from deltas since last sample; top processes sorted by CPU, same count the Linux provider returns). `pub struct WindowsHostAdapters` with `new()` / `Default`, wrapping `CompositeHostAdapters<SysinfoTelemetryProvider, DockerCliAdapter>`, implementing `HostAdapters` like `LinuxHostAdapters`. App: `#[cfg(windows)]` uses `WindowsHostAdapters`; `FallbackHostAdapters` remains only for `not(any(target_os = "linux", windows))`.

- [ ] **Step 1: Tests:** `sample_host_reports_ram`: `ram_total_bytes > 0` and `ram_used_bytes <= ram_total_bytes`. `second_sample_reports_cpu`: sample twice 300 ms apart, `cpu_percent` is `Some(v)` with `0.0..=100.0`. `top_processes_nonempty_and_sorted`: non-empty, CPU non-increasing. `gpu_unavailable_without_nvidia_smi`: provider built with a `LinuxGpuProbe::with_sources("definitely-not-nvidia-smi", "C:\\nonexistent", SystemProcessRunner)` yields `GpuTelemetry::Unavailable`.
- [ ] **Step 2:** VM run. Expected: FAIL.
- [ ] **Step 3: Implement** and wire the app.
- [ ] **Step 4:** VM + Linux green; `vm.sh run "cargo build -p tony-the-cat-desktop"` succeeds.
- [ ] **Step 5: Commit** `feat(windows): sysinfo-backed telemetry Adapter`.

### Task 8: Separator-agnostic file explorer paths

**Files:**
- Create: `apps/cockpit/src/lib/paths.ts`, `apps/cockpit/src/lib/paths.test.ts`
- Modify: `apps/cockpit/src/components/PaneViews.tsx:44-51` and any other frontend site that splits or joins paths with `/` (grep `lastIndexOf("/")`, `split("/")`, `` `${...}/` ``).

**Interfaces:**
- Produces: `export function parentDir(path: string): string | null` (null at root), `export function isRoot(path: string): boolean`, `export function joinPath(dir: string, name: string): string` (uses `\` if `dir` contains `\` and no `/`, else `/`), `export function basename(path: string): string`.

- [ ] **Step 1: Tests:** `parentDir("/home/a/b") === "/home/a"`, `parentDir("/home") === "/"`, `parentDir("/") === null`, `parentDir("C:\\Users\\x") === "C:\\Users"`, `parentDir("C:\\Users") === "C:\\"`, `parentDir("C:\\") === null`, `parentDir("\\\\srv\\share\\dir") === "\\\\srv\\share"`, `parentDir("\\\\srv\\share") === null`, `parentDir("C:\\Users\\x\\") === "C:\\Users"`; `isRoot` true for `/`, `C:\`, `\\srv\share`; `joinPath("C:\\a", "b") === "C:\\a\\b"`, `joinPath("C:\\", "b") === "C:\\b"`, `joinPath("/a", "b") === "/a/b"`, `joinPath("/", "b") === "/b"`; `basename("C:\\a\\b.txt") === "b.txt"`.
- [ ] **Step 2:** `cd apps/cockpit && pnpm test --run src/lib/paths.test.ts`. Expected: FAIL.
- [ ] **Step 3: Implement** and route `PaneViews.tsx` (and other found sites) through it; extend `PaneViews.test.tsx` with a case that a Windows `currentDir` of `C:\` disables "up".
- [ ] **Step 4:** `pnpm test --run` green on Linux and `vm.sh run "cd apps/cockpit; pnpm install --frozen-lockfile; pnpm test --run"` green.
- [ ] **Step 5: Commit** `fix(cockpit): handle Windows drive and UNC paths in the file explorer`.

## Phase 2: Package and ship

### Task 9: Windows bundle config and packaging script

**Files:**
- Create: `apps/cockpit/src-tauri/tauri.windows.conf.json`, `scripts/package-windows.ps1`, generated icons in `apps/cockpit/src-tauri/icons/`
- Modify: `apps/cockpit/package.json` (devDependency `@tauri-apps/cli` pinned exact 2.x; script `"tauri": "tauri"`), `.gitignore` (`dist-windows/`)

**Interfaces:**
- Produces: `tauri.windows.conf.json` = `{ "mainBinaryName": "tony-the-cat", "bundle": { "active": true, "targets": ["nsis"], "icon": ["icons/32x32.png","icons/128x128.png","icons/icon.ico"], "windows": { "webviewInstallMode": { "type": "downloadBootstrapper" }, "nsis": { "installMode": "currentUser" } } } }`.
- Produces: `scripts/package-windows.ps1 [-OutDir dist-windows]`: runs `pnpm install --frozen-lockfile` and `pnpm tauri build --features custom-protocol` in `apps/cockpit`, then copies the NSIS setup exe to `<OutDir>/TonyTheCat_<version>_x64-setup.exe` and zips `target/release/tony-the-cat.exe` to `<OutDir>/TonyTheCat_<version>_x64_portable.zip`; `<version>` from `tauri.conf.json`. Exits non-zero if either artifact is missing.

- [ ] **Step 1:** `cd apps/cockpit && pnpm add -D -E @tauri-apps/cli@<latest 2.x> && pnpm tauri icon src-tauri/icons/icon.png`; keep generated `icon.ico`, `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`; delete unrelated mobile outputs.
- [ ] **Step 2:** Linux check: `cargo build --release -p tony-the-cat-desktop --features custom-protocol` still works and `pnpm tauri build` on Linux produces no bundles (base config unchanged).
- [ ] **Step 3:** `vm.sh sync && vm.sh run "pwsh -File scripts/package-windows.ps1"`. Expected: both artifacts listed in `dist-windows`.
- [ ] **Step 4:** In the VM, run the setup exe silently (`vm.sh run ".\dist-windows\TonyTheCat_0.1.0_x64-setup.exe /S"`) and verify it installs under `%LOCALAPPDATA%` without UAC; launch the installed app via `vm.sh run "Start-Process ..."`; `vm.sh screenshot`; view the PNG and confirm the Cockpit renders.
- [ ] **Step 5: Commit** `feat(windows): NSIS per-user installer and portable zip packaging`.

### Task 10: CI and release workflows

**Files:**
- Create: `.github/workflows/ci.yml`, `.github/workflows/release.yml`

**Interfaces:**
- `ci.yml`: on `pull_request` and `push` to `main`. Matrix `ubuntu-24.04`, `windows-latest`. Steps: checkout, `dtolnay/rust-toolchain` (stable, pinned tag), `Swatinem/rust-cache` (pinned), pnpm + Node LTS setup (pinned), Ubuntu only: `sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev`; `cargo test --workspace`; `cd apps/cockpit && pnpm install --frozen-lockfile && pnpm test --run && pnpm build`.
- `release.yml`: on `push` tags `v*`. `windows-latest`: same setup, `pwsh -File scripts/package-windows.ps1`, then `gh release create "$GITHUB_REF_NAME" dist-windows/* --draft --title "$GITHUB_REF_NAME" --generate-notes` with `permissions: contents: write`.

- [ ] **Step 1:** Write both workflows; validate locally with `actionlint` if available (`pacman -Qi actionlint`), else note it.
- [ ] **Step 2:** Push the branch and open a draft PR (with user approval), observe `ci.yml` on both OSes with `gh run watch`. Expected: green. Fix and repeat until green.
- [ ] **Step 3:** Do NOT push a tag. Document in the PR how to cut a release (`git tag v0.1.0 && git push origin v0.1.0`); the user decides.
- [ ] **Step 4: Commit** `ci: Linux and Windows test matrix plus Windows release workflow`.

### Task 11: Docs and end-to-end smoke

**Files:**
- Modify: `README.md` (Windows section: download options, SmartScreen "More info, Run anyway" note, WebView2 note for portable, build-from-source steps, VM workflow pointer), `docs/feature-ideas.md` (entry: Cockpit "Launch Windows VM" action reusing `scripts/win-vm/`, alongside Android/iOS emulator ideas), `GLOSSARY.md` only if a new domain term is introduced
- Create: `docs/adr/0004-windows-distribution.md` (decisions D1, D7, D8, D9 in the ADR style of `0003`), `scripts/win-vm/README.md` (create, provision, sync, run, screenshot, 90-day rebuild)

- [ ] **Step 1:** Write docs.
- [ ] **Step 2: Smoke in VM** with the installed build, capturing a `vm.sh screenshot` after each: app launches with no console window; new terminal **Pane** opens PowerShell and `echo $PSVersionTable.PSVersion` renders; resize the window and confirm the terminal reflows; file explorer navigates `C:\Users` then up to `C:\` and stops; system monitor shows nonzero CPU and RAM; webpage preview loads `https://example.com`; agent **Pane** finds an npm-installed CLI if present (else note "not installed"); take 5 screenshots 2 s apart during telemetry polling and confirm no console window flashes; copy the portable exe into `C:\Users\tony\Downloads\Tony The Cat\` and launch it; create a **Workspace**, close, relaunch, confirm it persisted and `%APPDATA%\tony-the-cat\workspaces.toml` exists.
- [ ] **Step 3:** Attach the screenshot paths and results to the PR description.
- [ ] **Step 4:** Create a `ready-for-human` GitHub issue "Windows code signing" (stub: options are Azure Trusted Signing or an OV certificate; out of scope for this work).
- [ ] **Step 5: Commit** `docs: Windows distribution ADR, README, and VM workflow`.
