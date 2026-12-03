# Dynamic Pane Layout & Rearranging Design

Date: 2026-12-02
Status: draft (pending builder check and user approval)

## Intent

Give **Tony The Cat** (the Tauri **Cockpit**) Wave Terminal-style flexibility for arranging and sizing **Panes** inside a **Workspace**: multi-pane grids (`2x2`), asymmetric splits (`1 left + 2 right`, `2 top + 1 full-width bottom`), arbitrary nested splits, and wide multi-column rows (`5+` Panes side-by-side). Users can drag any Pane with live ghost previews, resize every internal border independently with preserved proportions, switch presets in one click, and never experience black flashes or harsh snapping when Panes move or resize.

This work is designed behind clean module seams and built in an isolated git worktree so it merges cleanly with another feature currently in development in parallel.

## Goals

- Represent each Workspace's arrangement as a persistent binary split tree (`layout_tree`) saved in `workspaces.toml` alongside the existing `LayoutPreset` for full backward compatibility.
- Auto-size newly opened Panes by splitting the largest visible Pane along its longest axis (`50/50`), while preserving all existing manually dragged split ratios.
- Auto-collapse closed Panes by promoting their sibling subtree in place without disturbing unrelated split ratios.
- Support one-click layout presets: `Auto Balance`, `1+2` (1 left + 2 stacked right), `2+1` (2 top + 1 full-width bottom), `2x2` Grid, `Columns` (N side-by-side), `Rows` (N stacked), `70/30`, `50/50`, `Equalize Sizes`, and `Focus` (temporary single-Pane zoom that leaves `layout_tree` intact; opening a new Pane while in `Focus` mode auto-exits `Focus` to show the new split).
- Support drag-and-drop rearranging with a floating **cursor drag ghost**, per-Pane 5-zone docking (`top`, `bottom`, `left`, `right`, `swap` center), canvas outer-edge full-span docking (`top`, `bottom`, `left`, `right`), and a translucent **drop-zone ghost rectangle** previewing the exact target bounds before release.
- Render every internal split border as a pointer-draggable and keyboard-accessible `role="separator"` divider, enforcing minimum readable Pane dimensions (`200px` wide by `140px` tall) propagated up the tree.
- Handle tight spaces cleanly: when `5+` Panes exceed the viewport width (or height) at minimum size, scroll the canvas smoothly instead of crushing Panes; below `680px` viewport width, render a temporary vertical stack fallback without overwriting the saved `layout_tree`.
- Prevent black flashes and snapping: keep every mounted Pane (`TerminalPane`, `TextEditorView`, `WebpageView`, etc.) in a stable flat React list positioned by computed bounds so reparenting never unmounts a Pane, animate layout bounds smoothly (`180ms` ease, disabled during active divider drag and under `prefers-reduced-motion`), and show a styled placeholder card when native Webpage webviews hide during drag/overlay states.

## Non-goals

- Floating/overlapping freeform windows or Picture-in-Picture Panes.
- Tabbed stacking of multiple Panes inside a single grid cell.
- Multi-window or multi-monitor detachable Panes.
- Translating arbitrary nested binary trees into Kitty CLI `splits` commands (Kitty-era `tony-core` / `tony-daemon` keeps `LayoutPreset` untouched).

## Anti-goals (failure even if it "works")

- Unmounting/remounting `TerminalPane` on rearrange or preset switch (causes xterm.js black flash, PTY backlog replay, and lost scroll/selection state).
- Overwriting manually dragged ratios when unrelated Panes open, close, or when entering/exiting `Focus` mode or narrow-screen fallback.
- Leaving native `WebpageView` webviews drawn above drag ghosts or menus, or leaving an unstyled black hole when they hide.
- Breaking deserialization of existing `workspaces.toml` files that do not have a `layout_tree` field.
- Scattering layout math across `App.tsx`, `Sidebar.tsx`, or unrelated Rust crates in ways that create merge conflicts with parallel feature work.

## Constraints and existing codebase facts (verified 2026-12-02)

- `apps/cockpit/src/components/CockpitCanvas.tsx` currently renders only `visiblePanes[0]` on the left (`split-primary`, width `--split-ratio` clamped `25%..80%`) and `visiblePanes.slice(1)` stacked vertically in one right column, with one `role="separator"` divider and `swap_panes` drag/keyboard reordering.
- `apps/cockpit/src/App.tsx` resets `splitRatio` to `70` or `50` whenever `activeWs?.id` or `activeWs?.layout` changes (`workspaces.toml` does not persist split ratios).
- `crates/tony-core/src/domain.rs` defines `LayoutPreset` (`Split70_30`, `Split50_50`, `Focus`) and `Workspace`; `crates/tony-daemon/src/persistence.rs` serializes `PersistedWorkspace` to `~/.config/tony-the-cat/workspaces.toml`.
- `apps/cockpit/src-tauri/src/cockpit.rs` manages `DesktopWorkspace` and exposes Tauri commands through `apps/cockpit/src-tauri/src/lib.rs` (`set_workspace_layout`, `swap_panes`, `open_pane`, `close_pane`, `focus_pane`).
- `apps/cockpit/src/components/TerminalPane.tsx` uses `@xterm/xterm` + `FitAddon` + `ResizeObserver`, issuing `api.ptyResize(paneId, cols, rows)` (`cols >= 20`, `rows >= 5`).
- `apps/cockpit/src/components/PaneViews.tsx` implements `WebpageView` using native child webviews positioned via `requestAnimationFrame` + `getBoundingClientRect()` (`browserShow`, `browserSetBounds`, `browserHide`) whenever no `[aria-modal="true"], [role="menu"]` overlay covers them.

## Approaches considered

1. **Binary Split Tree + Rect-Positioned Stable Pane Layer (chosen).**
   Store an optional recursive `layout_tree` per Workspace, solve exact `{ x, y, width, height }` rectangles and divider handles in a pure TypeScript layout module, and render Panes in a flat `key={pane.id}` list with computed CSS positioning.
   - *Pros:* Supports arbitrary Wave-style edge docking, all requested presets (`1+2`, `2+1`, `2x2`, `5+` columns), preserved per-split ratios, smooth geometry animations, zero React remounting (no black flash), and isolated files for conflict-free parallel work.
   - *Cons:* Requires pure solver logic for tree normalization, min-size propagation, and preset tree construction.

2. **Nested React Flex Containers.**
   Render nested flex rows/columns directly from the tree.
   - *Rejected:* Moving a Pane between branches changes its React parent, forcing `TerminalPane` / `TextEditorView` / `WebpageView` to unmount and remount (black flash + lost state) unless wrapped in portals, and CSS flexbox cannot smoothly animate across branch reparenting.

3. **Fixed CSS Grid Templates Only.**
   Expose only fixed grid presets (`2x2`, `1+2`, `2+1`, `N-col`) using CSS Grid tracks.
   - *Rejected:* Cannot support arbitrary edge-docking onto any Pane or nested sub-splits, and snaps abruptly when switching templates.

## Architecture & design

### 1. Data model and persistence (backward-compatible)

Add an optional `LayoutNode` tree to Rust and TypeScript Workspace models without altering `LayoutPreset`:

```rust
// crates/tony-core/src/domain.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitAxis {
    Row, // top/bottom split (horizontal divider)
    Col, // left/right split (vertical divider)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayoutNode {
    Leaf { pane_id: String },
    Split {
        axis: SplitAxis,
        ratio: f64, // clamped to [0.1, 0.9]
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}
```

- `Workspace` (`tony-core`), `PersistedWorkspace` (`tony-daemon/src/persistence.rs`), and `DesktopWorkspace` (`cockpit.rs` & `types.ts`) add:
  ```rust
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub layout_tree: Option<LayoutNode>,
  ```
- **Note on `Eq`:** Because `f64` does not implement `Eq`, `LayoutNode` derives `PartialEq` (and `Workspace` / `DesktopWorkspace` relax `Eq` to `PartialEq` if embedding `Option<LayoutNode>`, or store `ratio_milli: u16` 100..=900 in Rust and convert to `0.1..=0.9` in TS; using `u16` `ratio_bp` or `f64` with `PartialEq` is left to the builder, preferring `u16` basis points `100..=900` or `PartialEq` cleanly).
- **Migration & normalization:** On load (or whenever `layout_tree` is `None` or references missing/extra Pane IDs):
  - Prune any `Leaf` whose `pane_id` is not in `workspace.panes`.
  - Collapse any `Split` with an empty side by promoting the surviving child.
  - Insert any Pane present in `workspace.panes` that is missing from `layout_tree` using the auto-placement rule (split largest Pane along longest side).
  - If `layout_tree` was `None` on a legacy `workspaces.toml`, synthesize an initial tree from `workspace.layout` (`split70_30` or `split50_50` with `panes[0]` on left and `panes[1..]` stacked right).
- **Focus mode invariance & auto-exit:** Toggling `LayoutPreset::Focus` never modifies or clears `layout_tree`; it simply renders the single focused Pane full-bleed, and exiting `Focus` restores `layout_tree` verbatim. If a Workspace is currently in `Focus` mode and the user opens a new Pane (via `+ New`, an AI CLI button, or opening a file from File Explorer), the Cockpit auto-exits `Focus` mode (restoring `last_non_focus_layout` or `Split70_30` as our call) and inserts the new Pane via `insertPaneAuto` so the new split is visible immediately. Focusing an *already open* Pane via `open_or_focus_pane` (`created === false`) leaves `Focus` mode active on that Pane.

### 2. Pure frontend layout engine (`apps/cockpit/src/layout/`)

Isolate all tree, solver, preset, and drop-zone logic into pure TypeScript functions with comprehensive unit tests:

- **`tree.ts` (tree operations):**
  - `normalizeTree(tree, paneIds, fallbackPreset)`: reconciles `layout_tree` against `workspace.panes`.
  - `insertPaneAuto(tree, newPaneId, viewportSize)`: solves current bounds of all leaves, finds the leaf with maximum area (`width * height`), and replaces it with `Split(width >= height ? "col" : "row", 0.5, Leaf(target), Leaf(newPaneId))`.
  - `removePaneFromTree(tree, paneId)`: removes the leaf and promotes its sibling, preserving all other ratios.
  - `movePaneToTarget(tree, sourcePaneId, dropTarget)`:
    - If `dropTarget.kind === "swap"`: swaps the two `Leaf.pane_id` values in place (all ratios and structure preserved).
    - If `dropTarget.kind === "pane-edge"`: removes `sourcePaneId` (promoting its sibling), then wraps `targetPaneId` in a new `Split` (`row` for `top`/`bottom`, `col` for `left`/`right`, `ratio = 0.5`) with `sourcePaneId` on the chosen side.
    - If `dropTarget.kind === "canvas-edge"`: removes `sourcePaneId`, then wraps the entire root tree in a `Split` (`row` for `top`/`bottom`, `col` for `left`/`right`, default `ratio` such that the outer strip gets `1 / max(2, paneCount)` or `0.34` clamped safely, e.g., `1/3` for 3 Panes so `2 top + 1 bottom` feels natural immediately).
  - `updateSplitRatio(tree, splitPath, nextRatio)`: updates only the targeted internal split node's ratio, clamped to the computed min/max bounds derived from its subtrees' minimum pixel sizes.
  - `equalizeTree(tree)`: resets split ratios proportionally by leaf count (`leaves(first) / (leaves(first) + leaves(second))`) so nested splits become visually equal without losing topology.

- **`presets.ts` (one-click layout builders & Sidebar order sync):**
  All presets take the Workspace's current **visual leaf order** (top-to-bottom, left-to-right traversal of `layout_tree`, falling back to `workspace.panes` if no tree exists yet) so rearranging a Pane into the primary slot is preserved when applying a preset. Whenever `pane-edge`, `canvas-edge`, `swap`, or a preset commits via `set_workspace_layout_tree`, `workspace.panes` is reordered to match the new tree's visual leaf order so the Sidebar Pane list and keyboard reorder order stay synchronized with the canvas:
  - `auto`: builds a balanced recursive longest-side split tree for all Panes.
  - `one_plus_two` (`1 + 2`): Pane 0 at left (`0.5` or `0.6` col), remaining Panes stacked vertically on the right (`row` chain).
  - `two_plus_one` (`2 + 1`): Panes `0..N-1` (first 2 for 3 Panes) side-by-side on the top row (`0.55` height), last Pane full-width along the bottom. (For `< 3` Panes, degrades cleanly to 2 columns or 1 Pane.)
  - `grid_2x2` (`2x2`): 2 columns x 2 rows for 4 Panes (generalized as balanced grid for `N` Panes).
  - `columns` (`N columns`): horizontal `col` chain with proportional ratios (`1/N` each, e.g., 5 Panes side-by-side at `20%` each).
  - `rows` (`N rows`): vertical `row` chain with proportional ratios (`1/N` each).
  - `split70_30` / `split50_50`: Pane 0 left (`0.7` / `0.5`), remaining Panes stacked right (matches existing behavior).

- **`solver.ts` (bounds & divider geometry):**
  - Input: `LayoutNode`, `canvasWidth`, `canvasHeight`, `gapPx` (e.g. `8px`), `minPaneWidth = 200`, `minPaneHeight = 140`.
  - Computes required minimum dimensions bottom-up:
    - `Leaf`: `{ minW: 200, minH: 140 }`
    - `Split(col)`: `{ minW: a.minW + gap + b.minW, minH: max(a.minH, b.minH) }`
    - `Split(row)`: `{ minW: max(a.minW, b.minW), minH: a.minH + gap + b.minH }`
  - Computes effective virtual canvas size: `virtualW = max(canvasWidth, root.minW)`, `virtualH = max(canvasHeight, root.minH)`. If `virtualW > canvasWidth` or `virtualH > canvasHeight`, the canvas container becomes smoothly scrollable (`overflow-auto`) so 5+ columns remain readable instead of crushing below `200px`.
  - Below `680px` viewport width (`isCompactViewport`), switches to a responsive vertical stack (`100%` width, `min-h-[220px]` per Pane, scrollable vertically) without mutating `layout_tree`.
  - Top-down pass clamps each split's pixel split point against `[childA.min, total - gap - childB.min]` and emits:
    - `paneRects: Record<string, { x: number; y: number; width: number; height: number }>`
    - `dividers: Array<{ path: string; axis: "row" | "col"; x: number; y: number; length: number; ratio: number; minRatio: number; maxRatio: number; currentPixels: number; totalPixels: number }>`

- **`dropZones.ts` (hit-testing & ghost rectangle):**
  - Given pointer `(x, y)` relative to the canvas scroll content, canvas rect, and `paneRects`:
    1. If pointer is within `24px` of an outer canvas edge (`top`, `bottom`, `left`, `right`) and `panes.length >= 2`, return a `canvas-edge` drop target and compute the exact preview rectangle (e.g., full-width bottom strip for `2 top + 1 bottom`).
    2. Else find the hovered `targetPaneId` (excluding `sourcePaneId`). Within that Pane's rect, divide into 5 zones using edge thresholds (`28%` from top/bottom/left/right edges -> `top`/`bottom`/`left`/`right`; inner center -> `swap`) and return the exact preview rectangle (`top` half, `bottom` half, `left` half, `right` half, or full target rect for `swap`).

### 3. Rendering, animations, ghost UX, and zero-black-flash guarantees

- **Stable flat Pane layer (`CockpitCanvas.tsx`):**
  - On desktop (`>= 680px`), render an inner stage container sized `{ width: virtualW, height: virtualH }` (`relative`).
  - Render `visiblePanes` in a stable `.map((pane) => ...)` keyed strictly by `pane.id`, each with `position: absolute`, `left`, `top`, `width`, `height` from `paneRects[pane.id]`.
  - Apply CSS transition `left 180ms cubic-bezier(0.22, 1, 0.36, 1), top 180ms ..., width 180ms ..., height 180ms ...` whenever `activeDividerPath === null` (so divider dragging is instant with zero lag, while open, close, drop, equalize, and preset switches glide smoothly). Under `@media (prefers-reduced-motion: reduce)`, transitions collapse to `0.01ms` per existing `index.css`.
- **Drag ghost & drop-zone ghost preview:**
  - While `draggingPaneId !== null`:
    - Render a lightweight floating **drag ghost card** (`pointer-events-none`, fixed to cursor with slight offset, `scale(0.98)` -> `scale(1)` enter) displaying the dragged Pane's icon, title, and a `"Drop on edge to split, center to swap"` hint.
    - Render a translucent **drop-zone ghost rectangle** (`pointer-events-none`, positioned at `dropPreview.rect` with `var(--color-accent)` border + soft tinted fill + action badge such as `"Split Bottom (Full Width)"`, `"Split Right"`, or `"Swap"`), smoothly animating between drop zones as the pointer moves.
- **No black flash on TerminalPane & WebpageView:**
  - Because `pane.id` stays mounted at the same React tree position across all rearranges and preset changes, xterm.js instances are never recreated.
  - In `TerminalPane.tsx`, coalesce `ResizeObserver` `fit.fit()` + `ptyResize` notifications using `requestAnimationFrame` (and skip intermediate resize IPC bursts during a 180ms layout animation or debounce `ptyResize` by ~80ms while keeping `fit()` visual updates crisp) so terminal rows/columns settle cleanly without flicker.
  - In `PaneViews.tsx` (`WebpageView`), detect dragging via a canvas/document attribute or prop (`isLayoutInteracting`) in addition to `COVERING_OVERLAY_SELECTOR`: while hidden during Pane drag, divider drag, or open layout menu, show a clean styled placeholder card (`Globe` icon, active URL, `"Adjusting layout..."`) instead of an empty black `bg-canvas` void, and reposition `browserSetBounds` once the transition settles.

### 4. Backend IPC & UI integration

- **Tauri commands (`apps/cockpit/src-tauri/src/cockpit.rs` & `lib.rs`):**
  - Keep `swap_panes` and `set_workspace_layout` working for existing callers/tests.
  - Add `set_workspace_layout_tree(workspace_id, layout, layout_tree, pane_order)` (persists `layout`, `layout_tree`, and synchronized `pane_order` to `workspaces.toml` and returns `BootstrapSnapshot`), and update `open_or_focus_pane` / `close_pane` / `swap_panes` in `cockpit.rs` so Rust-side state stays synchronized (pruning closed Pane IDs, swapping `Leaf` IDs and `panes` order on `swap_panes`, and auto-exiting `Focus` when `open_or_focus_pane` creates a new Pane, while letting the frontend send updated trees on drag-dock, preset apply, or auto-insert with exact viewport aspect awareness).
  - *Important ownership boundary:* Frontend computes viewport-aware trees (`insertPaneAuto`, drag-dock, divider drag, presets) and persists via `set_workspace_layout_tree` (debounced on divider drag, immediate on commit/drop/preset); Rust `close_pane` / `swap_panes` also keep `layout_tree` consistent atomically if called directly.
- **TopBar & Command Palette (`TopBar.tsx`, `Overlays.tsx`):**
  - Replace the TopBar cycle button with a compact **Layout Picker** button + accessible `role="menu"` popover showing visual mini-thumbnails for: `Auto Balance`, `1+2 Split`, `2+1 (Wide Bottom)`, `2x2 Grid`, `Columns (Side-by-Side)`, `Rows`, `70/30`, `50/50`, `Equalize Sizes`, and `Focus (Ctrl+Alt+F)`.
  - Register matching entries in `CommandPalette` (`App.tsx`).

### 5. Parallel-session isolation plan

- Before implementation begins, create a dedicated git worktree (via `using-git-worktrees`) on a feature branch (e.g., `feat/dynamic-pane-layout`) from the user's chosen base branch.
- Keep new code in dedicated files (`apps/cockpit/src/layout/*`, `apps/cockpit/src/components/LayoutPicker.tsx`) and keep edits to shared files (`App.tsx`, `TopBar.tsx`, `types.ts`, `cockpit.rs`, `lib.rs`, `domain.rs`, `persistence.rs`) strictly additive so merging with the parallel session is straightforward.

## Left to the builder

- Exact `LayoutNode` ratio representation in Rust (`f64` with `PartialEq` vs `u16` basis points `100..=900` to keep `Eq` derives).
- Exact divider hit-target thickness (suggested `10px` invisible hit area around a `2px` visible track, matching WCAG `>= 24px` interactive controls where appropriate or keyboard-accessible `role="separator"`).
- Exact CSS color tokens / SVG thumbnails in the `LayoutPicker` popover.
- Debounce interval (e.g., `150ms`) before persisting `set_workspace_layout_tree` during continuous pointer divider dragging.
- Optional extra keyboard shortcuts for layout presets or directional Pane moves beyond `Ctrl+Alt+F` and `GripVertical` arrow-key reordering.
