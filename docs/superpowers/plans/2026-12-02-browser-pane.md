# Webpage Pane Browser Redesign & Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade Tony The Cat's Webpage Pane into a collapsible multi-tab native browser with Workspace-scoped search/link history (and favicons), smooth motion and feedback controls, and actionable Connection Lost / Error screens—isolated in `.worktrees/feat-browser-polish`.

**Architecture:** Rust owns multi-tab child webview lifecycles (`browser.rs`) and atomic JSON persistence for tabs and per-Workspace history (`browser_store.rs`) under `~/.config/tony-the-cat/browser-state.json`. React renders all browser chrome, collapsible tabs, `[role="menu"]` Workspace history dropdown, Quick-Jump New Tab, and Connection Lost cards inside `BrowserPane.tsx`, resizing `hostRef` cleanly around inline strips and hiding native webviews whenever overlays/errors/new-tabs are active.

**Tech Stack:** Rust (`tauri 2.12.7` with `unstable` + `devtools`, `wry 0.57.4`, `webview2-com 0.39.1`, `webkit2gtk 2.0.2`, `serde`, `serde_json`), React 19, TypeScript, Tailwind CSS v4, `lucide-react`, Vitest + Testing Library, Cargo test.

**Spec:** `docs/superpowers/specs/2026-12-02-browser-pane-design.md`

## Global Constraints

- Work strictly inside `D:\tony-the-cat\.worktrees\feat-browser-polish` (branch `feat/browser-polish`); do not touch `tony-core` or `workspaces.toml`.
- Keep `apps/cockpit/src-tauri/capabilities/default.json` scoped to `["main"]` only; child browser webviews receive zero Tauri IPC access.
- Any React menu/popover that covers `hostRef` must carry `[role="menu"]` or `[aria-modal="true"]` so the active native webview hides while it is open.
- Honor `@media (prefers-reduced-motion: reduce)` in `apps/cockpit/src/index.css` for all new transitions and keyframes.
- Preserve existing `WebpageView` export from `apps/cockpit/src/components/PaneViews.tsx` and keep `CockpitCanvas.tsx` changes minimal and additive to avoid merge conflicts with `feat/dynamic-pane-layout`.

## Review Focus

- **Corrupt or unreadable `browser-state.json` on startup:** Must fall back cleanly to default empty state without panicking, and atomic saves must not leave partial files. (Covered in Task 1)
- **Unsafe or oversized favicon URLs from `initialization_script`:** Must reject `javascript:`, `file:`, and `data:image/` payloads over `16384` bytes before persisting or emitting to `main`. (Covered in Task 1 & Task 2)
- **Stale events from background or closed tabs:** Events arriving for an inactive or closed `(pane_id, tab_id)` must not overwrite the active tab's loading/error state or re-show a hidden webview. (Covered in Task 2 & Task 5)
- **Cross-Workspace history leakage & orphaned state:** Workspace A's searches and visited links must never appear in Workspace B, and `close_pane` / `remove_workspace` must prune stale pane/workspace state. (Covered in Task 1 & Task 6)
- **Native webview painting over dropdowns or error/new-tab cards:** Opening the `[role="menu"]` history dropdown, showing the Connection Lost card, or switching to a Quick-Jump New Tab (`url: null`) must hide the native webview and keep it hidden across `requestAnimationFrame` ticks. (Covered in Task 5 & Task 6)

---

## File Structure

- **Create:** `apps/cockpit/src-tauri/src/browser_store.rs` — Persisted `BrowserStateFile`, per-pane tab state, per-Workspace search/link history, favicon sanitization, pruning, and Tauri store commands.
- **Modify:** `apps/cockpit/src-tauri/Cargo.toml` — Enable `"devtools"` feature on `tauri`.
- **Modify:** `apps/cockpit/src-tauri/src/browser.rs` — `(pane_id, tab_id)` webview lifecycle, `target="_blank"` new-tab event, zoom, stop, find, devtools, localhost TCP probe, and `#[cfg(windows)]` / `#[cfg(target_os = "linux")]` native error/history/progress/favicon hooks.
- **Modify:** `apps/cockpit/src-tauri/src/lib.rs` — Register `browser_store` state/commands, register new `browser` commands, prune browser state in `close_pane` and `remove_workspace`.
- **Modify:** `apps/cockpit/src/types.ts` — Add browser store, tab, history, error, find, and new-tab payload types + `api.*` bindings.
- **Create:** `apps/cockpit/src/lib/browserUrl.ts` & `apps/cockpit/src/lib/browserUrl.test.ts` — URL/search normalization, trust badge classification, and localhost detection.
- **Modify:** `apps/cockpit/src/index.css` — Collapsible tab strip transitions, progress shimmer, skeleton pulse, and reduced-motion entries.
- **Create:** `apps/cockpit/src/components/BrowserErrorCard.tsx` — Connection Lost / Error recovery card with localhost TCP auto-retry.
- **Create:** `apps/cockpit/src/components/BrowserHistoryMenu.tsx` — `[role="menu"]` Workspace-scoped history dropdown with favicons and keyboard navigation.
- **Create:** `apps/cockpit/src/components/BrowserPane.tsx` & `apps/cockpit/src/components/BrowserPane.test.tsx` — Full multi-tab `WebpageView` with collapsible tab strip, progress bar, Reload/Stop morph, copy feedback, zoom pill, Find strip, DevTools, Quick-Jump New Tab, and error/history integration.
- **Modify:** `apps/cockpit/src/components/PaneViews.tsx` — Re-export `WebpageView` from `./BrowserPane`.
- **Modify:** `apps/cockpit/src/components/CockpitCanvas.tsx` & `apps/cockpit/src/App.tsx` — Pass `workspaceId` and live active-tab `{ title, faviconUrl }` callback so the Pane header reflects the active page.
- **Modify:** `docs/adr/0005-native-browser-webviews.md` — Update `target=_blank` consequence note.

---

### Task 1: Browser State & Workspace History Store (`browser_store.rs`)

**Files:**
- Create: `apps/cockpit/src-tauri/src/browser_store.rs`
- Modify: `apps/cockpit/src-tauri/src/lib.rs` (add `pub mod browser_store;`, state, commands, and prune hooks)

**Interfaces:**
- Produces:
  - `BrowserTabState { id: String, url: Option<String>, title: String, favicon_url: Option<String> }`
  - `BrowserPaneState { tabs_visible: bool, active_tab_id: String, tabs: Vec<BrowserTabState> }`
  - `HistoryKind` (`Search | Url`)
  - `HistoryEntry { id: String, kind: HistoryKind, query_or_url: String, resolved_url: String, title: String, favicon_url: Option<String>, last_visited_ms: u64, visit_count: u32 }`
  - `BrowserStateSnapshot { panes: HashMap<String, BrowserPaneState>, history_by_workspace: HashMap<String, Vec<HistoryEntry>> }`
  - `sanitize_favicon_url(raw: &str) -> Option<String>`
  - `BrowserStore::load(path: PathBuf) -> Self`
  - Tauri commands: `browser_get_state`, `browser_save_pane_state`, `browser_record_history`, `browser_delete_history_entry`, `browser_clear_workspace_history`.

- [ ] **Step 1: Commit the approved design doc in the worktree**

```bash
git add docs/superpowers/specs/2026-12-02-browser-pane-design.md
git commit -m "docs: add webpage pane redesign and polish spec"
```

- [ ] **Step 2: Write failing unit tests in `apps/cockpit/src-tauri/src/browser_store.rs`**

Create `browser_store.rs` with stub types/methods and `#[cfg(test)] mod tests` asserting:
- `corrupt_json_falls_back_to_empty_state`: writing invalid JSON to `browser-state.json` loads default empty state without panicking.
- `sanitize_favicon_allows_http_https_and_bounded_data_image_only`: rejects `javascript:alert(1)`, `file:///a`, and `data:image/png;base64,...` > 16384 chars; accepts `https://site/icon.png` and small `data:image/svg+xml,...`.
- `record_history_is_isolated_per_workspace_and_deduplicates_with_cap`: recording searches & URLs in `ws-1` and `ws-2` keeps them separated, increments `visit_count` on repeat entries, updates `title`/`favicon_url`, and caps each Workspace at `200` entries.
- `prune_removes_closed_panes_and_deleted_workspaces`: `prune_pane("p1")` and `prune_workspace("ws-1", &["p1".into()])` delete matching keys and persist atomically.

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test -p tony-the-cat-desktop browser_store`
Expected: FAIL (stubs unimplemented / module not wired in `lib.rs`).

- [ ] **Step 4: Implement `BrowserStore` and commands in `apps/cockpit/src-tauri/src/browser_store.rs` and wire into `lib.rs`**

- Resolve default config path next to `workspaces.toml` (`default_browser_state_path(None)` -> `~/.config/tony-the-cat/browser-state.json`).
- Use atomic temp-file write + rename (with `std::fs::create_dir_all` on parent).
- Wrap store in `Mutex<BrowserStore>` inside `AppState` (or separate `tauri::Builder::manage(BrowserStoreState)` so `lib.rs` diff is minimal!). **Prefer separate `.manage(Mutex::new(BrowserStore::load(...)))`** so existing `AppState` fields stay untouched.
- Call `prune_pane` in `close_pane` and `prune_workspace` in `remove_workspace`.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p tony-the-cat-desktop browser_store`
Expected: PASS (4+ tests green).

- [ ] **Step 6: Commit Task 1**

```bash
git add apps/cockpit/src-tauri/src/browser_store.rs apps/cockpit/src-tauri/src/lib.rs
git commit -m "feat(cockpit): add persistent per-workspace browser history and tab store"
```

---

### Task 2: Multi-Tab Native Webviews & Platform Signals (`browser.rs`)

**Files:**
- Modify: `apps/cockpit/src-tauri/Cargo.toml` (add `"devtools"` feature to `tauri`)
- Modify: `apps/cockpit/src-tauri/src/browser.rs`
- Modify: `apps/cockpit/src-tauri/src/lib.rs` (register new `browser::*` commands)
- Modify: `docs/adr/0005-native-browser-webviews.md`

**Interfaces:**
- Consumes: `browser_store::sanitize_favicon_url`
- Produces:
  - Events: `browser-navigated`, `browser-tab-meta`, `browser-load-error`, `browser-new-tab-requested`, `browser-find-result`
  - Commands: `browser_show(pane_id, tab_id, url, bounds)`, `browser_set_bounds(pane_id, tab_id, bounds)`, `browser_hide(pane_id, tab_id)`, `browser_hide_pane(pane_id)`, `browser_navigate(pane_id, tab_id, url)`, `browser_reload(pane_id, tab_id)`, `browser_stop(pane_id, tab_id)`, `browser_go_back(pane_id, tab_id)`, `browser_go_forward(pane_id, tab_id)`, `browser_set_zoom(pane_id, tab_id, scale_factor)`, `browser_toggle_devtools(pane_id, tab_id)`, `browser_find(pane_id, tab_id, query, forward, find_next)`, `browser_clear_find(pane_id, tab_id)`, `browser_probe_local(url)`, `browser_close_tab(pane_id, tab_id)`
  - `close_for_panes(app, pane_ids)` closing every `"browser-<safe_pane>__*"` webview.

- [ ] **Step 1: Write failing unit tests in `apps/cockpit/src-tauri/src/browser.rs`**

Add unit tests covering:
- `tab_label_format_and_pane_prefix_matching`: `label_for("pane-1", "tab-a") == "browser-pane-1__tab-a"`, and `is_label_for_pane("browser-pane-1__tab-a", "pane-1") == true` while `is_label_for_pane("browser-pane-10__tab-a", "pane-1") == false`.
- `zoom_factor_is_clamped`: `clamp_zoom(0.1) == 0.5`, `clamp_zoom(5.0) == 2.5`, `clamp_zoom(f64::NAN) == 1.0`.
- `probe_local_accepts_only_loopback_hosts`: `is_local_probe_url("http://localhost:5173")` is `true`, `is_local_probe_url("https://example.com")` is `false`.
- `error_category_classification`: pure helper mapping error tags/codes (`connection_refused`, `offline`, `dns`, `timeout`, `tls`, `unknown`) to expected `ErrorCategory` variants.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p tony-the-cat-desktop browser::tests`
Expected: FAIL (new functions/types do not exist yet).

- [ ] **Step 3: Implement multi-tab `browser.rs`, Cargo `"devtools"` feature, and `lib.rs` command registration**

- Enable `features = ["unstable", "devtools"]` in `apps/cockpit/src-tauri/Cargo.toml`.
- Implement `(pane_id, tab_id)` keying; `browser_show` hides sibling visible tabs of the same `pane_id` before placing & showing the requested tab.
- Wire `on_document_title_changed` -> `browser-tab-meta`, `on_navigation` (reject non-http(s)), `on_new_window` -> emit `browser-new-tab-requested` + `NewWindowResponse::Deny`, `set_zoom(clamp_zoom(...))`, `open_devtools`/`close_devtools`, `browser_stop`, `browser_find` / `browser_clear_find`, `browser_probe_local` (async TCP connect with 500ms timeout on `127.0.0.1`/`localhost`/`[::1]` only).
- Inject unprivileged `INITIALIZATION_SCRIPT` (runs on DOM ready + `<head>` mutation observer) posting favicon URL via native WebView2 `window.chrome.webview.postMessage(...)` or WebKitGTK `window.webkit.messageHandlers.tonyBrowser.postMessage(...)`, validated with `sanitize_favicon_url`.
- Wire `#[cfg(windows)]` (`webview2-com`) `NavigationCompleted` (`IsSuccess == false` -> `browser-load-error`, `IsSuccess == true` -> `CanGoBack`/`CanGoForward`) and `HistoryChanged`, plus `#[cfg(target_os = "linux")]` (`webkit2gtk`) `load-changed`, `load-failed` (returning `true`), `notify::estimated-load-progress`, and `UserContentManager` handler. Keep clean non-windows/non-linux fallback so any target compiles.
- Update `docs/adr/0005-native-browser-webviews.md` note on `target=_blank` opening in a new tab in the same Pane.

- [ ] **Step 4: Run Rust test suite and build check**

Run: `cargo test --workspace`
Expected: PASS across workspace crates and `tony-the-cat-desktop`.

- [ ] **Step 5: Commit Task 2**

```bash
git add apps/cockpit/src-tauri/Cargo.toml apps/cockpit/src-tauri/src/browser.rs apps/cockpit/src-tauri/src/lib.rs docs/adr/0005-native-browser-webviews.md
git commit -m "feat(cockpit): add multi-tab native webviews and platform navigation hooks"
```

---

### Task 3: Frontend Types & Address/Search Normalization (`types.ts` + `browserUrl.ts`)

**Files:**
- Modify: `apps/cockpit/src/types.ts`
- Create: `apps/cockpit/src/lib/browserUrl.ts`
- Create: `apps/cockpit/src/lib/browserUrl.test.ts`

**Interfaces:**
- Produces:
  - `BrowserTabState`, `BrowserPaneState`, `BrowserHistoryEntry`, `BrowserStateSnapshot`
  - `BrowserNavPayload`, `BrowserTabMetaPayload`, `BrowserLoadErrorPayload`, `BrowserNewTabPayload`, `BrowserFindResultPayload`, `BrowserErrorCategory`
  - `parseBrowserInput(raw: string): { ok: true; kind: "url" | "search"; displayInput: string; url: string } | { ok: false; error: string }`
  - `classifyUrlTrust(url: string | null): "newtab" | "local" | "https" | "http"`
  - `isLocalDevUrl(url: string | null): boolean`
  - Complete `api.*` methods matching Tasks 1 and 2.

- [ ] **Step 1: Write failing Vitest tests in `apps/cockpit/src/lib/browserUrl.test.ts`**

Test:
- `localhost:5173`, `127.0.0.1:3000`, `[::1]:8080` -> `kind: "url"`, `http://...`.
- `github.com`, `docs.rs/tauri` -> `kind: "url"`, `https://...`.
- `tauri multiwebview bounds`, `useEffect` (single plain word without TLD/port) -> `kind: "search"`, `displayInput` preserved, `url: "https://duckduckgo.com/?q=..."`.
- `javascript:alert(1)`, `file:///etc/passwd` -> `{ ok: false, error: ... }`.
- `classifyUrlTrust`: returns `"local"`, `"https"`, `"http"`, `"newtab"`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `pnpm --dir apps/cockpit test -- --run src/lib/browserUrl.test.ts`
Expected: FAIL (module does not exist).

- [ ] **Step 3: Implement `browserUrl.ts` and update `types.ts`**

- Implement `parseBrowserInput`, `classifyUrlTrust`, `isLocalDevUrl`.
- Add all browser types, command wrappers, and event listeners to `apps/cockpit/src/types.ts`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `pnpm --dir apps/cockpit test -- --run src/lib/browserUrl.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit Task 3**

```bash
git add apps/cockpit/src/types.ts apps/cockpit/src/lib/browserUrl.ts apps/cockpit/src/lib/browserUrl.test.ts
git commit -m "feat(cockpit): add browser state types and URL/search normalization"
```

---

### Task 4: Motion, Shimmer & Reduced-Motion Styles (`index.css`)

**Files:**
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Produces CSS classes: `.browser-tab-strip`, `.browser-tab-enter`, `.browser-progress-indeterminate`, `.browser-skeleton` (all respecting `@media (prefers-reduced-motion: reduce)`).

- [ ] **Step 1: Add browser animations and reduced-motion rules to `apps/cockpit/src/index.css`**

- `.browser-tab-strip` with `data-open="true" | "false"` smooth `max-height` / `opacity` transition (`160ms cubic-bezier(0.22, 1, 0.36, 1)`).
- `.browser-tab-enter` (`120ms cubic-bezier(0.22, 1, 0.36, 1)` translateY/opacity).
- `.browser-progress-indeterminate` subtle horizontal gradient sweep using `--color-accent`.
- `.browser-skeleton` subtle pulse for first-paint wait state.
- Add `.browser-tab-strip, .browser-tab-enter, .browser-progress-indeterminate, .browser-skeleton` inside `@media (prefers-reduced-motion: reduce)`.

- [ ] **Step 2: Verify CSS builds cleanly**

Run: `pnpm --dir apps/cockpit build`
Expected: PASS with zero errors.

- [ ] **Step 3: Commit Task 4**

```bash
git add apps/cockpit/src/index.css
git commit -m "style(cockpit): add browser tab, progress, and skeleton animations"
```

---

### Task 5: Multi-Tab `BrowserPane`, Error Screen, & Interactive Feedback

**Files:**
- Create: `apps/cockpit/src/components/BrowserErrorCard.tsx`
- Create: `apps/cockpit/src/components/BrowserPane.tsx`
- Modify: `apps/cockpit/src/components/PaneViews.tsx` (re-export `WebpageView` from `./BrowserPane`)
- Create: `apps/cockpit/src/components/BrowserPane.test.tsx`

**Interfaces:**
- Consumes: `api.*` from `types.ts`, helpers from `browserUrl.ts`
- Produces:
  - `WebpageView({ workspaceId, paneId, initialUrl, onNavigate, onTabMetaChange })`
  - `BrowserErrorCard({ error, autoRetry, onToggleAutoRetry, onRetry, onFocusUrl, onOpenExternal })`

- [ ] **Step 1: Write failing component tests in `apps/cockpit/src/components/BrowserPane.test.tsx`**

Test:
1. **Collapsible tabs & last-tab reset:** Renders tab strip, opens a second tab with `+`, collapses tab strip (showing `[2 tabs]` toggle in toolbar), switches back, closes tabs down to the last tab, and closing the last tab resets to the Quick-Jump New Tab (`browserHide` / `browserCloseTab` called, native webview hidden).
2. **`target="_blank"` new-tab event:** Emitting `browser-new-tab-requested` for this `paneId` creates & activates a new tab at that URL and calls `browserShow` with the new `tabId`.
3. **Loading progress, Stop/Reload morph & Back/Forward state:** Emitting `browser-navigated` with `loading: true` renders Stop button (`aria-label="Stop loading"`), clicking calls `browserStop`; `can_go_back: false` disables Back button; `can_go_back: true` enables it.
4. **Copy URL & Zoom controls:** Clicking Copy URL copies active URL and shows `"Copied"` confirmation; Zoom `+` / `-` / reset pill calls `browserSetZoom` with clamped scale factor.
5. **Find-in-Page strip:** Toggling Find opens inline search bar (`browserFind`), displays match count from `browser-find-result`, and `Escape` closes it (`browserClearFind`).
6. **Connection Lost / Error screen + localhost auto-retry:** Emitting `browser-load-error` hides the native webview and renders `BrowserErrorCard` with category-specific message (`connection_refused` on `localhost:5173`), Retry button, and Auto-retry toggle calling `browserProbeLocal`.
7. **Stale event guard:** Events for a non-active `tab_id` update that background tab's metadata without hijacking the active tab's URL input or showing its error card.

- [ ] **Step 2: Run tests to verify they fail**

Run: `pnpm --dir apps/cockpit test -- --run src/components/BrowserPane.test.tsx`
Expected: FAIL (`BrowserPane` does not exist yet).

- [ ] **Step 3: Implement `BrowserErrorCard.tsx`, `BrowserPane.tsx`, and re-export from `PaneViews.tsx`**

- Keep `WebpageView` backward-compatible if `workspaceId` is omitted in existing `PaneViews.test.tsx` (default `workspaceId = "default"`).
- Hide native webview whenever: active tab has `url === null` (Quick-Jump New Tab), `error !== null` (`BrowserErrorCard`), or `COVERING_OVERLAY_SELECTOR` matches in DOM.
- Render Quick-Jump New Tab surface showing Workspace recent searches & visited links (with favicons) + quick localhost ports (`5173`, `3000`, `8080`, `1420`).
- Update `PaneViews.test.tsx` mock `api` methods if needed so existing tests continue to pass untouched.

- [ ] **Step 4: Run tests to verify they pass**

Run: `pnpm --dir apps/cockpit test -- --run src/components/BrowserPane.test.tsx src/components/PaneViews.test.tsx`
Expected: PASS across both test files.

- [ ] **Step 5: Commit Task 5**

```bash
git add apps/cockpit/src/components/BrowserErrorCard.tsx apps/cockpit/src/components/BrowserPane.tsx apps/cockpit/src/components/PaneViews.tsx apps/cockpit/src/components/BrowserPane.test.tsx apps/cockpit/src/components/PaneViews.test.tsx
git commit -m "feat(cockpit): implement multi-tab BrowserPane, controls, and error screens"
```

---

### Task 6: Workspace History Dropdown & Live Pane Header Identity

**Files:**
- Create: `apps/cockpit/src/components/BrowserHistoryMenu.tsx`
- Modify: `apps/cockpit/src/components/BrowserPane.tsx`
- Modify: `apps/cockpit/src/components/CockpitCanvas.tsx` (pass `workspaceId` and optional active-tab `{ title, faviconUrl }` to `PaneContainer` header)
- Modify: `apps/cockpit/src/App.tsx` (pass minimal callback or let `CockpitCanvas` keep transient active-tab meta per pane ID)
- Modify: `apps/cockpit/src/components/BrowserPane.test.tsx` & `apps/cockpit/src/components/CockpitCanvas.test.tsx`

**Interfaces:**
- Consumes: `BrowserHistoryEntry`, `api.browserDeleteHistoryEntry`, `api.browserClearWorkspaceHistory`
- Produces: `BrowserHistoryMenu({ entries, query, open, selectedIndex, onSelect, onDeleteEntry, onClearAll, onClose })`

- [ ] **Step 1: Write failing tests for Workspace history menu & live header title/favicon**

Add tests in `BrowserPane.test.tsx` and `CockpitCanvas.test.tsx` asserting:
- Focusing/typing in the address bar opens `[role="menu"]` showing **only** the active `workspaceId`'s searched words and visited links with favicon `<img>` (and fallback icon if missing/`onError`).
- Opening the menu hides the native webview (`browserHidePane` / `browserHide`), `ArrowDown` + `Enter` navigates and closes menu, `×` deletes an entry, and `Clear history` clears that Workspace's entries.
- `CockpitCanvas` updates a Webpage Pane header's title and favicon icon when `browser-tab-meta` arrives, while preserving non-webpage pane headers unchanged.

- [ ] **Step 2: Run tests to verify they fail**

Run: `pnpm --dir apps/cockpit test -- --run src/components/BrowserPane.test.tsx src/components/CockpitCanvas.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement `BrowserHistoryMenu.tsx`, wire into `BrowserPane.tsx` and `CockpitCanvas.tsx`**

- `BrowserHistoryMenu` renders with `role="menu"` so `COVERING_OVERLAY_SELECTOR` automatically hides the native webview while browsing suggestions.
- In `CockpitCanvas.tsx`, keep live `{ title, faviconUrl }` map keyed by `paneId` locally inside `CockpitCanvas` (so `App.tsx` doesn't even need heavy state churn!) and pass `workspaceId={workspace.id}` to `<WebpageView />`.

- [ ] **Step 4: Run full frontend + Rust verification**

Run:
- `pnpm --dir apps/cockpit test -- --run`
- `pnpm --dir apps/cockpit build`
- `cargo test --workspace`

Expected: All Vitest tests pass, `tsc && vite build` succeeds, and all Cargo workspace tests pass.

- [ ] **Step 5: Commit Task 6**

```bash
git add apps/cockpit/src/components/BrowserHistoryMenu.tsx apps/cockpit/src/components/BrowserPane.tsx apps/cockpit/src/components/CockpitCanvas.tsx apps/cockpit/src/components/BrowserPane.test.tsx apps/cockpit/src/components/CockpitCanvas.test.tsx
git commit -m "feat(cockpit): add workspace browser history dropdown and live pane header identity"
```

---

## Self-Review Notes (Completed)
- **Spec coverage:** Collapsible tabs + last-tab reset (Task 5), `target="_blank"` new tabs (Tasks 2 & 5), Workspace-scoped searched words + visited links with favicons (Tasks 1, 3, 5, 6), Connection Lost / Error screens + localhost TCP auto-retry (Tasks 2 & 5), Progress bar, Stop/Reload morph, disabled Back/Forward, trust badge, Copy URL check, Zoom, Find-in-Page, DevTools, animations + reduced motion (Tasks 2, 4, 5), live Pane header title/favicon (Task 6), and parallel-session isolation (`browser-state.json` + `BrowserPane.tsx` + minimal `CockpitCanvas.tsx` touch).
- **Type & name consistency verified** across all 6 tasks (`BrowserStore`, `browser_show`, `browser_hide_pane`, `parseBrowserInput`, `BrowserHistoryMenu`, `BrowserErrorCard`, `WebpageView`).
