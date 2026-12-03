import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  FileExplorerView,
  SystemView,
  TextEditorView,
  WebpageView,
} from "./PaneViews";
import { api, type BrowserNavPayload, type TelemetrySnapshot } from "../types";

vi.mock("../types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listDirEntries: vi.fn(),
      readTextFile: vi.fn(),
      writeTextFile: vi.fn(),
      startContainer: vi.fn(),
      stopContainer: vi.fn(),
      browserGetState: vi.fn().mockResolvedValue({ panes: {}, history_by_workspace: {} }),
      browserSavePaneState: vi.fn().mockResolvedValue(undefined),
      browserRecordHistory: vi.fn().mockResolvedValue([]),
      browserShow: vi.fn().mockResolvedValue(undefined),
      browserSetBounds: vi.fn().mockResolvedValue(undefined),
      browserHide: vi.fn().mockResolvedValue(undefined),
      browserHidePane: vi.fn().mockResolvedValue(undefined),
      browserNavigate: vi.fn().mockResolvedValue(undefined),
      browserReload: vi.fn().mockResolvedValue(undefined),
      browserStop: vi.fn().mockResolvedValue(undefined),
      browserGoBack: vi.fn().mockResolvedValue(undefined),
      browserGoForward: vi.fn().mockResolvedValue(undefined),
      browserSetZoom: vi.fn().mockResolvedValue(undefined),
      browserToggleDevtools: vi.fn().mockResolvedValue(true),
      browserFind: vi.fn().mockResolvedValue(undefined),
      browserClearFind: vi.fn().mockResolvedValue(undefined),
      browserProbeLocal: vi.fn().mockResolvedValue(false),
      browserCloseTab: vi.fn().mockResolvedValue(undefined),
      onBrowserNavigated: vi.fn().mockResolvedValue(() => {}),
      onBrowserTabMeta: vi.fn().mockResolvedValue(() => {}),
      onBrowserLoadError: vi.fn().mockResolvedValue(() => {}),
      onBrowserNewTabRequested: vi.fn().mockResolvedValue(() => {}),
      onBrowserFindResult: vi.fn().mockResolvedValue(() => {}),
      openExternalUrl: vi.fn().mockResolvedValue(undefined),
    },
  };
});

describe("PaneViews", () => {
  afterEach(() => {
    cleanup();
  });

  it("FileExplorerView disables Parent folder at / and renders empty folder state", async () => {
    vi.mocked(api.listDirEntries).mockResolvedValueOnce([]);
    render(<FileExplorerView rootDir="/" onOpenFile={vi.fn()} />);

    expect(screen.getByRole("button", { name: "Parent folder" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Refresh folder" })).toBeInTheDocument();
    expect(await screen.findByText("Empty folder")).toBeInTheDocument();
  });

  it("FileExplorerView disables Parent folder at a Windows drive root and UNC share root", async () => {
    vi.mocked(api.listDirEntries).mockResolvedValue([]);
    const { unmount } = render(<FileExplorerView rootDir={"C:\\"} onOpenFile={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Parent folder" })).toBeDisabled();
    unmount();

    render(<FileExplorerView rootDir={"\\\\srv\\share"} onOpenFile={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Parent folder" })).toBeDisabled();
  });

  it("FileExplorerView goes up from a Windows path to the drive root", async () => {
    const user = userEvent.setup();
    vi.mocked(api.listDirEntries).mockResolvedValue([]);
    render(<FileExplorerView rootDir={"C:\\Users"} onOpenFile={vi.fn()} />);

    await user.click(screen.getByRole("button", { name: "Parent folder" }));
    expect(api.listDirEntries).toHaveBeenLastCalledWith("C:\\");
    expect(screen.getByRole("button", { name: "Parent folder" })).toBeDisabled();
  });

  it("TextEditorView exposes aria-label, tracks dirty edits, and resets dirty on Save", async () => {
    const user = userEvent.setup();
    const onDirtyChange = vi.fn();
    vi.mocked(api.readTextFile).mockResolvedValueOnce("initial");
    vi.mocked(api.writeTextFile).mockResolvedValueOnce(undefined);

    render(<TextEditorView filePath="/tmp/note.md" onDirtyChange={onDirtyChange} />);
    const editor = await screen.findByRole("textbox", { name: "File editor" });
    expect(editor).toHaveValue("initial");

    await user.type(editor, " edited");
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onDirtyChange).toHaveBeenLastCalledWith(false));
    expect(screen.getByText("Changes saved")).toBeInTheDocument();
  });

  it("SystemView shows status levels, process column headers, and accessible container busy label", async () => {
    const user = userEvent.setup();
    let resolveStop: ((val: TelemetrySnapshot) => void) | undefined;
    const telemetry: TelemetrySnapshot = {
      cpu_percent: 88,
      ram_used_bytes: 16 * 1024 * 1024 * 1024,
      ram_total_bytes: 32 * 1024 * 1024 * 1024,
      gpu: { status: "unavailable" },
      net_rx_bytes_per_sec: 0,
      net_tx_bytes_per_sec: 0,
      docker: {
        status: "running",
        running_count: 1,
        total_count: 1,
        containers: [
          {
            id: "c1",
            name: "api-db",
            image: "postgres:16",
            status: "Up 1 hour",
            state: "running",
          },
        ],
      },
      top_processes: [
        { pid: 42, name: "cargo", cpu_percent: 55.2, rss_bytes: 512 * 1024 * 1024 },
      ],
    };

    vi.mocked(api.stopContainer).mockImplementationOnce(
      () => new Promise<TelemetrySnapshot>((res) => { resolveStop = res; })
    );

    render(<SystemView telemetry={telemetry} onTelemetryUpdate={vi.fn()} />);
    expect(screen.getByText("High")).toBeInTheDocument();
    expect(screen.getByText("PID")).toBeInTheDocument();
    expect(screen.getByText("Process")).toBeInTheDocument();
    expect(screen.getByText("512 MB")).toBeInTheDocument();

    const stopBtn = screen.getByRole("button", { name: "Stop api-db" });
    await user.click(stopBtn);
    expect(screen.getByRole("button", { name: /Stopping api-db/i })).toBeDisabled();
    resolveStop?.(telemetry);
  });

  it("SystemView shows a sampling placeholder instead of 0% when CPU usage is not sampled yet", () => {
    const telemetry: TelemetrySnapshot = {
      cpu_percent: null,
      ram_used_bytes: 0,
      ram_total_bytes: 0,
      gpu: { status: "unavailable" },
      net_rx_bytes_per_sec: 0,
      net_tx_bytes_per_sec: 0,
      docker: { status: "off" },
      top_processes: [],
    };

    render(<SystemView telemetry={telemetry} onTelemetryUpdate={vi.fn()} />);
    expect(screen.getByText("Sampling")).toBeInTheDocument();
    expect(screen.getByText("--%")).toBeInTheDocument();
  });

  it("SystemView renders GPU metrics from the Rust wire format, including unknown values", () => {
    const base: TelemetrySnapshot = {
      cpu_percent: 10,
      ram_used_bytes: 0,
      ram_total_bytes: 0,
      gpu: {
        status: "available",
        name: "RTX",
        util_percent: 42,
        vram_used_mb: 2048,
        vram_total_mb: 8192,
        temp_c: null,
        power_watts: null,
      },
      net_rx_bytes_per_sec: 0,
      net_tx_bytes_per_sec: 0,
      docker: { status: "off" },
      top_processes: [],
    };

    const { unmount } = render(<SystemView telemetry={base} onTelemetryUpdate={vi.fn()} />);
    expect(screen.getByText("42%")).toBeInTheDocument();
    expect(screen.getByText(/2\.0 \/ 8\.0 GB/)).toBeInTheDocument();
    unmount();

    render(
      <SystemView
        telemetry={{
          ...base,
          gpu: {
            status: "available",
            name: "Intel",
            util_percent: null,
            vram_used_mb: null,
            vram_total_mb: null,
            temp_c: null,
            power_watts: null,
          },
        }}
        onTelemetryUpdate={vi.fn()}
      />
    );
    expect(screen.getByText("--%")).toBeInTheDocument();
    expect(screen.getByText(/-- \/ -- GB/)).toBeInTheDocument();
  });

  describe("WebpageView (native browser webview)", () => {
    const rect = { x: 40, y: 80, left: 40, top: 80, width: 600, height: 400, right: 640, bottom: 480 };

    beforeEach(() => {
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
        ...rect,
        toJSON: () => rect,
      } as DOMRect);
    });

    afterEach(() => {
      vi.mocked(HTMLElement.prototype.getBoundingClientRect).mockRestore();
      vi.clearAllMocks();
    });

    it("shows the pane's native webview over its placeholder at the initial URL", async () => {
      render(<WebpageView paneId="pane-7" initialUrl="http://localhost:5173" />);

      await waitFor(() => {
        expect(api.browserShow).toHaveBeenCalledWith(
          "pane-7",
          expect.any(String),
          "http://localhost:5173",
          {
            x: 40,
            y: 80,
            width: 600,
            height: 400,
          }
        );
      });
    });

    it("hides the webview while a modal dialog or menu covers the Cockpit, and on unmount", async () => {
      const { unmount } = render(<WebpageView paneId="pane-7" initialUrl="http://localhost:5173" />);
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
      const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

      const dialog = document.createElement("div");
      dialog.setAttribute("aria-modal", "true");
      document.body.appendChild(dialog);
      await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-7", tabId));

      dialog.remove();
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(2));

      vi.mocked(api.browserHide).mockClear();
      unmount();
      await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-7", tabId));
    });

    it("hides the webview and renders a styled placeholder notice while layout is interacting", async () => {
      render(<WebpageView paneId="pane-7" initialUrl="http://localhost:5173" />);
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
      const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

      const canvas = document.createElement("div");
      canvas.setAttribute("data-layout-interacting", "true");
      document.body.appendChild(canvas);

      await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-7", tabId));
      const host = screen.getByTestId("browser-host");
      expect(host).toHaveTextContent("Adjusting layout...");
      expect(host).toHaveTextContent("http://localhost:5173");

      canvas.remove();
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(2));
      expect(screen.queryByText("Adjusting layout...")).not.toBeInTheDocument();
    });

    it("blocks unsafe schemes with an accessible alert", async () => {
      const user = userEvent.setup();
      render(<WebpageView paneId="pane-7" initialUrl="http://localhost:5173" />);

      const urlInput = screen.getByRole("textbox", { name: "Page URL" });
      await user.clear(urlInput);
      await user.type(urlInput, "javascript:alert(1){Enter}");

      expect(screen.getByRole("alert")).toHaveTextContent(/Only http:\/\/ or https:\/\/ URLs/i);
      expect(api.browserNavigate).not.toHaveBeenCalled();
    });

    it("navigates the webview to normalized URLs and drives back, forward, reload and external open", async () => {
      const user = userEvent.setup();
      const onNavigate = vi.fn();
      let emit: ((p: BrowserNavPayload) => void) | undefined;
      vi.mocked(api.onBrowserNavigated).mockImplementation(async (handler) => {
        emit = handler;
        return () => {};
      });
      render(
        <WebpageView paneId="pane-7" initialUrl="http://localhost:5173" onNavigate={onNavigate} />
      );
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
      const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

      const urlInput = screen.getByRole("textbox", { name: "Page URL" });
      await user.clear(urlInput);
      await user.type(urlInput, "github.com{Enter}");
      expect(api.browserNavigate).toHaveBeenCalledWith("pane-7", tabId, "https://github.com");
      expect(onNavigate).toHaveBeenCalledWith("https://github.com");

      act(() =>
        emit?.({
          pane_id: "pane-7",
          tab_id: tabId,
          url: "https://github.com",
          loading: false,
          can_go_back: true,
          can_go_forward: true,
          progress: 1,
        })
      );

      await user.click(screen.getByRole("button", { name: "Back" }));
      expect(api.browserGoBack).toHaveBeenCalledWith("pane-7", tabId);
      await user.click(screen.getByRole("button", { name: "Forward" }));
      expect(api.browserGoForward).toHaveBeenCalledWith("pane-7", tabId);
      await user.click(screen.getByRole("button", { name: "Reload page" }));
      expect(api.browserReload).toHaveBeenCalledWith("pane-7", tabId);

      await user.click(screen.getByRole("button", { name: "Open in external browser" }));
      expect(api.openExternalUrl).toHaveBeenCalledWith("https://github.com");
    });

    it("follows in-page navigation reported by its own webview only", async () => {
      let emit: ((p: BrowserNavPayload) => void) | undefined;
      vi.mocked(api.onBrowserNavigated).mockImplementation(async (handler) => {
        emit = handler;
        return () => {};
      });
      render(<WebpageView paneId="pane-7" initialUrl="http://localhost:5173" />);
      await waitFor(() => expect(emit).toBeDefined());
      await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
      const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

      act(() =>
        emit!({
          pane_id: "other",
          tab_id: tabId,
          url: "https://example.com/",
          loading: false,
          can_go_back: false,
          can_go_forward: false,
          progress: 1,
        })
      );
      expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue("http://localhost:5173");

      act(() =>
        emit!({
          pane_id: "pane-7",
          tab_id: tabId,
          url: "http://localhost:5173/about",
          loading: false,
          can_go_back: true,
          can_go_forward: false,
          progress: 1,
        })
      );
      expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue(
        "http://localhost:5173/about"
      );
    });
  });
});
