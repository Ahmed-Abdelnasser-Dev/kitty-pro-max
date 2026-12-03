# 0005. Native Browser Webviews for Webpage Panes

Status: accepted

The Webpage **Pane** shows a real native child webview (WebView2 on Windows, WebKitGTK on Linux) per **Pane**, added to the main window with Tauri's multiwebview API (`Window::add_child`, `tauri` feature `unstable`). The React `WebpageView` renders the toolbar and an empty placeholder box. Each animation frame it measures the box and tells Rust (`browser.rs`) where to place, show or hide the native webview.

This replaces the previous `<iframe>` routed through a local `curl` proxy (`web_proxy.rs`). That design could not work properly: it had no WebSocket upgrades (dev-server HMR), one shared `127.0.0.1` origin for every site (cross-site rules broke JS requests and root-relative asset paths), buffered responses, and stripped secure cookies, and login pages refuse to run in frames.

## Consequences

- Any http(s) site loads as in a normal browser, including localhost dev servers with HMR, cookies and logins.
- Native webviews always draw above HTML. `WebpageView` hides its webview while any `[aria-modal="true"]` dialog or `[role="menu"]` is in the DOM. New overlays must use one of these to stay visible over a Webpage Pane.
- On Linux, Tauri packs child webviews into the window's vertical `GtkBox`, which stacks them. `browser.rs` moves the main webview and every browser webview into a `GtkOverlay` and positions children with margins.
- Browser webviews get no IPC: the `default` capability is scoped to the `main` webview label.
- `target=_blank` and `window.open` emit `browser-new-tab-requested` to `main` so the **Pane** opens a new tab in the same **Pane** (keyed by `(pane_id, tab_id)`) instead of opening native popups.
- Keyboard focus inside a browser webview stays there; Cockpit shortcuts work again after clicking the Cockpit UI.
- A browser webview lives as long as its Pane: it is hidden when the Pane unmounts (Workspace switch) and closed when the Pane or Workspace is removed.
