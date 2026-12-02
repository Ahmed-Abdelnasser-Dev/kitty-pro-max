import { useEffect, useRef, useState } from "react";
import { RotateCcw } from "lucide-react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { listen } from "@tauri-apps/api/event";
import { api } from "../types";

interface PtyOutputEvent {
  pane_id: string;
  data_b64: string;
}

interface PtyExitEvent {
  pane_id: string;
  code: number | null;
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function base64ToBytes(b64: string): Uint8Array {
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function xtermTheme(theme: "dark" | "light") {
  if (theme === "light") {
    return {
      background: "#ffffff",
      foreground: "#09090b",
      cursor: "#09090b",
      cursorAccent: "#ffffff",
      selectionBackground: "rgba(37, 99, 235, 0.18)",
      black: "#18181b",
      red: "#dc2626",
      green: "#16a34a",
      yellow: "#ca8a04",
      blue: "#2563eb",
      magenta: "#9333ea",
      cyan: "#0891b2",
      white: "#e4e4e7",
      brightBlack: "#71717a",
      brightRed: "#ef4444",
      brightGreen: "#22c55e",
      brightYellow: "#eab308",
      brightBlue: "#3b82f6",
      brightMagenta: "#a855f7",
      brightCyan: "#06b6d4",
      brightWhite: "#fafafa",
    };
  }
  return {
    background: "#18181b",
    foreground: "#fafafa",
    cursor: "#ffffff",
    cursorAccent: "#18181b",
    selectionBackground: "rgba(59, 130, 246, 0.25)",
    black: "#27272a",
    red: "#ef4444",
    green: "#22c55e",
    yellow: "#f59e0b",
    blue: "#3b82f6",
    magenta: "#c084fc",
    cyan: "#22d3ee",
    white: "#e4e4e7",
    brightBlack: "#71717a",
    brightRed: "#f87171",
    brightGreen: "#4ade80",
    brightYellow: "#fbbf24",
    brightBlue: "#60a5fa",
    brightMagenta: "#d8b4fe",
    brightCyan: "#67e8f9",
    brightWhite: "#ffffff",
  };
}

export function TerminalPane({
  paneId,
  focused,
  theme,
}: {
  paneId: string;
  focused: boolean;
  theme: "dark" | "light";
}) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const focusedRef = useRef(focused);
  focusedRef.current = focused;
  const [exitedCode, setExitedCode] = useState<number | null>(null);
  const [ptyError, setPtyError] = useState<string | null>(null);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    setExitedCode(null);
    setPtyError(null);

    const term = new Terminal({
      cursorBlink: true,
      fontSize: 13,
      lineHeight: 1.42,
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace',
      theme: xtermTheme(theme),
      scrollback: 5000,
      allowProposedApi: false,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    try {
      fit.fit();
    } catch {
      // Initial container size may still be settling
    }

    termRef.current = term;
    fitRef.current = fit;

    const encoder = new TextEncoder();
    const dataSub = term.onData((text) => {
      const b64 = bytesToBase64(encoder.encode(text));
      void api.ptyWrite(paneId, b64).catch((err) => setPtyError(String(err)));
    });

    let unlistenOut: (() => void) | undefined;
    let unlistenExit: (() => void) | undefined;
    let disposed = false;
    let ptyReady = false;

    const readGridSize = () => ({
      cols: Math.max(20, term.cols || 80),
      rows: Math.max(5, term.rows || 24),
    });

    const setup = async () => {
      try {
        const outUnlisten = await listen<PtyOutputEvent>("pty-output", (event) => {
          if (!disposed && event.payload.pane_id === paneId) {
            term.write(base64ToBytes(event.payload.data_b64));
          }
        });
        if (disposed) {
          outUnlisten();
          return;
        }
        unlistenOut = outUnlisten;

        const exitUnlisten = await listen<PtyExitEvent>("pty-exit", (event) => {
          if (!disposed && event.payload.pane_id === paneId) {
            const code = event.payload.code ?? 0;
            setExitedCode(code);
            term.writeln(`\r\n\x1b[90m[Process exited with code ${code}]\x1b[0m`);
          }
        });
        if (disposed) {
          exitUnlisten();
          return;
        }
        unlistenExit = exitUnlisten;

        try {
          fit.fit();
        } catch {
          // Ignore transient fit errors
        }
        const initialSize = readGridSize();
        const result = await api.ensurePtyStarted(
          paneId,
          initialSize.cols,
          initialSize.rows
        );
        if (disposed) return;
        ptyReady = true;

        if (
          typeof result === "object" &&
          result !== null &&
          !result.started &&
          result.backlog_b64
        ) {
          term.write(base64ToBytes(result.backlog_b64));
        }

        try {
          fit.fit();
        } catch {
          // Ignore transient fit errors
        }
        const settledSize = readGridSize();
        if (
          settledSize.cols !== initialSize.cols ||
          settledSize.rows !== initialSize.rows
        ) {
          void api
            .ptyResize(paneId, settledSize.cols, settledSize.rows)
            .catch(() => {});
        }
        if (focusedRef.current) term.focus();
      } catch (err) {
        if (!disposed) setPtyError(String(err));
      }
    };
    void setup();

    let resizeFrame: number | null = null;
    let resizeTimer: ReturnType<typeof setTimeout> | null = null;

    const ro = new ResizeObserver(() => {
      if (disposed || resizeFrame !== null) return;
      resizeFrame = requestAnimationFrame(() => {
        resizeFrame = null;
        if (disposed || !fitRef.current || !termRef.current) return;
        try {
          fitRef.current.fit();
        } catch {
          // Ignore transient resize errors while unmounting
          return;
        }
        if (!ptyReady) return;
        if (resizeTimer !== null) {
          clearTimeout(resizeTimer);
        }
        resizeTimer = setTimeout(() => {
          resizeTimer = null;
          if (disposed || !termRef.current) return;
          const { cols, rows } = readGridSize();
          void api.ptyResize(paneId, cols, rows).catch(() => {});
        }, 80);
      });
    });
    ro.observe(el);

    return () => {
      disposed = true;
      ro.disconnect();
      if (resizeFrame !== null) {
        cancelAnimationFrame(resizeFrame);
        resizeFrame = null;
      }
      if (resizeTimer !== null) {
        clearTimeout(resizeTimer);
        resizeTimer = null;
      }
      dataSub.dispose();
      unlistenOut?.();
      unlistenExit?.();
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [paneId]);

  useEffect(() => {
    if (termRef.current) {
      termRef.current.options.theme = xtermTheme(theme);
    }
  }, [theme]);

  useEffect(() => {
    if (focused && termRef.current) {
      termRef.current.focus();
    }
  }, [focused]);

  const handleRestart = async () => {
    const term = termRef.current;
    const cols = Math.max(20, term?.cols || 80);
    const rows = Math.max(5, term?.rows || 24);
    setPtyError(null);
    setExitedCode(null);
    try {
      await api.ensurePtyStarted(paneId, cols, rows);
      term?.focus();
    } catch (err) {
      setPtyError(String(err));
    }
  };

  return (
    <div
      className="relative flex h-full w-full flex-col overflow-hidden"
      style={{
        background: focused
          ? "var(--color-bg-surface)"
          : "var(--color-bg-surface-inactive)",
      }}
    >
      {ptyError && (
        <div
          role="alert"
          className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11.5px]"
          style={{
            background: "var(--color-bg-canvas)",
            borderBottom: "1px solid var(--color-status-danger)",
            color: "var(--color-status-danger)",
          }}
        >
          <span className="truncate">{ptyError}</span>
          <button
            type="button"
            onClick={() => void handleRestart()}
            className="min-h-[24px] rounded px-2 py-0.5 text-[11px] font-medium"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            Retry
          </button>
        </div>
      )}
      {exitedCode !== null && !ptyError && (
        <div
          role="status"
          className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11.5px]"
          style={{
            background: "var(--color-bg-canvas)",
            borderBottom: "1px solid var(--color-border-subtle)",
            color: "var(--color-text-secondary)",
          }}
        >
          <span>Process exited with code {exitedCode}</span>
          <button
            type="button"
            onClick={() => void handleRestart()}
            className="flex min-h-[24px] items-center gap-1 rounded-[5px] px-2.5 py-0.5 text-[11px] font-medium hover:bg-[var(--color-bg-hover)]"
            style={{
              background: "var(--color-bg-surface)",
              border: "1px solid var(--color-border-strong)",
              color: "var(--color-text-primary)",
            }}
          >
            <RotateCcw size={11} aria-hidden="true" />
            <span>Restart</span>
          </button>
        </div>
      )}
      <div
        ref={containerRef}
        onMouseDown={() => termRef.current?.focus()}
        className="min-h-0 flex-1 w-full overflow-hidden"
      />
    </div>
  );
}
