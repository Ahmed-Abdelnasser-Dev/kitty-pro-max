# Windows Build Design

Date: 2026-11-30
Status: approved (grilling session, all recommendations accepted)

## Intent

Ship **Tony The Cat** (the Tauri **Cockpit**) on Windows with the same core experience as Linux: terminal and agent **Panes** over ConPTY, file explorer, editor, system monitor, and webpage preview. Windows builds and tests run in GitHub Actions on `windows-latest`; the user hand-tests the artifacts on their dual-boot Windows 11. (Revised 2026-11-30: the local Windows VM, D9-D13, is deferred until this work is complete.)

## Goals

- `cargo test --workspace` and `pnpm test` pass on Windows.
- A per-user NSIS installer (no admin prompt) and a portable zip, both x64, built in GitHub Actions on `windows-latest` and attached to a GitHub Release on `v*` tags.
- Windows telemetry for CPU, RAM, network, and top processes via the `sysinfo` crate; GPU via `nvidia-smi` when present, else `Unavailable`; Docker via the existing CLI adapter.
- Default shell on Windows: pwsh 7, else Windows PowerShell, else cmd. Git Bash selectable, never default.
- Agent CLIs installed via npm/pnpm/bun (`claude.cmd`, `codex.cmd`) resolve on Windows.
- External URLs open via `tauri-plugin-opener`, never `cmd /C start` (which treats `&` as a command separator).

## Non-goals

- ARM64 Windows. Windows older than 10 22H2.
- Code signing (stub ticket only). Auto-update.
- Linux packaging changes: Linux `tauri build` behavior stays exactly as today.
- Porting the legacy kitty-era Unix socket server (`tony-daemon/src/server.rs`) to named pipes.
- The "launch VM" **Cockpit** feature itself (recorded in `docs/feature-ideas.md` only).

## Anti-goals (failure even if it "works")

- Console windows flashing every telemetry tick (child processes like `nvidia-smi`, `docker`, `curl` spawned without `CREATE_NO_WINDOW`).
- Any regression on Linux (tests, dev loop, release build command in README).
- Verifying under Wine/Proton instead of real Windows.
- Overwriting the user's Kitty configs or Linux `~/.config/tony-the-cat` behavior.

## Constraints and facts (verified 2026-11-30)

- `tony-daemon` is linked in-process by the app (`apps/cockpit/src-tauri/Cargo.toml`); no separate service exists, so portable is viable.
- `crates/tony-daemon/src/server.rs` uses `tokio::net::UnixListener`: the workspace does not compile on Windows until it is gated `#[cfg(unix)]`. `src/main.rs` (the `tony-daemon` bin) depends on it. Tests `crates/tony-daemon/tests/unix_socket.rs`, `crates/tony-core/tests/tool_resolver.rs`, `crates/tony-core/tests/kitty_cli_port.rs`, `crates/tony-daemon/tests/telemetry_polling.rs`, `crates/tony-pty/tests/pty_registry.rs` reference unix APIs or paths and need checking.
- `apps/cockpit/src-tauri/src/lib.rs:15-30,457-460` uses `LinuxHostAdapters` on Linux and a `FallbackHostAdapters` (empty telemetry) elsewhere.
- `crates/tony-core/src/tools.rs:54` reads `HOME` only; `:192-200` checks unix exec bits; no `PATHEXT` handling.
- `crates/tony-pty/src/lib.rs:44-60` already has Windows shell candidates but picks the default from `SHELL`, which Windows lacks.
- `apps/cockpit/src/components/PaneViews.tsx:44-51` file explorer "up" logic assumes `/` separators and `/` root.
- `apps/cockpit/src-tauri/src/main.rs` already sets `windows_subsystem = "windows"` for release.
- Child process spawn sites: `crates/tony-core/src/kitty_cli.rs:31` (`SystemProcessRunner`, used by GPU and Docker probes), `apps/cockpit/src-tauri/src/web_proxy.rs:386` (`curl`), `apps/cockpit/src-tauri/src/lib.rs:316,378`.
- Only `apps/cockpit/src-tauri/icons/icon.png` exists; Windows bundling needs `icon.ico`. `@tauri-apps/cli` is not a devDependency.
- Release build command today: `cargo build --release -p tony-the-cat-desktop --features custom-protocol` (README).
- Host: KVM available, 24 threads, 31 GB RAM, ~180 GB free on `/`. Installed: qemu, libvirt, virt-install, virt-manager, virt-viewer, swtpm, OVMF (`/usr/share/edk2/x64/OVMF_CODE.secboot.4m.fd`), xorriso, magick. Missing: shellcheck, host SSH key. libvirt daemons inactive; user not in `libvirt` group.
- No CI exists (`.github/` absent).

## Approaches considered

1. **Installer only (NSIS/MSI).** Shortcuts, uninstall, WebView2 bootstrap. Rejected as sole format: the in-process daemon makes portable free.
2. **Portable only (Flutter-style folder/zip).** Tauri is a single exe, simpler than Flutter, but no WebView2 bootstrap, shortcuts, or update path.
3. **Both from one build (chosen).** NSIS `currentUser` installer as primary download plus the bare release exe zipped as portable. One CI job produces both.

Verification environment:
1. **Reuse Proton/Wine from games.** Rejected: Proton is Wine, not Windows; WebView2 and ConPTY results would be meaningless.
2. **CI only.** Proves compilation and tests, not rendering.
3. **Local Windows 11 Evaluation VM on KVM/libvirt + CI (chosen).** Scripted unattended install, rebuilt every 90 days by rerunning a script.

## Decisions

| # | Decision |
|---|----------|
| D1 | Ship NSIS per-user installer + portable zip, x64, Windows 10 22H2+ / 11. |
| D2 | GitHub Actions: `ci.yml` runs Linux + Windows tests on PRs and `main`; `release.yml` on `v*` tags builds Windows artifacts and attaches them to a GitHub Release. |
| D3 | Gate `tony-daemon::server` and the `tony-daemon` bin's server path with `#[cfg(unix)]`. |
| D4 | `WindowsHostAdapters` = `sysinfo`-backed `TelemetryProvider` + existing `LinuxGpuProbe` (nvidia-smi path works on Windows; drm root absent yields fallback) + `DockerCliAdapter`. |
| D5 | Windows default shell order: pwsh, powershell, cmd. |
| D6 | Tool resolver: home from `HOME` else `USERPROFILE`; on Windows honor `PATHEXT`; extra dirs `%APPDATA%\npm`, `%LOCALAPPDATA%\pnpm`, `%USERPROFILE%\.bun\bin`, `%USERPROFILE%\.cargo\bin`. |
| D7 | Unsigned; SmartScreen accepted. Signing gets a stub ticket. No auto-update. |
| D8 | Linux bundling unchanged: Windows bundle settings live in `apps/cockpit/src-tauri/tauri.windows.conf.json` (Tauri v2 platform config merge); base `tauri.conf.json` keeps `bundle.active: false`. |
| D9 (deferred) | VM: Windows 11 Enterprise Evaluation ISO (user downloads it; Microsoft gates the link behind a form), unattended install via `autounattend.xml`, libvirt `qemu:///system`, name `tony-win11`, 8 vCPU, 12 GB RAM, 100 GB thin qcow2 in `/var/lib/libvirt/images/`, UEFI + Secure Boot + swtpm TPM 2.0, virtio disk/net, SPICE display. |
| D10 (deferred) | VM access: OpenSSH Server in guest, local user `tony`, key auth with a dedicated host key `~/.ssh/tony-win-vm`, default SSH shell pwsh. |
| D11 (deferred) | Code sync: `tar` the working tree (excluding `target/`, `node_modules/`, `.git/`, `dist/`) over SSH into `C:\src\tony-the-cat`; guest builds on its own disk. |
| D12 (deferred) | Guest toolchain via winget: Git, PowerShell 7, Rustup (stable-x86_64-pc-windows-msvc), VS 2022 Build Tools with C++ workload, Node LTS, pnpm (via corepack), WebView2 runtime (present on Win11). |
| D13 (deferred) | Scripts live in `scripts/win-vm/`. "Launch VM" Cockpit action recorded in `docs/feature-ideas.md` only. |
| D15 | Windows verification is CI (`ci.yml` matrix from the first Windows task onward) plus the user's manual checklist on dual-boot Windows. Local cross-compiling from CachyOS is not used: Rust comes from pacman (no rustup Windows std), `nsis` is AUR-only, and Tauri's Linux-to-Windows bundling is experimental. |
| D14 | Tickets are GitHub issues labeled `ready-for-agent` (or `ready-for-human` for steps needing sudo / GUI / ISO download). |

## Left to the builder

- Exact `sysinfo` version (latest stable at implementation time, pinned in `Cargo.toml`).
- `autounattend.xml` details beyond: en-US, local account `tony`, no MS account, OOBE skipped, FirstLogonCommands run provisioning, OpenSSH enabled, firewall rule for port 22.
- Pinned GitHub Action versions (exact tags, not floating majors).
