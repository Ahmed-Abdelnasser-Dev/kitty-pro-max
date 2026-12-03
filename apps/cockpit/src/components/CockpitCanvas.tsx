import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, GripVertical, Maximize2, Minimize2, X } from "lucide-react";
import type { DesktopPane, DesktopWorkspace, PaneKind, TelemetrySnapshot } from "../types";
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
  onUpdatePaneUrl?: (paneId: string, url: string) => void;
  onSwapPanes?: (sourcePaneId: string, targetPaneId: string) => void;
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
  onUpdatePaneUrl,
  onSwapPanes,
  onDirtyChange,
}: CockpitCanvasProps) {
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const dragRef = useRef<{
    paneId: string;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const [draggingPaneId, setDraggingPaneId] = useState<string | null>(null);
  const [dropTargetPaneId, setDropTargetPaneId] = useState<string | null>(null);
  const [webpageMetaByPaneId, setWebpageMetaByPaneId] = useState<
    Record<string, { title: string; faviconUrl: string | null }>
  >({});

  const handleWebpageMetaChange = useCallback(
    (paneId: string, meta: { title: string; faviconUrl: string | null }) => {
      setWebpageMetaByPaneId((prev) => {
        const cur = prev[paneId];
        if (cur && cur.title === meta.title && cur.faviconUrl === meta.faviconUrl) {
          return prev;
        }
        return { ...prev, [paneId]: meta };
      });
    },
    []
  );

  useEffect(() => {
    const activePaneIds = new Set((workspace?.panes ?? []).map((p) => p.id));
    setWebpageMetaByPaneId((prev) => {
      let changed = false;
      const next: typeof prev = {};
      for (const [id, meta] of Object.entries(prev)) {
        if (activePaneIds.has(id)) {
          next[id] = meta;
        } else {
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [workspace?.panes]);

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

  const onSwapPanesRef = useRef(onSwapPanes);
  onSwapPanesRef.current = onSwapPanes;

  useEffect(() => {
    const findTargetPane = (clientX: number, clientY: number): string | null => {
      const root = canvasRef.current;
      if (!root) return null;
      const nodes = root.querySelectorAll<HTMLElement>("[data-pane-id]");
      for (const node of nodes) {
        const rect = node.getBoundingClientRect();
        if (
          clientX >= rect.left &&
          clientX <= rect.right &&
          clientY >= rect.top &&
          clientY <= rect.bottom
        ) {
          return node.dataset.paneId ?? null;
        }
      }
      return null;
    };

    const onPointerMove = (e: PointerEvent) => {
      const current = dragRef.current;
      if (!current) return;
      if (!current.active) {
        if (Math.hypot(e.clientX - current.startX, e.clientY - current.startY) < 6) {
          return;
        }
        current.active = true;
        setDraggingPaneId(current.paneId);
      }
      const hit = findTargetPane(e.clientX, e.clientY);
      setDropTargetPaneId(hit && hit !== current.paneId ? hit : null);
    };

    const finishDrag = (e: PointerEvent, commit: boolean) => {
      const current = dragRef.current;
      if (!current) return;
      dragRef.current = null;
      if (commit && current.active) {
        const hit = findTargetPane(e.clientX, e.clientY);
        if (hit && hit !== current.paneId) {
          onSwapPanesRef.current?.(current.paneId, hit);
        }
      }
      setDraggingPaneId(null);
      setDropTargetPaneId(null);
    };

    const onPointerUp = (e: PointerEvent) => finishDrag(e, true);
    const onPointerCancel = (e: PointerEvent) => finishDrag(e, false);
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerCancel);
    };
  }, []);

  const defaultRatio = workspace?.layout === "split50_50" ? 50 : 70;
  const isReordering = draggingPaneId !== null;

  const handleKeyboardReorder = (
    paneIndex: number,
    paneId: string,
    key: string
  ): boolean => {
    if (visiblePanes.length <= 1 || !onSwapPanes) return false;
    let targetIdx: number | null = null;
    if (key === "ArrowLeft" || key === "ArrowUp") {
      targetIdx = paneIndex > 0 ? paneIndex - 1 : null;
    } else if (key === "ArrowRight" || key === "ArrowDown") {
      targetIdx = paneIndex < visiblePanes.length - 1 ? paneIndex + 1 : null;
    } else if (key === "Home") {
      targetIdx = paneIndex > 0 ? 0 : null;
    }
    if (targetIdx === null) return false;
    const target = visiblePanes[targetIdx];
    if (target && target.id !== paneId) {
      onSwapPanes(paneId, target.id);
    }
    return true;
  };

  const renderPane = (
    pane: DesktopPane,
    paneIndex: number,
    focused: boolean,
    isFocusMode: boolean,
    extraClass: string,
    style?: React.CSSProperties
  ) => (
    <PaneContainer
      key={pane.id}
      pane={pane}
      workspaceId={workspace?.id ?? "default"}
      webpageMeta={pane.kind.type === "webpage" ? webpageMetaByPaneId[pane.id] : undefined}
      onWebpageMetaChange={
        pane.kind.type === "webpage"
          ? (meta) => handleWebpageMetaChange(pane.id, meta)
          : undefined
      }
      focused={focused}
      theme={theme}
      rootDir={workspace?.root_dir ?? "."}
      isFocusMode={isFocusMode}
      canReorder={visiblePanes.length > 1}
      isDragging={draggingPaneId === pane.id}
      isDropTarget={isReordering && dropTargetPaneId === pane.id}
      disableBodyPointerEvents={isReordering}
      onStartDrag={(clientX, clientY) => {
        if (visiblePanes.length <= 1) return;
        dragRef.current = { paneId: pane.id, startX: clientX, startY: clientY, active: false };
      }}
      onReorderKeyDown={(key) => handleKeyboardReorder(paneIndex, pane.id, key)}
      onFocus={() => onFocusPane(pane.id)}
      onToggleFocus={onToggleFocus}
      onClose={() => onClosePane(pane)}
      onOpenFile={onOpenFile}
      onUpdateUrl={onUpdatePaneUrl ? (url) => onUpdatePaneUrl(pane.id, url) : undefined}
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
        dragging || isReordering ? "select-none" : ""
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
      ) : (
        <>
          {renderPane(
            visiblePanes[0],
            0,
            visiblePanes.length === 1 || workspace.focused_pane_id === visiblePanes[0].id,
            visiblePanes.length === 1 && workspace.layout === "focus",
            visiblePanes.length === 1 ? "flex-1" : "split-primary",
            visiblePanes.length === 1
              ? undefined
              : { ["--split-ratio" as string]: `${splitRatio}%` }
          )}

          {visiblePanes.length > 1 && (
            <>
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
                {visiblePanes.slice(1).map((pane, idx) =>
                  renderPane(
                    pane,
                    idx + 1,
                    workspace.focused_pane_id === pane.id,
                    false,
                    "flex-1 min-h-[140px]"
                  )
                )}
              </div>
            </>
          )}
        </>
      )}
    </main>
  );
}

function PaneHeaderIcon({
  kind,
  faviconUrl,
}: {
  kind: PaneKind;
  faviconUrl: string | null;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [faviconUrl]);

  if (kind.type === "webpage" && faviconUrl && !imgFailed) {
    return (
      <img
        src={faviconUrl}
        alt=""
        className="h-3.5 w-3.5 shrink-0 rounded-[2px] object-contain transition-opacity duration-150"
        onError={() => setImgFailed(true)}
      />
    );
  }

  return <PaneKindIcon kind={kind} />;
}

function PaneContainer({
  pane,
  workspaceId,
  webpageMeta,
  onWebpageMetaChange,
  focused,
  theme,
  rootDir,
  isFocusMode,
  canReorder,
  isDragging,
  isDropTarget,
  disableBodyPointerEvents,
  onStartDrag,
  onReorderKeyDown,
  onFocus,
  onToggleFocus,
  onClose,
  onOpenFile,
  onUpdateUrl,
  onDirtyChange,
  telemetry,
  onTelemetryUpdate,
  className = "",
  style,
}: {
  pane: DesktopPane;
  workspaceId: string;
  webpageMeta?: { title: string; faviconUrl: string | null };
  onWebpageMetaChange?: (meta: { title: string; faviconUrl: string | null }) => void;
  focused: boolean;
  theme: "dark" | "light";
  rootDir: string;
  isFocusMode: boolean;
  canReorder: boolean;
  isDragging: boolean;
  isDropTarget: boolean;
  disableBodyPointerEvents: boolean;
  onStartDrag: (clientX: number, clientY: number) => void;
  onReorderKeyDown: (key: string) => boolean;
  onFocus: () => void;
  onToggleFocus: () => void;
  onClose: () => void;
  onOpenFile: (path: string) => void;
  onUpdateUrl?: (url: string) => void;
  onDirtyChange: (dirty: boolean) => void;
  telemetry: TelemetrySnapshot | null;
  onTelemetryUpdate: (snap: TelemetrySnapshot) => void;
  className?: string;
  style?: React.CSSProperties;
}) {
  const agentBrand = pane.kind.type === "agent" ? AGENT_BRAND[pane.kind.agent] : null;
  const focusLabel = isFocusMode ? "Restore split" : "Focus pane";
  const isWebpage = pane.kind.type === "webpage";
  const headerTitle = isWebpage && webpageMeta?.title ? webpageMeta.title : pane.title;
  const headerFaviconUrl = isWebpage ? webpageMeta?.faviconUrl ?? null : null;

  return (
    <section
      aria-label={pane.title}
      data-pane-id={pane.id}
      onMouseDown={onFocus}
      style={{
        ...style,
        background: focused ? "var(--color-bg-surface)" : "var(--color-bg-surface-inactive)",
        border: `1px solid ${
          isDropTarget
            ? "var(--color-accent)"
            : focused
              ? "var(--color-border-focus)"
              : "var(--color-border-subtle)"
        }`,
        outline: isDropTarget ? "2px solid var(--color-accent)" : undefined,
        outlineOffset: isDropTarget ? "-1px" : undefined,
        opacity: isDragging ? 0.72 : 1,
      }}
      className={`pane-enter flex min-w-0 flex-col overflow-hidden rounded-[10px] transition-colors ${className}`}
    >
      <div
        onPointerDown={(e) => {
          if (!canReorder || e.button !== 0) return;
          const target = e.target as HTMLElement | null;
          if (target?.closest("button, input, a")) return;
          onStartDrag(e.clientX, e.clientY);
        }}
        className={`flex h-[34px] shrink-0 items-center justify-between gap-2 px-3 ${
          canReorder ? "cursor-grab active:cursor-grabbing" : ""
        }`}
        style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          {canReorder && (
            <button
              type="button"
              aria-label={`Reorder ${pane.title}`}
              title="Drag to rearrange pane, or press Arrow keys / Home"
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                e.stopPropagation();
                onStartDrag(e.clientX, e.clientY);
              }}
              onKeyDown={(e) => {
                if (onReorderKeyDown(e.key)) {
                  e.preventDefault();
                }
              }}
              className="flex min-h-[24px] min-w-[20px] shrink-0 cursor-grab items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)] active:cursor-grabbing"
              style={{ color: "var(--color-text-muted)" }}
            >
              <GripVertical size={13} aria-hidden="true" />
            </button>
          )}
          <PaneHeaderIcon kind={pane.kind} faviconUrl={headerFaviconUrl} />
          <span
            className="truncate text-[12.5px] font-medium"
            title={headerTitle}
            style={{
              color: focused ? "var(--color-text-primary)" : "var(--color-text-secondary)",
            }}
          >
            {headerTitle}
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

      <div
        className={`min-h-0 flex-1 overflow-hidden ${
          disableBodyPointerEvents ? "pointer-events-none" : ""
        }`}
      >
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
        {pane.kind.type === "webpage" && (
          <WebpageView
            workspaceId={workspaceId}
            paneId={pane.id}
            initialUrl={pane.kind.url}
            onNavigate={onUpdateUrl}
            onTabMetaChange={onWebpageMetaChange}
          />
        )}
      </div>
    </section>
  );
}
