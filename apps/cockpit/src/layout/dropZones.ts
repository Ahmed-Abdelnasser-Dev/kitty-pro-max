import type { PaneRect } from "./solver";
import { clampRatioBp } from "./tree";
import type { DropEdge, DropTarget } from "./types";

export interface DropPreview {
  target: DropTarget;
  rect: PaneRect;
  label: string;
}

export interface HitTestDropZoneParams {
  pointerX: number;
  pointerY: number;
  scrollLeft: number;
  scrollTop: number;
  viewportWidth: number;
  viewportHeight: number;
  sourcePaneId: string;
  paneRects: Record<string, PaneRect>;
  paneCount: number;
}

const CANVAS_EDGE_PX = 24;
const PANE_EDGE_FRACTION = 0.28;

const CANVAS_EDGE_LABELS: Record<DropEdge, string> = {
  top: "Split Top (Full Width)",
  bottom: "Split Bottom (Full Width)",
  left: "Split Left (Full Height)",
  right: "Split Right (Full Height)",
};

const PANE_EDGE_LABELS: Record<DropEdge, string> = {
  top: "Split Top",
  bottom: "Split Bottom",
  left: "Split Left",
  right: "Split Right",
};

function splitPreviewRect(bounds: PaneRect, edge: DropEdge, fraction: number): PaneRect {
  switch (edge) {
    case "top":
      return {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: Math.round(bounds.height * fraction),
      };
    case "bottom": {
      const height = Math.round(bounds.height * fraction);
      return {
        x: bounds.x,
        y: bounds.y + bounds.height - height,
        width: bounds.width,
        height,
      };
    }
    case "left":
      return {
        x: bounds.x,
        y: bounds.y,
        width: Math.round(bounds.width * fraction),
        height: bounds.height,
      };
    case "right": {
      const width = Math.round(bounds.width * fraction);
      return {
        x: bounds.x + bounds.width - width,
        y: bounds.y,
        width,
        height: bounds.height,
      };
    }
  }
}

function getContentBounds(
  paneRects: Record<string, PaneRect>,
  viewportWidth: number,
  viewportHeight: number
): PaneRect {
  let width = viewportWidth;
  let height = viewportHeight;
  for (const rect of Object.values(paneRects)) {
    width = Math.max(width, rect.x + rect.width);
    height = Math.max(height, rect.y + rect.height);
  }
  return { x: 0, y: 0, width, height };
}

function pickSmallest<T extends { score: number }>(candidates: T[]): T | null {
  let best: T | null = null;
  for (const candidate of candidates) {
    if (!best || candidate.score < best.score) {
      best = candidate;
    }
  }
  return best;
}

/**
 * Hit-tests the dragged pointer against outer 24px canvas edges, 28% Pane edges,
 * and Pane center swap zones, returning the drop target and ghost preview rect.
 */
export function hitTestDropZone(params: HitTestDropZoneParams): DropPreview | null {
  const {
    pointerX,
    pointerY,
    scrollLeft,
    scrollTop,
    viewportWidth,
    viewportHeight,
    sourcePaneId,
    paneRects,
    paneCount,
  } = params;

  if (
    paneCount < 2 ||
    viewportWidth <= 0 ||
    viewportHeight <= 0 ||
    pointerX < 0 ||
    pointerY < 0 ||
    pointerX > viewportWidth ||
    pointerY > viewportHeight
  ) {
    return null;
  }

  const canvasEdgeCandidates: Array<{ edge: DropEdge; score: number }> = [
    { edge: "top" as const, score: pointerY },
    { edge: "bottom" as const, score: viewportHeight - pointerY },
    { edge: "left" as const, score: pointerX },
    { edge: "right" as const, score: viewportWidth - pointerX },
  ].filter((item) => item.score <= CANVAS_EDGE_PX);

  const bestCanvasEdge = pickSmallest(canvasEdgeCandidates);
  if (bestCanvasEdge) {
    const contentBounds = getContentBounds(paneRects, viewportWidth, viewportHeight);
    const stripFraction = clampRatioBp(Math.round(1000 / Math.max(2, paneCount))) / 1000;
    return {
      target: { kind: "canvas-edge", edge: bestCanvasEdge.edge },
      rect: splitPreviewRect(contentBounds, bestCanvasEdge.edge, stripFraction),
      label: CANVAS_EDGE_LABELS[bestCanvasEdge.edge],
    };
  }

  const contentX = pointerX + scrollLeft;
  const contentY = pointerY + scrollTop;

  const hovered = Object.entries(paneRects).find(
    ([, rect]) =>
      contentX >= rect.x &&
      contentX <= rect.x + rect.width &&
      contentY >= rect.y &&
      contentY <= rect.y + rect.height
  );

  if (!hovered) return null;
  const [targetPaneId, rect] = hovered;
  if (targetPaneId === sourcePaneId || rect.width <= 0 || rect.height <= 0) {
    return null;
  }

  const paneEdgeCandidates: Array<{ edge: DropEdge; score: number }> = [
    { edge: "top" as const, score: (contentY - rect.y) / rect.height },
    { edge: "bottom" as const, score: (rect.y + rect.height - contentY) / rect.height },
    { edge: "left" as const, score: (contentX - rect.x) / rect.width },
    { edge: "right" as const, score: (rect.x + rect.width - contentX) / rect.width },
  ].filter((item) => item.score <= PANE_EDGE_FRACTION);

  const bestPaneEdge = pickSmallest(paneEdgeCandidates);
  if (bestPaneEdge) {
    return {
      target: { kind: "pane-edge", targetPaneId, edge: bestPaneEdge.edge },
      rect: splitPreviewRect(rect, bestPaneEdge.edge, 0.5),
      label: PANE_EDGE_LABELS[bestPaneEdge.edge],
    };
  }

  return {
    target: { kind: "swap", targetPaneId },
    rect: { ...rect },
    label: "Swap",
  };
}
