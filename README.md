# Tony The Cat

A fast, mouse-first Rust TUI developer **Cockpit** for Linux (CachyOS / KDE Plasma).

## Features

- **Vertical Workspace Rail:** Organize projects into persistent named **Workspaces** backed by `workspaces.toml`, with single-click switching, expanded **Pane** trees, right-click context menus, inline rename/folder editing, and active-process close confirmation.
- **Top Quick-Action Strip:** One-click buttons for `Claude`, `Gemini`, `Codex`, and `Shell` (focuses existing AI sessions or `Shift+Click` to spawn duplicates), paired with `70/30`, `50/50`, and `Focus` layout presets.
- **Bottom Telemetry Dock & Resources Pane:** Single-line live monitor for CPU, RAM, GPU/VRAM, network throughput, and container status, plus a toggleable Resources detail **Pane** showing top processes and container Start/Stop controls.
- **Keyboard & Mouse Native:** Every primary action is reachable by mouse click, right-click menu, or global `Ctrl+Alt+...` shortcuts.
- **Swappable Adapters:** Hardware telemetry (`/proc`, `/sys`, `nvidia-smi`, DRM fallback), container runtimes (`docker` / `podman`), and CLI tools sit behind capability traits and degrade quietly when absent.

## Build & Run

Build all workspace binaries (`tony-the-cat`, `kpm-daemon`, `kpm-ui`):

```bash
cargo build --release --workspace
./target/release/tony-the-cat
```

Install binaries and desktop launcher entry (`Tony The Cat`):

```bash
install -Dm755 target/release/tony-the-cat ~/.local/bin/tony-the-cat
install -Dm755 target/release/kpm-daemon ~/.local/bin/kpm-daemon
install -Dm755 target/release/kpm-ui ~/.local/bin/kpm-ui
~/.local/bin/tony-the-cat --install-desktop
```

## Global Shortcuts

- `Ctrl+Alt+1` / `2` / `3`: Focus left rail, top strip, or bottom dock
- `Ctrl+Alt+[` / `]`: Previous / next **Workspace**
- `Ctrl+Alt+7` / `5` / `F`: Apply `70/30`, `50/50`, or `Focus` layout
- `Ctrl+Alt+R`: Toggle the Resources detail **Pane**

## Verification

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
