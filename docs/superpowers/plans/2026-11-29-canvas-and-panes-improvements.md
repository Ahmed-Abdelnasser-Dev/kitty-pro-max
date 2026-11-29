# Cockpit Canvas & Panes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix all verified UX, UI, feedback, animation, user flow, visual feedback, edge-case, accessibility, copywriting, and AI-slop issues across the Cockpit Canvas, Split Divider, `PaneContainer`, `TerminalPane`, and `PaneViews`.

**Architecture:** Extract the canvas layout, accessible `SplitDivider` (`role="separator"` with keyboard resize), and `PaneContainer` into `apps/cockpit/src/components/CockpitCanvas.tsx`, leaving `App.tsx` thin. Upgrade `FileExplorerView`, `TextEditorView`, `SystemView`, and `WebpageView` in `PaneViews.tsx`, add dirty-editor close guarding + PTY exit restart feedback in `TerminalPane.tsx`, and cover every seam with Vitest + React Testing Library + Playwright verification.

**Tech Stack:** React 19, TypeScript, Tailwind CSS v4, Lucide icons, xterm.js, Vitest + React Testing Library + jsdom, Playwright MCP verification.

## Global Constraints

- Zero em dashes (`—`) in code, copy, comments, or documentation.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`).
- WCAG 2.1 AA contrast (>= 4.5:1) and WCAG 2.2 AA target size (>= 24x24 CSS px) on all pane header and subview controls.
- Respect `@media (prefers-reduced-motion: reduce)` for all pane and progress bar transitions.

## Review Focus

- Closing an editor pane with unsaved changes must prompt before discarding edits, while closing a clean editor pane must close immediately without a prompt.
- The split divider must be keyboard-operable (`role="separator"`, `aria-valuenow`, `ArrowLeft`/`ArrowRight` step resizing, `Home`/`End` bounds, `Enter` reset to preset) in addition to pointer drag.
- Scrolling a long file in `TextEditorView` must keep the line-number gutter synchronized with the `<textarea>` scroll offset.
- Empty directories in `FileExplorerView` must render a clear empty state (`"Empty folder"`) rather than a blank canvas, and `Parent folder` must disable at `/`.
- Error banners in the canvas must have `role="alert"`, an accessible dismiss button (`>= 24x24px`), and never silently swallow layout or pane focus IPC failures.

---

### Task 1: Extract `CockpitCanvas` with Accessible `PaneContainer`, Keyboard `SplitDivider`, and Error Banner (TDD)

**Files:**
- Create: `apps/cockpit/src/components/CockpitCanvas.tsx`
- Create: `apps/cockpit/src/components/CockpitCanvas.test.tsx`

**Interfaces:**
- Produces:
```ts
export interface CockpitCanvasProps {
  workspace: DesktopWorkspace | null;
  visiblePanes: DesktopPane[];
  splitRatio: number;
  onSplitRatioChange: (pct: number) => void;
  theme: "dark" | "light";
  telemetry: TelemetrySnapshot | null;
  onTelemetryUpdate: (snap: TelemetrySnapshot) => void;
  errorBanner: string | null;
  onDismissError: () => void;
  onNewWorkspace: () => void;
  onOpenDefaultTerminal: () => void;
  onFocusPane: (paneId: string) => void;
  onToggleFocus: () => void;
  onClosePane: (pane: DesktopPane) => void;
  onOpenFile: (path: string) => void;
  onDirtyChange: (paneId: string, dirty: boolean) => void;
  onRestartPane?: (paneId: string) => void;
}
```

- [ ] **Step 1: Write failing tests in `CockpitCanvas.test.tsx`**

Assert:
1. Empty workspace (`workspace === null`) renders `"No workspaces open."` + `"Create Workspace"` CTA; 0-pane workspace renders `"No panes open in <name>."` + `"Open Terminal"` CTA.
2. Error banner renders with `role="alert"` and accessible `"Dismiss error"` button (`>= 24x24px` class).
3. Multi-pane view renders `<section aria-label="...">` for each pane with `aria-label="Focus pane"` / `"Restore split"` and `aria-label="Close <title>"` buttons (`min-h-[26px] min-w-[26px]`), plus a `role="separator"` divider supporting `ArrowLeft` / `ArrowRight` keyboard resizing (`onSplitRatioChange`).

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/CockpitCanvas.test.tsx`
Expected: FAIL because `CockpitCanvas.tsx` does not exist.

- [ ] **Step 3: Implement `CockpitCanvas.tsx`**

Implement `CockpitCanvas` (with `SplitDivider` supporting mouse drag + `ArrowLeft`/`ArrowRight`/`Shift+Arrow` + `Home`/`End`, visual drag state, single `PaneContainer` helper without duplication, responsive vertical stack fallback below `680px` width, and `pane-enter` transition).

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/CockpitCanvas.test.tsx`
Expected: PASS.

---

### Task 2: Upgrade `PaneViews` (`FileExplorerView`, `TextEditorView`, `SystemView`, `WebpageView`) via TDD

**Files:**
- Modify: `apps/cockpit/src/components/PaneViews.tsx`
- Create: `apps/cockpit/src/components/PaneViews.test.tsx`

**Interfaces:**
- Updates `TextEditorView`: accepts `onDirtyChange?: (dirty: boolean) => void`, synchronizes gutter `scrollTop` with `<textarea>`, adds `aria-label="File editor"`, readable status feedback (`Saved`, error alert), and `Ctrl+S` save.
- Updates `FileExplorerView`: adds loading state, `"Empty folder"` empty state, `Parent folder` disabled at `/`, file size hints (`tabular-nums`), and `>= 26x26px` toolbar buttons with `aria-label`s.
- Updates `SystemView`: adds `tabular-nums`, progress bars with color+label status thresholds (`OK` / `High` / `Critical`), column headers on `Top Processes`, accessible `Starting...`/`Stopping...` busy labels on container buttons, and dismissible error alert.
- Updates `WebpageView`: adds `aria-label="Page URL"`, `aria-label="Reload page"` (`min-h-[26px] min-w-[26px]`), and rejects unsafe non-`http(s)` schemes (`javascript:`, `data:`) with an inline validation alert.

- [ ] **Step 1: Write failing tests in `PaneViews.test.tsx`**

Test empty folder + disabled root `Parent folder` in `FileExplorerView`, dirty tracking + save + `aria-label` in `TextEditorView`, CPU/Memory/Docker busy label & table headers in `SystemView`, and URL validation (`javascript:alert(1)` rejected) + accessible reload button in `WebpageView`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/PaneViews.test.tsx`
Expected: FAIL on missing features/ARIA labels.

- [ ] **Step 3: Implement `PaneViews.tsx` upgrades**

Update all four views cleanly with zero duplicated styles and accessible target sizes.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/PaneViews.test.tsx`
Expected: PASS.

---

### Task 3: Upgrade `TerminalPane`, Dirty Editor Close Guard, and Wire `CockpitCanvas` into `App.tsx`

**Files:**
- Modify: `apps/cockpit/src/components/TerminalPane.tsx`
- Modify: `apps/cockpit/src/components/Overlays.tsx`
- Modify: `apps/cockpit/src/App.tsx`
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Updates `CloseGuardModal`: accepts optional `reason?: "process" | "unsaved"` (`"Close active process?"` vs `"Discard unsaved changes?"` with `"Keep Editing"` / `"Discard & Close"`).
- Updates `TerminalPane`: catches `ensurePtyStarted` / `ptyWrite` / `ptyResize` errors into an inline non-blocking error notice and shows an actionable `"Process exited (code N)"` bar with a `"Restart"` button (`onRestart` / re-spawn).

- [ ] **Step 1: Update `CloseGuardModal`, `TerminalPane.tsx`, and `App.tsx`**

Wire `dirtyPanes` state in `App.tsx` so closing a dirty editor pane opens `CloseGuardModal` with `reason="unsaved"`. Replace inline canvas + `PaneContainer` in `App.tsx` with `<CockpitCanvas />` and ensure `focusPane` / `setWorkspaceLayout` errors surface via `errorBanner`.

- [ ] **Step 2: Run full test suite, build, Rust tests, and live Playwright check**

Run: `cd apps/cockpit && pnpm test -- --run && pnpm build && cargo test --manifest-path src-tauri/Cargo.toml`
Verify in Chromium via Playwright MCP:
- Dirty editor close opens `CloseGuardModal` (`Discard unsaved changes?`).
- Divider has `role="separator"`, `tabindex="0"`, `aria-valuenow`, and resizes via `ArrowLeft`/`ArrowRight`.
- Every pane header & subview button is `>= 26x26px`.
- Narrow `640x480` multi-pane layout stacks cleanly with zero horizontal overflow.
