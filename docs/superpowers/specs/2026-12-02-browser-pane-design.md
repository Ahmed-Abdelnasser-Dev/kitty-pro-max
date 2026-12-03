# Webpage Pane Browser Redesign & Polish

Date: 2026-12-02
Status: ready for approval

## Intent

Transform Tony The Cat's bare native `WebpageView` into a responsive, cohesive, enjoyable built-in **Webpage Pane** browser that adopts the Cockpit's visual identity and gives clear, immediate feedback at every step—while isolating code changes cleanly in `.worktrees/feat-browser-polish` alongside parallel work in `feat/dynamic-pane-layout`.

## Goals

- **Collapsible multi-tab browsing per Webpage Pane:** Open, switch, close, and restore tabs inside a Webpage Pane, with a one-click toggle to show or hide the tab bar and reclaim vertical space.
- **Standard link-tab behavior:** `target="_blank"` and `window.open(...)` open a new tab inside the same Webpage Pane and switch to it.
- **Safe last-tab reset:** Closing the last remaining tab resets it to a fresh **Quick-Jump New Tab** view (keeping the Pane open in the Cockpit layout; closing the Pane itself remains on the Pane header `×`).
- **Per-Workspace search & visited-link history with favicons:** Typing in the address bar filters only the active Workspace's past search queries and visited links, displaying each entry's favicon, title, and URL. No bookmarks feature.
- **Rich user feedback & motion:** Edge-anchored loading progress bar, Reload ↔ Stop morph, real disabled states for Back/Forward, security/localhost indicator, one-click Copy URL confirmation, live page title + favicon in both tabs and the Pane header, transient Zoom controls, Find-in-Page strip, and DevTools toggle.
- **Actionable Connection Lost & Error screens:** Detect real network/connection failures (`ERR_CONNECTION_REFUSED`, offline, DNS failure, timeout, TLS errors) and replace raw browser error pages with a Tony-styled recovery screen (with Retry, localhost auto-retry option, Edit URL, and Open External).
- **App identity & accessibility:** Match Tony The Cat's dark/light CSS variable tokens (`--color-bg-*`, `--color-border-*`, `--color-accent`, `--color-status-*`), `lucide-react` icons, crisp `cubic-bezier(0.22, 1, 0.36, 1)` motion, full keyboard navigation, and `prefers-reduced-motion` compliance.

## Non-goals

- Bookmarks bar, bookmark folders, or cross-device sync.
- Browser extensions, password managers, or ad-blocking engines.
- Modifying `tony-core` domain types or `workspaces.toml` schema.
- Giving remote webpages access to Tauri IPC (`capabilities/default.json` remains scoped to `main` only).
- AI summarization or scraping of webpage content (per `docs/feature-ideas.md` principles).

## Anti-goals (failure even if it "works")

- Raw WebView2/WebKitGTK error screens flashing over the Cockpit UI when a local dev server is down.
- Native child webviews painting over Cockpit dropdowns, history popovers, or modals.
- Polluting `workspaces.toml` or conflicting unnecessarily with `feat/dynamic-pane-layout` in `CockpitCanvas.tsx`.
- Unbounded RAM growth on Workspace restore from eagerly spawning every background tab's native webview before it is viewed.
- Dropping `prefers-reduced-motion` or introducing laggy animations on the `requestAnimationFrame` bounds loop.

## Constraints (verified in codebase)

- **Native webview stacking (`docs/adr/0005-native-browser-webviews.md`):** Child webviews (`WebView2` on Windows, `WebKitGTK` inside `GtkOverlay` on Linux) always draw above HTML. Any React dropdown/popover covering the host rectangle **must** include `[aria-modal="true"]` or `[role="menu"]` so `WebpageView` hides the active webview while open. Inline strips above the host rectangle (tab bar, progress bar, find bar, error banner) resize `hostRef` naturally.
- **Tauri & Wry versions (`Cargo.lock`):** `tauri 2.12.7` (`unstable` feature), `wry 0.57.4`, `webview2-com 0.39.1` (Windows), `webkit2gtk 2.0.2` (Linux).
- **Zero IPC for remote webviews (`apps/cockpit/src-tauri/capabilities/default.json`):** Only `"main"` has Tauri IPC permissions. Any in-page helper script (`initialization_script`) must be strictly unprivileged and communicate only via native WebView2 `PostWebMessageAsString` / WebKitGTK user-script message handlers—never Tauri `invoke`.
- **Persistence boundary (`crates/tony-daemon/src/persistence.rs`):** `workspaces.toml` stores `{ id, title, role, cwd }` only. Browser tab state and per-Workspace history belong in a dedicated config file under `~/.config/tony-the-cat/` so `tony-core` / `tony-daemon` stay untouched.
- **Parallel-session isolation:** `main` already includes native browser webviews (`5b8c88f`, merged in `ca7dcc7`) and ignores `.worktrees/` (`d70c7a1`). Another session is working in `.worktrees/feat-dynamic-pane-layout` (`CockpitCanvas.tsx` / layout). All new browser UI goes into `BrowserPane.tsx` (re-exported as `WebpageView` from `PaneViews.tsx`) and Rust persistence goes into `browser_store.rs`, keeping `CockpitCanvas.tsx` changes to a single additive optional header/meta prop if needed.

## Approaches Considered

1. **Lazy Multi-Webview Per Tab + Native Platform Signals (Chosen):** Each `(pane_id, tab_id)` owns a child webview created lazily when first activated and hidden when switching tabs. `browser.rs` wires `WebviewBuilder` callbacks (`on_document_title_changed`, `on_navigation`, `on_page_load`) plus thin `#[cfg(windows)]` (`webview2-com`) and `#[cfg(target_os = "linux")]` (`webkit2gtk`) hooks for true navigation error detection, `can_go_back`/`can_go_forward`, `stop_loading`, and progress/favicon signals.
   - *Why:* Gives instant stateful tab switching (scroll, forms, HMR WebSockets, per-tab history) and reliable Connection Lost / Back-Forward feedback across Windows and Linux.
2. **Single Webview Per Pane + React Tab List:** Keep one webview per pane and re-navigate on tab switch.
   - *Rejected:* Destroys page state, scroll, and per-tab Back/Forward stacks on every tab switch.
3. **Multi-Webview Per Tab Without Native Platform Hooks:** Rely only on Tauri's `on_page_load` and JS `eval`.
   - *Rejected:* `on_page_load` cannot distinguish network failures (`ERR_CONNECTION_REFUSED`, offline) from normal finishes, and JS `eval` cannot reliably inspect browser-internal error pages (`chrome-error://`).

---

## Architecture & Detailed Design

### 1. Visual Layout & App Identity

Inside `PaneContainer` (`CockpitCanvas.tsx`), a Webpage Pane displays:

1. **Pane Header (existing `CockpitCanvas.tsx` row, minimally extended):** Shows the active tab's favicon (with smooth crossfade from `<Globe />` fallback) and live page title (e.g., `Vite App` instead of static `Webpage`), while preserving drag-to-reorder, Focus (`Ctrl+Alt+F`), and Close controls.
2. **Collapsible Tab Strip (toggled by user):**
   - Horizontal row (`h-[30px]`) directly under the Pane header, using `--color-bg-shell` / `--color-bg-surface` tokens and `1px solid var(--color-border-subtle)`.
   - Each tab pill shows: favicon (or animated mini-spinner while loading, or danger dot on error), truncated title (or `"New Tab"` for the Quick-Jump state), and a hover/active close `×` button (middle-click also closes).
   - **Closing the last tab:** Enforces a `>= 1` tab invariant; closing the only remaining tab resets it to a fresh **Quick-Jump New Tab** (`url: null`), hiding/destroying the previous native webview while keeping the Webpage Pane in the layout.
   - Trailing `+` button opens a fresh **Quick-Jump New Tab**.
   - Right-aligned collapse toggle (`ChevronUp`) smoothly collapses the tab strip (`160ms cubic-bezier(0.22, 1, 0.36, 1)`). When collapsed, a compact tab-count pill (`[2 tabs ▾]`) appears in the toolbar so tabs remain one click away.
3. **Browser Toolbar (`h-[38px]`):**
   - Left cluster: **Back** (`ArrowLeft`, disabled when `!canGoBack`), **Forward** (`ArrowRight`, disabled when `!canGoForward`), **Reload / Stop** (`RefreshCw` morphing to `X` while loading).
   - Center **Smart Address Bar**:
     - Left trust/env badge: pulsing local dot + `LOCAL` or Lock icon for `localhost`/`127.0.0.1`, Lock icon (`--color-status-ok`) for `https://`, subtle warning (`--color-status-warn`) for remote `http://`, Search icon on New Tab.
     - Input: auto-selects URL on focus, `Ctrl+L` shortcut when Cockpit UI is focused.
     - Right inline actions: **Copy URL** button (morphs `Copy` → `Check` in `--color-status-ok` for `1.5s` with `aria-live="polite"` status), **Clear** (`X`) while editing.
   - Right cluster: **Tabs Toggle Pill** (visible/accessible whether collapsed or expanded), **Zoom Controls / Pill** (shows `%` when `zoom !== 1` or via compact `- / 100% / +` controls), **Find in Page** (`Search` button), **DevTools** (`Code2` / `TerminalSquare` button), **Open in External Browser** (`ExternalLink`).
4. **Edge Progress Bar (`h-[2px]`):**
   - Anchored directly under the toolbar. Slides/grows across `--color-accent` during navigation and fades out cleanly on finish.
5. **Inline Find-in-Page Strip (optional collapsible row below toolbar):**
   - Opens via `Ctrl+F` (in Cockpit focus) or toolbar button; shrinks `hostRef` naturally so it never sits behind the native webview. Includes search input, match counter (`3 / 12`), Previous/Next, and Close (`Esc`).
6. **Viewport Area (`hostRef` + React States):**
   - **Normal loaded state:** Native child webview positioned over `hostRef`.
   - **Initial / First-boot Skeleton:** Subtle Tony-styled shimmer + `"Connecting to <host>..."` while the first navigation is in flight before first paint.
   - **Quick-Jump New Tab (`url: null`):** Native webview is hidden; React renders a clean Workspace-themed launch surface showing recent **Visited Links** and **Searched Words** for this Workspace (with favicons), plus quick `localhost` ports (`5173`, `3000`, `8080`, `1420`)—clicking any navigates immediately.
   - **Connection Lost / Error Screen (when native load fails):** Native webview is hidden; React renders a centered Cockpit card inside the viewport area (details in Section 4).

---

### 2. Multi-Webview Per Tab & Link Handling (`browser.rs`)

- **Webview Keying:** Keyed per `(pane_id, tab_id)` -> `"browser-<safe_pane_id>__<safe_tab_id>"`.
- **`target="_blank"` & `window.open(...)`:** In `on_new_window`, for `http://` / `https://` URLs, emit `browser-new-tab-requested` (`{ pane_id, source_tab_id, url }`) to `main` and return `NewWindowResponse::Deny`. React opens a new tab in that Webpage Pane, switches `active_tab_id` to it, persists the state, and shows/creates its native webview at `url`.
- **Commands (`apps/cockpit/src-tauri/src/browser.rs`):**
  - `browser_show(pane_id, tab_id, url, bounds)`: hides any *other* visible tab webview belonging to `pane_id`, creates the `(pane_id, tab_id)` webview if missing, places it at `bounds`, and shows it.
  - `browser_set_bounds(pane_id, tab_id, bounds)`
  - `browser_hide(pane_id, tab_id)` & `browser_hide_pane(pane_id)`
  - `browser_navigate(pane_id, tab_id, url)`
  - `browser_reload(pane_id, tab_id)`
  - `browser_stop(pane_id, tab_id)` (native `Stop` / `webkit_web_view_stop_loading` + `window.stop()` fallback)
  - `browser_go_back(pane_id, tab_id)` / `browser_go_forward(pane_id, tab_id)` (native `GoBack`/`GoForward`)
  - `browser_set_zoom(pane_id, tab_id, scale_factor)` (calls `webview.set_zoom(scale_factor)`)
  - `browser_toggle_devtools(pane_id, tab_id)` (calls `open_devtools()` / `close_devtools()`, with `"devtools"` feature enabled on `tauri` in `Cargo.toml`)
  - `browser_find(pane_id, tab_id, query, forward, find_next)` & `browser_clear_find(pane_id, tab_id)`
  - `browser_probe_local(url)` (fast `TcpStream::connect_timeout` probe for `localhost`/`127.0.0.1` auto-retry)
  - `browser_close_tab(pane_id, tab_id)` and `close_for_panes(app, pane_ids)` (closes all webviews matching `"browser-<safe_pane>__"`).
- **Events Emitted to `main`:**
  - `browser-navigated`: `{ pane_id, tab_id, url, loading, can_go_back, can_go_forward, progress }`
  - `browser-tab-meta`: `{ pane_id, tab_id, title?, favicon_url? }`
  - `browser-load-error`: `{ pane_id, tab_id, url, category, code, message }`
  - `browser-new-tab-requested`: `{ pane_id, source_tab_id, url }`
  - `browser-find-result`: `{ pane_id, tab_id, active_match, total_matches }`

#### Native Hooks & Favicon Extraction (Safe / Zero-IPC)
- **On Windows (`webview2-com` 0.39.1):** Attach `NavigationStarting`, `NavigationCompleted` (`IsSuccess == false` -> map `WebErrorStatus` to `browser-load-error`; `IsSuccess == true` -> query `CanGoBack`/`CanGoForward`), `HistoryChanged`, and `WebMessageReceived` (receive `{ type: "favicon", href }` from unprivileged `initialization_script`).
- **On Linux (`webkit2gtk` 2.0.2):** Connect `load-changed`, `load-failed` (emit `browser-load-error` and return `true` to suppress WebKit's default error page), `notify::estimated-load-progress`, and `UserContentManager` script message handler (`"tonyBrowser"`) for favicons.
- **Unprivileged `initialization_script`:** Runs after DOM ready + observes `<head>` changes, extracts `<link rel~="icon">` (else `<origin>/favicon.ico`), validates `http(s)` / `data:image/` URL, and posts to the native message handler (zero Tauri IPC).

---

### 3. Address Bar Search vs URL & Workspace-Scoped History (`browser_store.rs`)

- **Address Bar Normalization (`parseOrSearchInput`):**
  1. Explicit `http://` or `https://` -> navigate directly.
  2. Blocked explicit scheme (`javascript:`, `file:`, `data:`, etc.) -> inline `role="alert"` error, do not navigate or record.
  3. Local host/port pattern (`localhost`, `127.0.0.1`, `[::1]`, `host:port`) -> `http://...`.
  4. Domain-like single token (`example.com`, `docs.rs/tauri`) -> `https://...`.
  5. Otherwise (plain words / spaces) -> record as `kind: "search"` with `query_or_url = raw.trim()` and navigate to default search URL (`https://duckduckgo.com/?q=<encoded>`).
- **Per-Workspace History & Tab Persistence (`~/.config/tony-the-cat/browser-state.json`):**
  - Managed in Rust by `browser_store.rs` (atomic write via temp file + rename, matching `WorkspaceConfigStore`).
  - **Workspace History:** Up to `200` most recent entries per `workspace_id`, deduplicated by `(kind, normalized_key)`, storing `{ id, kind: "search" | "url", query_or_url, resolved_url, title, favicon_url, last_visited_ms, visit_count }`. Updated with live `title` and `favicon_url` as pages finish loading.
  - **Pane Tab State:** Per `pane_id`: `{ tabs_visible: bool, active_tab_id: string, tabs: [{ id, url: Option<string>, title, favicon_url }] }`. Restored on relaunch; pruned when a pane or Workspace is deleted.
- **History Dropdown UI (`[role="menu"]`):**
  - Opens when focusing/typing in the address bar (hiding the native webview via `COVERING_OVERLAY_SELECTOR`), filtering **only** entries from the active `workspace_id` (both searched words and visited links, each showing its **favicon** `<img>` with `<Globe />`/`<Search />` fallback, title, and URL).
  - Keyboard `ArrowDown` / `ArrowUp` / `Enter` / `Escape`, individual delete (`×`), and "Clear workspace history".

---

### 4. Connection Lost & Error Screens

When `browser-load-error` fires for the active tab:
1. `WebpageView` hides the native child webview for that tab so raw browser error pages never show.
2. React renders a Tony-styled error card inside `hostRef`:
   - **Categories:** `connection_refused` (*"Dev server isn't responding at `localhost:5173`"*), `offline` (*"No internet connection"*), `dns` (*"Couldn't find `host`"*), `timeout`, `tls`, `unknown`.
   - **Actions:** **Retry** button (with spin feedback), **Auto-retry every 2s** toggle on `localhost`/`127.0.0.1` (backed by `browser_probe_local`), **Edit URL**, and **Open in External Browser**.

---

### 5. Motion, Animations & User Feedback

All animations obey `@media (prefers-reduced-motion: reduce)` in `apps/cockpit/src/index.css`:
- **Tab Strip Collapse:** Smooth height + opacity transition (`160ms cubic-bezier(0.22, 1, 0.36, 1)`).
- **Tab Enter / Switch:** Subtle `tab-enter` slide/fade (`120ms`) and active tab highlight.
- **Progress Bar:** Smooth width glide (`transition-[width,opacity] duration-150 ease-out`) with subtle shimmer while connecting.
- **Micro-interactions:** Button press (`active:scale-[0.94]`), Reload → Stop morph, Copy URL → green Check flash, ephemeral Zoom badge (click to reset to 100%).

---

### 6. Calls Made in This Design (Verify While Reading)

1. **Search engine default:** Plain search phrases route to `https://duckduckgo.com/?q=...` while recording the typed phrase in Workspace history.
2. **New Tab surface:** `+` (and resetting the last tab) opens a local **Quick-Jump New Tab** showing this Workspace's searched words, visited links with favicons, and quick `localhost` ports (`5173`, `3000`, `8080`, `1420`) without launching a webview until navigated.
3. **DevTools in release builds:** Enable Tauri's `"devtools"` feature in `apps/cockpit/src-tauri/Cargo.toml` so the DevTools button works in packaged builds as well as dev mode.
4. **Localhost auto-retry probe:** Use a lightweight Rust TCP connect probe (`browser_probe_local`) for `localhost` auto-retry rather than repeatedly reloading the full WebView.
5. **Separate persistence file:** Persist tabs and per-Workspace history in `~/.config/tony-the-cat/browser-state.json` instead of altering `workspaces.toml`.

## Left to the Builder

- Exact Rust error-enum mapping from `COREWEBVIEW2_WEB_ERROR_STATUS` and `webkit2gtk::LoadError` / `NetworkError` into the 6 UI error categories.
- Exact `browser-state.json` pruning limits and favicon URL sanitization (`http://`, `https://`, `data:image/` length cap).
- Extracting `WebpageView` from `apps/cockpit/src/components/PaneViews.tsx` into `BrowserPane.tsx` (re-exporting `WebpageView` to preserve existing imports).
- Full Vitest and Cargo unit tests.
