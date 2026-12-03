# Custom Window Bar Design

Date: 2026-12-02
Status: approved

## Intent

Replace the plain native OS window title bar on Windows and Linux with a custom, frameless cockpit window bar in **Tony The Cat**, featuring left-aligned macOS-style window controls and matching both dark and light cockpit themes.

## Goals

- Remove native OS window decorations on Windows and Linux (`"decorations": false`, `"shadow": true`) on the `"main"` window in `apps/cockpit/src-tauri/tauri.conf.json`.
- Add a dedicated `30px` `WindowBar` strip directly above the existing `44px` `TopBar` (`apps/cockpit/src/components/TopBar.tsx`), keeping `TopBar` uncluttered and preserving its responsive behavior.
- Render three left-aligned mac-style **ghost dot** controls (`Close`, `Minimize`, `Maximize / Restore`): neutral muted circles at rest that illuminate to red (`#ff5f57`), amber (`#febc2e`), and green (`#28c840`) with crisp glyphs on hover or keyboard focus, and dim softly when the window loses focus.
- Display the **Tony The Cat** app icon (`apps/cockpit/src-tauri/icons/32x32.png`) alongside `Tony The Cat` and the active workspace context in the center of the strip, balanced by a clean empty right column.
- Support full cross-platform window interactions on Windows 10/11 and Linux (KDE Plasma / Wayland and X11): dragging anywhere on empty strip space, double-clicking to maximize/restore, edge and corner resizing when unmaximized, and a crisp `1px` outer border when unmaximized.
- Maintain WCAG 2.1 AA contrast, keyboard accessibility (`:focus-visible` rings, `aria-label`s, WCAG 2.2 AA target size/spacing), `prefers-reduced-motion` support, and clean non-Tauri browser/Vitest fallbacks.

## Non-goals

- macOS-native `titleBarStyle: "Overlay"` or `NSWindow` traffic-light integration (target platforms for this work are Windows and Linux).
- Intercepting window close with a custom "active terminal process" confirmation modal (closing via the custom `Close` button behaves like the current native `X` button; a close-guard hook can be added later via `onCloseRequested` if desired).
- Redesigning `TopBar.tsx` or moving workspace/pane/theme controls into `WindowBar`.
- Writing custom Win32 (`WM_NCHITTEST` / `DwmExtendFrameIntoClientArea`) or GTK `HeaderBar` native code unless live Windows/Linux testing uncovers an unavoidable compositor blocker.

## Anti-goals (failure even if it "works")

- Clicking a window control button initiates a window drag instead of triggering minimize, maximize, or close.
- Window cannot be resized from edges or corners on KDE Plasma / Wayland or borderless Windows.
- Unmaximized window blends invisibly into dark or light desktop wallpapers on Wayland because no outer border exists.
- Webpage Pane native child webviews (`apps/cockpit/src-tauri/src/browser.rs`) overlap `WindowBar` or become misaligned from their DOM container.
- Modal overlays (`apps/cockpit/src/components/Overlays.tsx`) leave `WindowBar` undimmed or allow accidental window dragging through a modal backdrop.
- Long workspace names overflow or clip the left window controls or push the bar wider than the viewport (`640px` / `960px`).

## Constraints and Verified Facts

- `apps/cockpit/src-tauri/tauri.conf.json` configures the single `"main"` window (`1380x860`, `minWidth: 960`, `minHeight: 620`, `"resizable": true`, `"decorations": true`).
- `apps/cockpit/src-tauri/capabilities/default.json` scopes permissions to `"webviews": ["main"]` and currently lists only `"core:default"` and `"opener:allow-open-url"`. Tauri v2 requires explicit permissions for custom window controls:
  - `core:window:allow-start-dragging`
  - `core:window:allow-start-resize-dragging`
  - `core:window:allow-minimize`
  - `core:window:allow-toggle-maximize`
  - `core:window:allow-close`
  - `core:window:allow-is-maximized`
- `@tauri-apps/api` (`2.12.5`) exposes `getCurrentWindow()` with `minimize()`, `toggleMaximize()`, `close()`, `isMaximized()`, `startDragging()`, `startResizeDragging(direction)`, `onResized(...)`, and `onFocusChanged(...)`.
- `apps/cockpit/src/App.tsx` lays out the shell as a full-screen flex column (`flex h-screen w-screen flex-col overflow-hidden`). Inserting a `shrink-0` `30px` `WindowBar` above `TopBar` keeps the middle `Sidebar + CockpitCanvas` (`flex-1 min-h-0`) and `28px` `StatusBar` sized automatically.
- `apps/cockpit/src-tauri/src/browser.rs` places child webviews from DOM `getBoundingClientRect()` coordinates sent by Webpage Panes, so shifting the canvas down by `30px` keeps webview bounds aligned automatically.
- `apps/cockpit/src/components/Overlays.tsx` renders modals with `fixed inset-0`, which naturally covers `WindowBar` when open.
- App icon assets exist at `apps/cockpit/src-tauri/icons/32x32.png` (and `128x128.png`).

## Approaches Considered

1. **Approach 1: Pure Tauri v2 Window API + Thin Resize Edges (Chosen)**
   - Set `"decorations": false` and `"shadow": true` in `tauri.conf.json`, grant the required `core:window:allow-*` permissions in `capabilities/default.json`, and build `WindowBar.tsx` plus thin `4px` edge/corner resize hit strips calling `getCurrentWindow()` through a small frontend window adapter (`apps/cockpit/src/lib/window.ts`).
   - **Why chosen:** Keeps the solution 100% cross-platform between Windows and Linux without maintaining `#[cfg(windows)]` Win32/DWM or GTK Rust hooks, delegates drag/tiling directly to Windows DWM and Linux Wayland/X11 compositors, and stays cleanly testable in Vitest/browser preview. If live Windows/Linux testing reveals a compositor quirk later, a surgical Rust hook can be layered underneath without changing the UI.
2. **Approach 2: Custom Rust Window Commands + Windows Win32/DWM Hook**
   - Same React `WindowBar.tsx`, backed by custom Tauri commands in `apps/cockpit/src-tauri/src/lib.rs` (including PTY close-guard logic) and `#[cfg(windows)]` Win32/DWM frame hooks.
   - **Tradeoff:** Adds platform-specific Rust surface area up front; deferred unless live testing shows Approach 1 needs Win32 frame adjustments.
3. **Approach 3: OS-Native Client-Side Decorations (GTK HeaderBar / Win32 `WM_NCPAINT`)**
   - **Rejected:** Diverges sharply across Linux and Windows and cannot share the React dark/light cockpit palette or unified left ghost-dot controls.

## Architecture and Component Design

### 1. Tauri Configuration & Capabilities

- `apps/cockpit/src-tauri/tauri.conf.json`: set `"decorations": false` and `"shadow": true` on the `"main"` window.
- `apps/cockpit/src-tauri/capabilities/default.json`: add `core:window:allow-start-dragging`, `core:window:allow-start-resize-dragging`, `core:window:allow-minimize`, `core:window:allow-toggle-maximize`, `core:window:allow-close`, and `core:window:allow-is-maximized`.

### 2. Frontend Window Adapter (`apps/cockpit/src/lib/window.ts`)

- Encapsulate `@tauri-apps/api/window` (`getCurrentWindow()`) behind a thin, mockable interface:
  - Detect Tauri runtime safely (e.g. `isTauri()` / `__TAURI_INTERNALS__` guard with try/catch) so `pnpm dev` in a normal browser and Vitest `jsdom` tests never throw.
  - Expose actions: `minimize()`, `toggleMaximize()`, `close()`, `isMaximized()`, `startDragging()`, `startResizeDragging(direction)`, and `subscribeWindowState({ onMaximizedChange, onFocusChange })` (cleaning up `onResized` and `onFocusChanged` listeners on unmount).

### 3. `WindowBar` Component (`apps/cockpit/src/components/WindowBar.tsx`)

- **Dimensions & Layout:** `h-[30px] shrink-0 select-none`, 3-column CSS grid (`grid-cols-[1fr_auto_1fr] items-center px-3`) so the center title remains centered while never colliding with the left controls.
- **Theme Surface:** Matches cockpit shell chrome in dark and light mode (`--color-bg-shell` or slightly deeper header strip token, with `1px solid var(--color-border-subtle)` bottom border).
- **Left Control Group (macOS order: Close, Minimize, Maximize / Restore):**
  - Three `<button type="button">` controls with explicit `aria-label`s (`Close window`, `Minimize window`, `Maximize window` / `Restore window`) and tooltips.
  - Visual dots (`12px x 12px`, `rounded-full`) centered in accessible click targets satisfying WCAG 2.2 AA target spacing/size, with keyboard `:focus-visible` outlines.
  - **Ghost Dot Behavior:**
    - Resting (window focused): neutral muted fill (`rgba(255, 255, 255, 0.16)` in dark mode, `rgba(0, 0, 0, 0.18)` in light mode); glyph hidden (`opacity: 0`).
    - Group hover or `:focus-within`: each dot transitions smoothly (`120ms`, disabled under `prefers-reduced-motion: reduce`) to `#ff5f57` (Close), `#febc2e` (Minimize), `#28c840` (Maximize/Restore) with dark crisp SVG icons (`×`, `−`, and `+` / restore icon when maximized).
    - Window unfocused (`focused === false`): muted lower-contrast dots and dimmed title text (`--color-text-muted`) until hovered or refocused.
  - Stop `mousedown` and `dblclick` propagation on the button group so interacting with buttons never triggers `startDragging()` or `toggleMaximize()`.
- **Center Brand & Context:**
  - `14x14px` app icon (`apps/cockpit/src-tauri/icons/32x32.png`), `Tony The Cat`, and when an active workspace exists, `· <workspace.name>` (truncated cleanly with `min-w-0 truncate` and full-path `title` tooltip).
  - Non-interactive (`pointer-events-none` or drag-pass-through) so dragging works smoothly across the center label too.
- **Drag & Double-Click:**
  - `onMouseDown` (primary button `e.button === 0`, outside control buttons): `e.detail === 1` calls `startDragging()`; `e.detail === 2` prevents default and calls `toggleMaximize()` directly (avoiding `data-tauri-drag-region` double-triggering alongside React handlers).

### 4. Root Shell Frame & Resize Handles (`apps/cockpit/src/App.tsx`, `apps/cockpit/src/index.css`)

- Wrap the root shell in `App.tsx` with window state (`maximized`, `focused`):
  - When `!maximized`: apply a subtle `1px` outer border (`1px solid var(--color-border-strong)`) around the root container so borderless edges remain visible on Wayland and Windows.
  - When `maximized`: remove the outer border (`border-0`) so the cockpit sits flush with screen edges.
  - When `!maximized`: render 8 thin (`4px` edge, `8px` corner) invisible resize hit strips around the perimeter (`z-30`, below `z-50` modal overlays) with appropriate `cursor-*-resize` cursors that call `startResizeDragging(direction)` on primary `mousedown`. Hide resize strips when `maximized` or when any modal overlay is open (`paletteOpen || newWsOpen || appsOpen || settingsOpen || closeCandidate || removeCandidate`).

## Verification Strategy

- **Unit Tests (Vitest + RTL):**
  - Test `WindowBar.tsx` for button order (`Close`, `Minimize`, `Maximize`/`Restore`), accessible names, maximize/restore label toggling, active workspace title truncation, unfocused styling state, ghost-dot hover/focus markup, and verifying button clicks invoke the matching adapter calls without triggering `startDragging()`.
  - Test `src/lib/window.ts` safe no-op behavior in non-Tauri environments.
- **Build & Existing Suite:**
  - Run `pnpm test -- --run`, `pnpm build`, and `cargo test --manifest-path src-tauri/Cargo.toml`.
- **Live Browser & Desktop Smoke Checks:**
  - Verify `WindowBar` + `TopBar` layout, dark/light contrast, no horizontal overflow at `640px` and `960px`, and modal backdrop coverage.
  - Manual desktop verification checklist on Windows 11 and Linux (CachyOS / KDE Plasma / Wayland): drag, double-click maximize/restore, minimize, close, edge/corner resize, unfocused dimming, and Webpage Pane webview alignment.

## Left to the Builder

- Exact hit-target dimensions and CSS gap math for the three dot buttons (balancing macOS traffic-light proportions with WCAG 2.2 AA `24px` target/spacing compliance).
- Exact background token for `WindowBar` (`--color-bg-shell` vs a slightly darker shade such as `#0c0c0e` in dark / `#ededf0` in light) so it complements `TopBar` cleanly in both themes.
- Whether to include `git_branch` alongside `workspace.name` in the center title on wider viewports.
- Exact implementation of the non-Tauri detection helper and Vitest mock setup in `src/lib/window.ts`.
