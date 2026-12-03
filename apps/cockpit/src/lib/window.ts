import { getCurrentWindow } from "@tauri-apps/api/window";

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

export function isTauriRuntime(): boolean {
  try {
    return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  } catch {
    return false;
  }
}

async function runWindowCall<T>(fallback: T, fn: () => Promise<T>): Promise<T> {
  if (!isTauriRuntime()) {
    return fallback;
  }
  try {
    return await fn();
  } catch {
    return fallback;
  }
}

export function createAppWindowAdapter(): AppWindowAdapter {
  return {
    minimize: () => runWindowCall(undefined, () => getCurrentWindow().minimize()),
    toggleMaximize: () => runWindowCall(undefined, () => getCurrentWindow().toggleMaximize()),
    close: () => runWindowCall(undefined, () => getCurrentWindow().close()),
    isMaximized: () => runWindowCall(false, () => getCurrentWindow().isMaximized()),
    startDragging: () => runWindowCall(undefined, () => getCurrentWindow().startDragging()),
    startResizeDragging: (direction) =>
      runWindowCall(undefined, () => getCurrentWindow().startResizeDragging(direction)),
    subscribeWindowState: ({ onMaximizedChange, onFocusChange }) => {
      if (!isTauriRuntime()) {
        return () => {};
      }

      let active = true;
      const unlistenFns: Array<() => void> = [];
      let win: ReturnType<typeof getCurrentWindow>;
      try {
        win = getCurrentWindow();
      } catch {
        return () => {};
      }

      const register = (promise: Promise<() => void>) => {
        void promise
          .then((unlisten) => {
            if (!active) {
              unlisten();
              return;
            }
            unlistenFns.push(unlisten);
          })
          .catch(() => {});
      };

      register(
        win.onResized(() => {
          void win
            .isMaximized()
            .then((maximized) => {
              if (active) {
                onMaximizedChange(maximized);
              }
            })
            .catch(() => {});
        })
      );

      register(
        win.onFocusChanged(({ payload }) => {
          if (active) {
            onFocusChange(payload);
          }
        })
      );

      return () => {
        active = false;
        while (unlistenFns.length > 0) {
          const unlisten = unlistenFns.pop();
          unlisten?.();
        }
      };
    },
  };
}

export const appWindow: AppWindowAdapter = createAppWindowAdapter();
