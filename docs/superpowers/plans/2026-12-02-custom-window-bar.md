# Custom Window Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the native OS window title bar on Windows and Linux with a custom `30px` cockpit `WindowBar` featuring left-aligned mac-style ghost dot controls, centered app icon + workspace context, borderless frame styling, and perimeter resize handles.

**Architecture:** Disable native decorations in Tauri (`"decorations": false`, `"shadow": true`) and grant explicit `core:window:allow-*` capabilities for `"main"`. Wrap `@tauri-apps/api/window` (`getCurrentWindow()`) behind a testable adapter in `apps/cockpit/src/lib/window.ts` with safe browser/jsdom fallbacks, render `WindowBar` and `WindowResizeHandles` from `App.tsx` above the untouched `TopBar`, and style dark/light ghost-dot controls and outer borderless frame states in `index.css`.

**Tech Stack:** Tauri v2 (`@tauri-apps/api` 2.12.5), React 19, TypeScript (strict), Tailwind CSS v4, Vitest + React Testing Library + jsdom, Cargo (`cargo test`).

**Spec:** [2026-12-02-custom-window-bar-design.md](file:///D:/tony-the-cat/docs/superpowers/specs/2026-12-02-custom-window-bar-design.md)

## Global Constraints

- Zero em dashes in code, copy, comments, or documentation.
- Target platforms: Windows 10/11 and Linux (KDE Plasma / Wayland and X11); macOS native titlebar integration is out of scope.
- Window controls order from left to right: `Close`, `Minimize`, `Maximize / Restore`.
- Dedicated `30px` `WindowBar` sits directly above the existing `44px` `TopBar`; `TopBar.tsx` layout and controls remain untouched.
- WCAG 2.1 AA contrast (>= 4.5:1) and WCAG 2.2 AA target size/spacing (>= `24px` target or center-to-center spacing), `:focus-visible` keyboard focus rings, and `@media (prefers-reduced-motion: reduce)` compliance.
- Non-Tauri environments (`vite` browser preview and Vitest `jsdom`) must never throw when window controls or listeners run.

## Review Focus

- Non-primary mouse clicks (`e.button !== 0`, e.g., right-click or middle-click) on `WindowBar` or `WindowResizeHandles` must not trigger `startDragging()` or `startResizeDragging()`.
- Double-clicking or pressing down on any of the three left control buttons must invoke the button action only and must never bubble into `onStartDragging()` or `onToggleMaximize()`.
- Unmounting before Tauri's async `onResized()` / `onFocusChanged()` listener promises resolve must still invoke the resolved `UnlistenFn` callbacks so window listeners never leak.
- Opening any modal overlay (`CommandPalette`, `NewWorkspaceModal`, `AppsModal`, `SettingsModal`, `CloseGuardModal`, `RemoveWorkspaceModal`) must deactivate `WindowResizeHandles` so edges cannot be dragged behind the backdrop.
- Long workspace names (60+ chars) must truncate inside `WindowBar`'s center slot without clipping the left controls or causing horizontal overflow.

---

### Task 1: Tauri Borderless Config, Capabilities, and Window Adapter (TDD)

**Files:**
- Modify: `apps/cockpit/src-tauri/tauri.conf.json`
- Modify: `apps/cockpit/src-tauri/capabilities/default.json`
- Create: `apps/cockpit/src/lib/window.ts`
- Create: `apps/cockpit/src/lib/window.test.ts`

**Interfaces:**
- Produces in `apps/cockpit/src/lib/window.ts`:
  ```ts
  export type WindowResizeDirection =
    | "East"
    | "North"
    | "NorthEast"
    | "NorthWest"
    | "South"
    | "SouthEast"
    | "SouthWest"
    | "West";

  export interface WindowStateHandlers {
    onMaximizedChange: (maximized: boolean) => void;
    onFocusChange: (focused: boolean) => void;
  }

  export interface AppWindowAdapter {
    minimize: () => Promise<void>;
    toggleMaximize: () => Promise<void>;
    close: () => Promise<void>;
    isMaximized: () => Promise<boolean>;
    startDragging: () => Promise<void>;
    startResizeDragging: (direction: WindowResizeDirection) => Promise<void>;
    subscribeWindowState: (handlers: WindowStateHandlers) => () => void;
  }

  export function isTauriRuntime(): boolean;
  export function createAppWindowAdapter(): AppWindowAdapter;
  export const appWindow: AppWindowAdapter;
  ```

- [ ] **Step 1: Write the failing unit tests in `apps/cockpit/src/lib/window.test.ts`**

Test both non-Tauri fallback and mocked `@tauri-apps/api/window` behavior:
```ts
import { afterEach, describe, expect, it, vi } from "vitest";
import { createAppWindowAdapter, isTauriRuntime } from "./window";

const mockGetCurrentWindow = vi.fn();

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => mockGetCurrentWindow(),
}));

describe("window adapter", () => {
  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    mockGetCurrentWindow.mockReset();
  });

  it("returns safe no-op actions outside Tauri runtime", async () => {
    expect(isTauriRuntime()).toBe(false);
    const adapter = createAppWindowAdapter();
    await expect(adapter.isMaximized()).resolves.toBe(false);
    await expect(adapter.minimize()).resolves.toBeUndefined();
    await expect(adapter.toggleMaximize()).resolves.toBeUndefined();
    await expect(adapter.close()).resolves.toBeUndefined();
    await expect(adapter.startDragging()).resolves.toBeUndefined();
    await expect(adapter.startResizeDragging("NorthWest")).resolves.toBeUndefined();
    const unsubscribe = adapter.subscribeWindowState({
      onMaximizedChange: vi.fn(),
      onFocusChange: vi.fn(),
    });
    expect(() => unsubscribe()).not.toThrow();
    expect(mockGetCurrentWindow).not.toHaveBeenCalled();
  });

  it("delegates window operations and cleans up late-resolving listeners when in Tauri", async () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    let resolveResize!: (fn: () => void) => void;
    const unlistenResize = vi.fn();
    const unlistenFocus = vi.fn();
    let focusHandler!: (ev: { payload: boolean }) => void;

    const fakeWin = {
      minimize: vi.fn().mockResolvedValue(undefined),
      toggleMaximize: vi.fn().mockResolvedValue(undefined),
      close: vi.fn().mockResolvedValue(undefined),
      isMaximized: vi.fn().mockResolvedValue(true),
      startDragging: vi.fn().mockResolvedValue(undefined),
      startResizeDragging: vi.fn().mockResolvedValue(undefined),
      onResized: vi.fn().mockImplementation(
        () =>
          new Promise<() => void>((resolve) => {
            resolveResize = resolve;
          })
      ),
      onFocusChanged: vi.fn().mockImplementation((cb) => {
        focusHandler = cb;
        return Promise.resolve(unlistenFocus);
      }),
    };
    mockGetCurrentWindow.mockReturnValue(fakeWin);

    const adapter = createAppWindowAdapter();
    await expect(adapter.isMaximized()).resolves.toBe(true);
    await adapter.minimize();
    await adapter.toggleMaximize();
    await adapter.close();
    await adapter.startDragging();
    await adapter.startResizeDragging("SouthEast");

    expect(fakeWin.minimize).toHaveBeenCalledTimes(1);
    expect(fakeWin.toggleMaximize).toHaveBeenCalledTimes(1);
    expect(fakeWin.close).toHaveBeenCalledTimes(1);
    expect(fakeWin.startDragging).toHaveBeenCalledTimes(1);
    expect(fakeWin.startResizeDragging).toHaveBeenCalledWith("SouthEast");

    const onMaximizedChange = vi.fn();
    const onFocusChange = vi.fn();
    const unsubscribe = adapter.subscribeWindowState({ onMaximizedChange, onFocusChange });

    await Promise.resolve();
    focusHandler({ payload: false });
    expect(onFocusChange).toHaveBeenCalledWith(false);

    // Unsubscribe before onResized resolves; resolving afterwards must still clean up.
    unsubscribe();
    resolveResize(unlistenResize);
    await Promise.resolve();
    await Promise.resolve();

    expect(unlistenFocus).toHaveBeenCalledTimes(1);
    expect(unlistenResize).toHaveBeenCalledTimes(1);
  });
});
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/lib/window.test.ts`
Expected: FAIL because `./window` does not exist.

- [ ] **Step 3: Implement `apps/cockpit/src/lib/window.ts`**

Implement `isTauriRuntime()`, `createAppWindowAdapter()`, and `appWindow`:
- `isTauriRuntime()` checks `typeof window !== "undefined" && "__TAURI_INTERNALS__" in window`.
- When `isTauriRuntime()` is false, all methods resolve harmlessly (`isMaximized()` returns `false`) and `subscribeWindowState` returns a no-op cleanup.
- When `isTauriRuntime()` is true, delegate to `getCurrentWindow()` from `@tauri-apps/api/window`, catch rejected native calls defensively so dev preview never crashes, and track an `active` boolean inside `subscribeWindowState` so any `unlisten` promise resolving after `unsubscribe()` runs immediately cleans up. On `onResized`, call `win.isMaximized()` (guarded by `active`) and pass the boolean to `onMaximizedChange`.

- [ ] **Step 4: Run the adapter unit tests to verify they pass**

Run: `cd apps/cockpit && pnpm test -- --run src/lib/window.test.ts`
Expected: PASS (2 tests).

- [ ] **Step 5: Update `apps/cockpit/src-tauri/tauri.conf.json` and `apps/cockpit/src-tauri/capabilities/default.json`**

- In `apps/cockpit/src-tauri/tauri.conf.json`, change `"decorations": true` on the `"main"` window to `"decorations": false` and add `"shadow": true`.
- In `apps/cockpit/src-tauri/capabilities/default.json`, add these six permissions to `"permissions"`:
  - `"core:window:allow-start-dragging"`
  - `"core:window:allow-start-resize-dragging"`
  - `"core:window:allow-minimize"`
  - `"core:window:allow-toggle-maximize"`
  - `"core:window:allow-close"`
  - `"core:window:allow-is-maximized"`

- [ ] **Step 6: Verify Tauri config and capabilities compile cleanly**

Run: `cargo test --manifest-path apps/cockpit/src-tauri/Cargo.toml`
Expected: PASS (all Rust tests pass and `tauri-build` validates `tauri.conf.json` and `capabilities/default.json`).

- [ ] **Step 7: Commit Task 1**

```bash
git add apps/cockpit/src-tauri/tauri.conf.json apps/cockpit/src-tauri/capabilities/default.json apps/cockpit/src/lib/window.ts apps/cockpit/src/lib/window.test.ts
git commit -m "feat(cockpit): configure borderless window and Tauri window adapter"
```

---

### Task 2: `WindowBar` Component, App Icon Typing, and Ghost-Dot Styles (TDD)

**Files:**
- Create: `apps/cockpit/src/vite-env.d.ts`
- Modify: `apps/cockpit/src/index.css`
- Create: `apps/cockpit/src/components/WindowBar.tsx`
- Create: `apps/cockpit/src/components/WindowBar.test.tsx`

**Interfaces:**
- Consumes: `DesktopWorkspace` from `../types`, `apps/cockpit/src-tauri/icons/32x32.png`
- Produces in `apps/cockpit/src/components/WindowBar.tsx`:
  ```ts
  export interface WindowBarProps {
    activeWorkspace: DesktopWorkspace | null;
    maximized: boolean;
    focused: boolean;
    onClose: () => void;
    onMinimize: () => void;
    onToggleMaximize: () => void;
    onStartDragging: () => void;
  }

  export function WindowBar(props: WindowBarProps): JSX.Element;
  ```

- [ ] **Step 1: Write the failing component tests in `apps/cockpit/src/components/WindowBar.test.tsx`**

Verify order, accessible labels, maximize/restore toggling, drag/double-click isolation, non-primary mouse filtering, unfocused styling, and long-name truncation:
```tsx
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { DesktopWorkspace } from "../types";
import { WindowBar, type WindowBarProps } from "./WindowBar";

function makeWorkspace(overrides: Partial<DesktopWorkspace> = {}): DesktopWorkspace {
  return {
    id: "ws-1",
    name: "tony-the-cat",
    root_dir: "/home/dev/tony-the-cat",
    git_branch: "main",
    layout: "split70_30",
    focused_pane_id: null,
    panes: [],
    ...overrides,
  };
}

function renderWindowBar(overrides: Partial<WindowBarProps> = {}) {
  const props: WindowBarProps = {
    activeWorkspace: makeWorkspace(),
    maximized: false,
    focused: true,
    onClose: vi.fn(),
    onMinimize: vi.fn(),
    onToggleMaximize: vi.fn(),
    onStartDragging: vi.fn(),
    ...overrides,
  };
  return { ...render(<WindowBar {...props} />), props };
}

describe("WindowBar", () => {
  it("renders Close, Minimize, Maximize in macOS order on the left and app icon + workspace context in center", () => {
    renderWindowBar();
    const region = screen.getByRole("region", { name: "Window bar" });
    const buttons = screen.getAllByRole("button");
    expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual([
      "Close window",
      "Minimize window",
      "Maximize window",
    ]);
    expect(region).toHaveTextContent("Tony The Cat");
    expect(region).toHaveTextContent("tony-the-cat");
    const img = region.querySelector("img");
    expect(img).not.toBeNull();
    expect(img).toHaveAttribute("aria-hidden", "true");
  });

  it("switches maximize label and tooltip when maximized, and omits workspace suffix when null", () => {
    renderWindowBar({ maximized: true, activeWorkspace: null });
    expect(screen.getByRole("button", { name: "Restore window" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Window bar" })).toHaveTextContent("Tony The Cat");
  });

  it("triggers button callbacks without bubbling into startDragging or double-click maximize", async () => {
    const user = userEvent.setup();
    const { props } = renderWindowBar();

    const closeBtn = screen.getByRole("button", { name: "Close window" });
    const minBtn = screen.getByRole("button", { name: "Minimize window" });
    const maxBtn = screen.getByRole("button", { name: "Maximize window" });

    await user.click(closeBtn);
    await user.click(minBtn);
    await user.click(maxBtn);
    fireEvent.doubleClick(minBtn);

    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(props.onMinimize).toHaveBeenCalledTimes(1);
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(1);
    expect(props.onStartDragging).not.toHaveBeenCalled();
  });

  it("starts dragging only on primary single mouseDown and toggles maximize on strip doubleClick", () => {
    const { props } = renderWindowBar();
    const region = screen.getByRole("region", { name: "Window bar" });

    // Right-click (button 2) and middle-click (button 1) must not drag.
    fireEvent.mouseDown(region, { button: 2, detail: 1 });
    fireEvent.mouseDown(region, { button: 1, detail: 1 });
    expect(props.onStartDragging).not.toHaveBeenCalled();

    // Second click of a double-click (detail 2) must not initiate drag; doubleClick toggles maximize.
    fireEvent.mouseDown(region, { button: 0, detail: 2 });
    expect(props.onStartDragging).not.toHaveBeenCalled();

    fireEvent.mouseDown(region, { button: 0, detail: 1 });
    expect(props.onStartDragging).toHaveBeenCalledTimes(1);

    fireEvent.doubleClick(region);
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(1);
  });

  it("marks unfocused state and truncates long workspace names cleanly", () => {
    const longName = "very-long-workspace-name-that-exceeds-sixty-characters-easily-here";
    renderWindowBar({
      focused: false,
      activeWorkspace: makeWorkspace({ name: longName }),
    });
    const region = screen.getByRole("region", { name: "Window bar" });
    expect(region).toHaveAttribute("data-focused", "false");
    const titleSpan = screen.getByText(new RegExp(longName));
    expect(titleSpan.className).toContain("truncate");
  });
});
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd apps/cockpit && pnpm test -- --run src/components/WindowBar.test.tsx`
Expected: FAIL because `WindowBar.tsx` does not exist.

- [ ] **Step 3: Add Vite client types, titlebar tokens/ghost-dot CSS, and `WindowBar.tsx`**

1. Create `apps/cockpit/src/vite-env.d.ts` containing `/// <reference types="vite/client" />`.
2. In `apps/cockpit/src/index.css`:
   - Add `--color-bg-titlebar: #0c0c0e;` to `:root` and `--color-bg-titlebar: #ededf0;` to `html.light`.
   - Add `.window-controls` / `.window-dot` rules for ghost-dot behavior:
     - Resting dot fill: `rgba(255, 255, 255, 0.16)` in dark (`rgba(0, 0, 0, 0.18)` in `html.light`); `.window-dot-glyph` starts at `opacity: 0`.
     - When `.window-controls:hover` or `.window-controls:focus-within`: `.window-dot[data-kind="close"]` turns `#ff5f57`, `minimize` turns `#febc2e`, `maximize` turns `#28c840`, and `.window-dot-glyph` becomes `opacity: 1` (dark `rgba(0, 0, 0, 0.78)` stroke for high contrast).
     - When `[data-focused="false"]`: `.window-dot` dims (`opacity: 0.6`) unless `.window-controls:hover` or `.window-controls:focus-within`.
     - Ensure `@media (prefers-reduced-motion: reduce)` covers `.window-dot` and `.window-dot-glyph` transitions cleanly (already covered by `*` in `index.css`).
3. Implement `apps/cockpit/src/components/WindowBar.tsx`:
   - Import `appIconUrl` from `../../src-tauri/icons/32x32.png`.
   - Root element: `<div role="region" aria-label="Window bar" data-focused={focused ? "true" : "false"} data-tauri-drag-region className="relative z-20 grid h-[30px] shrink-0 select-none grid-cols-[1fr_minmax(0,auto)_1fr] items-center gap-2 px-2.5" ...>` styled with `background: var(--color-bg-titlebar)` and `borderBottom: "1px solid var(--color-border-subtle)"`.
   - `onMouseDown`: ignore if `e.button !== 0 || e.detail > 1` or `(e.target as HTMLElement).closest("[data-window-control]")`; otherwise call `onStartDragging()`.
   - `onDoubleClick`: ignore if `(e.target as HTMLElement).closest("[data-window-control]")`; otherwise call `onToggleMaximize()`.
   - Left slot (`flex items-center justify-self-start`): `.window-controls` group (`role="group" aria-label="Window controls"`) with three `24x24px` `<button type="button" data-window-control ...>` buttons in order: `Close window`, `Minimize window`, and `maximized ? "Restore window" : "Maximize window"`. Stop `onMouseDown` and `onDoubleClick` propagation on the group (`e.stopPropagation()`). Render a `12x12px` `.window-dot` inside each button with a crisp `8x8` inline SVG glyph (`×`, `−`, and `+` or two-square restore icon when `maximized`).
   - Center slot (`min-w-0 justify-self-center flex items-center gap-1.5 pointer-events-none`): `14x14` `<img src={appIconUrl} alt="" aria-hidden="true" className="h-3.5 w-3.5 shrink-0 rounded-[3px]" />` and a `<span className="truncate text-[11.5px] font-medium" ...>` showing `Tony The Cat` (plus ` · ${activeWorkspace.name}` when `activeWorkspace` is non-null, with `title` on the center container showing full name + `root_dir`). Text color uses `--color-text-secondary` when focused and `--color-text-muted` when unfocused.
   - Right slot (`justify-self-end` empty spacer `<div aria-hidden="true" />`) for symmetric centering.

- [ ] **Step 4: Run `WindowBar` tests and TypeScript check to verify they pass**

Run: `cd apps/cockpit && pnpm test -- --run src/components/WindowBar.test.tsx && pnpm build`
Expected: PASS (5 tests pass, `tsc && vite build` succeeds).

- [ ] **Step 5: Commit Task 2**

```bash
git add apps/cockpit/src/vite-env.d.ts apps/cockpit/src/index.css apps/cockpit/src/components/WindowBar.tsx apps/cockpit/src/components/WindowBar.test.tsx
git commit -m "feat(cockpit): add custom WindowBar with mac-style ghost dot controls"
```

---

### Task 3: Perimeter Resize Handles and `App.tsx` Integration (TDD)

**Files:**
- Create: `apps/cockpit/src/components/WindowResizeHandles.tsx`
- Create: `apps/cockpit/src/components/WindowResizeHandles.test.tsx`
- Modify: `apps/cockpit/src/App.tsx`
- Create: `apps/cockpit/src/App.window.test.tsx`

**Interfaces:**
- Consumes: `WindowResizeDirection`, `appWindow` from `../lib/window`, `WindowBar` from `./components/WindowBar`
- Produces in `apps/cockpit/src/components/WindowResizeHandles.tsx`:
  ```ts
  export interface WindowResizeHandlesProps {
    active: boolean;
    onStartResize: (direction: WindowResizeDirection) => void;
  }

  export function WindowResizeHandles(props: WindowResizeHandlesProps): JSX.Element | null;
  ```

- [ ] **Step 1: Write failing tests for `WindowResizeHandles` and `App` window integration**

1. Create `apps/cockpit/src/components/WindowResizeHandles.test.tsx`:
```tsx
import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { WindowResizeHandles } from "./WindowResizeHandles";

describe("WindowResizeHandles", () => {
  it("renders nothing when inactive", () => {
    const { container } = render(
      <WindowResizeHandles active={false} onStartResize={vi.fn()} />
    );
    expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(0);
  });

  it("renders all 8 directions and starts resize only on primary mouseDown", () => {
    const onStartResize = vi.fn();
    const { container } = render(
      <WindowResizeHandles active={true} onStartResize={onStartResize} />
    );
    const handles = container.querySelectorAll("[data-resize-direction]");
    expect(handles).toHaveLength(8);

    const nw = container.querySelector('[data-resize-direction="NorthWest"]')!;
    fireEvent.mouseDown(nw, { button: 2 });
    expect(onStartResize).not.toHaveBeenCalled();

    fireEvent.mouseDown(nw, { button: 0 });
    expect(onStartResize).toHaveBeenCalledWith("NorthWest");
  });
});
```

2. Create `apps/cockpit/src/App.window.test.tsx` (mocking `api.getBootstrapState` to return `{ workspaces: [], active_workspace_id: null, available_shells: [], suggested_folders: [], integrations: [] }`, `api.getTelemetry` to return a default `TelemetrySnapshot`, `@tauri-apps/api/event`'s `listen`, and `../lib/window`'s `appWindow` so `subscribeWindowState` captures handlers):
   - `"renders WindowBar above TopBar with unmaximized outer border and routes window controls"`: asserts `WindowBar` precedes `header` in DOM order, root shell has class `border` (not `border-0`), and clicking `Close window`, `Minimize window`, and `Maximize window` calls `appWindow.close()`, `appWindow.minimize()`, and `appWindow.toggleMaximize()`.
   - `"collapses outer border, switches to Restore window, and hides resize handles when maximized"`: invokes captured `onMaximizedChange(true)` inside `act(...)`, asserts root shell swaps to `border-0`, `"Restore window"` button appears, and `[data-resize-direction]` count drops from `8` to `0`.
   - `"deactivates resize handles while CommandPalette modal is open"`: presses `Ctrl+K`, asserts `[data-resize-direction]` count drops to `0`, presses `Escape`, and asserts count returns to `8`.

- [ ] **Step 2: Run the new tests to verify they fail**

Run: `cd apps/cockpit && pnpm test -- --run src/components/WindowResizeHandles.test.tsx src/App.window.test.tsx`
Expected: FAIL because `WindowResizeHandles.tsx` does not exist and `App.tsx` does not mount `WindowBar`.

- [ ] **Step 3: Implement `WindowResizeHandles.tsx` and wire `WindowBar` + window state into `apps/cockpit/src/App.tsx`**

1. Create `apps/cockpit/src/components/WindowResizeHandles.tsx`:
   - Return `null` when `!active`.
   - Map all 8 `WindowResizeDirection` values from a single declarative table with edge/corner positioning (`fixed`, `z-30`, `4px` edge thickness, `8px` corner squares, matching `cursor-n-resize` / `cursor-nwse-resize` / etc.) and `data-resize-direction={dir}`.
   - On `onMouseDown`, ignore `e.button !== 0`, call `e.preventDefault(); e.stopPropagation(); onStartResize(dir)`.
2. Update `apps/cockpit/src/App.tsx`:
   - Import `appWindow` from `./lib/window`, `WindowBar` from `./components/WindowBar`, and `WindowResizeHandles` from `./components/WindowResizeHandles`.
   - Add state `windowMaximized` (default `false`) and `windowFocused` (default `true`).
   - Add `useEffect` calling `appWindow.isMaximized().then(...)` (guarded by mounted flag) and `appWindow.subscribeWindowState({ onMaximizedChange: setWindowMaximized, onFocusChange: setWindowFocused })`, returning the cleanup function.
   - Compute `const anyModalOpen = paletteOpen || newWsOpen || appsOpen || settingsOpen || closeCandidate !== null || removeCandidate !== null;`.
   - On the root `<div>` (`flex h-screen w-screen flex-col overflow-hidden`), apply `border` with `borderColor: "var(--color-border-strong)"` when `!windowMaximized`, and `border-0` when `windowMaximized`.
   - Render `<WindowBar ... />` as the first child inside the root `<div>`, directly above `<TopBar ... />`.
   - Render `<WindowResizeHandles active={!windowMaximized && !anyModalOpen} onStartResize={(dir) => void appWindow.startResizeDragging(dir)} />` inside the root container.

- [ ] **Step 4: Run the full frontend test suite, TypeScript + Vite build, and Rust tests**

Run: `cd apps/cockpit && pnpm test -- --run && pnpm build && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: All unit tests pass, `tsc && vite build` succeeds, and all Cargo tests pass.

- [ ] **Step 5: Commit Task 3**

```bash
git add apps/cockpit/src/components/WindowResizeHandles.tsx apps/cockpit/src/components/WindowResizeHandles.test.tsx apps/cockpit/src/App.tsx apps/cockpit/src/App.window.test.tsx
git commit -m "feat(cockpit): wire WindowBar, outer frame, and resize handles in App"
```

---

### Task 4: Visual & Cross-Platform Verification

**Files:**
- Verify only (no planned code edits unless a visual/compositor issue is uncovered)

- [ ] **Step 1: Verify rendered UI in browser preview (`vite` + Playwright/DevTools) across dark/light themes and widths**

Check `apps/cockpit` in dev preview at `1280x800`, `960x620` (`minWidth` x `minHeight`), and `640x480` (with a 60+ char workspace name):
- `WindowBar` sits cleanly above `TopBar` at `30px` height with zero horizontal overflow (`scrollWidth <= clientWidth`).
- Ghost dots start muted, reveal red/amber/green + SVG glyphs on hover/focus, and maintain crisp contrast in both dark and light themes.
- Center icon + title stay centered and truncate cleanly without colliding with left controls.
- Modal overlays (`Ctrl+K`) dim the entire viewport including `WindowBar` and deactivate resize handles.

- [ ] **Step 2: Run Windows & Linux desktop smoke check (`pnpm tauri dev`)**

On Windows 11 and Linux (CachyOS / KDE Plasma / Wayland):
- Confirm native OS titlebar is absent and `1px` border + shadow appear when unmaximized.
- Confirm dragging empty `WindowBar` space moves the window, double-clicking toggles maximize/restore (collapsing the outer `1px` border), and all 3 left buttons (`Close`, `Minimize`, `Maximize / Restore`) work cleanly.
- Confirm perimeter edge/corner resizing works on both Windows and KDE Plasma / Wayland, unfocused dimming triggers on Alt+Tab, and Webpage Pane child webviews (`browser.rs`) align exactly below `WindowBar + TopBar`.
