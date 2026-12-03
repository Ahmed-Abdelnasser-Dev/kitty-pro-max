import {
  RATIO_BP_HALF,
  RATIO_BP_MAX,
  RATIO_BP_MIN,
  ROOT_SPLIT_PATH,
  buildPrimarySplitTree,
  clampRatioBp,
  dedupeIds,
} from "./tree";
import type { LayoutNode, SplitAxis } from "./types";

export interface PaneRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DividerHandle {
  path: string;
  axis: SplitAxis;
  x: number;
  y: number;
  length: number;
  ratioBp: number;
  minRatioBp: number;
  maxRatioBp: number;
  totalPx: number;
}

export interface SolvedLayout {
  compact: boolean;
  virtualWidth: number;
  virtualHeight: number;
  paneRects: Record<string, PaneRect>;
  dividers: DividerHandle[];
}

export interface SolveLayoutOptions {
  gapPx?: number;
  minPaneWidth?: number;
  minPaneHeight?: number;
  compactBreakpoint?: number;
}

const DEFAULT_GAP_PX = 8;
const DEFAULT_MIN_PANE_WIDTH = 200;
const DEFAULT_MIN_PANE_HEIGHT = 140;
const DEFAULT_COMPACT_BREAKPOINT = 680;
const COMPACT_MIN_PANE_HEIGHT = 220;

type MeasuredNode =
  | { type: "leaf"; pane_id: string; minW: number; minH: number }
  | {
      type: "split";
      axis: SplitAxis;
      ratio_bp: number;
      minW: number;
      minH: number;
      first: MeasuredNode;
      second: MeasuredNode;
    };

function measureMinDimensions(
  node: LayoutNode,
  minPaneWidth: number,
  minPaneHeight: number,
  gapPx: number
): MeasuredNode {
  if (node.type === "leaf") {
    return {
      type: "leaf",
      pane_id: node.pane_id,
      minW: minPaneWidth,
      minH: minPaneHeight,
    };
  }
  const first = measureMinDimensions(node.first, minPaneWidth, minPaneHeight, gapPx);
  const second = measureMinDimensions(node.second, minPaneWidth, minPaneHeight, gapPx);
  const isCol = node.axis === "col";
  return {
    type: "split",
    axis: node.axis,
    ratio_bp: node.ratio_bp,
    minW: isCol ? first.minW + gapPx + second.minW : Math.max(first.minW, second.minW),
    minH: isCol ? Math.max(first.minH, second.minH) : first.minH + gapPx + second.minH,
    first,
    second,
  };
}

function computeRatioBounds(
  firstMin: number,
  secondMin: number,
  availablePx: number
): { minRatioBp: number; maxRatioBp: number } {
  const rawMinBp = Math.ceil((firstMin / availablePx) * 1000);
  const rawMaxBp = Math.floor(((availablePx - secondMin) / availablePx) * 1000);

  if (rawMinBp > rawMaxBp) {
    const tightBp = clampRatioBp(Math.round((firstMin / availablePx) * 1000));
    return { minRatioBp: tightBp, maxRatioBp: tightBp };
  }

  if (rawMaxBp < RATIO_BP_MIN || rawMinBp > RATIO_BP_MAX) {
    return { minRatioBp: rawMinBp, maxRatioBp: rawMaxBp };
  }

  return {
    minRatioBp: Math.max(RATIO_BP_MIN, rawMinBp),
    maxRatioBp: Math.min(RATIO_BP_MAX, rawMaxBp),
  };
}

function solveCompactStack(
  orderedPaneIds: string[],
  viewportWidth: number,
  viewportHeight: number,
  gapPx: number,
  minPaneHeight: number
): SolvedLayout {
  const virtualWidth = Math.max(1, Math.round(viewportWidth));
  const minStackHeight = Math.max(minPaneHeight, COMPACT_MIN_PANE_HEIGHT);
  const totalGap = gapPx * Math.max(0, orderedPaneIds.length - 1);
  const equalHeight = Math.floor(Math.max(0, Math.round(viewportHeight) - totalGap) / orderedPaneIds.length);
  const paneHeight = Math.max(minStackHeight, equalHeight);

  const paneRects: Record<string, PaneRect> = {};
  orderedPaneIds.forEach((paneId, index) => {
    paneRects[paneId] = {
      x: 0,
      y: index * (paneHeight + gapPx),
      width: virtualWidth,
      height: paneHeight,
    };
  });

  const stackHeight = orderedPaneIds.length * paneHeight + totalGap;
  return {
    compact: true,
    virtualWidth,
    virtualHeight: Math.max(Math.round(viewportHeight), stackHeight),
    paneRects,
    dividers: [],
  };
}

/**
 * Solves pixel Pane rectangles and divider handles for `tree` within `viewport`,
 * enforcing descendant minimum sizes, virtual scroll expansion, and compact stacking.
 */
export function solveLayout(
  tree: LayoutNode | null,
  orderedPaneIds: string[],
  viewport: { width: number; height: number },
  options?: SolveLayoutOptions
): SolvedLayout {
  const gapPx = Math.max(0, Math.round(options?.gapPx ?? DEFAULT_GAP_PX));
  const minPaneWidth = Math.max(1, Math.round(options?.minPaneWidth ?? DEFAULT_MIN_PANE_WIDTH));
  const minPaneHeight = Math.max(1, Math.round(options?.minPaneHeight ?? DEFAULT_MIN_PANE_HEIGHT));
  const compactBreakpoint = options?.compactBreakpoint ?? DEFAULT_COMPACT_BREAKPOINT;
  const ids = dedupeIds(orderedPaneIds);
  const viewportWidth = Math.max(0, Math.round(viewport.width));
  const viewportHeight = Math.max(0, Math.round(viewport.height));

  if (ids.length === 0) {
    return {
      compact: viewport.width < compactBreakpoint,
      virtualWidth: viewportWidth,
      virtualHeight: viewportHeight,
      paneRects: {},
      dividers: [],
    };
  }

  if (viewport.width < compactBreakpoint) {
    return solveCompactStack(ids, viewportWidth, viewportHeight, gapPx, minPaneHeight);
  }

  const effectiveTree = tree ?? buildPrimarySplitTree(ids, 700);
  if (!effectiveTree) {
    return {
      compact: false,
      virtualWidth: viewportWidth,
      virtualHeight: viewportHeight,
      paneRects: {},
      dividers: [],
    };
  }

  const measured = measureMinDimensions(effectiveTree, minPaneWidth, minPaneHeight, gapPx);
  const virtualWidth = Math.max(viewportWidth, measured.minW);
  const virtualHeight = Math.max(viewportHeight, measured.minH);

  const paneRects: Record<string, PaneRect> = {};
  const dividers: DividerHandle[] = [];

  const assignRects = (node: MeasuredNode, rect: PaneRect, path: string) => {
    if (node.type === "leaf") {
      paneRects[node.pane_id] = rect;
      return;
    }

    const isCol = node.axis === "col";
    const totalSpan = isCol ? rect.width : rect.height;
    const availablePx = Math.max(1, totalSpan - gapPx);
    const firstMin = isCol ? node.first.minW : node.first.minH;
    const secondMin = isCol ? node.second.minW : node.second.minH;
    const maxFirstPx = Math.max(firstMin, availablePx - secondMin);

    const { minRatioBp, maxRatioBp } = computeRatioBounds(firstMin, secondMin, availablePx);
    const finiteRatio = Number.isFinite(node.ratio_bp) ? Math.round(node.ratio_bp) : RATIO_BP_HALF;
    const clampedRatioBp = Math.min(maxRatioBp, Math.max(minRatioBp, finiteRatio));
    const desiredFirstPx = Math.round((availablePx * clampedRatioBp) / 1000);
    const firstSize = Math.min(maxFirstPx, Math.max(firstMin, desiredFirstPx));
    const secondSize = Math.max(secondMin, availablePx - firstSize);

    const firstRect: PaneRect = isCol
      ? { x: rect.x, y: rect.y, width: firstSize, height: rect.height }
      : { x: rect.x, y: rect.y, width: rect.width, height: firstSize };

    const secondRect: PaneRect = isCol
      ? { x: rect.x + firstSize + gapPx, y: rect.y, width: secondSize, height: rect.height }
      : { x: rect.x, y: rect.y + firstSize + gapPx, width: rect.width, height: secondSize };

    dividers.push({
      path,
      axis: node.axis,
      x: isCol ? rect.x + firstSize : rect.x,
      y: isCol ? rect.y : rect.y + firstSize,
      length: isCol ? rect.height : rect.width,
      ratioBp: clampedRatioBp,
      minRatioBp,
      maxRatioBp,
      totalPx: availablePx,
    });

    assignRects(node.first, firstRect, `${path}.first`);
    assignRects(node.second, secondRect, `${path}.second`);
  };

  assignRects(measured, { x: 0, y: 0, width: virtualWidth, height: virtualHeight }, ROOT_SPLIT_PATH);

  return {
    compact: false,
    virtualWidth,
    virtualHeight,
    paneRects,
    dividers,
  };
}
