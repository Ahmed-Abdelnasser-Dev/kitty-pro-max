# 0002. Single Daemon with Thin UI Panes

Status: superseded by ADR 0003 (Tauri + React Desktop Cockpit)

`tony-daemon` (formerly `kpm-daemon`) owned **Workspace** state, system/Docker polling, and all `kitty @` control over a local Unix socket, while thin Ratatui clients rendered the rail, action strip, and telemetry dock. Polling and state stayed in one place instead of duplicating probes across separate UI panes, and chrome restarts never dropped **Workspace** or **Pane** state.
