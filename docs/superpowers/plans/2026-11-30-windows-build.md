# Windows Build Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Tony The Cat build, test, and ship on Windows x64 (NSIS per-user installer + portable zip), built and tested in GitHub Actions on `windows-latest` and hand-tested by the user on their dual-boot Windows 11.

**Architecture:** No local Windows environment: the development host is CachyOS. Task 3 adds a Linux + Windows CI matrix and makes the Rust workspace compile on Windows; every later task is verified by pushing the branch and watching the Windows CI job. Phase 1 adds `cfg` seams (unix-only socket server, hidden child consoles, safe external URL opening, `PATHEXT`-aware tool resolver, Windows default shell, `sysinfo` telemetry **Adapter**, separator-agnostic frontend paths). Phase 2 adds Windows-only bundle config, a packaging script, a release workflow, and a manual test checklist the user runs on real Windows.

**Tech Stack:** Rust 2024 workspace, Tauri v2, React 19 + Vitest, portable-pty (ConPTY), `sysinfo`, `tauri-plugin-opener`, PowerShell 7, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-30-windows-build-design.md`

## Deferred

Tasks 0-2 (local Windows 11 VM, issues #9-#11) are deferred until this plan is complete. Nothing below depends on them.

## Global Constraints

- Branch: `feat/windows-build` off `main`. Do not start if `git status` shows uncommitted changes you did not make; ask the user to commit them first.
- Zero em dashes in code, copy, comments, docs.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`).
- Linux behavior must not change: `cargo test --workspace` and `cd apps/cockpit && pnpm test --run` stay green on Linux after every task; base `tauri.conf.json` keeps `"bundle": { "active": false, ... }`.
- Windows-only code lives behind `#[cfg(windows)]`; unix-only behind `#[cfg(unix)]`. No runtime `if cfg!(...)` branches for platform APIs that do not compile cross-platform.
- Windows targets: x64 only, Windows 10 22H2+ / 11. Installer `installMode: "currentUser"`, `webviewInstallMode: { "type": "downloadBootstrapper" }`.
- Pin every new dependency and GitHub Action to an exact version.
- Windows verification = a green `windows-latest` job of `ci.yml` on the branch's latest commit (`git push`, then `gh run watch <id> --exit-status`). Paste the run URL into the task's issue comment. Never claim Windows behavior without it. `#[cfg(windows)]` tests do not run on the Linux host, so a Linux-only green run proves nothing about them.
- Do not push tags. Do not merge.

## Review Focus

1. Console windows flashing on Windows when telemetry polls `nvidia-smi` / `docker` or when the webpage preview calls `curl`: every non-PTY child spawn must use `CREATE_NO_WINDOW` (Task 4 code + Task 11 manual check).
2. A link containing shell metacharacters (`https://example.com/?a=1&calc`) opened "externally" must open exactly that URL and start no other program (Task 4 test).
3. File explorer "up" at a drive root (`C:\`) or a UNC path (`\\server\share\dir`) must stop at the root and never produce an empty string or `C:` (Task 8 tests).
4. User has `claude` installed only via npm (`%APPDATA%\npm\claude.cmd`, next to an extensionless `claude` shell shim) and no `HOME` variable: agent **Pane** must still find the `.cmd` (Task 5 tests).
5. Running the portable exe from a folder with spaces (e.g. `C:\Users\Jane Doe\Downloads\Tony The Cat`) must launch and persist **Workspaces** to `%APPDATA%\tony-the-cat\workspaces.toml` (Task 11 manual check).

---

## Phase 1: Workspace on Windows

Every task ends with: Linux `cargo test --workspace && (cd apps/cockpit && pnpm test --run)` green, then `git push` and a green `ci.yml` run on both OSes.

### Task 3: CI matrix and compile on Windows

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `crates/tony-daemon/src/lib.rs`, `crates/tony-daemon/src/main.rs`, `crates/tony-daemon/tests/unix_socket.rs`, and any of `crates/tony-core/tests/tool_resolver.rs`, `crates/tony-core/tests/kitty_cli_port.rs`, `crates/tony-daemon/tests/telemetry_polling.rs`, `crates/tony-pty/tests/pty_registry.rs` that fail to compile or assume unix paths on Windows.

**Interfaces:**
- Produces: `ci.yml` triggered on `pull_request`, `push` to `main` and `feat/**`, and `workflow_dispatch`. Matrix `ubuntu-24.04`, `windows-latest`, `fail-fast: false`. Steps: checkout, `dtolnay/rust-toolchain` (stable), `Swatinem/rust-cache`, `pnpm/action-setup` + `actions/setup-node` (LTS, pnpm cache keyed on `apps/cockpit/pnpm-lock.yaml`); Ubuntu only: `sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev`; then `cargo test --workspace`; then in `apps/cockpit`: `pnpm install --frozen-lockfile`, `pnpm test --run`, `pnpm build`. All actions pinned to exact tags.
- Produces: `tony_daemon::server` exists only on `cfg(unix)`. The `tony-daemon` binary on non-unix prints `tony-daemon server mode requires a Unix platform` to stderr and exits with code 2.

- [ ] **Step 1:** Create `ci.yml`, push the branch, `gh run watch --exit-status`. Expected: Linux green, Windows FAIL with `unresolved import tokio::net::UnixListener` (record exact errors from `gh run view --log-failed`).
- [ ] **Step 2: Gate** `pub mod server;` with `#[cfg(unix)]`; split `main.rs` into `#[cfg(unix)] fn main()` (existing body) and `#[cfg(not(unix))] fn main()`; add `#![cfg(unix)]` to unix-only test files; for tests that are portable except a hardcoded path or command, use `tempfile` or `cfg`-selected commands (follow the existing `#[cfg(windows)]` pattern in `pty_registry.rs:25-30`).
- [ ] **Step 3:** Push; Windows job compiles. Any remaining Windows test failure that belongs to Tasks 4-8 is marked `#[cfg_attr(windows, ignore = "fixed in Task N")]` and listed in the commit message; any other failure is fixed here. Expected: both jobs green.
- [ ] **Step 4: Commit** `ci: Linux and Windows test matrix; gate unix socket server`.

### Task 4: Hidden child consoles and safe external URL opening

**Files:**
- Create: `crates/tony-core/src/process.rs`, `crates/tony-core/tests/process.rs`
- Modify: `crates/tony-core/src/lib.rs`, `crates/tony-core/src/kitty_cli.rs:31`, `apps/cockpit/src-tauri/src/web_proxy.rs:386`, `apps/cockpit/src-tauri/src/lib.rs:295-322,378`, `apps/cockpit/src-tauri/Cargo.toml`, `apps/cockpit/src-tauri/capabilities/*.json`, `Cargo.toml` (workspace dep `url`)

**Interfaces:**
- Produces: `pub fn background_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command` in `tony_core::process`: `Command::new(program)` plus, on Windows only, `CommandExt::creation_flags(0x0800_0000)` (`CREATE_NO_WINDOW`). Used at `kitty_cli.rs:31`, `web_proxy.rs:386`, `lib.rs:378`. PTY spawns (portable-pty) are untouched.
- Produces: `pub fn validate_external_url(raw: &str) -> Result<String, String>` (in `apps/cockpit/src-tauri/src/lib.rs` or a small module it owns): trims, parses with `url::Url::parse`, accepts only `http` and `https`, returns `Url::as_str()`. `open_external_url` calls it, then opens via `tauri-plugin-opener` (`app.opener().open_url(url, None::<&str>)`) on every OS. The `xdg-open` / `open` / `cmd /C start` branches are deleted: `cmd /C start` treats `&` as a command separator (command injection).

- [ ] **Step 1: Tests:** `background_command_runs_and_captures_stdout` (unix: `sh -c "echo ok"`, windows: `cmd /C echo ok`; status success, trimmed stdout `"ok"`). `validate_external_url` tests: `"https://example.com/?a=1&calc"` returns `Ok` with the `&calc` query intact; `" http://x.test "` returns `Ok("http://x.test/")`; `"file:///etc/passwd"`, `"javascript:alert(1)"`, `"calc.exe"`, `""` return `Err`.
- [ ] **Step 2:** Run `cargo test -p tony-core --test process` and the app's tests. Expected: FAIL (missing).
- [ ] **Step 3: Implement**; add `tauri-plugin-opener` (exact 2.x) and register it, with an `opener:allow-open-url` permission in the capability file.
- [ ] **Step 4:** Linux green; push; both CI jobs green.
- [ ] **Step 5: Commit** `fix(windows): hide helper consoles and open external URLs without cmd.exe`.

### Task 5: Windows-aware tool resolver

**Files:**
- Modify: `crates/tony-core/src/tools.rs:47-80,190-200`
- Test: `crates/tony-core/tests/tool_resolver.rs` (new `#[cfg(windows)]` tests; existing unix tests under `#[cfg(unix)]`)

**Interfaces:**
- Produces (behavior of `SystemToolResolver`, signatures unchanged): home dir = env `HOME` if non-empty else `USERPROFILE`. On Windows, a candidate name without an extension is tried only with each `PATHEXT` extension (env value, default `.COM;.EXE;.BAT;.CMD`), in `PATHEXT` order, per search dir, never bare (npm drops an extensionless POSIX shell shim next to the `.cmd`); a name that already has an extension is tried as-is; any existing regular file counts as executable. Extra search dirs on Windows: `%APPDATA%\npm`, `%LOCALAPPDATA%\pnpm`, `<home>\.bun\bin`, `<home>\.cargo\bin`. Env lookups go through `explicit_env` when set so tests stay hermetic.

- [ ] **Step 1: Tests** (all `#[cfg(windows)]`, `SystemToolResolver::with_paths_and_env` and a `tempfile` dir):
  - `resolves_cmd_shim_via_pathext`: dir has `claude.cmd`; env `PATHEXT=.COM;.EXE;.BAT;.CMD`; `resolve_binary(&["claude"])` ends with `claude.cmd`.
  - `ignores_extensionless_npm_shell_shim`: dir has `claude` and `claude.cmd`; result ends with `claude.cmd`.
  - `prefers_exe_over_cmd_by_pathext_order`: dir has `codex.exe` and `codex.cmd`; result ends with `codex.exe`.
  - `uses_userprofile_when_home_missing`: env `USERPROFILE=<tmp>`, no `HOME`; `<tmp>\.cargo\bin\rg.exe` exists; `resolve_binary(&["rg"])` finds it with empty explicit paths.
  - `finds_npm_global_shim_in_appdata`: env `APPDATA=<tmp>`, `<tmp>\npm\claude.cmd` exists; found.
- [ ] **Step 2:** Push; Windows job FAILS on these five.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Linux green; push; both jobs green.
- [ ] **Step 5: Commit** `feat(windows): PATHEXT and USERPROFILE aware tool resolution`.

### Task 6: Windows default shell

**Files:**
- Modify: `crates/tony-pty/src/lib.rs:42-90`
- Test: `crates/tony-pty/tests/shells.rs` (`#![cfg(windows)]`)

**Interfaces:**
- Produces: `detect_available_shells` on Windows when `SHELL` is unset marks exactly one option `is_default = true`: first found of `pwsh`, `powershell`, `cmd`. Git Bash (`bash`) is listed if found, never default unless `SHELL` points to it. Unix behavior unchanged.

- [ ] **Step 1: Tests** (`SystemToolResolver::with_paths_and_env`, empty `.exe` files, env without `SHELL`):
  - `windows_defaults_to_pwsh_when_present`: `pwsh.exe`, `powershell.exe`, `cmd.exe`, `bash.exe`; default id `"pwsh"`.
  - `windows_falls_back_to_windows_powershell`: `powershell.exe`, `cmd.exe`, `bash.exe`; default id `"powershell"`.
  - `windows_never_defaults_to_git_bash`: `bash.exe`, `cmd.exe`; default id `"cmd"`.
- [ ] **Step 2:** Push; Windows job FAILS on these.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Linux green; push; both jobs green.
- [ ] **Step 5: Commit** `feat(windows): default to PowerShell for new terminal Panes`.

### Task 7: Windows telemetry Adapter

**Files:**
- Modify: `Cargo.toml` (workspace dep `sysinfo = "<exact latest>"`), `crates/tony-daemon/Cargo.toml` (`[target.'cfg(windows)'.dependencies] sysinfo.workspace = true`), `crates/tony-daemon/src/adapters/mod.rs`, `apps/cockpit/src-tauri/src/lib.rs:15-30,457-460`
- Create: `crates/tony-daemon/src/adapters/sysinfo_stats.rs` (`#[cfg(windows)]`)
- Test: `crates/tony-daemon/tests/windows_adapters.rs` (`#![cfg(windows)]`)

**Interfaces:**
- Consumes: `tony_core::{TelemetryProvider, HostMetrics, ProcessMetrics, CompositeHostAdapters, HostAdapters, SystemProcessRunner}`, `LinuxGpuProbe`, `GpuProbe`, `DockerCliAdapter`.
- Produces: `pub struct SysinfoTelemetryProvider` implementing `TelemetryProvider` (`Mutex<sysinfo::System>` + `Mutex<sysinfo::Networks>` + `Box<dyn GpuProbe>`; network rates from deltas since last sample; top processes sorted by CPU, same count the Linux provider returns), with `new()` and `with_gpu_probe(Box<dyn GpuProbe>)`. `pub struct WindowsHostAdapters` with `new()` / `Default`, wrapping `CompositeHostAdapters<SysinfoTelemetryProvider, DockerCliAdapter>`, implementing `HostAdapters` like `LinuxHostAdapters`. App: `#[cfg(windows)]` uses `WindowsHostAdapters`; `FallbackHostAdapters` remains only for `not(any(target_os = "linux", windows))`.

- [ ] **Step 1: Tests:** `sample_host_reports_ram` (`ram_total_bytes > 0`, `ram_used_bytes <= ram_total_bytes`); `second_sample_reports_cpu` (two samples 300 ms apart, `cpu_percent` is `Some(v)`, `0.0..=100.0`); `top_processes_nonempty_and_sorted` (CPU non-increasing); `gpu_unavailable_without_nvidia_smi` (`with_gpu_probe(Box::new(LinuxGpuProbe::with_sources("definitely-not-nvidia-smi", "C:\\nonexistent", SystemProcessRunner)))` yields `GpuTelemetry::Unavailable`).
- [ ] **Step 2:** Push; Windows job FAILS on these.
- [ ] **Step 3: Implement** and wire the app.
- [ ] **Step 4:** Linux green; push; both jobs green.
- [ ] **Step 5: Commit** `feat(windows): sysinfo-backed telemetry Adapter`.

### Task 8: Separator-agnostic file explorer paths

**Files:**
- Create: `apps/cockpit/src/lib/paths.ts`, `apps/cockpit/src/lib/paths.test.ts`
- Modify: `apps/cockpit/src/components/PaneViews.tsx` (the `atRoot` / `goUp` logic near line 44) and any other frontend site that splits or joins paths with `/` (grep `lastIndexOf("/")`, `split("/")`, `` `${...}/` ``).

**Interfaces:**
- Produces: `export function parentDir(path: string): string | null` (null at root), `export function isRoot(path: string): boolean`, `export function joinPath(dir: string, name: string): string` (uses `\` if `dir` contains `\` and no `/`, else `/`), `export function basename(path: string): string`.

- [ ] **Step 1: Tests:** `parentDir("/home/a/b") === "/home/a"`, `parentDir("/home") === "/"`, `parentDir("/") === null`, `parentDir("C:\\Users\\x") === "C:\\Users"`, `parentDir("C:\\Users") === "C:\\"`, `parentDir("C:\\") === null`, `parentDir("\\\\srv\\share\\dir") === "\\\\srv\\share"`, `parentDir("\\\\srv\\share") === null`, `parentDir("C:\\Users\\x\\") === "C:\\Users"`; `isRoot` true for `/`, `C:\`, `\\srv\share`; `joinPath("C:\\a", "b") === "C:\\a\\b"`, `joinPath("C:\\", "b") === "C:\\b"`, `joinPath("/a", "b") === "/a/b"`, `joinPath("/", "b") === "/b"`; `basename("C:\\a\\b.txt") === "b.txt"`.
- [ ] **Step 2:** `cd apps/cockpit && pnpm test --run src/lib/paths.test.ts`. Expected: FAIL. (Runs on Linux: pure string logic.)
- [ ] **Step 3: Implement** and route `PaneViews.tsx` (and other found sites) through it; extend `PaneViews.test.tsx` with a case that `currentDir` of `C:\` disables "up".
- [ ] **Step 4:** Linux green; push; both jobs green.
- [ ] **Step 5: Commit** `fix(cockpit): handle Windows drive and UNC paths in the file explorer`.

## Phase 2: Package and ship

### Task 9: Windows bundle config, packaging script, packaging workflow

**Files:**
- Create: `apps/cockpit/src-tauri/tauri.windows.conf.json`, `scripts/package-windows.ps1`, `.github/workflows/release.yml`, generated icons in `apps/cockpit/src-tauri/icons/`
- Modify: `apps/cockpit/package.json` (devDependency `@tauri-apps/cli` pinned exact 2.x; script `"tauri": "tauri"`), `.gitignore` (`dist-windows/`)

**Interfaces:**
- Produces: `tauri.windows.conf.json` = `{ "mainBinaryName": "tony-the-cat", "bundle": { "active": true, "targets": ["nsis"], "icon": ["icons/32x32.png","icons/128x128.png","icons/icon.ico"], "windows": { "webviewInstallMode": { "type": "downloadBootstrapper" }, "nsis": { "installMode": "currentUser" } } } }`.
- Produces: `scripts/package-windows.ps1 [-OutDir dist-windows]`: in `apps/cockpit` runs `pnpm install --frozen-lockfile` and `pnpm tauri build --features custom-protocol`, copies the NSIS setup exe to `<OutDir>/TonyTheCat_<version>_x64-setup.exe`, zips `target/release/tony-the-cat.exe` to `<OutDir>/TonyTheCat_<version>_x64_portable.zip`; `<version>` from `tauri.conf.json`. Exits non-zero if either artifact is missing.
- Produces: `release.yml` on `workflow_dispatch` and `push` tags `v*`, `windows-latest`, same toolchain setup as `ci.yml`, runs `pwsh -File scripts/package-windows.ps1`, uploads `dist-windows/*` with `actions/upload-artifact` (name `tony-the-cat-windows`); on tags only, also `gh release create "$GITHUB_REF_NAME" dist-windows/* --draft --title "$GITHUB_REF_NAME" --generate-notes` with `permissions: contents: write`.

- [ ] **Step 1:** `cd apps/cockpit && pnpm add -D -E @tauri-apps/cli@<latest 2.x> && pnpm tauri icon src-tauri/icons/icon.png`; keep `icon.ico`, `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`; delete mobile outputs.
- [ ] **Step 2:** Linux check: `cargo build --release -p tony-the-cat-desktop --features custom-protocol` still works and `pnpm tauri build` on Linux produces no bundles.
- [ ] **Step 3:** Push; `gh workflow run release.yml --ref feat/windows-build`; `gh run watch --exit-status`; `gh run download <id> -n tony-the-cat-windows -D /tmp/...` and list both files with sizes.
- [ ] **Step 4: Commit** `feat(windows): NSIS per-user installer, portable zip, packaging workflow`.

### Task 10: Draft PR

- [ ] **Step 1:** Open a draft PR `feat/windows-build` -> `main` linking #8, listing each task's CI run URL, and the `release.yml` run URL holding the artifacts. Do not tag, do not merge.

### Task 11: Docs and user's manual Windows test

**Files:**
- Modify: `README.md` (Windows section: installer vs portable, SmartScreen "More info, Run anyway", WebView2 note for portable, build via `release.yml`, how to cut a release with a `v*` tag), `docs/feature-ideas.md` (entry: Cockpit "Launch Windows VM" action, alongside Android/iOS emulator ideas; note the VM scripts are deferred issues #9-#11)
- Create: `docs/adr/0004-windows-distribution.md` (decisions D1, D2, D7, D8 in the style of `0003`), `docs/windows-test-checklist.md`

**Interfaces:**
- Produces: `docs/windows-test-checklist.md`, a checkbox list the user runs on their dual-boot Windows with the artifacts from Task 9: installer runs with no UAC prompt and adds a Start menu entry; app launches with no console window; new terminal **Pane** opens PowerShell and `echo $PSVersionTable.PSVersion` renders; window resize reflows the terminal; file explorer goes `C:\Users` then up to `C:\` and stops; system monitor shows nonzero CPU/RAM and the real GPU if NVIDIA; watch 30 s of telemetry with no console window flashes; webpage preview loads `https://example.com`; "open externally" on `https://example.com/?a=1&b=2` opens the browser on exactly that URL; agent **Pane** finds an npm-installed CLI if present; portable exe from `C:\Users\<you>\Downloads\Tony The Cat\` launches; create a **Workspace**, close, relaunch, it persists and `%APPDATA%\tony-the-cat\workspaces.toml` exists; uninstall from Settings > Apps removes it. Each item has a "notes" field for failures.

- [ ] **Step 1:** Write docs; link the checklist in the PR body.
- [ ] **Step 2:** Create a `ready-for-human` GitHub issue "Windows code signing" (stub: Azure Trusted Signing or an OV certificate; out of scope here).
- [ ] **Step 3: Commit** `docs: Windows distribution ADR, README, and manual test checklist`; push.
- [ ] **Step 4:** Hand off to the user: artifacts link + checklist link. Their results come back as PR comments or new issues.
