# Tony The Cat: Project Idea & Overview

## Core Idea

**Tony The Cat** is a Wave-inspired developer **Cockpit** built with Tauri, React, xterm.js, and Rust (`tony-core`, `tony-daemon`, `tony-pty`) for Linux (CachyOS / KDE Plasma / Wayland).

Instead of bouncing across separate terminal windows, horizontal tabs, AI CLI windows (`claude`, `gemini`, `codex`), `btop`, and Docker CLI checks, **Tony The Cat** brings project terminals, AI CLIs, file browsing, text editing, live telemetry, and webpage previews into one mouse-first, keyboard-reachable desktop **Cockpit**.

## Design Principles

- **Thin React UI, Rust state and PTY core:** `apps/cockpit` renders the chrome (`TopBar`, `Sidebar`, `CockpitCanvas`, `StatusBar`, `Overlays`) while Rust (`tony-the-cat-desktop`, `tony-core`, `tony-daemon`, `tony-pty`) owns **Workspace** persistence (`~/.config/tony-the-cat/workspaces.toml`), PTY lifecycle, and host telemetry.
- **Swappable capability adapters:** Hardware telemetry (`/proc`, `/sys`, `nvidia-smi`, DRM fallback), container runtimes (`docker` / `podman`, graceful `Docker off`), and tool launchers (`$SHELL`, `$EDITOR`, `$BROWSER`, AI CLIs) sit behind small trait seams so missing tools degrade quietly without crashes.
- **Restrained monochrome chrome:** Dark and light semantic surface tokens with color reserved for brand icons, active focus indicators, and resource threshold states.

## Domain Vocabulary

- **Cockpit:** The managed desktop application, its UI chrome, and its Rust backend.
- **Workspace:** A named project context in the left sidebar owning a root folder, layout preset, and set of **Panes**.
- **Pane:** Any content slot inside a **Workspace** (terminal, AI CLI, file explorer, text editor, system monitor, webpage preview).
- **Adapter:** A swappable backend behind a capability seam (telemetry, containers, tools).

## Implemented Cockpit Features

1. **Workspace Sidebar (`Sidebar.tsx`):**
   - Single-click **Workspace** switching, expanded **Pane** tree with running/attention status dots, inline rename (`F2` or double-click), live filter (when 5+ **Workspaces** exist), and active-process close/remove guards (allowing 0 **Workspaces**).
2. **Persistence & Native Folder Picker (`tony-daemon` + `tauri-plugin-dialog`):**
   - Persists **Workspaces**, root directories, saved **Panes**, and layout presets to `~/.config/tony-the-cat/workspaces.toml` and restores them on relaunch.
   - Seeds folder suggestions from `~/Programming` and `~/Projects` and provides a native OS folder picker (`Browse...`) in the New Workspace dialog.
3. **Top Bar & Command Palette (`TopBar.tsx`, `Overlays.tsx`):**
   - Active **Workspace** switcher, `Ctrl+K` command palette, quick buttons for `Claude`, `Gemini`, and `Codex` (left-click focuses an existing AI **Pane** or spawns if absent; `Shift+Click` spawns a duplicate), `New Pane` menu, and layout presets (`70/30 Split`, `50/50 Split`, `Focus`).
4. **Cockpit Canvas & Pane Views (`CockpitCanvas.tsx`, `TerminalPane.tsx`, `PaneViews.tsx`):**
   - Keyboard- and pointer-resizable split divider, `xterm.js` PTY panes with exit restart bar, directory browser, scroll-synced text editor with unsaved-changes guard, live System & Containers view, and HTTP/HTTPS webpage preview.
5. **Bottom Status Bar (`StatusBar.tsx`):**
   - Single-line live bar showing active **Workspace**, Git branch, CPU %, RAM used, GPU %, and Docker status.

## Global Keyboard Shortcuts

- `Ctrl+K`: Open Command Palette
- `Ctrl+B`: Toggle Sidebar
- `Ctrl+Alt+[` / `]`: Previous / Next **Workspace**
- `Ctrl+Alt+F`: Toggle Focus layout
- `Ctrl+Alt+R`: Open System & Containers **Pane**
- `Ctrl+S`: Save active file in Text Editor **Pane**
- `F2`: Rename focused **Workspace** in Sidebar

## Quick Launch Reference

```bash
cd apps/cockpit && pnpm build
cd ../..
cargo build --release -p tony-the-cat-desktop --features custom-protocol
./target/release/tony-the-cat-desktop
```
