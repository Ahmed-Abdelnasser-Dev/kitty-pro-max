import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, ArrowUp, ExternalLink, FileCode2, Folder, Globe, RefreshCw, Save, X } from "lucide-react";
import { isRoot, parentDir } from "../lib/paths";
import { api, type DirEntryItem, type TelemetrySnapshot } from "../types";

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function FileExplorerView({
  rootDir,
  onOpenFile,
}: {
  rootDir: string;
  onOpenFile: (path: string) => void;
}) {
  const [currentDir, setCurrentDir] = useState(rootDir);
  const [entries, setEntries] = useState<DirEntryItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setCurrentDir(rootDir);
  }, [rootDir]);

  const load = useCallback(async (dir: string) => {
    setLoading(true);
    try {
      const list = await api.listDirEntries(dir);
      setEntries(list);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(currentDir);
  }, [currentDir, load]);

  const atRoot = isRoot(currentDir);

  const goUp = () => {
    const parent = parentDir(currentDir);
    if (parent !== null) setCurrentDir(parent);
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <div
        className="flex items-center gap-1.5 px-2.5 py-1.5 text-[12px]"
        style={{
          borderBottom: "1px solid var(--color-border-subtle)",
          color: "var(--color-text-muted)",
        }}
      >
        <button
          type="button"
          onClick={goUp}
          disabled={atRoot}
          aria-label="Parent folder"
          title={atRoot ? "Already at filesystem root" : "Parent folder"}
          className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] disabled:cursor-not-allowed disabled:opacity-40"
        >
          <ArrowUp size={13} aria-hidden="true" />
        </button>
        <span className="min-w-0 flex-1 truncate" title={currentDir}>
          {currentDir}
        </span>
        <button
          type="button"
          onClick={() => void load(currentDir)}
          disabled={loading}
          aria-label="Refresh folder"
          title="Refresh folder"
          className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] disabled:opacity-50"
        >
          <RefreshCw
            size={12}
            aria-hidden="true"
            className={loading ? "animate-spin" : ""}
          />
        </button>
      </div>
      {error ? (
        <div
          role="alert"
          className="flex flex-col items-start gap-2 p-3 text-[12px]"
          style={{ color: "var(--color-status-danger)" }}
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={() => void load(currentDir)}
            className="min-h-[26px] rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            Retry
          </button>
        </div>
      ) : loading && entries.length === 0 ? (
        <div
          className="flex flex-1 items-center justify-center p-4 text-[12px]"
          style={{ color: "var(--color-text-muted)" }}
        >
          Loading folder...
        </div>
      ) : entries.length === 0 ? (
        <div
          className="flex flex-1 items-center justify-center p-4 text-[12px]"
          style={{ color: "var(--color-text-muted)" }}
        >
          Empty folder
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto p-1.5">
          {entries.map((item) => (
            <button
              key={item.path}
              type="button"
              onClick={() =>
                item.is_dir ? setCurrentDir(item.path) : onOpenFile(item.path)
              }
              title={item.path}
              className="flex min-h-[28px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.99]"
              style={{ color: "var(--color-text-secondary)" }}
            >
              {item.is_dir ? (
                <Folder
                  size={14}
                  aria-hidden="true"
                  className="shrink-0"
                  style={{ color: "var(--color-text-primary)" }}
                />
              ) : (
                <FileCode2
                  size={14}
                  aria-hidden="true"
                  className="shrink-0"
                  style={{ color: "var(--color-text-muted)" }}
                />
              )}
              <span className="min-w-0 flex-1 truncate">{item.name}</span>
              {!item.is_dir && (
                <span
                  className="shrink-0 text-[11px] tabular-nums"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  {formatSize(item.size_bytes)}
                </span>
              )}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function TextEditorView({
  filePath,
  onDirtyChange,
}: {
  filePath: string | null;
  onDirtyChange?: (dirty: boolean) => void;
}) {
  const [content, setContent] = useState("");
  const [savedContent, setSavedContent] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const gutterRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!filePath) return;
    let cancelled = false;
    api
      .readTextFile(filePath)
      .then((text) => {
        if (cancelled) return;
        setContent(text);
        setSavedContent(text);
        setStatus(null);
        setError(null);
      })
      .catch((e) => {
        if (!cancelled) setError(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [filePath]);

  const dirty = Boolean(filePath) && content !== savedContent;

  useEffect(() => {
    onDirtyChange?.(dirty);
    return () => onDirtyChange?.(false);
  }, [dirty, onDirtyChange]);

  const save = async () => {
    if (!filePath || saving) return;
    setSaving(true);
    setError(null);
    try {
      await api.writeTextFile(filePath, content);
      setSavedContent(content);
      setStatus("Changes saved");
      setTimeout(() => setStatus(null), 1800);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  if (!filePath) {
    return (
      <div
        className="flex h-full items-center justify-center p-6 text-center text-[13px]"
        style={{ color: "var(--color-text-muted)" }}
      >
        Select a file from File Explorer to edit.
      </div>
    );
  }

  const lines = content.split("\n").length;

  return (
    <div
      className="flex h-full flex-col overflow-hidden"
      onKeyDown={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
          e.preventDefault();
          void save();
        }
      }}
    >
      <div
        className="flex items-center gap-2 px-3 py-1.5 text-[12px]"
        style={{
          borderBottom: "1px solid var(--color-border-subtle)",
          color: "var(--color-text-muted)",
        }}
      >
        <span className="min-w-0 flex-1 truncate" title={filePath}>
          {filePath}
        </span>
        {dirty && (
          <span
            className="rounded px-1.5 py-0.5 text-[10.5px] font-medium"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-status-warn)",
            }}
          >
            Unsaved
          </span>
        )}
        {status && (
          <span aria-live="polite" style={{ color: "var(--color-status-ok)" }}>
            {status}
          </span>
        )}
        <button
          type="button"
          onClick={() => void save()}
          disabled={!dirty || saving}
          title="Save file (Ctrl+S)"
          className="flex min-h-[26px] items-center gap-1 rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium transition-opacity disabled:opacity-40"
          style={{
            background: "var(--color-bg-primary)",
            color: "var(--color-text-on-primary)",
          }}
        >
          <Save size={12} aria-hidden="true" />
          <span>{saving ? "Saving..." : dirty ? "Save" : "Saved"}</span>
        </button>
      </div>
      {error && (
        <div
          role="alert"
          className="px-3 py-1.5 text-[12px]"
          style={{
            background: "var(--color-bg-canvas)",
            borderBottom: "1px solid var(--color-border-subtle)",
            color: "var(--color-status-danger)",
          }}
        >
          {error}
        </div>
      )}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div
          ref={gutterRef}
          aria-hidden="true"
          className="font-mono-code select-none overflow-hidden py-3 pl-3 pr-2 text-right text-[12.5px] leading-[1.55] tabular-nums"
          style={{ color: "var(--color-text-muted)" }}
        >
          {Array.from({ length: lines }, (_, i) => (
            <div key={i}>{i + 1}</div>
          ))}
        </div>
        <textarea
          aria-label="File editor"
          value={content}
          onChange={(e) => setContent(e.target.value)}
          onScroll={(e) => {
            if (gutterRef.current) {
              gutterRef.current.scrollTop = e.currentTarget.scrollTop;
            }
          }}
          spellCheck={false}
          className="font-mono-code flex-1 resize-none overflow-y-auto border-none bg-transparent py-3 pr-4 pl-2 text-[12.5px] leading-[1.55] outline-none select-text"
          style={{ color: "var(--color-text-primary)" }}
        />
      </div>
    </div>
  );
}

function formatGiB(bytes: number): string {
  return (bytes / (1024 * 1024 * 1024)).toFixed(1);
}

/** Formats a Rust `Option` number, showing `--` when the value is unknown. */
function formatOptional(value: number | null | undefined, digits: number, divisor = 1): string {
  return value == null ? "--" : (value / divisor).toFixed(digits);
}

function usageLevel(percent: number): { label: string; color: string } {
  if (percent >= 90) {
    return { label: "Critical", color: "var(--color-status-danger)" };
  }
  if (percent >= 75) {
    return { label: "High", color: "var(--color-status-warn)" };
  }
  return { label: "Normal", color: "var(--color-status-ok)" };
}

export function SystemView({
  telemetry,
  onTelemetryUpdate,
}: {
  telemetry: TelemetrySnapshot | null;
  onTelemetryUpdate: (snap: TelemetrySnapshot) => void;
}) {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [actionErr, setActionErr] = useState<string | null>(null);

  if (!telemetry) {
    return (
      <div
        className="flex h-full items-center justify-center text-[13px]"
        style={{ color: "var(--color-text-muted)" }}
      >
        Sampling host telemetry...
      </div>
    );
  }

  const toggleContainer = async (idOrName: string, isRunning: boolean) => {
    setBusyId(idOrName);
    setActionErr(null);
    try {
      const next = isRunning
        ? await api.stopContainer(idOrName)
        : await api.startContainer(idOrName);
      onTelemetryUpdate(next);
    } catch (e) {
      setActionErr(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const cpuPct =
    telemetry.cpu_percent === null ? null : Math.min(100, Math.max(0, telemetry.cpu_percent));
  const cpuLevel =
    cpuPct === null
      ? { label: "Sampling", color: "var(--color-text-muted)" }
      : usageLevel(cpuPct);
  const ramPct =
    telemetry.ram_total_bytes > 0
      ? Math.min(100, (telemetry.ram_used_bytes / telemetry.ram_total_bytes) * 100)
      : 0;
  const ramLevel = usageLevel(ramPct);

  return (
    <div className="flex h-full flex-col gap-4 overflow-y-auto p-4">
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
        <div
          className="rounded-[8px] p-3"
          style={{
            background: "var(--color-bg-canvas)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <div className="flex items-center justify-between text-[11px]">
            <span style={{ color: "var(--color-text-muted)" }}>CPU</span>
            <span style={{ color: cpuLevel.color }}>{cpuLevel.label}</span>
          </div>
          <div className="mt-0.5 text-[18px] font-semibold tabular-nums">
            {cpuPct === null ? "--" : cpuPct.toFixed(0)}%
          </div>
          <div
            className="mt-2 h-1.5 w-full overflow-hidden rounded-full"
            style={{ background: "var(--color-bg-hover)" }}
          >
            <div
              className="h-full rounded-full transition-[width] duration-200"
              style={{ width: `${cpuPct ?? 0}%`, background: cpuLevel.color }}
            />
          </div>
        </div>

        <div
          className="rounded-[8px] p-3"
          style={{
            background: "var(--color-bg-canvas)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <div className="flex items-center justify-between text-[11px]">
            <span style={{ color: "var(--color-text-muted)" }}>Memory</span>
            <span style={{ color: ramLevel.color }}>{ramLevel.label}</span>
          </div>
          <div className="mt-0.5 text-[18px] font-semibold tabular-nums">
            {formatGiB(telemetry.ram_used_bytes)} GB
          </div>
          <div className="text-[11px] tabular-nums" style={{ color: "var(--color-text-muted)" }}>
            of {formatGiB(telemetry.ram_total_bytes)} GB
          </div>
          <div
            className="mt-2 h-1.5 w-full overflow-hidden rounded-full"
            style={{ background: "var(--color-bg-hover)" }}
          >
            <div
              className="h-full rounded-full transition-[width] duration-200"
              style={{ width: `${ramPct}%`, background: ramLevel.color }}
            />
          </div>
        </div>

        <div
          className="rounded-[8px] p-3"
          style={{
            background: "var(--color-bg-canvas)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <div className="text-[11px]" style={{ color: "var(--color-text-muted)" }}>
            GPU
          </div>
          {telemetry.gpu.status === "available" ? (
            <>
              <div className="mt-0.5 text-[18px] font-semibold tabular-nums">
                {formatOptional(telemetry.gpu.util_percent, 0)}%
              </div>
              <div className="truncate text-[11px] tabular-nums" style={{ color: "var(--color-text-muted)" }}>
                {formatOptional(telemetry.gpu.vram_used_mb, 1, 1024)} /{" "}
                {formatOptional(telemetry.gpu.vram_total_mb, 1, 1024)} GB
              </div>
            </>
          ) : (
            <div className="mt-1 text-[13px]" style={{ color: "var(--color-text-muted)" }}>
              Unavailable
            </div>
          )}
        </div>
      </div>

      <div>
        <div className="mb-2 text-[12px] font-medium" style={{ color: "var(--color-text-secondary)" }}>
          Containers
        </div>
        {actionErr && (
          <div
            role="alert"
            className="mb-2 flex items-center justify-between gap-2 rounded-[6px] px-2.5 py-1.5 text-[12px]"
            style={{
              background: "var(--color-bg-canvas)",
              border: "1px solid var(--color-status-danger)",
              color: "var(--color-status-danger)",
            }}
          >
            <span className="min-w-0 flex-1">{actionErr}</span>
            <button
              type="button"
              onClick={() => setActionErr(null)}
              aria-label="Dismiss container error"
              className="flex min-h-[24px] min-w-[24px] items-center justify-center rounded hover:bg-[var(--color-bg-hover)]"
            >
              <X size={12} aria-hidden="true" />
            </button>
          </div>
        )}
        {telemetry.docker.status === "off" ? (
          <div
            className="rounded-[8px] p-3 text-[12.5px]"
            style={{
              background: "var(--color-bg-canvas)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-muted)",
            }}
          >
            Docker daemon is off or unreachable.
          </div>
        ) : telemetry.docker.containers.length === 0 ? (
          <div
            className="rounded-[8px] p-3 text-[12.5px]"
            style={{
              background: "var(--color-bg-canvas)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-muted)",
            }}
          >
            No containers found.
          </div>
        ) : (
          <div className="flex flex-col gap-2">
            {telemetry.docker.containers.map((c) => {
              const isRunning = c.state.toLowerCase() === "running";
              const isBusy = busyId === c.id;
              const actionLabel = isBusy
                ? isRunning
                  ? `Stopping ${c.name}...`
                  : `Starting ${c.name}...`
                : isRunning
                ? `Stop ${c.name}`
                : `Start ${c.name}`;
              return (
                <div
                  key={c.id}
                  className="flex items-center gap-3 rounded-[8px] px-3 py-2.5"
                  style={{
                    background: "var(--color-bg-canvas)",
                    border: "1px solid var(--color-border-subtle)",
                  }}
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-medium">{c.name}</div>
                    <div className="truncate text-[11.5px]" style={{ color: "var(--color-text-muted)" }}>
                      {c.image} · {c.status}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={isBusy}
                    aria-label={actionLabel}
                    onClick={() => void toggleContainer(c.id, isRunning)}
                    className="min-h-[28px] rounded-[6px] px-3 py-1 text-[12px] font-medium transition-opacity disabled:opacity-50"
                    style={
                      isRunning
                        ? {
                            background: "var(--color-bg-surface)",
                            border: "1px solid var(--color-border-strong)",
                            color: "var(--color-text-primary)",
                          }
                        : {
                            background: "var(--color-bg-primary)",
                            color: "var(--color-text-on-primary)",
                          }
                    }
                  >
                    {isBusy ? (isRunning ? "Stopping..." : "Starting...") : isRunning ? "Stop" : "Start"}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {telemetry.top_processes.length > 0 && (
        <div>
          <div className="mb-2 text-[12px] font-medium" style={{ color: "var(--color-text-secondary)" }}>
            Top Processes
          </div>
          <div
            className="rounded-[8px] px-3 py-2"
            style={{
              background: "var(--color-bg-canvas)",
              border: "1px solid var(--color-border-subtle)",
            }}
          >
            <div
              className="flex items-center gap-3 pb-1 text-[11px] font-medium"
              style={{
                color: "var(--color-text-muted)",
                borderBottom: "1px solid var(--color-border-subtle)",
              }}
            >
              <span className="w-12">PID</span>
              <span className="flex-1">Process</span>
              <span>CPU</span>
              <span className="w-16 text-right">Memory</span>
            </div>
            {telemetry.top_processes.slice(0, 6).map((p) => (
              <div
                key={p.pid}
                className="flex items-center gap-3 py-1 text-[12px] tabular-nums"
              >
                <span className="w-12" style={{ color: "var(--color-text-muted)" }}>
                  {p.pid}
                </span>
                <span className="flex-1 truncate">{p.name}</span>
                <span style={{ color: "var(--color-text-secondary)" }}>
                  {p.cpu_percent.toFixed(1)}%
                </span>
                <span className="w-16 text-right" style={{ color: "var(--color-text-muted)" }}>
                  {(p.rss_bytes / (1024 * 1024)).toFixed(0)} MB
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

function normalizeWebUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const hasScheme = /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed);
  if (hasScheme) {
    return trimmed.startsWith("http://") || trimmed.startsWith("https://") ? trimmed : null;
  }
  const isLocal =
    /^(localhost|127\.|0\.0\.0\.0|\[::1\])([:/]|$)/i.test(trimmed) ||
    /^[^/]+:\d+(\/|$)/.test(trimmed);
  return `${isLocal ? "http" : "https"}://${trimmed}`;
}

/** Native webviews draw above all HTML, so hide them while these are open or layout is interacting. */
const LAYOUT_INTERACTING_SELECTOR = '[data-layout-interacting="true"]';
const COVERING_OVERLAY_SELECTOR = `[aria-modal="true"], [role="menu"], ${LAYOUT_INTERACTING_SELECTOR}`;

export function WebpageView({
  paneId,
  initialUrl,
  onNavigate,
}: {
  paneId: string;
  initialUrl: string;
  onNavigate?: (url: string) => void;
}) {
  const [urlInput, setUrlInput] = useState(initialUrl);
  const [activeUrl, setActiveUrl] = useState(initialUrl);
  const [urlError, setUrlError] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [isLayoutInteracting, setIsLayoutInteracting] = useState(false);
  const hostRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  // URL the webview is created with; later navigation happens inside the webview.
  const createUrlRef = useRef(initialUrl);

  useEffect(() => {
    if (document.activeElement !== inputRef.current) {
      setUrlInput((current) => (current === initialUrl ? current : initialUrl));
    }
  }, [initialUrl]);

  // Follow navigation happening inside this pane's webview (links, redirects).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void api
      .onBrowserNavigated((payload) => {
        if (payload.pane_id !== paneId) return;
        setLoading(payload.loading);
        setActiveUrl(payload.url);
        if (document.activeElement !== inputRef.current) setUrlInput(payload.url);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [paneId]);

  // Keep the native webview glued to the placeholder: position, size, and
  // visibility (hidden while a modal/menu would be drawn underneath it).
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    let frame = 0;
    let disposed = false;
    let shown = false;
    let lastKey = "";
    // Serialize native calls so a slow create never lands after a newer move.
    let queue: Promise<unknown> = Promise.resolve();
    const enqueue = (call: () => Promise<unknown>) => {
      queue = queue.then(call).catch((err) => {
        if (!disposed) setLoadError(String(err));
      });
    };

    const tick = () => {
      if (disposed) return;
      const r = host.getBoundingClientRect();
      const interacting = document.querySelector(LAYOUT_INTERACTING_SELECTOR) !== null;
      const covered = interacting || document.querySelector(COVERING_OVERLAY_SELECTOR) !== null;
      setIsLayoutInteracting((prev) => (prev === interacting ? prev : interacting));
      const visible = !covered && r.width >= 2 && r.height >= 2;
      if (!visible) {
        if (shown) {
          shown = false;
          lastKey = "";
          enqueue(() => api.browserHide(paneId));
        }
      } else {
        const bounds = { x: r.left, y: r.top, width: r.width, height: r.height };
        const key = `${bounds.x}:${bounds.y}:${bounds.width}:${bounds.height}`;
        if (!shown) {
          shown = true;
          lastKey = key;
          enqueue(() => api.browserShow(paneId, createUrlRef.current, bounds));
        } else if (key !== lastKey) {
          lastKey = key;
          enqueue(() => api.browserSetBounds(paneId, bounds));
        }
      }
      frame = requestAnimationFrame(tick);
    };
    tick();

    return () => {
      disposed = true;
      cancelAnimationFrame(frame);
      void queue.then(() => api.browserHide(paneId)).catch(() => {});
    };
  }, [paneId]);

  const navigate = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = urlInput.trim();
    if (!trimmed) {
      setUrlError("Enter a URL to open.");
      return;
    }
    const normalized = normalizeWebUrl(trimmed);
    if (!normalized) {
      setUrlError("Only http:// or https:// URLs are supported.");
      return;
    }
    setUrlError(null);
    setLoadError(null);
    setUrlInput(normalized);
    setActiveUrl(normalized);
    createUrlRef.current = normalized;
    inputRef.current?.blur();
    void api.browserNavigate(paneId, normalized).catch((err) => setLoadError(String(err)));
    onNavigate?.(normalized);
  };

  const navButton = (label: string, icon: React.ReactNode, action: () => Promise<void>) => (
    <button
      type="button"
      onClick={() => void action().catch((err) => setLoadError(String(err)))}
      aria-label={label}
      title={label}
      className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)]"
      style={{ color: "var(--color-text-muted)" }}
    >
      {icon}
    </button>
  );

  const alertText = urlError ?? loadError;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <form
        onSubmit={navigate}
        className="flex items-center gap-1 px-3 py-1.5"
        style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
      >
        {navButton("Back", <ArrowLeft size={13} aria-hidden="true" />, () =>
          api.browserGoBack(paneId)
        )}
        {navButton("Forward", <ArrowRight size={13} aria-hidden="true" />, () =>
          api.browserGoForward(paneId)
        )}
        {navButton(
          "Reload page",
          <RefreshCw size={13} aria-hidden="true" className={loading ? "animate-spin" : ""} />,
          () => api.browserReload(paneId)
        )}
        <input
          ref={inputRef}
          type="text"
          aria-label="Page URL"
          aria-invalid={urlError ? "true" : undefined}
          value={urlInput}
          onChange={(e) => {
            setUrlInput(e.target.value);
            if (urlError) setUrlError(null);
          }}
          placeholder="http://localhost:5173"
          className="ml-1 h-[28px] flex-1 rounded-[6px] px-2.5 py-1 text-[12px] outline-none select-text"
          style={{
            background: "var(--color-bg-canvas)",
            border: `1px solid ${
              urlError ? "var(--color-status-danger)" : "var(--color-border-subtle)"
            }`,
            color: "var(--color-text-primary)",
          }}
        />
        {navButton("Open in external browser", <ExternalLink size={13} aria-hidden="true" />, () =>
          api.openExternalUrl(activeUrl)
        )}
      </form>
      {alertText && (
        <div
          role="alert"
          className="px-3 py-1.5 text-[11.5px]"
          style={{
            background: "var(--color-bg-canvas)",
            borderBottom: "1px solid var(--color-border-subtle)",
            color: "var(--color-status-danger)",
          }}
        >
          {alertText}
        </div>
      )}
      {/* Placeholder: the native browser webview is positioned over this box. */}
      <div
        ref={hostRef}
        data-testid="browser-host"
        className="relative flex min-h-0 w-full flex-1 items-center justify-center p-4"
        style={{ background: "var(--color-bg-canvas)" }}
      >
        {isLayoutInteracting && (
          <div
            className="flex max-w-full flex-col items-center gap-1.5 rounded-[10px] px-4 py-3 text-center"
            style={{
              background: "var(--color-bg-surface)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-secondary)",
            }}
          >
            <Globe
              size={18}
              aria-hidden="true"
              style={{ color: "var(--color-accent)" }}
            />
            <span
              className="max-w-[280px] truncate text-[12px] font-medium"
              style={{ color: "var(--color-text-primary)" }}
            >
              {activeUrl}
            </span>
            <span
              className="text-[11.5px]"
              style={{ color: "var(--color-text-muted)" }}
            >
              Adjusting layout...
            </span>
          </div>
        )}
      </div>
    </div>
  );
}
