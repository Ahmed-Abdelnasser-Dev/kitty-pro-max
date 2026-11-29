import { useEffect, useRef, useState } from "react";
import { AlertCircle, Maximize2, Minimize2, X } from "lucide-react";
import type { DesktopPane, DesktopWorkspace, TelemetrySnapshot } from "../types";
import { AGENT_BRAND } from "./BrandIcons";
import { PaneKindIcon } from "./Sidebar";
import { TerminalPane } from "./TerminalPane";
import {
  FileExplorerView,
  SystemView,
  TextEditorView,
  WebpageView,
} from "./PaneViews";

export interface CockpitCanvasProps {
  workspace: DesktopWorkspace | null;
  visiblePanes: DesktopPane[];
  splitRatio: number;
  onSplitRatioChange: (pct: number) => void;
  theme: "dark" | "light";
  telemetry: TelemetrySnapshot | null;
  onTelemetryUpdate: (snap: TelemetrySnapshot) => void;
  errorBanner: string | null;
  onDismissError: () => void;
  onNewWorkspace: () => void;
  onOpenDefaultTerminal: () => void;
  onFocusPane: (paneId: string) => void;
  onToggleFocus: () => void;
  onClosePane: (pane: DesktopPane) => void;
  onOpenFile: (path: string) => void;
  onDirtyChange: (paneId: string, dirty: boolean) => void;
}

const MIN_SPLIT = 25;
const MAX_SPLIT = 80;

function clampSplit(pct: number): number {
  return Math.max(MIN_SPLIT, Math.min(MAX_SPLIT, Math.round(pct)));
}

export function CockpitCanvas({
  workspace,
  visiblePanes,
  splitRatio,
  onSplitRatioChange,
  theme,
  telemetry,
  onTelemetryUpdate,
  errorBanner,
  onDismissError,
  onNewWorkspace,
  onOpenDefaultTerminal,
  onFocusPane,
  onToggleFocus,
  onClosePane,
  onOpenFile,
  onDirtyChange,
}: CockpitCanvasProps) {
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: MouseEvent) => {
      if (!canvasRef.current) return;
      const rect = canvasRef.current.getBoundingClientRect();
      if (rect.width <= 0) return;
      const pct = ((e.clientX - rect.left) / rect.width) * 100;
      onSplitRatioChange(clampSplit(pct));
    };
    const onUp = () => setDragging(false);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [dragging, onSplitRatioChange]);

  const defaultRatio = workspace?.layout === "split50_50" ? 50 : 70;

  const renderPane = (
    pane: DesktopPane,
    focused: boolean,
    isFocusMode: boolean,
    extraClass: string,
    style?: React.CSSProperties
  ) => (
    <PaneContainer
      key={pane.id}
      pane={pane}
      focused={focused}
      theme={theme}
      rootDir={workspace?.root_dir ?? "."}
      isFocusMode={isFocusMode}
      onFocus={() => onFocusPane(pane.id)}
      onToggleFocus={onToggleFocus}
      onClose={() => onClosePane(pane)}
      onOpenFile={onOpenFile}
      onDirtyChange={(dirty) => onDirtyChange(pane.id, dirty)}
      telemetry={telemetry}
      onTelemetryUpdate={onTelemetryUpdate}
      className={extraClass}
      style={style}
    />
  );

  return (
    <main
      ref={canvasRef}
      aria-label="Cockpit canvas"
      className={`relative flex min-w-0 flex-1 flex-col md:flex-row gap-2 md:gap-0 overflow-hidden p-2.5 ${
        dragging ? "select-none" : ""
      }`}
      style={{ background: "var(--color-bg-canvas)" }}
    >
      {errorBanner && (
        <div
          role="alert"
          aria-live="assertive"
          className="menu-enter absolute right-4 top-3 z-30 flex max-w-[440px] items-center gap-2 rounded-[8px] px-3 py-2 text-[12px] shadow-lg"
          style={{
            background: "var(--color-bg-surface)",
            border: "1px solid var(--color-status-danger)",
            color: "var(--color-status-danger)",
          }}
        >
          <AlertCircle size={14} aria-hidden="true" className="shrink-0" />
          <span className="min-w-0 flex-1 break-words">{errorBanner}</span>
          <button
            type="button"
            onClick={onDismissError}
            aria-label="Dismiss error"
            title="Dismiss error"
            className="flex min-h-[26px] min-w-[26px] shrink-0 items-center justify-center rounded-[5px] hover:bg-[var(--color-bg-hover)]"
          >
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      )}

      {!workspace ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
          <p className="text-[13px]" style={{ color: "var(--color-text-muted)" }}>
            No workspaces open.
          </p>
          <button
            type="button"
            onClick={onNewWorkspace}
            className="min-h-[32px] rounded-[7px] px-3.5 py-1.5 text-[12.5px] font-medium transition-opacity hover:opacity-90 active:scale-[0.98]"
            style={{
              background: "var(--color-bg-primary)",
              color: "var(--color-text-on-primary)",
            }}
          >
            Create Workspace
          </button>
        </div>
      ) : visiblePanes.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
          <p className="text-[13px]" style={{ color: "var(--color-text-muted)" }}>
            No panes open in {workspace.name}.
          </p>
          <button
            type="button"
            onClick={onOpenDefaultTerminal}
            className="min-h-[32px] rounded-[7px] px-3.5 py-1.5 text-[12.5px] font-medium transition-opacity hover:opacity-90 active:scale-[0.98]"
            style={{
              background: "var(--color-bg-primary)",
              color: "var(--color-text-on-primary)",
            }}
          >
            Open Terminal
          </button>
        </div>
      ) : visiblePanes.length === 1 ? (
        renderPane(visiblePanes[0], true, workspace.layout === "focus", "flex-1")
      ) : (
        <>
          {renderPane(
            visiblePanes[0],
            workspace.focused_pane_id === visiblePanes[0].id,
            false,
            "split-primary",
            { ["--split-ratio" as string]: `${splitRatio}%` }
          )}

          {/* Accessible Resizable Split Divider (Desktop horizontal split) */}
          <div
            role="separator"
            tabIndex={0}
            aria-label="Resize panes"
            aria-orientation="vertical"
            aria-valuenow={splitRatio}
            aria-valuemin={MIN_SPLIT}
            aria-valuemax={MAX_SPLIT}
            title="Drag or use Left/Right arrows to resize (Enter to reset)"
            onMouseDown={(e) => {
              e.preventDefault();
              setDragging(true);
            }}
            onDoubleClick={() => onSplitRatioChange(defaultRatio)}
            onKeyDown={(e) => {
              const step = e.shiftKey ? 10 : 5;
              if (e.key === "ArrowLeft") {
                e.preventDefault();
                onSplitRatioChange(clampSplit(splitRatio - step));
              } else if (e.key === "ArrowRight") {
                e.preventDefault();
                onSplitRatioChange(clampSplit(splitRatio + step));
              } else if (e.key === "Home") {
                e.preventDefault();
                onSplitRatioChange(MIN_SPLIT);
              } else if (e.key === "End") {
                e.preventDefault();
                onSplitRatioChange(MAX_SPLIT);
              } else if (e.key === "Enter") {
                e.preventDefault();
                onSplitRatioChange(defaultRatio);
              }
            }}
            className="group hidden md:flex w-2.5 shrink-0 cursor-col-resize items-center justify-center rounded-[4px]"
          >
            <div
              className="h-10 w-[2px] rounded-full transition-colors group-hover:bg-[var(--color-accent)] group-focus-visible:bg-[var(--color-accent)]"
              style={{
                background: dragging ? "var(--color-accent)" : "var(--color-border-strong)",
              }}
            />
          </div>

          <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2">
            {visiblePanes.slice(1).map((pane) =>
              renderPane(
                pane,
                workspace.focused_pane_id === pane.id,
                false,
                "flex-1 min-h-[140px]"
              )
            )}
          </div>
        </>
      )}
    </main>
  );
}

function PaneContainer({
  pane,
  focused,
  theme,
  rootDir,
  isFocusMode,
  onFocus,
  onToggleFocus,
  onClose,
  onOpenFile,
  onDirtyChange,
  telemetry,
  onTelemetryUpdate,
  className = "",
  style,
}: {
  pane: DesktopPane;
  focused: boolean;
  theme: "dark" | "light";
  rootDir: string;
  isFocusMode: boolean;
  onFocus: () => void;
  onToggleFocus: () => void;
  onClose: () => void;
  onOpenFile: (path: string) => void;
  onDirtyChange: (dirty: boolean) => void;
  telemetry: TelemetrySnapshot | null;
  onTelemetryUpdate: (snap: TelemetrySnapshot) => void;
  className?: string;
  style?: React.CSSProperties;
}) {
  const agentBrand = pane.kind.type === "agent" ? AGENT_BRAND[pane.kind.agent] : null;
  const focusLabel = isFocusMode ? "Restore split" : "Focus pane";

  return (
    <section
      aria-label={pane.title}
      onMouseDown={onFocus}
      style={{
        ...style,
        background: focused ? "var(--color-bg-surface)" : "var(--color-bg-surface-inactive)",
        border: `1px solid ${
          focused ? "var(--color-border-focus)" : "var(--color-border-subtle)"
        }`,
      }}
      className={`pane-enter flex min-w-0 flex-col overflow-hidden rounded-[10px] transition-colors ${className}`}
    >
      <div
        className="flex h-[34px] shrink-0 items-center justify-between gap-2 px-3"
        style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <PaneKindIcon kind={pane.kind} />
          <span
            className="truncate text-[12.5px] font-medium"
            title={pane.title}
            style={{
              color: focused ? "var(--color-text-primary)" : "var(--color-text-secondary)",
            }}
          >
            {pane.title}
          </span>
          {agentBrand && (
            <span
              className="shrink-0 rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-medium"
              style={{ background: agentBrand.softBg, color: agentBrand.color }}
            >
              CLI
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1" style={{ color: "var(--color-text-muted)" }}>
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleFocus();
            }}
            aria-label={focusLabel}
            title={`${focusLabel} (Ctrl+Alt+F)`}
            className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.95]"
          >
            {isFocusMode ? (
              <Minimize2 size={13} aria-hidden="true" />
            ) : (
              <Maximize2 size={13} aria-hidden="true" />
            )}
          </button>
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onClose();
            }}
            aria-label={`Close ${pane.title}`}
            title={`Close ${pane.title}`}
            className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.95]"
          >
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-hidden">
        {(pane.kind.type === "terminal" || pane.kind.type === "agent") && (
          <TerminalPane paneId={pane.id} focused={focused} theme={theme} />
        )}
        {pane.kind.type === "files" && (
          <FileExplorerView rootDir={pane.cwd ?? rootDir} onOpenFile={onOpenFile} />
        )}
        {pane.kind.type === "editor" && (
          <TextEditorView filePath={pane.kind.file_path} onDirtyChange={onDirtyChange} />
        )}
        {pane.kind.type === "system" && (
          <SystemView telemetry={telemetry} onTelemetryUpdate={onTelemetryUpdate} />
        )}
        {pane.kind.type === "webpage" && <WebpageView initialUrl={pane.kind.url} />}
      </div>
    </section>
  );
}
