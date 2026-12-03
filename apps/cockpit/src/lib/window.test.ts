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

  it("delegates window operations, propagates resize/focus state, and cleans up late-resolving listeners when in Tauri", async () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    let resolveResize!: (fn: () => void) => void;
    const unlistenResize = vi.fn();
    const unlistenFocus = vi.fn();
    let focusHandler!: (ev: { payload: boolean }) => void;
    let immediateResizeHandler!: () => void;

    const fakeWin = {
      minimize: vi.fn().mockResolvedValue(undefined),
      toggleMaximize: vi.fn().mockResolvedValue(undefined),
      close: vi.fn().mockResolvedValue(undefined),
      isMaximized: vi.fn().mockResolvedValue(true),
      startDragging: vi.fn().mockResolvedValue(undefined),
      startResizeDragging: vi.fn().mockResolvedValue(undefined),
      onResized: vi.fn().mockImplementation((cb) => {
        immediateResizeHandler = cb;
        return new Promise<() => void>((resolve) => {
          resolveResize = resolve;
        });
      }),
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

    immediateResizeHandler();
    await Promise.resolve();
    await Promise.resolve();
    expect(onMaximizedChange).toHaveBeenCalledWith(true);

    // Unsubscribe before onResized resolves; resolving afterwards must still clean up.
    unsubscribe();
    resolveResize(unlistenResize);
    await Promise.resolve();
    await Promise.resolve();

    expect(unlistenFocus).toHaveBeenCalledTimes(1);
    expect(unlistenResize).toHaveBeenCalledTimes(1);
  });
});
