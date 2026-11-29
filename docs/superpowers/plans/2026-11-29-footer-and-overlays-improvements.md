# Bottom Footer & Overlays Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix all verified UX, UI, feedback, animation, user flow, visual feedback, edge-case, accessibility, copywriting, and AI-slop issues across the Bottom Footer (`StatusBar`), `CommandPalette`, `NewWorkspaceModal`, `AppsModal`, and `SettingsModal`.

**Architecture:** Extract `StatusBar` into `apps/cockpit/src/components/StatusBar.tsx` with `whitespace-nowrap`, `tabular-nums`, truncation on workspace/branch, GPU/Docker status dots, and 0-workspace disabled guards. Upgrade `CommandPalette` (grouped listbox, `role="dialog"` + `role="combobox"`, `aria-activedescendant`, scroll-into-view, focus restore, clear-search recovery), `NewWorkspaceModal` (bound labels, inline empty-path validation, `aria-describedby`, in-flight `"Creating..."` guard, state reset only on open), `AppsModal` (0-workspace guard on webpage pane), and extract `SettingsModal` into `Overlays.tsx`.

**Tech Stack:** React 19, TypeScript, Tailwind CSS v4, Lucide icons, Vitest + React Testing Library + jsdom, Playwright MCP verification.

## Global Constraints

- Zero em dashes (`—`) in code, copy, comments, or documentation.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`; avoid `"Surfaces"` in user-facing copy).
- WCAG 2.1 AA contrast (>= 4.5:1) and WCAG 2.2 AA target size (>= 24x24 CSS px).
- Respect `@media (prefers-reduced-motion: reduce)` for modal entrance animations.

## Review Focus

- Long workspace and branch names in `StatusBar` at `640px` width must truncate cleanly on one line without wrapping or overflowing the `28px` bar height.
- Opening `CommandPalette` and pressing `Escape` must close it and restore focus to the opener; `ArrowUp`/`ArrowDown` must update `aria-activedescendant` across grouped items.
- Submitting `NewWorkspaceModal` with an empty path must show an inline `role="alert"` error linked via `aria-describedby`, and typing must clear the error (`error-clears-on-fix`).
- `NewWorkspaceModal` must disable submit with `"Creating..."` while `onCreate` is in flight, and must not wipe user input if `suggestions` refreshes while open.
- `SettingsModal` must live in `Overlays.tsx` with `useDialogEscapeAndRestore`, returning focus to the Settings trigger on `Escape` or close.

---

### Task 1: Extract `StatusBar` Component with Truncation, Tabular Numbers, and 0-Workspace Guards (TDD)

**Files:**
- Create: `apps/cockpit/src/components/StatusBar.tsx`
- Create: `apps/cockpit/src/components/StatusBar.test.tsx`

**Interfaces:**
- Produces:
```ts
export interface StatusBarProps {
  workspace: DesktopWorkspace | null;
  telemetry: TelemetrySnapshot | null;
  onOpenSystem: () => void;
}
```

- [ ] **Step 1: Write failing tests in `StatusBar.test.tsx`**

Assert:
1. Renders `<footer aria-label="Status bar">` with `"No Workspace"` when `workspace === null` and disables telemetry triggers (`"Create a workspace first"`).
2. Displays CPU, RAM, GPU (when available), and Docker status with `tabular-nums`, `whitespace-nowrap`, and semantic status dot.
3. Clicking System or Docker button calls `onOpenSystem` when workspace is active.

- [ ] **Step 2: Run test to verify it fails, implement `StatusBar.tsx`, and verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/StatusBar.test.tsx`

---

### Task 2: Upgrade `CommandPalette`, `NewWorkspaceModal`, `AppsModal`, and Extract `SettingsModal` in `Overlays.tsx` (TDD)

**Files:**
- Modify: `apps/cockpit/src/components/Overlays.tsx`
- Modify: `apps/cockpit/src/components/Overlays.test.tsx`
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Produces: `SettingsModal` in `Overlays.tsx`.
- Updates `CommandPalette`: `role="dialog"`, `aria-modal="true"`, `useDialogEscapeAndRestore`, `role="combobox"` input with `aria-activedescendant` & `aria-controls`, grouped `role="listbox"` / `role="option"` items, `Home`/`End` navigation, and `"Clear search"` on 0 results.
- Updates `NewWorkspaceModal`: `htmlFor`/`id` labels, inline empty-path error with `role="alert"` + `aria-describedby`, error-clears-on-fix, in-flight `"Creating..."` disable guard, reset only when `open` transitions `false -> true`.
- Updates `AppsModal`: disables `"Webpage Pane"` when `workspace === null`.

- [ ] **Step 1: Add failing tests to `Overlays.test.tsx`**

Test `CommandPalette` (dialog/combobox/listbox roles, grouped headers, `aria-activedescendant`, `Clear search`, focus restore on `Escape`), `NewWorkspaceModal` (empty path inline error + error-clears-on-fix + in-flight `"Creating..."` state + preserving input when `suggestions` updates), `AppsModal` (disables `"Webpage Pane"` when `workspace === null`), and `SettingsModal`.

- [ ] **Step 2: Run tests to verify Red, implement upgrades + `.modal-enter` CSS, and verify Green**

Run: `cd apps/cockpit && pnpm test -- --run src/components/Overlays.test.tsx`

---

### Task 3: Wire `StatusBar`, `SettingsModal`, and Updated `paletteActions` into `App.tsx`, Then Verify All Checks

**Files:**
- Modify: `apps/cockpit/src/App.tsx`

**Interfaces:**
- Consumes: `StatusBar` from `./components/StatusBar`, `SettingsModal` from `./components/Overlays`.

- [ ] **Step 1: Wire `StatusBar`, `SettingsModal`, and improved `paletteActions` in `App.tsx`**

Update `paletteActions` to:
- Rename `"Surfaces"` group to `"Panes"` (`GLOSSARY.md` consistency) and omit workspace-required actions when `!activeWs`.
- Add `"New Workspace"`, `"Toggle Sidebar"`, and `"Switch to Light/Dark Theme"` commands.
- Wrap `api.switchWorkspace` in `.catch((e) => setErrorBanner(String(e)))`.
- Replace inline `<footer>` and inline Settings JSX with `<StatusBar />` and `<SettingsModal />`.

- [ ] **Step 2: Run full Vitest suite, TypeScript + Vite build, Rust tests, and live Playwright check**

Run: `cd apps/cockpit && pnpm test -- --run && pnpm build && cargo test --manifest-path src-tauri/Cargo.toml`
Verify in Chromium via Playwright MCP:
- `<footer>` stays single-line (`h <= 28px`, `overflows640: false`) at `640x480` even with 60-char workspace + branch names.
- `CommandPalette` has `role="dialog"`, `role="combobox"`, `role="listbox"`, and restores focus on `Escape`.
- `NewWorkspaceModal` displays inline `role="alert"` on empty submit.
- `SettingsModal` restores focus to `Settings` button on `Escape`.
