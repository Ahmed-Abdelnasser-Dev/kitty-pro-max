# Tony The Cat

A Wave-inspired developer **Cockpit** named **Tony The Cat**, built with Tauri, React, and Rust for Linux (CachyOS / KDE Plasma / Wayland).

## Language

**Tony The Cat**:
The user-facing **Cockpit** application and launcher identity.
_Avoid_: kpm, kitty-pro-max

**Cockpit**:
The full managed desktop application, its surrounding UI chrome, and its Rust state/PTY backend.
_Avoid_: app, shell, dashboard

**Workspace**:
A named project context in the vertical rail, owning a root directory and a set of **Panes**.
_Avoid_: tab, project tab

**Pane**:
Any content slot inside a **Workspace**, such as a terminal, AI CLI, webpage preview, file explorer, text editor, or system view.
_Avoid_: terminal, window, widget, surface

**Adapter**:
A swappable backend behind a capability seam, such as GPU telemetry, Docker status, editor, browser, or external launcher.
_Avoid_: plugin, driver, integration
