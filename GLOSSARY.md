# Tony The Cat (kitty-pro-max)

A Wave-inspired developer **Cockpit** named **Tony The Cat**, built on top of Kitty for CachyOS.

## Language

**Tony The Cat**:
The user-facing **Cockpit** application and launcher identity.
_Avoid_: kpm, kitty-pro-max app

**Cockpit**:
The full managed Kitty OS window, its surrounding UI chrome, and its background state daemon.
_Avoid_: app, shell, dashboard

**Workspace**:
A named project context in the vertical rail, owning a root directory and a set of **Panes**.
_Avoid_: tab, project tab

**Pane**:
Any content slot inside a **Workspace**, such as a shell, AI CLI, browser, editor, or resource view.
_Avoid_: terminal, window, widget

**Adapter**:
A swappable backend behind a capability seam, such as GPU telemetry, Docker status, editor, browser, or external launcher.
_Avoid_: plugin, driver, integration
