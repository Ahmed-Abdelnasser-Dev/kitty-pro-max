# Dynamic Pane Layout & Rearranging Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Wave Terminal-style flexible **Pane** layouts (`1+2`, `2+1`, `2x2`, `5+` columns, arbitrary nested splits), drag-and-drop ghost previews, per-split preserved resizing, and flicker-free transitions inside an isolated worktree.

**Architecture:** Store an optional recursive `layout_tree` (`Split` / `Leaf` with basis-point ratios) per **Workspace** in `workspaces.toml` alongside the existing `LayoutPreset`. A pure TypeScript engine under `apps/cockpit/src/layout/` computes exact rectangles, divider bounds, auto-placement, presets, and drop-zone targets; `CockpitCanvas` renders Panes in a flat `key={pane.id}` layer positioned by computed bounds so rearranging never unmounts `TerminalPane`, `TextEditorView`, or `WebpageView`.

**Tech Stack:** Rust (`tony-core`, `tony-daemon`, `tony-the-cat-desktop` / Tauri v2), React 19, TypeScript, Tailwind CSS v4, Lucide icons, xterm.js, Vitest + React Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-02-dynamic-pane-layout-design.md`

## Global Constraints

- Zero em dashes in code, copy, comments, or documentation.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`).
- Minimum readable Pane size: `200px` width by `140px` height; compact vertical stack fallback below `680px` canvas width without mutating `layout_tree`.
- WCAG 2.1 AA contrast (`>= 4.5:1`) and WCAG 2.2 AA target size (`>= 24x24 CSS px`) on interactive controls.
- Honor `@media (prefers-reduced-motion: reduce)` for all layout, ghost, and divider transitions.
- Preserve backward-compatible `workspaces.toml` deserialization when `layout_tree` is omitted.

## Review Focus

- Loading a legacy `workspaces.toml` without `layout_tree` (or with stale/missing Pane IDs) must reconcile cleanly into a valid tree matching `layout`.
- Dragging any divider in a multi-level tree (such as `2x2` or `5 columns`) must clamp against summed descendant minimum sizes (`200x140` + `8px` gaps) rather than crushing any Pane.
- Opening a new Pane while in `Focus` mode must auto-exit `Focus` and split the largest visible Pane along its longest side while preserving existing dragged ratios; focusing an already open Pane must keep `Focus` active.
- Committing a `pane-edge`, `canvas-edge`, `swap`, or preset must synchronize both `layout_tree` and `workspace.panes` visual reading order (keeping Sidebar and canvas aligned) without unmounting mounted Panes.
- Dragging a Pane or opening the layout menu over a native `WebpageView` must hide the native webview cleanly and display a styled placeholder card rather than a black void or captured pointer events.

---

### Task 1: Rust Domain `LayoutNode`, Persistence, and `CockpitManager` Sync (TDD)

**Files:**
- Modify: `crates/tony-core/src/domain.rs`
- Modify: `crates/tony-daemon/src/persistence.rs`
- Modify: `crates/tony-daemon/src/daemon.rs`
- Modify: `crates/tony-daemon/tests/persistence_and_folders.rs`
- Modify: `crates/tony-daemon/tests/daemon_core.rs`
- Modify: `apps/cockpit/src-tauri/src/cockpit.rs`
- Modify: `apps/cockpit/src-tauri/src/lib.rs`
- Modify: `apps/cockpit/src-tauri/tests/cockpit_state.rs`

**Interfaces:**
- Produces in `crates/tony-core/src/domain.rs`:
  ```rust
  pub enum SplitAxis { Row, Col }
  pub enum LayoutNode {
      Leaf { pane_id: String },
      Split { axis: SplitAxis, ratio_bp: u16, first: Box<LayoutNode>, second: Box<LayoutNode> },
  }
  // Added to Workspace:
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub layout_tree: Option<LayoutNode>,
  ```
- Produces in `apps/cockpit/src-tauri/src/cockpit.rs` & `lib.rs`:
  - `DesktopWorkspace.layout_tree: Option<LayoutNode>`
  - `CockpitManager::set_layout_tree(&mut self, workspace_id: &str, layout: LayoutPreset, layout_tree: Option<LayoutNode>, pane_order: Option<Vec<String>>) -> anyhow::Result<()>`
  - Tauri command `set_workspace_layout_tree(workspace_id: String, layout: LayoutPreset, layout_tree: Option<LayoutNode>, pane_order: Option<Vec<String>>) -> Result<BootstrapSnapshot, String>`

- [ ] **Step 1: Write failing tests in `crates/tony-daemon/tests/persistence_and_folders.rs` and `apps/cockpit/src-tauri/tests/cockpit_state.rs`**

Add tests asserting:
1. `WorkspaceConfigStore` loads legacy TOML without `layout_tree` as `None` and round-trips a nested `LayoutNode::Split` (`ratio_bp` preserved) to `workspaces.toml`.
2. `CockpitManager::set_layout_tree` clamps out-of-range `ratio_bp` into `100..=900`, reorders `ws.panes` according to `pane_order` (ignoring unknown IDs and keeping any omitted Panes at the end), and persists across reload.
3. `CockpitManager::close_pane` removes the closed Pane from `layout_tree` by promoting its sibling subtree, preserving unrelated split ratios.
4. `CockpitManager::swap_panes` swaps matching `Leaf { pane_id }` nodes in `layout_tree` as well as `ws.panes`.
5. `CockpitManager::open_or_focus_pane` auto-exits `LayoutPreset::Focus` (restoring `last_split_layout` or `LayoutPreset::Split70_30`) when `created == true`, while keeping `LayoutPreset::Focus` when focusing an existing Pane (`created == false`).

- [ ] **Step 2: Run Rust tests to verify they fail**

Run: `cargo test --workspace`
Expected: FAIL because `LayoutNode`, `layout_tree`, and `set_layout_tree` do not exist yet.

- [ ] **Step 3: Implement `SplitAxis`, `LayoutNode`, persistence, and `CockpitManager` tree helpers**

- Define `SplitAxis` and `LayoutNode` in `crates/tony-core/src/domain.rs` (`#[serde(tag = "type", rename_all = "snake_case")]`, `LayoutNode::normalized(self) -> Self` clamping `ratio_bp` to `100..=900`).
- Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub layout_tree: Option<LayoutNode>` to `Workspace` (`domain.rs`), `PersistedWorkspace` (`persistence.rs`), and `DesktopWorkspace` (`cockpit.rs`), initializing `layout_tree: None` in existing `Workspace` literals (`daemon.rs`, test fixtures).
- Add `last_split_layout: HashMap<String, LayoutPreset>` (or field on `DesktopWorkspace` skipped from serde) in `cockpit.rs` so `open_or_focus_pane` restores the previous non-focus preset (`Split70_30` fallback) when creating a new Pane in `Focus` mode.
- Implement `prune_pane_from_tree`, `swap_panes_in_tree`, and `set_layout_tree` in `cockpit.rs`, plus expose `set_workspace_layout_tree` in `apps/cockpit/src-tauri/src/lib.rs` (`generate_handler!`).

- [ ] **Step 4: Run Rust tests to verify they pass**

Run: `cargo test --workspace`
Expected: PASS (all crates and tests green).

- [ ] **Step 5: Commit**

```bash
git add crates/ apps/cockpit/src-tauri/
git commit -m "feat(cockpit): persist workspace layout_tree and sync pane state"
```

---

### Task 2: Pure TypeScript Layout Tree Operations & Presets (TDD)

**Files:**
- Modify: `apps/cockpit/src/types.ts`
- Create: `apps/cockpit/src/layout/types.ts`
- Create: `apps/cockpit/src/layout/tree.ts`
- Create: `apps/cockpit/src/layout/presets.ts`
- Create: `apps/cockpit/src/layout/tree.test.ts`

**Interfaces:**
- Consumes from `types.ts`: `LayoutPreset`, `DesktopPane`, `DesktopWorkspace`.
- Produces in `apps/cockpit/src/types.ts`:
  ```ts
  export type SplitAxis = "row" | "col";
  export type LayoutNode =
    | { type: "leaf"; pane_id: string }
    | { type: "split"; axis: SplitAxis; ratio_bp: number; first: LayoutNode; second: LayoutNode };
  // Optional on DesktopWorkspace: layout_tree?: LayoutNode | null;
  // api.setWorkspaceLayoutTree(workspaceId, layout, layoutTree, paneOrder)
  ```
- Produces in `apps/cockpit/src/layout/types.ts`, `tree.ts`, `presets.ts`:
  - `LayoutPresetId = "auto" | "one_plus_two" | "two_plus_one" | "grid_2x2" | "columns" | "rows" | "split70_30" | "split50_50"`
  - `DropTarget = { kind: "swap"; targetPaneId: string } | { kind: "pane-edge"; targetPaneId: string; edge: "top" | "bottom" | "left" | "right" } | { kind: "canvas-edge"; edge: "top" | "bottom" | "left" | "right" }`
  - `getVisualLeafOrder(tree: LayoutNode | null, panes: DesktopPane[]): string[]`
  - `normalizeTree(tree: LayoutNode | null | undefined, paneIds: string[], fallbackLayout: LayoutPreset, viewport: { width: number; height: number }): LayoutNode | null`
  - `insertPaneAuto(tree: LayoutNode | null, newPaneId: string, viewport: { width: number; height: number }): LayoutNode`
  - `removePaneFromTree(tree: LayoutNode | null, paneId: string): LayoutNode | null`
  - `movePaneToTarget(tree: LayoutNode, sourcePaneId: string, target: DropTarget, paneCount: number): LayoutNode`
  - `updateSplitRatio(tree: LayoutNode, splitPath: string, ratioBp: number): LayoutNode`
  - `equalizeTree(tree: LayoutNode): LayoutNode`
  - `buildPresetTree(preset: LayoutPresetId, orderedPaneIds: string[], viewport: { width: number; height: number }): LayoutNode | null`

- [ ] **Step 1: Write failing unit tests in `apps/cockpit/src/layout/tree.test.ts`**

Assert:
1. `insertPaneAuto` progresses `1 -> 2 (col 50/50) -> 3 (1 left + 2 right) -> 4 (2x2)` on a `1200x800` viewport while preserving any custom `ratio_bp` on existing splits.
2. `removePaneFromTree` removes a leaf and promotes its sibling while keeping unrelated split `ratio_bp` intact.
3. `movePaneToTarget` handles `swap`, `pane-edge` (`top`/`bottom`/`left`/`right`), and `canvas-edge` (`bottom` creates `2 top + 1 full-width bottom` with `ratio_bp` around `660` for 3 Panes).
4. `buildPresetTree` builds `two_plus_one` (2 top + 1 wide bottom), `one_plus_two` (1 left + 2 stacked right), `grid_2x2` (4 quadrants), and `columns` for 5 Panes (`5` equal columns at ~`200/1000` each).
5. `normalizeTree` reconciles stale/missing Pane IDs and synthesizes a legacy `split70_30` tree when `layout_tree` is `null`.
6. `equalizeTree` weights nested splits proportionally by leaf counts (e.g., 2 leaves vs 1 leaf becomes `667` / `333`).

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/layout/tree.test.ts`
Expected: FAIL because `src/layout/*` files do not exist.

- [ ] **Step 3: Implement `types.ts`, `layout/types.ts`, `layout/tree.ts`, and `layout/presets.ts`**

Implement pure tree helpers, `getVisualLeafOrder` (pre-order traversal of `first` then `second`, which yields top-left to bottom-right reading order), `insertPaneAuto` (using a small standalone recursive leaf-bounds walk inside `tree.ts` so Task 2 has zero dependency on `solver.ts`), `movePaneToTarget`, `equalizeTree`, and preset builders. Add `LayoutNode` and `api.setWorkspaceLayoutTree` to `apps/cockpit/src/types.ts`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/layout/tree.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/cockpit/src/types.ts apps/cockpit/src/layout/
git commit -m "feat(layout): add binary split tree engine and layout presets"
```

---

### Task 3: Pure TypeScript Bounds Solver & Drop-Zone Hit Tester (TDD)

**Files:**
- Create: `apps/cockpit/src/layout/solver.ts`
- Create: `apps/cockpit/src/layout/dropZones.ts`
- Create: `apps/cockpit/src/layout/index.ts`
- Create: `apps/cockpit/src/layout/solver.test.ts`

**Interfaces:**
- Consumes: `LayoutNode`, `DropTarget` from `apps/cockpit/src/layout/types.ts`.
- Produces in `apps/cockpit/src/layout/solver.ts`:
  ```ts
  export interface PaneRect { x: number; y: number; width: number; height: number }
  export interface DividerHandle {
    path: string;
    axis: "row" | "col";
    x: number;
    y: number;
    length: number;
    ratioBp: number;
    minRatioBp: number;
    maxRatioBp: number;
    totalPx: number;
  }
  export interface SolvedLayout {
    compact: boolean;
    virtualWidth: number;
    virtualHeight: number;
    paneRects: Record<string, PaneRect>;
    dividers: DividerHandle[];
  }
  export function solveLayout(
    tree: LayoutNode | null,
    orderedPaneIds: string[],
    viewport: { width: number; height: number },
    options?: { gapPx?: number; minPaneWidth?: number; minPaneHeight?: number; compactBreakpoint?: number }
  ): SolvedLayout
  ```
- Produces in `apps/cockpit/src/layout/dropZones.ts`:
  ```ts
  export interface DropPreview {
    target: DropTarget;
    rect: PaneRect;
    label: string;
  }
  export function hitTestDropZone(params: {
    pointerX: number;
    pointerY: number;
    scrollLeft: number;
    scrollTop: number;
    viewportWidth: number;
    viewportHeight: number;
    sourcePaneId: string;
    paneRects: Record<string, PaneRect>;
    paneCount: number;
  }): DropPreview | null
  ```

- [ ] **Step 1: Write failing tests in `apps/cockpit/src/layout/solver.test.ts`**

Assert:
1. `solveLayout` computes non-overlapping rects with `8px` gaps for `2x2` and `2+1` trees and emits `3` dividers for `2x2`.
2. Minimum size clamping prevents any leaf from falling below `200x140`, clamping `minRatioBp` / `maxRatioBp` on parent dividers accurately.
3. With `5` columns on a `900x700` viewport (`5 * 200 + 4 * 8 = 1032px`), `virtualWidth === 1032` and `compact === false`.
4. With `viewport.width === 640` (`< 680`), `compact === true` and Panes stack vertically at full width.
5. `hitTestDropZone` detects outer `24px` canvas edges (`"Split Bottom (Full Width)"`, etc.), Pane `28%` edges (`"Split Left"`, `"Split Top"`, etc.), and inner center (`"Swap"`), returning `null` when hovering only over `sourcePaneId`'s inner region.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/layout/solver.test.ts`
Expected: FAIL because `solver.ts` and `dropZones.ts` do not exist.

- [ ] **Step 3: Implement `solver.ts`, `dropZones.ts`, and `index.ts`**

Implement bottom-up min-dimension propagation, virtual canvas sizing, top-down clamped rect/divider emission, compact stack layout, and edge/center drop-zone hit-testing.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/layout/solver.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/cockpit/src/layout/
git commit -m "feat(layout): add bounds solver and drop-zone hit testing"
```

---

### Task 4: `LayoutPicker` Menu in `TopBar` (TDD)

**Files:**
- Create: `apps/cockpit/src/components/LayoutPicker.tsx`
- Modify: `apps/cockpit/src/components/TopBar.tsx`
- Modify: `apps/cockpit/src/components/TopBar.test.tsx`

**Interfaces:**
- Consumes: `LayoutPreset`, `DesktopWorkspace` from `../types`, `LayoutPresetId` from `../layout`.
- Produces: `LayoutPicker` component + `TopBarProps` updated with `onApplyLayoutPreset: (preset: LayoutPresetId) => void`, `onEqualizeLayout: () => void`, `onToggleFocus: () => void`, keeping `onCycleLayout` optional or removed cleanly across `TopBar` and `App.tsx`.

- [ ] **Step 1: Update `apps/cockpit/src/components/TopBar.test.tsx` with failing tests**

Assert:
1. Clicking the Layout trigger opens `role="menu"` (`aria-label="Layout presets"`), closes any open `Workspaces` or `New Pane` menu, and closes on `Escape` / outside click returning focus to the trigger.
2. Menu exposes `Auto Balance`, `1+2 Split`, `2+1 (Wide Bottom)`, `2x2 Grid`, `Columns`, `Rows`, `70/30 Split`, `50/50 Split`, `Equalize Sizes`, and `Focus`.
3. Clicking `2+1 (Wide Bottom)` invokes `onApplyLayoutPreset("two_plus_one")`; clicking `Equalize Sizes` invokes `onEqualizeLayout()`.
4. All menu items and trigger meet `>= 24x24` target size (`min-h-[28px]` / `min-h-[30px]`).

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/TopBar.test.tsx`
Expected: FAIL on missing layout menu items/callbacks.

- [ ] **Step 3: Implement `LayoutPicker.tsx` and wire into `TopBar.tsx`**

Use the same keyboard navigation helper (`ArrowDown`, `ArrowUp`, `Home`, `End`, `Escape`) and mutual exclusion (`openMenu: "workspaces" | "new" | "layout" | null`) in `TopBar.tsx`. Render crisp SVG mini-diagrams next to each preset label.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/TopBar.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/cockpit/src/components/LayoutPicker.tsx apps/cockpit/src/components/TopBar.tsx apps/cockpit/src/components/TopBar.test.tsx
git commit -m "feat(cockpit): add LayoutPicker menu to TopBar"
```

---

### Task 5: Rect-Positioned `CockpitCanvas`, Multi-Divider Resize, and Ghost Drag UX (TDD)

**Files:**
- Modify: `apps/cockpit/src/components/CockpitCanvas.tsx`
- Modify: `apps/cockpit/src/components/CockpitCanvas.test.tsx`
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Consumes: `solveLayout`, `hitTestDropZone`, `getVisualLeafOrder`, `normalizeTree`, `updateSplitRatio` from `../layout`.
- Produces updated `CockpitCanvasProps`:
  - `layoutTree: LayoutNode | null`
  - `onUpdateSplitRatio: (splitPath: string, ratioBp: number) => void`
  - `onResetSplitRatio: (splitPath: string) => void`
  - `onDropPane: (sourcePaneId: string, target: DropTarget) => void`
  - `onLayoutInteractingChange?: (interacting: boolean) => void` (or DOM attribute `data-layout-interacting="true"` on canvas/root for `WebpageView`).

- [ ] **Step 1: Update `apps/cockpit/src/components/CockpitCanvas.test.tsx` with failing tests**

Assert:
1. Multi-pane layout renders every `split` node's `role="separator"` divider (`2x2` renders `3` separators) with `aria-orientation` (`"vertical"` or `"horizontal"`) and `aria-valuenow`.
2. Arrow keys and `Enter` on a divider invoke `onUpdateSplitRatio` (with `splitPath` and clamped `ratioBp`) and `onResetSplitRatio(splitPath)`.
3. Dragging a Pane header renders a floating drag ghost card (`role="status"` / `data-testid="pane-drag-ghost"`) and a drop-zone preview ghost (`data-testid="drop-zone-ghost"`), and releasing over an edge calls `onDropPane(sourceId, { kind: "pane-edge" | "canvas-edge", ... })`.
4. Rearranging Panes preserves existing `PaneContainer` DOM node instances (no unmount/remount on `pane_id` order changes).
5. Empty states, error alert, and keyboard reorder on `GripVertical` continue to pass.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/CockpitCanvas.test.tsx`
Expected: FAIL on missing multi-divider / ghost preview / `onDropPane` props.

- [ ] **Step 3: Implement rect-positioned `CockpitCanvas.tsx` and CSS transitions in `index.css`**

- Measure canvas dimensions with `ResizeObserver` (defaulting to a sensible fallback like `1200x800` in jsdom tests when `getBoundingClientRect()` returns `0x0`).
- Render `visiblePanes` in a stable `key={pane.id}` order (sorted by `pane.id` in DOM so React never reorders DOM children when visual layout changes, using CSS `left`/`top`/`width`/`height` for exact placement!).
- Add `.pane-rect-animated` transition class in `index.css` (`180ms cubic-bezier(0.22, 1, 0.36, 1)` on `left, top, width, height`, skipped while `activeDividerPath !== null` and collapsed under `prefers-reduced-motion`).
- Render `dividers`, floating drag ghost card, and animated drop-zone ghost box (`data-testid="drop-zone-ghost"`). Set `data-layout-interacting="true"` on the root element while dragging a Pane or divider.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/CockpitCanvas.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/cockpit/src/components/CockpitCanvas.tsx apps/cockpit/src/components/CockpitCanvas.test.tsx apps/cockpit/src/index.css
git commit -m "feat(cockpit): rect-positioned CockpitCanvas with multi-split and drag ghosts"
```

---

### Task 6: Flicker-Free `TerminalPane` / `WebpageView` & `App.tsx` Wiring (TDD)

**Files:**
- Modify: `apps/cockpit/src/components/TerminalPane.tsx`
- Modify: `apps/cockpit/src/components/PaneViews.tsx`
- Modify: `apps/cockpit/src/components/PaneViews.test.tsx`
- Modify: `apps/cockpit/src/App.tsx`

**Interfaces:**
- Consumes: `LayoutNode`, `DropTarget`, `LayoutPresetId`, `buildPresetTree`, `equalizeTree`, `getVisualLeafOrder`, `insertPaneAuto`, `movePaneToTarget`, `normalizeTree`, `updateSplitRatio` from `./layout`.

- [ ] **Step 1: Add failing test in `apps/cockpit/src/components/PaneViews.test.tsx`**

Assert that when a `[data-layout-interacting="true"]` ancestor/element is present on the document, `WebpageView` hides the native browser (`api.browserHide`) and renders a visible styled placeholder notice (`"Adjusting layout..."`) instead of a blank box.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/PaneViews.test.tsx`
Expected: FAIL because `WebpageView` does not check `[data-layout-interacting="true"]` or show the placeholder message.

- [ ] **Step 3: Update `TerminalPane.tsx`, `PaneViews.tsx`, and `App.tsx`**

- In `TerminalPane.tsx`: coalesce `ResizeObserver` `fit()` on `requestAnimationFrame` and debounce `api.ptyResize` (`~80ms`, trailing call) so CSS layout transitions settle smoothly without spamming PTY resize bursts or flashing.
- In `PaneViews.tsx`: extend `COVERING_OVERLAY_SELECTOR` with `[data-layout-interacting="true"]`, track `isOverlayCovered` state in `WebpageView`, and render a clean placeholder badge (`Globe` icon + `activeUrl` + `"Adjusting layout..."`) when hidden due to layout interaction.
- In `App.tsx`:
  - Derive normalized `layoutTree` for `activeWs`, persist `setWorkspaceLayoutTree` (debounced `150ms` on continuous divider drags, immediate on drop/preset/equalize/open/keyboard reset).
  - On `handleOpenPane` when `created === true`: auto-place the new Pane via `insertPaneAuto` using current canvas dimensions and persist via `setWorkspaceLayoutTree`.
  - Wire `LayoutPicker` presets, `Equalize Sizes`, `Focus` toggle, and matching `CommandPalette` actions.

- [ ] **Step 4: Run full frontend tests, TypeScript build, and Rust tests**

Run:
- `cd apps/cockpit && pnpm test -- --run`
- `cd apps/cockpit && pnpm build`
- `cargo test --workspace`

Expected: All unit/component tests, TypeScript build, and Rust workspace tests PASS with zero errors.

- [ ] **Step 5: Commit**

```bash
git add apps/cockpit/src/components/TerminalPane.tsx apps/cockpit/src/components/PaneViews.tsx apps/cockpit/src/components/PaneViews.test.tsx apps/cockpit/src/App.tsx
git commit -m "feat(cockpit): wire dynamic pane layout, presets, and flicker-free views"
```
