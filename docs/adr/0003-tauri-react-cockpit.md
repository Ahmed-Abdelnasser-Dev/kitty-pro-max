# 0003. Tauri + React Desktop Cockpit

Status: accepted

**Tony The Cat** (`tony-the-cat`) replaces the Ratatui + Kitty remote-control UI panes with a unified Tauri v2 desktop **Cockpit** (`apps/cockpit`) backed by Rust state (`tony-core`, `tony-daemon`) and `portable-pty` (`tony-pty`). React 19, Tailwind CSS, and `xterm.js` render the **Sidebar**, **TopBar**, **CockpitCanvas** (terminal/agent PTYs, file explorer, editor, system monitor, webpage preview), **StatusBar**, and **Overlays**, while Rust persists **Workspaces** in `~/.config/tony-the-cat/workspaces.toml` and samples host telemetry behind swappable **Adapter** traits.
