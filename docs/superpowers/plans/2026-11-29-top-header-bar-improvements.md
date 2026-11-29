# Top Header Bar Improvements Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix all verified UX, UI, feedback, animation, user flow, visual feedback, edge-case, accessibility, copywriting, and AI-slop issues in the Cockpit Top Header Bar, backed by automated component and live browser tests.

**Architecture:** Extract `<header>` from `apps/cockpit/src/App.tsx` into `apps/cockpit/src/components/TopBar.tsx` with an explicit callback/data interface. Add mutually exclusive dropdown management with outside-click dismissal, `Escape` focus return, `ArrowUp`/`ArrowDown` menu navigation, responsive narrow-viewport compaction (zero horizontal overflow at `640px`), human layout labels, and 0-workspace disabled guards.

**Tech Stack:** React 19, TypeScript, Tailwind CSS v4, Lucide icons, Vitest + React Testing Library + jsdom, Playwright MCP verification.

## Global Constraints

- Zero em dashes (`—`) in code, copy, comments, or documentation.
- Follow `GLOSSARY.md` vocabulary (`Cockpit`, `Workspace`, `Pane`, `Adapter`).
- WCAG 2.1 AA contrast (>= 4.5:1) and WCAG 2.2 AA target size (>= 24x24 CSS px, `28x28px` standard for header icon buttons).
- Zero horizontal overflow in `<header>` at `640px`, `768px`, and `1280px` even with 60-character workspace names.
- Respect `@media (prefers-reduced-motion: reduce)` for dropdown and chevron transitions.

## Review Focus

- Opening the Workspace menu while the New Pane menu is open must close the other menu automatically, and clicking anywhere outside `<header>` menus must close whichever menu is open.
- Long workspace names (> 50 chars) must truncate inside the switcher button with `title` disclosing the full name and root path without pushing the header wider than `640px`.
- When 0 workspaces exist (`activeWorkspace === null`), Workspace-dependent controls (`Claude`, `Gemini`, `Codex`, `New Pane`, `Layout`) must be disabled with explanatory tooltips instead of silently no-oping.
- Pressing `Escape` inside an open Workspace or New Pane menu must close the menu and return focus to its trigger button.
- Layout toggle must show human-readable labels (`70/30 Split`, `50/50 Split`, `Focus`) rather than raw `split70_30` enum strings.

---

### Task 1: CSS Motion & Dropdown Utilities (`apps/cockpit/src/index.css`)

**Files:**
- Modify: `apps/cockpit/src/index.css`

**Interfaces:**
- Produces: `.menu-enter` animation class (respecting `@media (prefers-reduced-motion: reduce)` via existing global rule) and `.agent-chip` hover/active feedback styles.

- [ ] **Step 1: Add `.menu-enter` animation and `.agent-chip` hover/press rules to `apps/cockpit/src/index.css`**

Keep transitions crisp (`120ms` enter) and ensure `@media (prefers-reduced-motion: reduce)` disables them.

---

### Task 2: Extract `TopBar` Component with Menus, Keyboard Nav, Responsive Truncation, and 0-Workspace Guards (TDD)

**Files:**
- Create: `apps/cockpit/src/components/TopBar.tsx`
- Create: `apps/cockpit/src/components/TopBar.test.tsx`

**Interfaces:**
- Produces:
```ts
export interface TopBarProps {
  sidebarOpen: boolean;
  workspaces: DesktopWorkspace[];
  activeWorkspace: DesktopWorkspace | null;
  availableShells: ShellOption[];
  theme: "dark" | "light";
  onToggleSidebar: () => void;
  onSwitchWorkspace: (workspaceId: string) => void;
  onNewWorkspace: () => void;
  onOpenPalette: () => void;
  onOpenPane: (kind: PaneKind, forceNew: boolean, title?: string | null) => void;
  onCycleLayout: () => void;
  onToggleTheme: () => void;
}
```

- [ ] **Step 1: Write failing tests in `TopBar.test.tsx`**

Assert:
1. Accessible names and attributes: `Toggle sidebar` (`aria-expanded`), Workspace switcher (`aria-haspopup="menu"`, `aria-expanded`, `title` with full name + `root_dir`), Command palette button (`aria-keyshortcuts="Control+K"`), `Claude`/`Gemini`/`Codex` (`aria-pressed`), `New Pane` (`aria-haspopup="menu"`), Layout button (human label `"Layout: 70/30 Split (Ctrl+Alt+F)"`, NOT `split70_30`), Theme button (`"Switch to light theme"` / `"Switch to dark theme"`).
2. Mutually exclusive menus, outside-click dismissal, `Escape` closing with focus return to trigger, and `ArrowDown`/`ArrowUp` menu item focus navigation.
3. Workspace dropdown includes `"New Workspace"` action and marks the active workspace with `aria-current="true"`, plus scrollable list container (`max-h-[260px] overflow-y-auto`).
4. When `activeWorkspace === null` (0 workspaces), `Claude`, `Gemini`, `Codex`, `New Pane`, and `Layout` buttons are disabled with explanatory `title="Create a workspace first"`.
5. `Shift+Click` on an agent button passes `forceNew = true`; normal click passes `forceNew = false`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/TopBar.test.tsx`
Expected: FAIL because `TopBar.tsx` does not exist.

- [ ] **Step 3: Implement `apps/cockpit/src/components/TopBar.tsx`**

Implement `TopBar` with clean left/center/right flex layout (`min-w-0`), truncating workspace switcher (`max-w-[200px]` on desktop, `max-w-[120px]` on narrow viewports), responsive hiding of agent text labels & `Ctrl+K` hint below `md`/`sm` breakpoints while preserving icons and `aria-label`s, shared menu outside-click + `Escape` + arrow-key navigation, readable layout badge (`70/30`, `50/50`, `Focus`), and `28x28px`+ icon buttons.

- [ ] **Step 4: Run test to verify it passes**

Run: `cd apps/cockpit && pnpm test -- --run src/components/TopBar.test.tsx`
Expected: PASS.

---

### Task 3: Wire `TopBar` into `App.tsx` and Verify Unit, Build, Rust, and Live Browser Checks

**Files:**
- Modify: `apps/cockpit/src/App.tsx`

**Interfaces:**
- Consumes: `TopBar` from `./components/TopBar`.

- [ ] **Step 1: Replace inline `<header>` in `App.tsx` with `<TopBar />`**

Remove duplicated dropdown state (`newMenuOpen`, `wsDropdownOpen`, and Escape branches for them) from `App.tsx`, add `.catch((e) => setErrorBanner(String(e)))` to `handleCycleLayout` and `Ctrl+Alt+F`, and wire `TopBar`.

- [ ] **Step 2: Run full test suite, build, and Rust tests**

Run: `cd apps/cockpit && pnpm test -- --run && pnpm build && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: All unit tests pass, TypeScript + Vite build succeed, Rust tests pass.

- [ ] **Step 3: Live Playwright verification of `<header>`**

Verify at `1280x800`, `768x600`, and `640x480` (with a 60-char workspace name):
- `scrollWidth <= clientWidth` (`overflows: false`) at every tested viewport width.
- Mutual exclusion + outside-click dismissal of Workspace and `New Pane` menus.
- `Escape` closes open menu and returns focus to trigger.
- Every button in `<header>` has `w >= 28` and `h >= 28`, contrast >= 4.5:1 in dark & light themes.
- Layout button shows human label (`70/30` -> `50/50` -> `Focus`) and `activeWorkspace === null` disables workspace-scoped header buttons.
