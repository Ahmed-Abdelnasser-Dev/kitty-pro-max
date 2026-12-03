import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BootstrapSnapshot, TelemetrySnapshot } from "./types";
import type { WindowStateHandlers } from "./lib/window";

const {
  getCapturedHandlers,
  resetCapturedHandlers,
  mockAppWindow,
  emptyBootstrap,
  defaultTelemetry,
} = vi.hoisted(() => {
  let handlers: WindowStateHandlers | null = null;
  const unsubscribe = vi.fn();

  const bootstrap: BootstrapSnapshot = {
    workspaces: [],
    active_workspace_id: null,
    available_shells: [],
    suggested_folders: [],
    integrations: [],
  };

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

  const windowMock = {
    minimize: vi.fn().mockResolvedValue(undefined),
    toggleMaximize: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
    isMaximized: vi.fn().mockResolvedValue(false),
    startDragging: vi.fn().mockResolvedValue(undefined),
    startResizeDragging: vi.fn().mockResolvedValue(undefined),
    subscribeWindowState: vi.fn((nextHandlers: WindowStateHandlers) => {
      handlers = nextHandlers;
      return unsubscribe;
    }),
  };

  return {
    getCapturedHandlers: () => handlers,
    resetCapturedHandlers: () => {
      handlers = null;
    },
    mockAppWindow: windowMock,
    emptyBootstrap: bootstrap,
    defaultTelemetry: telemetry,
  };
});

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("./lib/window", () => ({
  appWindow: mockAppWindow,
}));

vi.mock("./types", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./types")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      getBootstrapState: vi.fn().mockResolvedValue(emptyBootstrap),
      getTelemetry: vi.fn().mockResolvedValue(defaultTelemetry),
    },
  };
});

import { App } from "./App";

describe("App window bar integration", () => {
  beforeEach(() => {
    resetCapturedHandlers();
    vi.clearAllMocks();
    mockAppWindow.isMaximized.mockResolvedValue(false);
  });

  it("renders WindowBar above TopBar with unmaximized outer border and routes window controls", async () => {
    const user = userEvent.setup();
    const { container } = render(<App />);

    const windowBar = await screen.findByRole("region", { name: "Window bar" });
    const header = screen.getByRole("banner");
    expect(
      Boolean(windowBar.compareDocumentPosition(header) & Node.DOCUMENT_POSITION_FOLLOWING)
    ).toBe(true);

    const shell = container.firstElementChild as HTMLElement;
    expect(shell.className).toContain("border");
    expect(shell.className).not.toContain("border-0");

    await user.click(screen.getByRole("button", { name: "Close window" }));
    await user.click(screen.getByRole("button", { name: "Minimize window" }));
    await user.click(screen.getByRole("button", { name: "Maximize window" }));

    expect(mockAppWindow.close).toHaveBeenCalledTimes(1);
    expect(mockAppWindow.minimize).toHaveBeenCalledTimes(1);
    expect(mockAppWindow.toggleMaximize).toHaveBeenCalledTimes(1);
  });

  it("collapses outer border, switches to Restore window, and hides resize handles when maximized", async () => {
    const { container } = render(<App />);

    await waitFor(() => {
      expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(8);
    });
    const handlers = getCapturedHandlers();
    expect(handlers).not.toBeNull();

    act(() => {
      handlers?.onMaximizedChange(true);
    });

    const shell = container.firstElementChild as HTMLElement;
    expect(shell.className).toContain("border-0");
    expect(screen.getByRole("button", { name: "Restore window" })).toBeInTheDocument();
    expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(0);
  });

  it("deactivates resize handles while CommandPalette modal is open", async () => {
    const { container } = render(<App />);

    await waitFor(() => {
      expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(8);
    });

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await waitFor(() => {
      expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(0);
    });

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(8);
    });
  });
});
