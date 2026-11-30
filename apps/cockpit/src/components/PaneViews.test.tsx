import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  FileExplorerView,
  SystemView,
  TextEditorView,
  WebpageView,
} from "./PaneViews";
import { api, type TelemetrySnapshot } from "../types";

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
      getWebProxyOrigin: vi.fn().mockResolvedValue(null),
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
        { pid: 42, name: "cargo", cpu_percent: 55.2, memory_bytes: 512 * 1024 * 1024 },
      ],
    };

    vi.mocked(api.stopContainer).mockImplementationOnce(
      () => new Promise<TelemetrySnapshot>((res) => { resolveStop = res; })
    );

    render(<SystemView telemetry={telemetry} onTelemetryUpdate={vi.fn()} />);
    expect(screen.getByText("High")).toBeInTheDocument();
    expect(screen.getByText("PID")).toBeInTheDocument();
    expect(screen.getByText("Process")).toBeInTheDocument();

    const stopBtn = screen.getByRole("button", { name: "Stop api-db" });
    await user.click(stopBtn);
    expect(screen.getByRole("button", { name: /Stopping api-db/i })).toBeDisabled();
    resolveStop?.(telemetry);
  });

  it("WebpageView provides accessible URL controls and blocks unsafe schemes", async () => {
    const user = userEvent.setup();
    render(<WebpageView initialUrl="http://localhost:5173" />);

    expect(screen.getByRole("button", { name: "Reload page" })).toBeInTheDocument();
    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.clear(urlInput);
    await user.type(urlInput, "javascript:alert(1){Enter}");

    expect(screen.getByRole("alert")).toHaveTextContent(/Only http:\/\/ or https:\/\/ URLs/i);
  });

  it("WebpageView routes through desktop proxy when available, normalizes domains, and supports external browser", async () => {
    const user = userEvent.setup();
    const onNavigate = vi.fn();
    vi.mocked(api.getWebProxyOrigin).mockResolvedValueOnce("http://127.0.0.1:43210");

    render(<WebpageView initialUrl="http://localhost:5173" onNavigate={onNavigate} />);

    const frame = await screen.findByTitle("Webpage Preview");
    await waitFor(() => {
      expect(frame.getAttribute("src")).toMatch(/^http:\/\/127\.0\.0\.1:43210\/__p\//);
    });

    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.clear(urlInput);
    await user.type(urlInput, "github.com{Enter}");

    expect(onNavigate).toHaveBeenCalledWith("https://github.com");
    expect(frame.getAttribute("src")).toMatch(/^http:\/\/127\.0\.0\.1:43210\/__p\//);

    await user.click(screen.getByRole("button", { name: "Open in external browser" }));
    expect(api.openExternalUrl).toHaveBeenCalledWith("https://github.com");
  });
});
