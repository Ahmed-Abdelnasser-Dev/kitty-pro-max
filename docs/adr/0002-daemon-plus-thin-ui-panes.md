# 0002. Single Daemon with Thin UI Panes

Status: accepted

`kpm-daemon` owns **Workspace** state, system/Docker polling, and all `kitty @` control over a local Unix socket, while thin `kpm-ui` Ratatui clients render the rail, action strip, and telemetry dock. Polling and Kitty state stay in one place instead of duplicating probes across separate UI panes, and chrome restarts never drop **Workspace** or **Pane** state.
