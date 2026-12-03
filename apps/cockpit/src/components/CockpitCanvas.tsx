import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AlertCircle, GripVertical, Maximize2, Minimize2, X } from "lucide-react";
import type { DesktopPane, DesktopWorkspace, LayoutNode, PaneKind, TelemetrySnapshot } from "../types";
import {
  ROOT_SPLIT_PATH,
  clampRatioBp,
  getVisualLeafOrder,
  hitTestDropZone,
  normalizeTree,
  solveLayout,
  updateSplitRatio,
  type DividerHandle,
  type DropPreview,
  type DropTarget,
  type PaneRect,
  type SplitAxis,
  type ViewportSize,
} from "../layout";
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
  layoutTree?: LayoutNode | null;
  splitRatio?: number;
  onSplitRatioChange?: (pct: number) => void;
  onUpdateSplitRatio?: (splitPath: string, ratioBp: number) => void;
  onResetSplitRatio?: (splitPath: string) => void;
  onDropPane?: (sourcePaneId: string, target: DropTarget) => void;
  onLayoutInteractingChange?: (interacting: boolean) => void;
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

const DEFAULT_VIEWPORT: ViewportSize = { width: 1200, height: 800 };
const DIVIDER_HIT_THICKNESS_PX = 12;
const DIVIDER_GAP_PX = 8;
const DIVIDER_HIT_OFFSET_PX = (DIVIDER_HIT_THICKNESS_PX - DIVIDER_GAP_PX) / 2;

function measureElementSize(el: HTMLElement): ViewportSize | null {
  const width = Math.round(el.clientWidth || el.getBoundingClientRect().width);
  const height = Math.round(el.clientHeight || el.getBoundingClientRect().height);
  if (width > 0 && height > 0) {
    return { width, height };
  }
  return null;
}

function readDomPaneRects(root: HTMLElement): {
  paneRects: Record<string, PaneRect>;
  bounds: ViewportSize;
} | null {
  const nodes = root.querySelectorAll<HTMLElement>("[data-pane-id]");
  const paneRects: Record<string, PaneRect> = {};
  let maxRight = 0;
  let maxBottom = 0;
  let foundPositive = false;

  for (const node of nodes) {
    const id = node.dataset.paneId;
    if (!id) continue;
    const rect = node.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0) {
      foundPositive = true;
      paneRects[id] = {
        x: rect.left,
        y: rect.top,
        width: rect.width,
        height: rect.height,
      };
      maxRight = Math.max(maxRight, rect.right);
      maxBottom = Math.max(maxBottom, rect.bottom);
    }
  }

  if (!foundPositive) return null;
  return {
    paneRects,
    bounds: { width: Math.max(1, maxRight), height: Math.max(1, maxBottom) },
  };
}

export function CockpitCanvas({
  workspace,
  visiblePanes,
  layoutTree,
  splitRatio,
  onSplitRatioChange,
  onUpdateSplitRatio,
  onResetSplitRatio,
  onDropPane,
  onLayoutInteractingChange,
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
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const [viewportSize, setViewportSize] = useState<ViewportSize>(DEFAULT_VIEWPORT);

  const activeDividerRef = useRef<{
    path: string;
    axis: SplitAxis;
    startClientPos: number;
    startRatioBp: number;
    minRatioBp: number;
    maxRatioBp: number;
    totalPx: number;
  } | null>(null);
  const [activeDividerPath, setActiveDividerPath] = useState<string | null>(null);

  const dragRef = useRef<{
    paneId: string;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const [draggingPaneId, setDraggingPaneId] = useState<string | null>(null);
  const [dragPointer, setDragPointer] = useState<{ x: number; y: number } | null>(null);
  const [dropPreview, setDropPreview] = useState<DropPreview | null>(null);
  const [webpageMetaByPaneId, setWebpageMetaByPaneId] = useState<
    Record<string, { title: string; faviconUrl: string | null }>
  >({});

  const hasPanes = Boolean(workspace && visiblePanes.length > 0);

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
    const el = viewportRef.current;
    if (!el) return;

    const initial = measureElementSize(el);
    if (initial) {
      setViewportSize(initial);
    }

    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      const nextWidth = Math.round(entry?.contentRect.width ?? 0);
      const nextHeight = Math.round(entry?.contentRect.height ?? 0);
      const next =
        nextWidth > 0 && nextHeight > 0
          ? { width: nextWidth, height: nextHeight }
          : measureElementSize(el);
      if (!next) return;
      setViewportSize((prev) =>
        prev.width === next.width && prev.height === next.height ? prev : next
      );
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [hasPanes]);

  const visiblePaneIds = useMemo(() => visiblePanes.map((pane) => pane.id), [visiblePanes]);
  const rawTree = layoutTree !== undefined ? layoutTree : workspace?.layout_tree;

  const effectiveTree = useMemo(() => {
    if (!workspace || visiblePaneIds.length === 0) return null;
    let normalized = normalizeTree(rawTree, visiblePaneIds, workspace.layout, viewportSize);
    if (
      normalized &&
      !rawTree &&
      splitRatio !== undefined &&
      normalized.type === "split"
    ) {
      normalized = updateSplitRatio(normalized, ROOT_SPLIT_PATH, splitRatio * 10);
    }
    return normalized;
  }, [workspace, rawTree, visiblePaneIds, viewportSize, splitRatio]);

  const visualOrderIds = useMemo(
    () => getVisualLeafOrder(effectiveTree, visiblePanes),
    [effectiveTree, visiblePanes]
  );

  const visualIndexMap = useMemo(() => {
    const map = new Map<string, number>();
    visualOrderIds.forEach((id, index) => map.set(id, index));
    return map;
  }, [visualOrderIds]);

  const solved = useMemo(
    () => solveLayout(effectiveTree, visualOrderIds, viewportSize),
    [effectiveTree, visualOrderIds, viewportSize]
  );

  // Keep DOM order independent of visual order so rearranging never remounts Panes.
  const stablePanes = useMemo(
    () => [...visiblePanes].sort((a, b) => a.id.localeCompare(b.id)),
    [visiblePanes]
  );

  const defaultRatio = workspace?.layout === "split50_50" ? 50 : 70;
  const onSplitRatioChangeRef = useRef(onSplitRatioChange);
  onSplitRatioChangeRef.current = onSplitRatioChange;
  const onUpdateSplitRatioRef = useRef(onUpdateSplitRatio);
  onUpdateSplitRatioRef.current = onUpdateSplitRatio;
  const onResetSplitRatioRef = useRef(onResetSplitRatio);
  onResetSplitRatioRef.current = onResetSplitRatio;
  const onDropPaneRef = useRef(onDropPane);
  onDropPaneRef.current = onDropPane;
  const onSwapPanesRef = useRef(onSwapPanes);
  onSwapPanesRef.current = onSwapPanes;
  const solvedRef = useRef(solved);
  solvedRef.current = solved;
  const viewportSizeRef = useRef(viewportSize);
  viewportSizeRef.current = viewportSize;
  const visiblePaneCountRef = useRef(visiblePanes.length);
  visiblePaneCountRef.current = visiblePanes.length;

  const commitDividerRatio = useCallback(
    (path: string, ratioBp: number, minRatioBp: number, maxRatioBp: number) => {
      const clamped = clampRatioBp(Math.min(maxRatioBp, Math.max(minRatioBp, Math.round(ratioBp))));
      if (onUpdateSplitRatioRef.current) {
        onUpdateSplitRatioRef.current(path, clamped);
      } else if (path === ROOT_SPLIT_PATH) {
        onSplitRatioChangeRef.current?.(Math.round(clamped / 10));
      }
    },
    []
  );

  const resetDividerRatio = useCallback(
    (path: string) => {
      if (onResetSplitRatioRef.current) {
        onResetSplitRatioRef.current(path);
      } else if (path === ROOT_SPLIT_PATH) {
        onSplitRatioChangeRef.current?.(defaultRatio);
      }
    },
    [defaultRatio]
  );

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const active = activeDividerRef.current;
      if (!active) return;
      const currentPos = active.axis === "col" ? e.clientX : e.clientY;
      const deltaPx = currentPos - active.startClientPos;
      const deltaBp = (deltaPx / Math.max(1, active.totalPx)) * 1000;
      commitDividerRatio(
        active.path,
        active.startRatioBp + deltaBp,
        active.minRatioBp,
        active.maxRatioBp
      );
    };

    const endDividerDrag = () => {
      if (!activeDividerRef.current) return;
      activeDividerRef.current = null;
      setActiveDividerPath(null);
    };

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", endDividerDrag);
    window.addEventListener("pointercancel", endDividerDrag);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", endDividerDrag);
      window.removeEventListener("pointercancel", endDividerDrag);
    };
  }, [commitDividerRatio]);

  const computeDropPreview = useCallback(
    (clientX: number, clientY: number, sourcePaneId: string): DropPreview | null => {
      const viewportEl = viewportRef.current;
      const viewportRect = viewportEl?.getBoundingClientRect();
      const paneCount = visiblePaneCountRef.current;

      let pointerX = clientX;
      let pointerY = clientY;
      let scrollLeft = 0;
      let scrollTop = 0;
      let viewportWidth = viewportSizeRef.current.width;
      let viewportHeight = viewportSizeRef.current.height;
      let paneRects = solvedRef.current.paneRects;

      if (viewportEl && viewportRect && viewportRect.width > 0 && viewportRect.height > 0) {
        pointerX = clientX - viewportRect.left;
        pointerY = clientY - viewportRect.top;
        scrollLeft = viewportEl.scrollLeft;
        scrollTop = viewportEl.scrollTop;
        viewportWidth = viewportEl.clientWidth || viewportRect.width;
        viewportHeight = viewportEl.clientHeight || viewportRect.height;
      } else if (canvasRef.current) {
        const domRects = readDomPaneRects(canvasRef.current);
        if (domRects) {
          paneRects = domRects.paneRects;
          viewportWidth = domRects.bounds.width;
          viewportHeight = domRects.bounds.height;
        }
      }

      const preview = hitTestDropZone({
        pointerX,
        pointerY,
        scrollLeft,
        scrollTop,
        viewportWidth,
        viewportHeight,
        sourcePaneId,
        paneRects,
        paneCount,
      });
      if (!preview) return null;

      if (!onDropPaneRef.current) {
        if (preview.target.kind === "canvas-edge") return null;
        if (preview.target.kind === "pane-edge") {
          const targetId = preview.target.targetPaneId;
          return {
            target: { kind: "swap", targetPaneId: targetId },
            rect: paneRects[targetId] ?? preview.rect,
            label: "Swap",
          };
        }
      }

      return preview;
    },
    []
  );

  useEffect(() => {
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
      setDragPointer({ x: e.clientX, y: e.clientY });
      setDropPreview(computeDropPreview(e.clientX, e.clientY, current.paneId));
    };

    const finishDrag = (e: PointerEvent, commit: boolean) => {
      const current = dragRef.current;
      if (!current) return;
      dragRef.current = null;
      if (commit && current.active) {
        const preview = computeDropPreview(e.clientX, e.clientY, current.paneId);
        if (preview) {
          if (onDropPaneRef.current) {
            onDropPaneRef.current(current.paneId, preview.target);
          } else if (preview.target.kind === "swap") {
            onSwapPanesRef.current?.(current.paneId, preview.target.targetPaneId);
          }
        }
      }
      setDraggingPaneId(null);
      setDragPointer(null);
      setDropPreview(null);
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
  }, [computeDropPreview]);

  const isReordering = draggingPaneId !== null;
  const isInteracting = isReordering || activeDividerPath !== null;

  const prevInteractingRef = useRef(false);
  useEffect(() => {
    if (prevInteractingRef.current !== isInteracting) {
      prevInteractingRef.current = isInteracting;
      onLayoutInteractingChange?.(isInteracting);
    }
  }, [isInteracting, onLayoutInteractingChange]);

  const draggingPane = useMemo(
    () => (draggingPaneId ? visiblePanes.find((p) => p.id === draggingPaneId) ?? null : null),
    [draggingPaneId, visiblePanes]
  );

  const handleKeyboardReorder = (paneId: string, key: string): boolean => {
    if (visualOrderIds.length <= 1 || (!onDropPane && !onSwapPanes)) return false;
    const paneIndex = visualOrderIds.indexOf(paneId);
    if (paneIndex < 0) return false;

    let targetIdx: number | null = null;
    if (key === "ArrowLeft" || key === "ArrowUp") {
      targetIdx = paneIndex > 0 ? paneIndex - 1 : null;
    } else if (key === "ArrowRight" || key === "ArrowDown") {
      targetIdx = paneIndex < visualOrderIds.length - 1 ? paneIndex + 1 : null;
    } else if (key === "Home") {
      targetIdx = paneIndex > 0 ? 0 : null;
    }
    if (targetIdx === null) return false;

    const targetId = visualOrderIds[targetIdx];
    if (targetId && targetId !== paneId) {
      if (onDropPane) {
        onDropPane(paneId, { kind: "swap", targetPaneId: targetId });
      } else {
        onSwapPanes?.(paneId, targetId);
      }
    }
    return true;
  };

  const handleDividerKeyDown = (divider: DividerHandle, e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 100 : 50;
    const decKey = divider.axis === "col" ? "ArrowLeft" : "ArrowUp";
    const incKey = divider.axis === "col" ? "ArrowRight" : "ArrowDown";

    if (e.key === decKey) {
      e.preventDefault();
      commitDividerRatio(divider.path, divider.ratioBp - step, divider.minRatioBp, divider.maxRatioBp);
    } else if (e.key === incKey) {
      e.preventDefault();
      commitDividerRatio(divider.path, divider.ratioBp + step, divider.minRatioBp, divider.maxRatioBp);
    } else if (e.key === "Home") {
      e.preventDefault();
      commitDividerRatio(divider.path, divider.minRatioBp, divider.minRatioBp, divider.maxRatioBp);
    } else if (e.key === "End") {
      e.preventDefault();
      commitDividerRatio(divider.path, divider.maxRatioBp, divider.minRatioBp, divider.maxRatioBp);
    } else if (e.key === "Enter") {
      e.preventDefault();
      resetDividerRatio(divider.path);
    }
  };

  const isFocusMode = visiblePanes.length === 1 && workspace?.layout === "focus";
  const prevCanvasContextRef = useRef<{
    workspaceId: string | undefined;
    isFocusMode: boolean;
  }>({
    workspaceId: workspace?.id,
    isFocusMode,
  });

  useEffect(() => {
    const prev = prevCanvasContextRef.current;
    prevCanvasContextRef.current = { workspaceId: workspace?.id, isFocusMode };
    const switchedWorkspace =
      prev.workspaceId !== undefined && prev.workspaceId !== workspace?.id;
    const toggledFocus =
      prev.workspaceId === workspace?.id && prev.isFocusMode !== isFocusMode;
    if (!switchedWorkspace && !toggledFocus) {
      return;
    }
    activeDividerRef.current = null;
    dragRef.current = null;
    setActiveDividerPath(null);
    setDraggingPaneId(null);
    setDragPointer(null);
    setDropPreview(null);
  }, [workspace?.id, isFocusMode]);

  const singleDivider = solved.dividers.length === 1;

  return (
    <main
      ref={canvasRef}
      aria-label="Cockpit canvas"
      data-layout-interacting={isInteracting ? "true" : undefined}
      className={`relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden p-2.5 ${
        isInteracting ? "select-none" : ""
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
        <div
          ref={viewportRef}
          className={`relative min-h-0 min-w-0 flex-1 ${
            solved.compact ? "overflow-y-auto overflow-x-hidden" : "overflow-auto"
          }`}
        >
          <div
            data-testid="cockpit-stage"
            className={solved.compact ? "relative flex min-h-full w-full flex-col gap-2" : "relative"}
            style={
              solved.compact
                ? undefined
                : { width: solved.virtualWidth, height: solved.virtualHeight }
            }
          >
            {stablePanes.map((pane) => {
              const rect = solved.paneRects[pane.id];
              const focused =
                visiblePanes.length === 1 || workspace.focused_pane_id === pane.id;
              const isDropTarget =
                isReordering &&
                dropPreview?.target.kind === "swap" &&
                dropPreview.target.targetPaneId === pane.id;

              const paneStyle: React.CSSProperties = solved.compact
                ? {
                    order: visualIndexMap.get(pane.id) ?? 0,
                    minHeight: 220,
                    height: rect?.height,
                  }
                : {
                    position: "absolute",
                    left: rect?.x ?? 0,
                    top: rect?.y ?? 0,
                    width: rect?.width ?? viewportSize.width,
                    height: rect?.height ?? viewportSize.height,
                  };

              const paneClassName = solved.compact
                ? "min-h-[220px] w-full flex-1 transition-colors"
                : activeDividerPath === null
                  ? "pane-rect-animated"
                  : "transition-colors";

              return (
                <PaneContainer
                  key={pane.id}
                  pane={pane}
                  workspaceId={workspace.id}
                  webpageMeta={webpageMetaByPaneId[pane.id]}
                  onWebpageMetaChange={(meta) => handleWebpageMetaChange(pane.id, meta)}
                  focused={focused}
                  theme={theme}
                  rootDir={workspace.root_dir ?? "."}
                  isFocusMode={isFocusMode}
                  canReorder={visiblePanes.length > 1}
                  isDragging={draggingPaneId === pane.id}
                  isDropTarget={isDropTarget}
                  disableBodyPointerEvents={isInteracting}
                  onStartDrag={(clientX, clientY) => {
                    if (visiblePanes.length <= 1) return;
                    dragRef.current = {
                      paneId: pane.id,
                      startX: clientX,
                      startY: clientY,
                      active: false,
                    };
                  }}
                  onReorderKeyDown={(key) => handleKeyboardReorder(pane.id, key)}
                  onFocus={() => onFocusPane(pane.id)}
                  onToggleFocus={onToggleFocus}
                  onClose={() => onClosePane(pane)}
                  onOpenFile={onOpenFile}
                  onUpdateUrl={
                    onUpdatePaneUrl ? (url) => onUpdatePaneUrl(pane.id, url) : undefined
                  }
                  onDirtyChange={(dirty) => onDirtyChange(pane.id, dirty)}
                  telemetry={telemetry}
                  onTelemetryUpdate={onTelemetryUpdate}
                  className={paneClassName}
                  style={paneStyle}
                />
              );
            })}

            {!solved.compact &&
              solved.dividers.map((divider) => {
                const isCol = divider.axis === "col";
                const isActive = activeDividerPath === divider.path;
                const ariaLabel = singleDivider
                  ? "Resize panes"
                  : `Resize ${isCol ? "columns" : "rows"} (${divider.path})`;
                return (
                  <div
                    key={divider.path}
                    role="separator"
                    tabIndex={0}
                    data-divider-path={divider.path}
                    aria-label={ariaLabel}
                    aria-orientation={isCol ? "vertical" : "horizontal"}
                    aria-valuenow={Math.round(divider.ratioBp / 10)}
                    aria-valuemin={Math.round(divider.minRatioBp / 10)}
                    aria-valuemax={Math.round(divider.maxRatioBp / 10)}
                    title={
                      isCol
                        ? "Drag or use Left/Right arrows to resize (Enter to reset)"
                        : "Drag or use Up/Down arrows to resize (Enter to reset)"
                    }
                    onPointerDown={(e) => {
                      if (e.button !== 0) return;
                      e.preventDefault();
                      e.stopPropagation();
                      activeDividerRef.current = {
                        path: divider.path,
                        axis: divider.axis,
                        startClientPos: isCol ? e.clientX : e.clientY,
                        startRatioBp: divider.ratioBp,
                        minRatioBp: divider.minRatioBp,
                        maxRatioBp: divider.maxRatioBp,
                        totalPx: divider.totalPx,
                      };
                      setActiveDividerPath(divider.path);
                    }}
                    onDoubleClick={() => resetDividerRatio(divider.path)}
                    onKeyDown={(e) => handleDividerKeyDown(divider, e)}
                    style={{
                      left: isCol ? divider.x - DIVIDER_HIT_OFFSET_PX : divider.x,
                      top: isCol ? divider.y : divider.y - DIVIDER_HIT_OFFSET_PX,
                      width: isCol ? DIVIDER_HIT_THICKNESS_PX : divider.length,
                      height: isCol ? divider.length : DIVIDER_HIT_THICKNESS_PX,
                    }}
                    className={`group absolute z-10 flex items-center justify-center rounded-[4px] focus-visible:outline-2 focus-visible:outline-[var(--color-accent)] focus-visible:outline-offset-[-2px] ${
                      isCol ? "cursor-col-resize" : "cursor-row-resize"
                    }`}
                  >
                    <div
                      className={`${
                        isCol ? "h-10 w-[2px]" : "h-[2px] w-10"
                      } rounded-full bg-[var(--color-border-strong)] transition-colors group-hover:bg-[var(--color-accent)] group-focus-visible:bg-[var(--color-accent)]`}
                      style={isActive ? { background: "var(--color-accent)" } : undefined}
                    />
                  </div>
                );
              })}

            {isReordering && dropPreview && (
              <div
                data-testid="drop-zone-ghost"
                className="drop-zone-ghost pointer-events-none absolute z-20 flex items-center justify-center rounded-[10px]"
                style={{
                  left: dropPreview.rect.x,
                  top: dropPreview.rect.y,
                  width: dropPreview.rect.width,
                  height: dropPreview.rect.height,
                  border: "2px dashed var(--color-accent)",
                  background: "rgba(59, 130, 246, 0.14)",
                }}
              >
                <span
                  className="rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium shadow-sm"
                  style={{
                    background: "var(--color-bg-surface)",
                    border: "1px solid var(--color-accent)",
                    color: "var(--color-text-primary)",
                  }}
                >
                  {dropPreview.label}
                </span>
              </div>
            )}
          </div>
        </div>
      )}

      {draggingPane && dragPointer && (
        <div
          role="status"
          aria-live="polite"
          data-testid="pane-drag-ghost"
          className="drag-ghost-enter pointer-events-none fixed z-50 flex max-w-[260px] flex-col gap-0.5 rounded-[8px] px-3 py-2 shadow-xl"
          style={{
            left: Math.max(8, Math.min(dragPointer.x + 14, Math.max(8, window.innerWidth - 260))),
            top: Math.max(8, Math.min(dragPointer.y + 14, Math.max(8, window.innerHeight - 64))),
            background: "var(--color-bg-surface)",
            border: "1px solid var(--color-accent)",
            color: "var(--color-text-primary)",
          }}
        >
          <div className="flex items-center gap-1.5">
            <PaneKindIcon kind={draggingPane.kind} />
            <span className="truncate text-[12.5px] font-medium">{draggingPane.title}</span>
          </div>
          <span className="text-[11px]" style={{ color: "var(--color-text-muted)" }}>
            Drop on edge to split, center to swap
          </span>
        </div>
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
      className={`pane-enter flex min-w-0 flex-col overflow-hidden rounded-[10px] ${className}`}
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
              className="flex min-h-[24px] min-w-[24px] shrink-0 cursor-grab items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)] active:cursor-grabbing"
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
