import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CockpitCanvas, type CockpitCanvasProps } from "./CockpitCanvas";
import {
  api,
  type BrowserTabMetaPayload,
  type DesktopPane,
  type DesktopWorkspace,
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
