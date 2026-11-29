# Sidebar Improvements Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix all verified UX, UI, feedback, animation, user flow, visual feedback, edge-case, accessibility, copywriting, and AI-slop issues in the Cockpit Sidebar, backed by automated component and browser tests.

**Architecture:** Extract the monolithic sidebar block from `apps/cockpit/src/App.tsx` into a dedicated `Sidebar` component (`apps/cockpit/src/components/Sidebar.tsx`) with a narrow, testable callback seam. Pair it with accessible CSS tokens/focus-visible/reduced-motion rules in `apps/cockpit/src/index.css`, modal Escape/focus restoration in `apps/cockpit/src/components/Overlays.tsx`, and workspace removal confirmation + error handling in `App.tsx`.

**Tech Stack:** React 19, TypeScript, Tailwind CSS v4, Lucide icons, Vitest + React Testing Library + jsdom, Playwright MCP verification.

## Global Constraints

- Zero em dashes (`—`) in code, copy, comments, or documentation.
- Follow `GLOSSARY.md` vocabulary: `Cockpit`, `Workspace`, `Pane`, `Adapter` (avoid `integration` in user-facing copy).
- WCAG 2.1 AA text contrast (>= 4.5:1) in both dark and light themes.
- WCAG 2.2 AA target size (>= 24x24 CSS px) for all interactive sidebar buttons.
- Respect `@media (prefers-reduced-motion: reduce)` for all sidebar and pane-tree transitions.
- Every sidebar action must be keyboard-reachable with visible `:focus-visible` rings, never hover-only (`display: none`).

## Review Focus

- Rapidly clicking workspace switch or delete while an async IPC call is pending should not double-invoke or corrupt state.
- Deleting a workspace with an active PTY child process must prompt for confirmation naming the workspace before killing processes.
- Long workspace names and pane titles (> 40 chars) must truncate cleanly without overflowing horizontally and disclose full text via `title` / tooltip.
- Renaming a workspace with blank/whitespace-only input must show inline validation and keep the input open instead of silently failing or corrupting state.
- Opening `Apps & Tools`, `New Workspace`, or `Settings` from the sidebar and pressing `Escape` must close the modal and restore focus to the sidebar trigger.

---

### Task 1: Vitest Setup & Contrast / Focus / Reduced-Motion CSS Foundation

**Files:**
- Modify: `apps/cockpit/package.json`
- Create: `apps/cockpit/vitest.config.ts`
- Create: `apps/cockpit/src/test/setup.ts`
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Produces: `pnpm test` script running Vitest in `jsdom` with `@testing-library/jest-dom`.
- Produces: CSS semantic tokens `--color-text-muted` (>= 4.5:1 in dark and light), `--color-bg-active`, `:focus-visible` ring, `.sidebar-shell` / `.pane-tree` motion classes respecting `prefers-reduced-motion`.

- [ ] **Step 1: Add Vitest config, test setup, and `"test"` script in `apps/cockpit/package.json`**

Configure `vitest.config.ts` with `environment: "jsdom"`, `setupFiles: ["./src/test/setup.ts"]`, and `@tailwindcss/vite` / React compatibility (or standard Vite config).

- [ ] **Step 2: Update `apps/cockpit/src/index.css` tokens and accessibility/motion rules**

Update `--color-text-muted` in `:root` to `#94949e` (contrast >= 5.3:1 on `#111113`) and in `html.light` to `#52525b` (contrast >= 6.8:1 on `#f4f4f5`), add `--color-bg-active` and global `button:focus-visible, [role="button"]:focus-visible, input:focus-visible` ring styles, and add `.sidebar-panel` / `.pane-tree` transitions gated behind `@media (prefers-reduced-motion: reduce)`.

- [ ] **Step 3: Verify build and test runner boot**

Run: `cd apps/cockpit && pnpm build && pnpm test -- --run`
Expected: Vite build succeeds; Vitest runs cleanly.

---

### Task 2: Extract `Sidebar` Component with Semantic Landmarks, Target Sizes, Active/Status Indicators, and Error/Loading States (TDD)

**Files:**
- Create: `apps/cockpit/src/components/Sidebar.tsx`
- Create: `apps/cockpit/src/components/Sidebar.test.tsx`

**Interfaces:**
- Produces:
```ts
export interface SidebarProps {
  open: boolean;
  loading: boolean;
  workspaces: DesktopWorkspace[];
  activeWorkspaceId: string | null;
  pendingWorkspaceId: string | null;
  onNewWorkspace: () => void;
  onSwitchWorkspace: (workspaceId: string) => Promise<void> | void;
  onRenameWorkspace: (workspaceId: string, newName: string) => Promise<void>;
  onRequestRemoveWorkspace: (workspace: DesktopWorkspace) => void;
  onFocusPane: (workspaceId: string, paneId: string) => Promise<void> | void;
  onClosePane: (pane: DesktopPane) => void;
  onOpenApps: () => void;
  onOpenSettings: () => void;
}
```

- [ ] **Step 1: Write failing test for sidebar landmarks, loading skeleton, ARIA states, and keyboard-accessible workspace/pane controls**

In `apps/cockpit/src/components/Sidebar.test.tsx`, assert:
1. Loading state (`loading={true}`) renders `aria-busy="true"` skeleton placeholders.
2. `<aside aria-label="Workspace navigation">` contains `<nav aria-label="Workspaces">`, active workspace has `aria-current="true"` and `aria-expanded="true"`, focused pane has `aria-current="true"`.
3. `New Workspace` button (`aria-label="New Workspace"`), `Rename <name>` button, `Remove <name>` button, and `Close <pane>` button are all in the DOM and NOT `display: none`, so keyboard Tab reaches them.
4. `needs_attention` pane displays an accessible `"Needs attention"` indicator; `running` pane displays a `"Running"` status indicator.
5. Long workspace name sets full `title` attribute including `root_dir`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/Sidebar.test.tsx`
Expected: FAIL because `Sidebar.tsx` does not exist yet.

- [ ] **Step 3: Implement `Sidebar.tsx` core structure, status indicators, and accessible controls**

Implement `Sidebar` in `apps/cockpit/src/components/Sidebar.tsx` with pinned `"Workspaces"` header + count + `New Workspace` button (`min-h-[28px] min-w-[28px]`), collapsible workspace filter when `workspaces.length >= 5`, semantic `<ul>/<li>` workspace list with active accent bar, git branch subtitle, collapsed pane count badge, keyboard-reachable Rename/Remove buttons (disabled with clear `title` when `workspaces.length === 1`), nested pane tree with guide line + running/attention indicators + close button, `aria-live="polite"` announcement region, and `Apps & Tools` / `Settings` footer separated by a border.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/Sidebar.test.tsx`
Expected: PASS.

---

### Task 3: Inline Workspace Rename, Validation, Filter Empty State, and Confirmation/Modal Keyboard Polish (TDD)

**Files:**
- Modify: `apps/cockpit/src/components/Sidebar.tsx`
- Modify: `apps/cockpit/src/components/Sidebar.test.tsx`
- Modify: `apps/cockpit/src/components/Overlays.tsx`

**Interfaces:**
- Produces: `RemoveWorkspaceModal` in `Overlays.tsx` (confirming target workspace name and active pane count before removal).
- Updates: `AppsModal`, `NewWorkspaceModal`, `CloseGuardModal` in `Overlays.tsx` with `role="dialog"`, `aria-modal="true"`, `Escape` key closing, and focus restoration to opener.
- Updates: `AppsModal` heading from `"Apps & Integrations"` to `"Apps & Tools"` to match sidebar label.

- [ ] **Step 1: Write failing tests for inline workspace rename, blank-name validation, filter empty state, and `AppsModal` Escape + heading copy**

Test:
1. Clicking `Rename <name>` (or pressing `F2` on workspace row) opens an inline `<input>` prefilled with `ws.name`; submitting blank text shows `"Workspace name cannot be empty"` and does NOT call `onRenameWorkspace`; submitting `"renamed-app"` calls `onRenameWorkspace(ws.id, "renamed-app")` and closes the editor. Pressing `Escape` cancels without calling `onRenameWorkspace`.
2. With 5+ workspaces, filtering to `"zzz"` shows `"No workspaces match \"zzz\""` and a `"Clear filter"` button that restores the list.
3. `AppsModal` has `role="dialog"`, heading `"Apps & Tools"`, and closes when `Escape` is pressed.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd apps/cockpit && pnpm test -- --run`
Expected: FAIL on missing rename validation / filter / `AppsModal` Escape & heading.

- [ ] **Step 3: Implement inline rename + filter in `Sidebar.tsx` and dialog accessibility/copy fixes in `Overlays.tsx`**

Implement inline rename state (`editingId`, `draftName`, `renameError`, `submitting`), `F2` shortcut on workspace button, filter input when `workspaces.length >= 5`, `RemoveWorkspaceModal`, and `Escape` + `role="dialog"` + focus-return in `Overlays.tsx`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd apps/cockpit && pnpm test -- --run`
Expected: PASS.

---

### Task 4: Wire `Sidebar` and Safe Workspace Removal / Error Handling / Shortcuts into `App.tsx`, Then Verify in Live Browser

**Files:**
- Modify: `apps/cockpit/src/App.tsx`

**Interfaces:**
- Consumes: `Sidebar` from `./components/Sidebar` and `RemoveWorkspaceModal` from `./components/Overlays`.

- [ ] **Step 1: Wire `Sidebar` into `App.tsx`**

Replace the inline `<aside>` block (lines 508-627) with `<Sidebar />`. Keep `<Sidebar />` mounted with CSS collapse state (`open={sidebarOpen}`) so open/close animates smoothly and respects `prefers-reduced-motion`. Wire:
- `onSwitchWorkspace` / `onFocusPane` / `onRenameWorkspace` with `pendingWorkspaceId` lock and `.catch((e) => setErrorBanner(String(e)))`.
- `onRequestRemoveWorkspace`: check `ptyHasActiveChild` for PTY panes in that workspace and open `RemoveWorkspaceModal` (showing active process warning when applicable), never deleting silently without confirmation.
- `Ctrl+B` shortcut to toggle sidebar, `Ctrl+Alt+[` / `Ctrl+Alt+]` to cycle workspaces, and `role="dialog"` + focus return on the inline Settings modal.

- [ ] **Step 2: Run full unit tests, TypeScript check, Vite build, and Rust tests**

Run: `cd apps/cockpit && pnpm test -- --run && pnpm build && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: All tests pass, zero TypeScript or build errors, Rust `cockpit_state` tests pass.

- [ ] **Step 3: Run live Playwright verification in dark & light themes**

Verify via Playwright MCP:
- Contrast >= 4.5:1 on all sidebar text in both dark and light modes.
- Every sidebar button target size >= 24x24 CSS px and reachable via `Tab`.
- `RemoveWorkspaceModal` opens on Delete and requires confirmation before removing.
- Inline rename works via click and `F2`.
- `Apps & Tools` modal and `Settings` modal close on `Escape` and restore focus.
- Narrow viewport (`640x480`) has no horizontal overflow.
