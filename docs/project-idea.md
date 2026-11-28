# Tony The Cat (`kitty-pro-max`): Project Idea & Overview

## Core Idea

**Tony The Cat** is a Wave-inspired developer **Cockpit** built in Rust and Ratatui on top of Kitty for CachyOS (KDE Plasma / Wayland).

Instead of bouncing across separate terminal windows, horizontal Kitty tabs, AI CLI windows (`claude`, `gemini`, `codex`), `btop`, and Docker CLI checks, **Tony The Cat** turns a single Kitty OS window into a mouse-first, keyboard-reachable project workspace environment while keeping Kitty's GPU terminal rendering untouched.

## Design Principles

- **Non-destructive Kitty layering:** Launching **Tony The Cat** generates an isolated runtime config under `$XDG_RUNTIME_DIR/tony-the-cat/` that includes `~/.config/kitty/kitty.conf` first (inheriting your existing theme, fonts, and opacity) and layers remote control, `splits`/`stack` layouts, hidden native tab bars, draggable titlebars, and global Cockpit shortcuts on top. Standalone Kitty windows remain unaffected.
- **Single daemon, thin UI panes:** `kpm-daemon` owns **Workspace** state (`workspaces.toml`), Kitty remote control (`KittyPort`), and host/container polling (`HostAdapters`) over a local Unix socket. Thin `kpm-ui` Ratatui clients render the chrome (`rail`, `topbar`, `dock`, `resources`).
- **Swappable capability adapters:** Hardware telemetry (`/proc`, `/sys`, `nvidia-smi`, DRM fallback), container runtimes (`docker` / `podman`, graceful `Docker off`), and tool launchers (`$SHELL`, `$EDITOR`, `$BROWSER`, AI CLIs) sit behind small trait seams so missing tools degrade quietly without crashes.
- **Restrained monochrome chrome:** Terminal-native surface colors (`Color::Reset`) with color reserved for icons, active focus indicators, and resource threshold states.

## Domain Vocabulary

- **Cockpit:** The managed Kitty OS window, its surrounding Ratatui UI chrome, and `kpm-daemon`.
- **Workspace:** A named project context in the left rail owning a root folder, layout preset, and set of **Panes**.
- **Pane:** Any content slot inside a **Workspace** (shell, AI CLI, resources detail view, browser, editor).
- **Adapter:** A swappable backend behind a capability seam (telemetry, containers, tools, Kitty control).

## What Milestone 1 Implements

1. **Launcher & Desktop Entry (`tony-the-cat`):**
   - Non-destructive layered Kitty runtime config + per-session Unix sockets.
   - Installable `Tony The Cat` desktop entry (`--install-desktop`) and CLI control helper (`tony-the-cat ctl`).
2. **Daemon & Persistence (`kpm-daemon`):**
   - Persists **Workspaces**, root directories, saved **Panes**, and layout presets to `~/.config/kitty-pro-max/workspaces.toml` and restores them on relaunch.
   - Seeds new **Workspace** folder suggestions from `~/Programming` and `~/Projects` (defaulting blank names to the folder basename).
   - Guards destructive **Workspace** removals and **Pane** closes by prompting for confirmation only when a child process is still active.
3. **Vertical Workspace Rail (`kpm-ui --role rail`):**
   - Single-click **Workspace** switching and expanded **Pane** tree with color-coded icons (Unicode with `--ascii` fallback).
   - Right-click context menus for **Workspaces** (`New Workspace`, `Rename`, `Change Folder`, `Add Pane`, `Remove`) and **Panes** (`Focus`, `Rename`, `Swap Main`, `Magnify / Restore`, `Close`) with inline editing.
4. **Top Quick-Action Strip (`kpm-ui --role topbar`):**
   - Active **Workspace** context, quick buttons for `Claude`, `Gemini`, `Codex`, and `Shell` (left-click focuses an existing AI **Pane** or spawns if absent; `Shift+Click` spawns a duplicate; `Shell` always spawns fresh).
   - Single-click layout presets: `70/30`, `50/50`, and `Focus` (`stack` magnification).
5. **Bottom Telemetry Dock & Resources Pane (`kpm-ui --role dock` / `resources`):**
   - Single-line live bar showing CPU %, RAM used/total, GPU % + VRAM (or `GPU n/a`), network up/down rates, and Docker container count (or `Docker off`).
   - Clickable `Resources` toggle opening an in-workspace **Pane** with top CPU/RAM processes and Docker container `Start`/`Stop` actions.

## Global Keyboard Shortcuts

From any content **Pane** inside the **Cockpit**:

- `Ctrl+Alt+1` / `2` / `3`: Focus `rail`, `topbar`, or `dock`
- `Ctrl+Alt+[` / `]`: Previous / next **Workspace**
- `Ctrl+Alt+7` / `5` / `F`: Apply `70/30`, `50/50`, or `Focus` layout preset
- `Ctrl+Alt+R`: Toggle the `Resources` detail **Pane**

## Future Roadmap (Milestone 2+)

- **Files & Git Worktree Drawer:** Browse project files and Git worktrees in the Cockpit with click-to-edit `micro` integration.
- **Terminal Browser Integration (`kb`):** Deep integration with `~/.local/bin/kb` via `kb ctl` and `kb mcp`.
- **External App & Emulator Orchestration:** Launch and track Android emulator, Godot, Unity, Blender, and KDE/KWin windows alongside project **Workspaces**.
- **Audio & Theme Polish:** PipeWire (`wpctl`/`pactl`) quick controls and extended workspace templates.

## Quick Launch Reference

Build all workspace binaries (`tony-the-cat`, `kpm-daemon`, `kpm-ui` must sit side-by-side or on `PATH`):

```bash
cargo build --release --workspace
./target/release/tony-the-cat
```

Optional desktop launcher installation:

```bash
./target/release/tony-the-cat --install-desktop
```
