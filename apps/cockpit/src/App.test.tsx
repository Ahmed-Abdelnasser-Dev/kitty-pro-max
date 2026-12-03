import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { api, type BootstrapSnapshot, type DesktopPane, type DesktopWorkspace } from "./types";

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("./types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("./types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getBootstrapState: vi.fn(),
      getTelemetry: vi.fn().mockResolvedValue(null),
      listDirEntries: vi.fn().mockResolvedValue([]),
      setWorkspaceLayoutTree: vi.fn(),
      openPane: vi.fn(),
      focusPane: vi.fn(),
      closePane: vi.fn(),
      switchWorkspace: vi.fn(),
      browserGetState: vi.fn().mockResolvedValue({ panes: {}, history_by_workspace: {} }),
      browserSavePaneState: vi.fn().mockResolvedValue(undefined),
      browserShow: vi.fn().mockResolvedValue(undefined),
      browserHide: vi.fn().mockResolvedValue(undefined),
      onBrowserNavigated: vi.fn().mockResolvedValue(() => {}),
      onBrowserTabMeta: vi.fn().mockResolvedValue(() => {}),
      onBrowserLoadError: vi.fn().mockResolvedValue(() => {}),
      onBrowserNewTabRequested: vi.fn().mockResolvedValue(() => {}),
      onBrowserFindResult: vi.fn().mockResolvedValue(() => {}),
    },
  };
});

function makePane(id: string, title: string, kind: DesktopPane["kind"] = { type: "files" }): DesktopPane {
  return {
    id,
    title,
    kind,
    cwd: "/tmp/ws",
    running: false,
    needs_attention: false,
  };
}

function makeSnapshot(overrides: Partial<DesktopWorkspace> = {}): BootstrapSnapshot {
  const panes = overrides.panes ?? [
    makePane("p1", "Files", { type: "files" }),
    makePane("p2", "System", { type: "system" }),
    makePane("p3", "Files 2", { type: "files" }),
  ];
  const ws: DesktopWorkspace = {
    id: "ws-1",
    name: "tony-the-cat",
    root_dir: "/tmp/ws",
    git_branch: "main",
    layout: "split70_30",
    focused_pane_id: panes[0]?.id ?? null,
    panes,
    ...overrides,
  };
  return {
    workspaces: [ws],
    active_workspace_id: ws.id,
    available_shells: [],
    suggested_folders: [],
    integrations: [],
  };
}

describe("App dynamic layout wiring", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(api.setWorkspaceLayoutTree).mockImplementation(
      async (_wsId, _layout, _tree, _order) => undefined as unknown as BootstrapSnapshot
    );
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("applies LayoutPicker presets, Equalize Sizes, Focus toggle, and exposes CommandPalette layout actions", async () => {
    const user = userEvent.setup();
    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(makeSnapshot());

    render(<App />);
    const layoutBtn = await screen.findByRole("button", { name: "Layout: 70/30 Split" });
    expect(layoutBtn).not.toBeDisabled();

    // Apply 2+1 (Wide Bottom) from LayoutPicker
    await user.click(layoutBtn);
    await user.click(screen.getByRole("menuitem", { name: "2+1 (Wide Bottom)" }));

    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
      "ws-1",
      "split50_50",
      {
        type: "split",
        axis: "row",
        ratio_bp: 550,
        first: {
          type: "split",
          axis: "col",
          ratio_bp: 500,
          first: { type: "leaf", pane_id: "p1" },
          second: { type: "leaf", pane_id: "p2" },
        },
        second: { type: "leaf", pane_id: "p3" },
      },
      ["p1", "p2", "p3"]
    );

    // Equalize Sizes updates root ratio proportionally (2 leaves top vs 1 leaf bottom -> 667)
    vi.mocked(api.setWorkspaceLayoutTree).mockClear();
    await user.click(screen.getByRole("button", { name: /Layout:/i }));
    await user.click(screen.getByRole("menuitem", { name: "Equalize Sizes" }));
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
      "ws-1",
      "split50_50",
      expect.objectContaining({ type: "split", axis: "row", ratio_bp: 667 }),
      ["p1", "p2", "p3"]
    );

    // Toggle Focus on then off restores prior split layout (split50_50)
    vi.mocked(api.setWorkspaceLayoutTree).mockClear();
    await user.click(screen.getByRole("button", { name: /Layout:/i }));
    await user.click(screen.getByRole("menuitem", { name: "Focus" }));
    expect(api.setWorkspaceLayoutTree).toHaveBeenLastCalledWith(
      "ws-1",
      "focus",
      expect.objectContaining({ type: "split" }),
      null
    );

    await user.click(screen.getByRole("button", { name: "Layout: Focus" }));
    await user.click(screen.getByRole("menuitem", { name: "Focus" }));
    expect(api.setWorkspaceLayoutTree).toHaveBeenLastCalledWith(
      "ws-1",
      "split50_50",
      expect.objectContaining({ type: "split" }),
      null
    );

    // CommandPalette exposes all layout actions
    await user.click(screen.getByRole("button", { name: /Open command palette/i }));
    const paletteInput = screen.getByRole("combobox", { name: "Search commands" });
    for (const label of [
      "Auto Balance",
      "1+2 Split",
      "2+1 (Wide Bottom)",
      "2x2 Grid",
      "Columns",
      "Rows",
      "Equalize Sizes",
      "Toggle Focus",
    ]) {
      const escaped = label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      expect(screen.getByRole("option", { name: new RegExp(escaped, "i") })).toBeInTheDocument();
    }

    vi.mocked(api.setWorkspaceLayoutTree).mockClear();
    await user.type(paletteInput, "2x2 Grid");
    await user.click(screen.getByRole("option", { name: /2x2 Grid/i }));
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
      "ws-1",
      "split50_50",
      expect.objectContaining({ type: "split", axis: "row", ratio_bp: 500 }),
      ["p1", "p2", "p3"]
    );
  });

  it("debounces divider drag persistence (150ms) and resets divider immediately", async () => {
    vi.useFakeTimers();
    const panes = [makePane("p1", "Files"), makePane("p2", "System")];
    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(
      makeSnapshot({
        panes,
        layout_tree: {
          type: "split",
          axis: "col",
          ratio_bp: 500,
          first: { type: "leaf", pane_id: "p1" },
          second: { type: "leaf", pane_id: "p2" },
        },
      })
    );

    render(<App />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    const divider = screen.getByRole("separator", { name: "Resize panes" });
    expect(divider).toHaveAttribute("aria-valuenow", "50");

    // Continuous pointer drag updates optimistic aria-valuenow immediately and debounces persistence
    fireEvent.pointerDown(divider, { button: 0, clientX: 596, clientY: 200 });
    fireEvent.pointerMove(window, { clientX: 700, clientY: 200 });
    fireEvent.pointerMove(window, { clientX: 740, clientY: 200 });
    expect(api.setWorkspaceLayoutTree).not.toHaveBeenCalled();

    vi.advanceTimersByTime(149);
    expect(api.setWorkspaceLayoutTree).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledTimes(1);

    fireEvent.pointerUp(window, { clientX: 740, clientY: 200 });

    // Enter resets divider immediately
    vi.mocked(api.setWorkspaceLayoutTree).mockClear();
    fireEvent.keyDown(divider, { key: "Enter" });
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledTimes(1);
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
      "ws-1",
      "split70_30",
      {
        type: "split",
        axis: "col",
        ratio_bp: 700,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      null
    );
  });

  it("auto-places newly created Panes with insertPaneAuto and exits Focus only when created is true", async () => {
    const user = userEvent.setup();
    const p1 = makePane("p1", "Files");
    const p2 = makePane("p2", "System");
    const initialTree = {
      type: "split" as const,
      axis: "col" as const,
      ratio_bp: 650,
      first: { type: "leaf" as const, pane_id: "p1" },
      second: { type: "leaf" as const, pane_id: "p2" },
    };

    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(
      makeSnapshot({
        layout: "split50_50",
        layout_tree: initialTree,
        panes: [p1, p2],
      })
    );

    render(<App />);
    const canvas = await screen.findByLabelText("Cockpit canvas");
    vi.spyOn(canvas, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 1200,
      bottom: 800,
      width: 1200,
      height: 800,
      toJSON: () => ({}),
    });

    // Enter Focus mode
    const layoutBtn = await screen.findByRole("button", { name: "Layout: 50/50 Split" });
    await user.click(layoutBtn);
    await user.click(screen.getByRole("menuitem", { name: "Focus" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Layout: Focus" })).toBeInTheDocument()
    );

    // Focusing an existing Pane (created: false) keeps Focus active
    vi.mocked(api.openPane).mockResolvedValueOnce({
      created: false,
      pane_id: "p2",
      snapshot: makeSnapshot({
        layout: "focus",
        layout_tree: initialTree,
        focused_pane_id: "p2",
        panes: [p1, p2],
      }),
    });
    vi.mocked(api.setWorkspaceLayoutTree).mockClear();
    await user.click(screen.getByRole("button", { name: "New Pane" }));
    await user.click(screen.getByRole("menuitem", { name: "System & Containers" }));
    await waitFor(() => expect(api.openPane).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("button", { name: "Layout: Focus" })).toBeInTheDocument();
    expect(api.setWorkspaceLayoutTree).not.toHaveBeenCalled();

    // Creating a new Pane (created: true) exits Focus -> split50_50, preserves 650 ratio, inserts p3
    const p3 = makePane("p3", "Webpage", { type: "webpage", url: "http://localhost:5173" });
    vi.mocked(api.openPane).mockResolvedValueOnce({
      created: true,
      pane_id: "p3",
      snapshot: makeSnapshot({
        layout: "focus",
        layout_tree: initialTree,
        focused_pane_id: "p3",
        panes: [p1, p2, p3],
      }),
    });

    await user.click(screen.getByRole("button", { name: "New Pane" }));
    await user.click(screen.getByRole("menuitem", { name: "Webpage" }));

    await waitFor(() =>
      expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
        "ws-1",
        "split50_50",
        {
          type: "split",
          axis: "col",
          ratio_bp: 650,
          first: {
            type: "split",
            axis: "row",
            ratio_bp: 500,
            first: { type: "leaf", pane_id: "p1" },
            second: { type: "leaf", pane_id: "p3" },
          },
          second: { type: "leaf", pane_id: "p2" },
        },
        ["p1", "p3", "p2"]
      )
    );
    expect(screen.getByRole("button", { name: "Layout: 50/50 Split" })).toBeInTheDocument();
  });

  it("commits drag-and-drop Pane moves immediately via setWorkspaceLayoutTree with visual paneOrder", async () => {
    const p1 = makePane("p1", "Files");
    const p2 = makePane("p2", "System");
    const p3 = makePane("p3", "Files 2");
    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(
      makeSnapshot({
        layout: "split50_50",
        panes: [p1, p2, p3],
        layout_tree: {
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
        },
      })
    );

    render(<App />);
    const p3Handle = await screen.findByRole("button", { name: "Reorder Files 2" });

    fireEvent.pointerDown(p3Handle, { button: 0, clientX: 700, clientY: 500 });
    fireEvent.pointerMove(window, { clientX: 600, clientY: 790 });
    fireEvent.pointerUp(window, { clientX: 600, clientY: 790 });

    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledTimes(1);
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledWith(
      "ws-1",
      "split50_50",
      {
        type: "split",
        axis: "row",
        ratio_bp: 667,
        first: {
          type: "split",
          axis: "col",
          ratio_bp: 500,
          first: { type: "leaf", pane_id: "p1" },
          second: { type: "leaf", pane_id: "p2" },
        },
        second: { type: "leaf", pane_id: "p3" },
      },
      ["p1", "p2", "p3"]
    );
  });

  it("ignores stale setWorkspaceLayoutTree responses after switchWorkspace and suppresses missing-command errors", async () => {
    const user = userEvent.setup();
    const ws1: DesktopWorkspace = {
      id: "ws-1",
      name: "Workspace One",
      root_dir: "/tmp/ws-1",
      git_branch: "main",
      layout: "split50_50",
      layout_tree: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      focused_pane_id: "p1",
      panes: [makePane("p1", "Files"), makePane("p2", "System")],
    };
    const ws2: DesktopWorkspace = {
      id: "ws-2",
      name: "Workspace Two",
      root_dir: "/tmp/ws-2",
      git_branch: "main",
      layout: "split70_30",
      focused_pane_id: "p3",
      panes: [makePane("p3", "Files 3")],
    };

    const initialSnap: BootstrapSnapshot = {
      workspaces: [ws1, ws2],
      active_workspace_id: "ws-1",
      available_shells: [],
      suggested_folders: [],
      integrations: [],
    };
    const ws2ActiveSnap: BootstrapSnapshot = {
      workspaces: [ws1, ws2],
      active_workspace_id: "ws-2",
      available_shells: [],
      suggested_folders: [],
      integrations: [],
    };

    let resolveSlowPersist: ((snap: BootstrapSnapshot) => void) | undefined;
    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(initialSnap);
    vi.mocked(api.setWorkspaceLayoutTree).mockImplementationOnce(
      () =>
        new Promise<BootstrapSnapshot>((resolve) => {
          resolveSlowPersist = resolve;
        })
    );
    vi.mocked(api.switchWorkspace).mockResolvedValueOnce(ws2ActiveSnap);

    render(<App />);
    const divider = await screen.findByRole("separator", { name: "Resize panes" });

    // Start dragging divider on ws-1 (schedules 150ms debounced persist)
    fireEvent.pointerDown(divider, { button: 0, clientX: 596, clientY: 200 });
    fireEvent.pointerMove(window, { clientX: 700, clientY: 200 });

    // Switch to ws-2 within 150ms (flushes ws-1 persist in-flight, then switches to ws-2)
    await user.click(screen.getByRole("button", { name: "Switch workspace: Workspace One" }));
    await user.click(screen.getByRole("menuitem", { name: "Workspace Two" }));

    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Switch workspace: Workspace Two" })
      ).toBeInTheDocument()
    );
    expect(api.setWorkspaceLayoutTree).toHaveBeenCalledTimes(1);

    // Slow ws-1 persist resolves AFTER switchWorkspace("ws-2") with active_workspace_id: "ws-1"
    await act(async () => {
      resolveSlowPersist?.(initialSnap);
      await Promise.resolve();
    });

    // Must remain on Workspace Two, never reverted to Workspace One
    expect(
      screen.getByRole("button", { name: "Switch workspace: Workspace Two" })
    ).toBeInTheDocument();

    // Real IPC errors surface an error banner
    vi.mocked(api.setWorkspaceLayoutTree).mockRejectedValueOnce(new Error("Disk full"));
    await user.click(screen.getByRole("button", { name: /Layout:/i }));
    await user.click(screen.getByRole("menuitem", { name: "Rows" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Disk full");
  });

  it("cancels a pending debounced divider persist when closing a Pane within 150ms", async () => {
    vi.useFakeTimers();
    const p1 = makePane("p1", "Files", { type: "files" });
    const p2 = makePane("p2", "System", { type: "system" });
    const initialTree = {
      type: "split" as const,
      axis: "col" as const,
      ratio_bp: 500,
      first: { type: "leaf" as const, pane_id: "p1" },
      second: { type: "leaf" as const, pane_id: "p2" },
    };

    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(
      makeSnapshot({
        layout: "split50_50",
        panes: [p1, p2],
        layout_tree: initialTree,
      })
    );
    vi.mocked(api.closePane).mockResolvedValueOnce(
      makeSnapshot({
        layout: "split50_50",
        panes: [p1],
        focused_pane_id: "p1",
        layout_tree: { type: "leaf", pane_id: "p1" },
      })
    );

    render(<App />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    const divider = screen.getByRole("separator", { name: "Resize panes" });
    // Start a debounced divider resize (schedules 150ms persist timer)
    fireEvent.pointerDown(divider, { button: 0, clientX: 596, clientY: 200 });
    fireEvent.pointerMove(window, { clientX: 720, clientY: 200 });
    expect(api.setWorkspaceLayoutTree).not.toHaveBeenCalled();

    // Close p2 within 150ms before the debounce timer fires
    const systemPane = screen.getByRole("region", { name: "System" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(50);
      fireEvent.click(within(systemPane).getByRole("button", { name: "Close System" }));
      await Promise.resolve();
    });

    expect(api.closePane).toHaveBeenCalledWith("ws-1", "p2");

    // Advance well past 150ms and release pointer; stale divider persist must never fire
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    fireEvent.pointerUp(window, { clientX: 720, clientY: 200 });

    expect(api.setWorkspaceLayoutTree).not.toHaveBeenCalled();
    expect(screen.getByRole("region", { name: "Files" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "System" })).not.toBeInTheDocument();
  });

  it("preserves concurrently opened Panes when two openPane calls overlap before resolving", async () => {
    const user = userEvent.setup();
    const p1 = makePane("p1", "Files", { type: "files" });
    const p2 = makePane("p2", "System", { type: "system" });
    const p3 = makePane("p3", "Webpage", { type: "webpage", url: "http://localhost:5173" });

    vi.mocked(api.getBootstrapState).mockResolvedValueOnce(
      makeSnapshot({
        layout: "split50_50",
        panes: [p1],
        layout_tree: { type: "leaf", pane_id: "p1" },
      })
    );

    let resolveFirst!: (res: Awaited<ReturnType<typeof api.openPane>>) => void;
    let resolveSecond!: (res: Awaited<ReturnType<typeof api.openPane>>) => void;
    vi.mocked(api.openPane)
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveFirst = resolve;
          })
      )
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveSecond = resolve;
          })
      );

    render(<App />);
    const canvas = await screen.findByLabelText("Cockpit canvas");
    vi.spyOn(canvas, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 1200,
      bottom: 800,
      width: 1200,
      height: 800,
      toJSON: () => ({}),
    });

    // Trigger two openPane actions before either resolves
    await screen.findByRole("button", { name: "Layout: 50/50 Split" });
    await user.click(screen.getByRole("button", { name: "New Pane" }));
    await user.click(screen.getByRole("menuitem", { name: "System & Containers" }));
    await user.click(screen.getByRole("button", { name: "New Pane" }));
    await user.click(screen.getByRole("menuitem", { name: "Webpage" }));

    expect(api.openPane).toHaveBeenCalledTimes(2);

    await act(async () => {
      resolveFirst({
        created: true,
        pane_id: "p2",
        snapshot: makeSnapshot({
          layout: "split50_50",
          panes: [p1, p2],
          focused_pane_id: "p2",
        }),
      });
      await Promise.resolve();
    });

    await act(async () => {
      resolveSecond({
        created: true,
        pane_id: "p3",
        snapshot: makeSnapshot({
          layout: "split50_50",
          panes: [p1, p2, p3],
          focused_pane_id: "p3",
        }),
      });
      await Promise.resolve();
    });

    await waitFor(() => expect(api.setWorkspaceLayoutTree).toHaveBeenCalledTimes(2));

    expect(api.setWorkspaceLayoutTree).toHaveBeenLastCalledWith(
      "ws-1",
      "split50_50",
      {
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
      },
      ["p1", "p2", "p3"]
    );
  });
});
