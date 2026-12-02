import { StrictMode } from "react";
import { render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TerminalPane } from "./TerminalPane";
import { CockpitCanvas, type CockpitCanvasProps } from "./CockpitCanvas";
import { api, type DesktopPane, type DesktopWorkspace } from "../types";

const terminalInstances: Array<{
  writes: string[];
  disposed: boolean;
}> = [];

vi.mock("@xterm/xterm", () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    options: Record<string, unknown> = {};
    private instance: { writes: string[]; disposed: boolean };

    constructor() {
      this.instance = { writes: [], disposed: false };
      terminalInstances.push(this.instance);
    }

    loadAddon() {}
    open() {}
    focus() {}
    onData() {
      return { dispose: vi.fn() };
    }
    write(data: Uint8Array | string) {
      if (this.instance.disposed) return;
      const text =
        typeof data === "string" ? data : new TextDecoder().decode(data);
      this.instance.writes.push(text);
    }
    writeln(line: string) {
      this.write(`${line}\n`);
    }
    dispose() {
      this.instance.disposed = true;
    }
  }
  return { Terminal: MockTerminal };
});

const fitSpy = vi.fn();

vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {
      fitSpy();
    }
  },
}));

const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, cb: (event: { payload: unknown }) => void) => {
    await Promise.resolve();
    let set = listeners.get(eventName);
    if (!set) {
      set = new Set();
      listeners.set(eventName, set);
    }
    set.add(cb);
    return () => {
      set?.delete(cb);
    };
  }),
}));

vi.mock("../types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      ensurePtyStarted: vi.fn(),
      ptyWrite: vi.fn().mockResolvedValue(undefined),
      ptyResize: vi.fn().mockResolvedValue(undefined),
    },
  };
});

function emitEvent(eventName: string, payload: unknown) {
  for (const cb of listeners.get(eventName) ?? []) {
    cb({ payload });
  }
}

describe("TerminalPane startup and remount behavior", () => {
  beforeEach(() => {
    terminalInstances.length = 0;
    listeners.clear();
    vi.clearAllMocks();
    globalThis.ResizeObserver = class {
      observe() {}
      disconnect() {}
      unobserve() {}
    } as unknown as typeof ResizeObserver;
  });

  it("delivers initial PTY output to the active terminal even under StrictMode double-mount", async () => {
    let spawned = false;
    vi.mocked(api.ensurePtyStarted).mockImplementation(async (paneId) => {
      if (!spawned) {
        spawned = true;
        emitEvent("pty-output", {
          pane_id: paneId,
          data_b64: btoa("Claude Code ready\r\n"),
        });
        return { started: true, backlog_b64: "" };
      }
      return { started: false, backlog_b64: btoa("Claude Code ready\r\n") };
    });

    render(
      <StrictMode>
        <TerminalPane paneId="pane-agent-1" focused={true} theme="dark" />
      </StrictMode>
    );

    await waitFor(() => {
      const active = terminalInstances.find((t) => !t.disposed);
      expect(active).toBeDefined();
      expect(active!.writes.join("")).toContain("Claude Code ready");
    });

    // Disposed StrictMode mount must not leak listeners or call ensurePtyStarted
    expect(listeners.get("pty-output")?.size ?? 0).toBe(1);
    expect(api.ensurePtyStarted).toHaveBeenCalledTimes(1);
  });

  it("replays backlog output when remounting an already-running PTY pane", async () => {
    vi.mocked(api.ensurePtyStarted).mockResolvedValueOnce({
      started: false,
      backlog_b64: btoa("Previously printed agent banner\r\n"),
    });

    render(<TerminalPane paneId="pane-agent-2" focused={true} theme="dark" />);

    await waitFor(() => {
      const active = terminalInstances.find((t) => !t.disposed);
      expect(active).toBeDefined();
      expect(active!.writes.join("")).toContain("Previously printed agent banner");
    });
  });

  it("does not remount the first pane when opening a second pane in CockpitCanvas", async () => {
    vi.mocked(api.ensurePtyStarted).mockResolvedValue({ started: true, backlog_b64: "" });

    const p1: DesktopPane = {
      id: "pane-1",
      title: "Main Shell",
      kind: { type: "terminal", shell_id: null },
      cwd: "/tmp/ws",
      running: false,
      needs_attention: false,
    };
    const p2: DesktopPane = {
      id: "pane-2",
      title: "Claude",
      kind: { type: "agent", agent: "claude" },
      cwd: "/tmp/ws",
      running: false,
      needs_attention: false,
    };

    const makeProps = (panes: DesktopPane[]): CockpitCanvasProps => {
      const ws: DesktopWorkspace = {
        id: "ws-1",
        name: "ws",
        root_dir: "/tmp/ws",
        git_branch: "main",
        layout: "split70_30",
        focused_pane_id: panes[panes.length - 1]?.id ?? null,
        panes,
      };
      return {
        workspace: ws,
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
      };
    };

    const { rerender } = render(<CockpitCanvas {...makeProps([p1])} />);
    await waitFor(() => expect(api.ensurePtyStarted).toHaveBeenCalledWith("pane-1", 80, 24));

    rerender(<CockpitCanvas {...makeProps([p1, p2])} />);
    await waitFor(() => expect(api.ensurePtyStarted).toHaveBeenCalledWith("pane-2", 80, 24));

    const p1Calls = vi.mocked(api.ensurePtyStarted).mock.calls.filter((c) => c[0] === "pane-1");
    expect(p1Calls).toHaveLength(1);
  });

  it("coalesces ResizeObserver fit() on rAF and debounces trailing ptyResize calls (~80ms)", async () => {
    vi.useFakeTimers();
    const rafCallbacks: FrameRequestCallback[] = [];
    let nextRafId = 1;
    const rafSpy = vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => {
      rafCallbacks.push(cb);
      return nextRafId++;
    });
    const cancelRafSpy = vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});

    const originalRO = globalThis.ResizeObserver;
    let resizeCb: ResizeObserverCallback | null = null;
    class MockResizeObserver {
      constructor(cb: ResizeObserverCallback) {
        resizeCb = cb;
      }
      observe() {}
      disconnect() {}
      unobserve() {}
    }
    globalThis.ResizeObserver = MockResizeObserver as unknown as typeof ResizeObserver;
    const triggerResize = () => {
      (resizeCb as ResizeObserverCallback | null)?.([] as ResizeObserverEntry[], {} as ResizeObserver);
    };

    try {
      vi.mocked(api.ensurePtyStarted).mockResolvedValueOnce({
        started: true,
        backlog_b64: "",
      });

      const { unmount } = render(<TerminalPane paneId="pane-resize" focused={true} theme="dark" />);
      for (let i = 0; i < 10; i += 1) {
        await Promise.resolve();
      }
      expect(api.ensurePtyStarted).toHaveBeenCalledWith("pane-resize", 80, 24);

      fitSpy.mockClear();
      vi.mocked(api.ptyResize).mockClear();

      // Burst of 4 synchronous ResizeObserver callbacks coalesces into 1 rAF fit()
      triggerResize();
      triggerResize();
      triggerResize();
      triggerResize();

      expect(fitSpy).not.toHaveBeenCalled();
      expect(rafSpy).toHaveBeenCalledTimes(1);

      const cb = rafCallbacks.shift();
      cb?.(16);
      expect(fitSpy).toHaveBeenCalledTimes(1);
      // Trailing debounce: ptyResize has not fired yet before 80ms
      expect(api.ptyResize).not.toHaveBeenCalled();

      vi.advanceTimersByTime(79);
      expect(api.ptyResize).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(api.ptyResize).toHaveBeenCalledTimes(1);
      expect(api.ptyResize).toHaveBeenCalledWith("pane-resize", 80, 24);

      // Schedule another resize and unmount before rAF/timer fires -> must cancel cleanly
      vi.mocked(api.ptyResize).mockClear();
      triggerResize();
      unmount();
      expect(cancelRafSpy).toHaveBeenCalled();
      vi.advanceTimersByTime(200);
      expect(api.ptyResize).not.toHaveBeenCalled();
    } finally {
      globalThis.ResizeObserver = originalRO;
      rafSpy.mockRestore();
      cancelRafSpy.mockRestore();
      vi.useRealTimers();
    }
  });
});
