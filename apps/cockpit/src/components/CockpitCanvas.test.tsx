import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CockpitCanvas, type CockpitCanvasProps } from "./CockpitCanvas";
import {
  api,
  type BrowserTabMetaPayload,
  type DesktopPane,
  type DesktopWorkspace,
  type LayoutNode,
} from "../types";

vi.mock("../types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listDirEntries: vi.fn().mockResolvedValue([]),
      readTextFile: vi.fn().mockResolvedValue("hello"),
      browserGetState: vi.fn().mockResolvedValue({ panes: {}, history_by_workspace: {} }),
      browserSavePaneState: vi.fn().mockResolvedValue(undefined),
      browserRecordHistory: vi.fn().mockResolvedValue([]),
      browserShow: vi.fn().mockResolvedValue(undefined),
      browserSetBounds: vi.fn().mockResolvedValue(undefined),
      browserHide: vi.fn().mockResolvedValue(undefined),
      browserHidePane: vi.fn().mockResolvedValue(undefined),
      browserNavigate: vi.fn().mockResolvedValue(undefined),
      browserCloseTab: vi.fn().mockResolvedValue(undefined),
      onBrowserNavigated: vi.fn().mockResolvedValue(() => {}),
      onBrowserTabMeta: vi.fn().mockResolvedValue(() => {}),
      onBrowserLoadError: vi.fn().mockResolvedValue(() => {}),
      onBrowserNewTabRequested: vi.fn().mockResolvedValue(() => {}),
      onBrowserFindResult: vi.fn().mockResolvedValue(() => {}),
    },
  };
});

function makePane(id: string, title: string, kind: DesktopPane["kind"]): DesktopPane {
  return {
    id,
    title,
    kind,
    cwd: "/tmp/ws",
    running: false,
    needs_attention: false,
  };
}

function makeWorkspace(panes: DesktopPane[]): DesktopWorkspace {
  return {
    id: "ws-1",
    name: "tony-the-cat",
    root_dir: "/tmp/ws",
    git_branch: "main",
    layout: "split70_30",
    focused_pane_id: panes[0]?.id ?? null,
    panes,
  };
}

function renderCanvas(overrides: Partial<CockpitCanvasProps> = {}) {
  const panes = [
    makePane("p1", "File Explorer", { type: "files" }),
    makePane("p2", "System & Containers", { type: "system" }),
  ];
  const props: CockpitCanvasProps = {
    workspace: makeWorkspace(panes),
    visiblePanes: panes,
    splitRatio: 70,
    onSplitRatioChange: vi.fn(),
    theme: "dark",
    telemetry: null,
    onTelemetryUpdate: vi.fn(),
    errorBanner: null,
    onDismissError: vi.fn(),
    onNewWorkspace: vi.fn(),
    onOpenDefaultTerminal: vi.fn(),
    onFocusPane: vi.fn(),
    onToggleFocus: vi.fn(),
    onClosePane: vi.fn(),
    onOpenFile: vi.fn(),
    onDirtyChange: vi.fn(),
    ...overrides,
  };
  return { ...render(<CockpitCanvas {...props} />), props };
}

describe("CockpitCanvas", () => {
  it("renders actionable empty states when workspace is null or has zero panes", async () => {
    const user = userEvent.setup();
    const onNewWorkspace = vi.fn();
    const onOpenDefaultTerminal = vi.fn();

    const { rerender, props } = renderCanvas({
      workspace: null,
      visiblePanes: [],
      onNewWorkspace,
      onOpenDefaultTerminal,
    });
    expect(screen.getByText("No workspaces open.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Create Workspace" }));
    expect(onNewWorkspace).toHaveBeenCalledTimes(1);

    rerender(
      <CockpitCanvas
        {...props}
        workspace={makeWorkspace([])}
        visiblePanes={[]}
        onOpenDefaultTerminal={onOpenDefaultTerminal}
      />
    );
    expect(screen.getByText("No panes open in tony-the-cat.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open Terminal" }));
    expect(onOpenDefaultTerminal).toHaveBeenCalledTimes(1);
  });

  it("renders accessible error alert with dismiss control", async () => {
    const user = userEvent.setup();
    const onDismissError = vi.fn();
    renderCanvas({ errorBanner: "Failed to save", onDismissError });

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Failed to save");
    await user.click(screen.getByRole("button", { name: "Dismiss error" }));
    expect(onDismissError).toHaveBeenCalledTimes(1);
  });

  it("renders pane region labels, accessible close buttons, and keyboard-resizable split divider", async () => {
    const user = userEvent.setup();
    const onSplitRatioChange = vi.fn();
    const onClosePane = vi.fn();
    renderCanvas({ splitRatio: 70, onSplitRatioChange, onClosePane });

    expect(screen.getByRole("region", { name: "File Explorer" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "System & Containers" })).toBeInTheDocument();

    const divider = screen.getByRole("separator", { name: "Resize panes" });
    expect(divider).toHaveAttribute("aria-valuenow", "70");
    divider.focus();
    await user.keyboard("{ArrowLeft}");
    expect(onSplitRatioChange).toHaveBeenCalledWith(65);
    await user.keyboard("{ArrowRight}");
    expect(onSplitRatioChange).toHaveBeenCalledWith(75);

    await user.click(screen.getByRole("button", { name: "Close File Explorer" }));
    expect(onClosePane).toHaveBeenCalledWith(expect.objectContaining({ id: "p1" }));
  });

  it("reorders panes via keyboard on the reorder handle and pointer drag-and-drop", async () => {
    const user = userEvent.setup();
    const onSwapPanes = vi.fn();
    renderCanvas({ onSwapPanes });

    const p1Handle = screen.getByRole("button", { name: "Reorder File Explorer" });
    p1Handle.focus();
    await user.keyboard("{ArrowRight}");
    expect(onSwapPanes).toHaveBeenCalledWith("p1", "p2");

    onSwapPanes.mockClear();
    const p1Region = screen.getByRole("region", { name: "File Explorer" });
    const p2Region = screen.getByRole("region", { name: "System & Containers" });
    vi.spyOn(p1Region, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      right: 400,
      bottom: 600,
      width: 400,
      height: 600,
      x: 0,
      y: 0,
      toJSON: () => {},
    });
    vi.spyOn(p2Region, "getBoundingClientRect").mockReturnValue({
      left: 420,
      top: 0,
      right: 800,
      bottom: 600,
      width: 380,
      height: 600,
      x: 420,
      y: 0,
      toJSON: () => {},
    });

    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, { clientX: 520, clientY: 120 });
    fireEvent.pointerUp(window, { clientX: 520, clientY: 120 });

    expect(onSwapPanes).toHaveBeenCalledWith("p1", "p2");
  });

  it("renders a separator for every split node in a 2x2 layout with orientation and ratio", () => {
    const panes = [
      makePane("p1", "Pane 1", { type: "files" }),
      makePane("p2", "Pane 2", { type: "system" }),
      makePane("p3", "Pane 3", { type: "files" }),
      makePane("p4", "Pane 4", { type: "system" }),
    ];
    const layoutTree: LayoutNode = {
      type: "split",
      axis: "row",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: {
        type: "split",
        axis: "col",
        ratio_bp: 600,
        first: { type: "leaf", pane_id: "p3" },
        second: { type: "leaf", pane_id: "p4" },
      },
    };

    renderCanvas({
      workspace: makeWorkspace(panes),
      visiblePanes: panes,
      layoutTree,
      onUpdateSplitRatio: vi.fn(),
      onResetSplitRatio: vi.fn(),
      onDropPane: vi.fn(),
    });

    const separators = screen.getAllByRole("separator");
    expect(separators).toHaveLength(3);
    expect(separators.filter((el) => el.getAttribute("aria-orientation") === "horizontal")).toHaveLength(1);
    expect(separators.filter((el) => el.getAttribute("aria-orientation") === "vertical")).toHaveLength(2);
    expect(separators.map((el) => el.getAttribute("aria-valuenow"))).toEqual(["50", "50", "60"]);
  });

  it("resizes and resets dividers via keyboard arrows, Shift+arrows, Home/End, Enter, and pointer drag", async () => {
    const user = userEvent.setup();
    const onUpdateSplitRatio = vi.fn();
    const onResetSplitRatio = vi.fn();
    const panes = [
      makePane("p1", "Pane 1", { type: "files" }),
      makePane("p2", "Pane 2", { type: "system" }),
      makePane("p3", "Pane 3", { type: "files" }),
    ];
    const layoutTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    };

    renderCanvas({
      workspace: makeWorkspace(panes),
      visiblePanes: panes,
      layoutTree,
      onUpdateSplitRatio,
      onResetSplitRatio,
      onDropPane: vi.fn(),
    });

    const separators = screen.getAllByRole("separator");
    const colDivider = separators.find((el) => el.getAttribute("aria-orientation") === "vertical")!;
    const rowDivider = separators.find((el) => el.getAttribute("aria-orientation") === "horizontal")!;

    colDivider.focus();
    await user.keyboard("{ArrowLeft}");
    expect(onUpdateSplitRatio).toHaveBeenLastCalledWith("root", 450);

    await user.keyboard("{Shift>}{ArrowRight}{/Shift}");
    expect(onUpdateSplitRatio).toHaveBeenLastCalledWith("root", 600);

    await user.keyboard("{Home}");
    expect(onUpdateSplitRatio).toHaveBeenLastCalledWith("root", 168);

    await user.keyboard("{End}");
    expect(onUpdateSplitRatio).toHaveBeenLastCalledWith("root", 832);

    await user.keyboard("{Enter}");
    expect(onResetSplitRatio).toHaveBeenCalledWith("root");

    rowDivider.focus();
    await user.keyboard("{ArrowDown}");
    expect(onUpdateSplitRatio).toHaveBeenLastCalledWith("root.second", 550);

    await user.dblClick(rowDivider);
    expect(onResetSplitRatio).toHaveBeenLastCalledWith("root.second");

    onUpdateSplitRatio.mockClear();
    const canvasRoot = screen.getByLabelText("Cockpit canvas");
    const p1Region = screen.getByRole("region", { name: "Pane 1" });
    expect(p1Region.className).toContain("pane-rect-animated");

    const colBar = colDivider.firstElementChild as HTMLElement;
    expect(colDivider.className).not.toContain("focus-visible:outline-none");
    expect(colDivider.className).toContain("focus-visible:outline-2");
    expect(colBar.className).toContain("bg-[var(--color-border-strong)]");
    expect(colBar.className).toContain("group-hover:bg-[var(--color-accent)]");
    expect(colBar.className).toContain("group-focus-visible:bg-[var(--color-accent)]");
    expect(colBar.style.background).toBe("");

    fireEvent.pointerDown(colDivider, { button: 0, clientX: 596, clientY: 200 });
    expect(canvasRoot).toHaveAttribute("data-layout-interacting", "true");
    expect(p1Region.className).not.toContain("pane-rect-animated");
    expect(colBar.style.background).toBe("var(--color-accent)");
    fireEvent.pointerMove(window, { clientX: 716, clientY: 200 });
    fireEvent.pointerUp(window, { clientX: 716, clientY: 200 });
    expect(onUpdateSplitRatio).toHaveBeenCalledWith("root", expect.any(Number));
    expect(canvasRoot).not.toHaveAttribute("data-layout-interacting");
    expect(p1Region.className).toContain("pane-rect-animated");
    expect(colBar.style.background).toBe("");
  });

  it("renders floating drag ghost and drop-zone preview ghost, and dispatches onDropPane on release", () => {
    const onDropPane = vi.fn();
    const onLayoutInteractingChange = vi.fn();
    const panes = [
      makePane("p1", "File Explorer", { type: "files" }),
      makePane("p2", "System & Containers", { type: "system" }),
    ];
    const layoutTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    };

    renderCanvas({
      workspace: makeWorkspace(panes),
      visiblePanes: panes,
      layoutTree,
      onUpdateSplitRatio: vi.fn(),
      onResetSplitRatio: vi.fn(),
      onDropPane,
      onLayoutInteractingChange,
    });

    const p1Handle = screen.getByRole("button", { name: "Reorder File Explorer" });
    const canvasRoot = screen.getByLabelText("Cockpit canvas");

    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, { clientX: 640, clientY: 400 });

    expect(canvasRoot).toHaveAttribute("data-layout-interacting", "true");
    expect(onLayoutInteractingChange).toHaveBeenCalledWith(true);

    const dragGhost = screen.getByTestId("pane-drag-ghost");
    expect(dragGhost).toHaveAttribute("role", "status");
    expect(dragGhost).toHaveTextContent("File Explorer");

    const dropGhost = screen.getByTestId("drop-zone-ghost");
    expect(dropGhost).toHaveTextContent("Split Left");

    fireEvent.pointerMove(window, { clientX: 600, clientY: 790 });
    expect(screen.getByTestId("drop-zone-ghost")).toHaveTextContent("Split Bottom (Full Width)");

    fireEvent.pointerUp(window, { clientX: 600, clientY: 790 });
    expect(onDropPane).toHaveBeenCalledWith("p1", { kind: "canvas-edge", edge: "bottom" });
    expect(screen.queryByTestId("pane-drag-ghost")).not.toBeInTheDocument();
    expect(screen.queryByTestId("drop-zone-ghost")).not.toBeInTheDocument();
    expect(canvasRoot).not.toHaveAttribute("data-layout-interacting");
    expect(onLayoutInteractingChange).toHaveBeenLastCalledWith(false);

    onDropPane.mockClear();
    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, { clientX: 640, clientY: 400 });
    expect(screen.getByTestId("drop-zone-ghost")).toHaveTextContent("Split Left");
    fireEvent.pointerUp(window, { clientX: 640, clientY: 400 });
    expect(onDropPane).toHaveBeenCalledWith("p1", {
      kind: "pane-edge",
      targetPaneId: "p2",
      edge: "left",
    });

    onDropPane.mockClear();
    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, { clientX: 900, clientY: 400 });
    expect(screen.getByTestId("drop-zone-ghost")).toHaveTextContent("Swap");
    fireEvent.pointerUp(window, { clientX: 900, clientY: 400 });
    expect(onDropPane).toHaveBeenCalledWith("p1", {
      kind: "swap",
      targetPaneId: "p2",
    });
  });

  it("preserves existing PaneContainer DOM nodes when visiblePanes or layoutTree order changes", () => {
    const p1 = makePane("p1", "File Explorer", { type: "files" });
    const p2 = makePane("p2", "System & Containers", { type: "system" });
    const initialTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    };

    const { rerender, props } = renderCanvas({
      workspace: makeWorkspace([p1, p2]),
      visiblePanes: [p1, p2],
      layoutTree: initialTree,
      onUpdateSplitRatio: vi.fn(),
      onResetSplitRatio: vi.fn(),
      onDropPane: vi.fn(),
    });

    const p1NodeBefore = screen.getByRole("region", { name: "File Explorer" });
    const p2NodeBefore = screen.getByRole("region", { name: "System & Containers" });

    const rearrangedTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p2" },
      second: { type: "leaf", pane_id: "p1" },
    };

    rerender(
      <CockpitCanvas
        {...props}
        workspace={makeWorkspace([p2, p1])}
        visiblePanes={[p2, p1]}
        layoutTree={rearrangedTree}
      />
    );

    expect(screen.getByRole("region", { name: "File Explorer" })).toBe(p1NodeBefore);
    expect(screen.getByRole("region", { name: "System & Containers" })).toBe(p2NodeBefore);
    expect(parseFloat(p2NodeBefore.style.left)).toBe(0);
    expect(parseFloat(p1NodeBefore.style.left)).toBeGreaterThan(500);
  });

  it("expands virtual width for 5+ columns and falls back to compact stack below 680px", () => {
    let resizeCallback: ResizeObserverCallback | null = null;
    const originalRO = globalThis.ResizeObserver;
    class MockResizeObserver {
      constructor(cb: ResizeObserverCallback) {
        resizeCallback = cb;
      }
      observe() {}
      disconnect() {}
      unobserve() {}
    }
    globalThis.ResizeObserver = MockResizeObserver as unknown as typeof ResizeObserver;

    try {
      const panes = ["p1", "p2", "p3", "p4", "p5"].map((id, i) =>
        makePane(id, `Pane ${i + 1}`, { type: "files" })
      );
      const colTree: LayoutNode = {
        type: "split",
        axis: "col",
        ratio_bp: 200,
        first: { type: "leaf", pane_id: "p1" },
        second: {
          type: "split",
          axis: "col",
          ratio_bp: 250,
          first: { type: "leaf", pane_id: "p2" },
          second: {
            type: "split",
            axis: "col",
            ratio_bp: 333,
            first: { type: "leaf", pane_id: "p3" },
            second: {
              type: "split",
              axis: "col",
              ratio_bp: 500,
              first: { type: "leaf", pane_id: "p4" },
              second: { type: "leaf", pane_id: "p5" },
            },
          },
        },
      };

      renderCanvas({
        workspace: makeWorkspace(panes),
        visiblePanes: panes,
        layoutTree: colTree,
        onUpdateSplitRatio: vi.fn(),
        onResetSplitRatio: vi.fn(),
        onDropPane: vi.fn(),
      });

      const stage = screen.getByTestId("cockpit-stage");
      act(() => {
        resizeCallback?.(
          [{ contentRect: { width: 900, height: 700 } } as ResizeObserverEntry],
          {} as ResizeObserver
        );
      });

      expect(stage.style.width).toBe("1032px");
      expect(screen.getAllByRole("separator")).toHaveLength(4);
      expect(parseFloat(screen.getByRole("region", { name: "Pane 1" }).style.width)).toBeGreaterThanOrEqual(200);

      act(() => {
        resizeCallback?.(
          [{ contentRect: { width: 640, height: 700 } } as ResizeObserverEntry],
          {} as ResizeObserver
        );
      });

      expect(screen.queryAllByRole("separator")).toHaveLength(0);
      expect(stage.className).toContain("min-h-full");
      const compactPane1 = screen.getByRole("region", { name: "Pane 1" });
      expect(compactPane1.className).toContain("min-h-[220px]");
      expect(compactPane1.className).toContain("flex-1");
      expect(compactPane1.style.height).toBe("220px");
    } finally {
      globalThis.ResizeObserver = originalRO;
    }
  });

  it("fills viewport height for 1-2 panes in compact mode below 680px", () => {
    let resizeCallback: ResizeObserverCallback | null = null;
    const originalRO = globalThis.ResizeObserver;
    class MockResizeObserver {
      constructor(cb: ResizeObserverCallback) {
        resizeCallback = cb;
      }
      observe() {}
      disconnect() {}
      unobserve() {}
    }
    globalThis.ResizeObserver = MockResizeObserver as unknown as typeof ResizeObserver;

    try {
      const p1 = makePane("p1", "Pane 1", { type: "files" });
      const p2 = makePane("p2", "Pane 2", { type: "system" });
      const { rerender, props } = renderCanvas({
        workspace: makeWorkspace([p1]),
        visiblePanes: [p1],
        layoutTree: { type: "leaf", pane_id: "p1" },
      });

      act(() => {
        resizeCallback?.(
          [{ contentRect: { width: 640, height: 700 } } as ResizeObserverEntry],
          {} as ResizeObserver
        );
      });

      const stage = screen.getByTestId("cockpit-stage");
      expect(stage.className).toContain("min-h-full");
      expect(stage.className).toContain("relative");
      const singlePane = screen.getByRole("region", { name: "Pane 1" });
      expect(singlePane.className).toContain("flex-1");
      expect(singlePane.style.height).toBe("700px");

      rerender(
        <CockpitCanvas
          {...props}
          workspace={makeWorkspace([p1, p2])}
          visiblePanes={[p1, p2]}
          layoutTree={{
            type: "split",
            axis: "col",
            ratio_bp: 500,
            first: { type: "leaf", pane_id: "p1" },
            second: { type: "leaf", pane_id: "p2" },
          }}
        />
      );

      expect(screen.getByRole("region", { name: "Pane 1" }).style.height).toBe("346px");
      expect(screen.getByRole("region", { name: "Pane 2" }).style.height).toBe("346px");
    } finally {
      globalThis.ResizeObserver = originalRO;
    }
  });

  it("resets active Pane and divider drag state when workspace.id or Focus mode changes mid-drag", () => {
    const onDropPane = vi.fn();
    const onUpdateSplitRatio = vi.fn();
    const panes = [
      makePane("p1", "File Explorer", { type: "files" }),
      makePane("p2", "System & Containers", { type: "system" }),
    ];
    const layoutTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    };

    const { rerender, props } = renderCanvas({
      workspace: makeWorkspace(panes),
      visiblePanes: panes,
      layoutTree,
      onDropPane,
      onUpdateSplitRatio,
      onResetSplitRatio: vi.fn(),
    });

    const canvasRoot = screen.getByLabelText("Cockpit canvas");
    const p1Handle = screen.getByRole("button", { name: "Reorder File Explorer" });

    // Start a Pane drag, then switch workspace.id mid-drag
    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, { clientX: 640, clientY: 400 });
    expect(canvasRoot).toHaveAttribute("data-layout-interacting", "true");
    expect(screen.getByTestId("pane-drag-ghost")).toBeInTheDocument();
    expect(screen.getByTestId("drop-zone-ghost")).toBeInTheDocument();

    const ws2: DesktopWorkspace = {
      ...makeWorkspace(panes),
      id: "ws-2",
      name: "workspace-two",
    };
    rerender(<CockpitCanvas {...props} workspace={ws2} />);

    expect(canvasRoot).not.toHaveAttribute("data-layout-interacting");
    expect(screen.queryByTestId("pane-drag-ghost")).not.toBeInTheDocument();
    expect(screen.queryByTestId("drop-zone-ghost")).not.toBeInTheDocument();

    fireEvent.pointerUp(window, { clientX: 640, clientY: 400 });
    expect(onDropPane).not.toHaveBeenCalled();

    // Start a divider drag, then enter Focus mode mid-drag
    const divider = screen.getByRole("separator", { name: "Resize panes" });
    fireEvent.pointerDown(divider, { button: 0, clientX: 596, clientY: 200 });
    expect(canvasRoot).toHaveAttribute("data-layout-interacting", "true");

    rerender(
      <CockpitCanvas
        {...props}
        workspace={{ ...ws2, layout: "focus" }}
        visiblePanes={[panes[0]]}
      />
    );

    expect(canvasRoot).not.toHaveAttribute("data-layout-interacting");
    fireEvent.pointerMove(window, { clientX: 720, clientY: 200 });
    fireEvent.pointerUp(window, { clientX: 720, clientY: 200 });
    expect(onUpdateSplitRatio).not.toHaveBeenCalled();
  });

  it("clamps floating pane-drag-ghost inside the viewport bounds", () => {
    const panes = [
      makePane("p1", "File Explorer", { type: "files" }),
      makePane("p2", "System & Containers", { type: "system" }),
    ];
    renderCanvas({
      workspace: makeWorkspace(panes),
      visiblePanes: panes,
      onDropPane: vi.fn(),
    });

    const p1Handle = screen.getByRole("button", { name: "Reorder File Explorer" });
    fireEvent.pointerDown(p1Handle, { button: 0, clientX: 40, clientY: 16 });
    fireEvent.pointerMove(window, {
      clientX: window.innerWidth + 100,
      clientY: window.innerHeight + 100,
    });

    const dragGhost = screen.getByTestId("pane-drag-ghost");
    expect(parseFloat(dragGhost.style.left)).toBe(Math.max(8, window.innerWidth - 260));
    expect(parseFloat(dragGhost.style.top)).toBe(Math.max(8, window.innerHeight - 64));

    fireEvent.pointerUp(window, { clientX: 100, clientY: 100 });
  });

  it("updates webpage pane header title and favicon on browser-tab-meta while keeping non-webpage headers unchanged", async () => {
    let metaHandler: ((payload: BrowserTabMetaPayload) => void) | undefined;
    vi.mocked(api.onBrowserTabMeta).mockImplementation(async (fn) => {
      metaHandler = fn;
      return () => {};
    });

    const panes = [
      makePane("p-web", "Browser", { type: "webpage", url: "http://localhost:5173" }),
      makePane("p-files", "File Explorer", { type: "files" }),
    ];
    renderCanvas({ workspace: makeWorkspace(panes), visiblePanes: panes });

    await waitFor(() => expect(metaHandler).toBeDefined());

    const webRegion = screen.getByRole("region", { name: "Browser" });
    const webHeader = screen.getByRole("button", { name: "Close Browser" }).parentElement!
      .parentElement!;
    const filesRegion = screen.getByRole("region", { name: "File Explorer" });
    const filesHeader = screen.getByRole("button", { name: "Close File Explorer" }).parentElement!
      .parentElement!;

    // Non-webpage header keeps its title and has no favicon img
    expect(filesHeader).toHaveTextContent("File Explorer");
    expect(filesHeader.querySelector("img")).toBeNull();

    act(() => {
      metaHandler!({
        pane_id: "p-web",
        tab_id: "tab-1",
        title: "Vite Dev App",
        favicon_url: "http://localhost:5173/vite.svg",
      });
    });

    await waitFor(() => expect(webHeader).toHaveTextContent("Vite Dev App"));
    const headerImg = webHeader.querySelector('img[src="http://localhost:5173/vite.svg"]');
    expect(headerImg).not.toBeNull();
    expect(webRegion).toContainElement(webHeader);

    // Non-webpage header remains untouched
    expect(filesHeader).toHaveTextContent("File Explorer");
    expect(filesHeader.querySelector("img")).toBeNull();
    expect(filesRegion).toContainElement(filesHeader);

    // Favicon falls back cleanly when image errors
    fireEvent.error(headerImg!);
    expect(webHeader.querySelector('img[src="http://localhost:5173/vite.svg"]')).toBeNull();
  });
});
