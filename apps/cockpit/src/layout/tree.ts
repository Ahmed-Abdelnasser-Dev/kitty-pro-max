import type { DesktopPane, LayoutPreset } from "../types";
import type { DropEdge, DropTarget, LayoutNode, SplitAxis, ViewportSize } from "./types";

export const RATIO_BP_MIN = 100;
export const RATIO_BP_MAX = 900;
export const RATIO_BP_HALF = 500;
export const ROOT_SPLIT_PATH = "root";

/** Clamps a basis-points split ratio into the wire-safe 100..=900 range. */
export function clampRatioBp(ratioBp: number): number {
  if (!Number.isFinite(ratioBp)) return RATIO_BP_HALF;
  return Math.round(Math.min(RATIO_BP_MAX, Math.max(RATIO_BP_MIN, ratioBp)));
}

/** Deduplicates IDs while preserving first-seen order. */
export function dedupeIds(ids: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const id of ids) {
    if (!seen.has(id)) {
      seen.add(id);
      out.push(id);
    }
  }
  return out;
}

/**
 * Builds a proportional chain of splits along one axis so every node in `nodes`
 * receives an equal share (1 / nodes.length) of the axis span.
 */
export function buildProportionalChain(axis: SplitAxis, nodes: LayoutNode[]): LayoutNode {
  if (nodes.length === 0) {
    throw new Error("buildProportionalChain requires at least one node");
  }
  if (nodes.length === 1) return nodes[0];
  return {
    type: "split",
    axis,
    ratio_bp: clampRatioBp(Math.round(1000 / nodes.length)),
    first: nodes[0],
    second: buildProportionalChain(axis, nodes.slice(1)),
  };
}

/** Builds the primary-left + stacked-right legacy split tree for `paneIds`. */
export function buildPrimarySplitTree(paneIds: string[], primaryRatioBp: number): LayoutNode | null {
  const unique = dedupeIds(paneIds);
  if (unique.length === 0) return null;
  if (unique.length === 1) return { type: "leaf", pane_id: unique[0] };
  const rightLeaves: LayoutNode[] = unique.slice(1).map((pane_id) => ({
    type: "leaf",
    pane_id,
  }));
  return {
    type: "split",
    axis: "col",
    ratio_bp: clampRatioBp(primaryRatioBp),
    first: { type: "leaf", pane_id: unique[0] },
    second: buildProportionalChain("row", rightLeaves),
  };
}

/**
 * Returns Pane IDs in top-left to bottom-right pre-order traversal of `tree`,
 * falling back to `panes` order for any missing Panes or when `tree` is null.
 */
export function getVisualLeafOrder(tree: LayoutNode | null, panes: DesktopPane[]): string[] {
  const paneIds = dedupeIds(panes.map((pane) => pane.id));
  if (paneIds.length === 0) return [];
  if (!tree) return paneIds;

  const valid = new Set(paneIds);
  const ordered: string[] = [];
  const seen = new Set<string>();

  const walk = (node: LayoutNode) => {
    if (node.type === "leaf") {
      if (valid.has(node.pane_id) && !seen.has(node.pane_id)) {
        seen.add(node.pane_id);
        ordered.push(node.pane_id);
      }
      return;
    }
    walk(node.first);
    walk(node.second);
  };

  walk(tree);
  for (const id of paneIds) {
    if (!seen.has(id)) {
      ordered.push(id);
    }
  }
  return ordered;
}

function containsPane(tree: LayoutNode, paneId: string): boolean {
  if (tree.type === "leaf") return tree.pane_id === paneId;
  return containsPane(tree.first, paneId) || containsPane(tree.second, paneId);
}

interface LeafMeasure {
  paneId: string;
  width: number;
  height: number;
  area: number;
}

function findLargestLeaf(tree: LayoutNode, viewport: ViewportSize): LeafMeasure {
  let best: LeafMeasure | null = null;

  const walk = (node: LayoutNode, width: number, height: number) => {
    if (node.type === "leaf") {
      const area = width * height;
      // Tie-break with >= so equal-area splits expand the right/bottom side first (1+2 -> 2x2).
      if (!best || area >= best.area) {
        best = { paneId: node.pane_id, width, height, area };
      }
      return;
    }

    const ratio = clampRatioBp(node.ratio_bp) / 1000;
    if (node.axis === "col") {
      const firstWidth = width * ratio;
      walk(node.first, firstWidth, height);
      walk(node.second, width - firstWidth, height);
    } else {
      const firstHeight = height * ratio;
      walk(node.first, width, firstHeight);
      walk(node.second, width, height - firstHeight);
    }
  };

  walk(tree, Math.max(1, viewport.width), Math.max(1, viewport.height));
  return best!;
}

function replaceLeaf(
  node: LayoutNode,
  targetPaneId: string,
  replacement: LayoutNode
): LayoutNode {
  if (node.type === "leaf") {
    return node.pane_id === targetPaneId ? replacement : node;
  }
  const nextFirst = replaceLeaf(node.first, targetPaneId, replacement);
  const nextSecond = replaceLeaf(node.second, targetPaneId, replacement);
  if (nextFirst === node.first && nextSecond === node.second) return node;
  return { ...node, first: nextFirst, second: nextSecond };
}

/**
 * Inserts `newPaneId` by splitting the largest visible leaf along its longest axis at 50/50.
 * Existing split ratios remain untouched.
 */
export function insertPaneAuto(
  tree: LayoutNode | null,
  newPaneId: string,
  viewport: ViewportSize
): LayoutNode {
  if (!tree) {
    return { type: "leaf", pane_id: newPaneId };
  }
  if (containsPane(tree, newPaneId)) {
    return tree;
  }

  const target = findLargestLeaf(tree, viewport);
  const axis: SplitAxis = target.width >= target.height ? "col" : "row";
  return replaceLeaf(tree, target.paneId, {
    type: "split",
    axis,
    ratio_bp: RATIO_BP_HALF,
    first: { type: "leaf", pane_id: target.paneId },
    second: { type: "leaf", pane_id: newPaneId },
  });
}

/** Removes `paneId` from `tree` and promotes its sibling subtree in place. */
export function removePaneFromTree(tree: LayoutNode | null, paneId: string): LayoutNode | null {
  if (!tree) return null;
  if (tree.type === "leaf") {
    return tree.pane_id === paneId ? null : tree;
  }
  const nextFirst = removePaneFromTree(tree.first, paneId);
  const nextSecond = removePaneFromTree(tree.second, paneId);
  if (!nextFirst && !nextSecond) return null;
  if (!nextFirst) return nextSecond;
  if (!nextSecond) return nextFirst;
  if (nextFirst === tree.first && nextSecond === tree.second) return tree;
  return { ...tree, first: nextFirst, second: nextSecond };
}

function pruneAndClampTree(
  node: LayoutNode,
  validIds: Set<string>,
  seen: Set<string>
): LayoutNode | null {
  if (node.type === "leaf") {
    if (!validIds.has(node.pane_id) || seen.has(node.pane_id)) {
      return null;
    }
    seen.add(node.pane_id);
    return node;
  }
  const nextFirst = pruneAndClampTree(node.first, validIds, seen);
  const nextSecond = pruneAndClampTree(node.second, validIds, seen);
  if (!nextFirst && !nextSecond) return null;
  if (!nextFirst) return nextSecond;
  if (!nextSecond) return nextFirst;
  return {
    type: "split",
    axis: node.axis,
    ratio_bp: clampRatioBp(node.ratio_bp),
    first: nextFirst,
    second: nextSecond,
  };
}

/**
 * Reconciles `tree` against `paneIds`, pruning stale leaves, inserting missing Panes,
 * or synthesizing a legacy tree from `fallbackLayout` when `tree` is null/undefined.
 */
export function normalizeTree(
  tree: LayoutNode | null | undefined,
  paneIds: string[],
  fallbackLayout: LayoutPreset,
  viewport: ViewportSize
): LayoutNode | null {
  const uniqueIds = dedupeIds(paneIds);
  if (uniqueIds.length === 0) return null;

  if (!tree) {
    const ratioBp = fallbackLayout === "split50_50" ? RATIO_BP_HALF : 700;
    return buildPrimarySplitTree(uniqueIds, ratioBp);
  }

  const validSet = new Set(uniqueIds);
  const seen = new Set<string>();
  let current = pruneAndClampTree(tree, validSet, seen);

  for (const id of uniqueIds) {
    if (!seen.has(id)) {
      seen.add(id);
      current = insertPaneAuto(current, id, viewport);
    }
  }
  return current;
}

function swapLeaves(node: LayoutNode, a: string, b: string): LayoutNode {
  if (node.type === "leaf") {
    if (node.pane_id === a) return { type: "leaf", pane_id: b };
    if (node.pane_id === b) return { type: "leaf", pane_id: a };
    return node;
  }
  const nextFirst = swapLeaves(node.first, a, b);
  const nextSecond = swapLeaves(node.second, a, b);
  if (nextFirst === node.first && nextSecond === node.second) return node;
  return { ...node, first: nextFirst, second: nextSecond };
}

function edgeToAxis(edge: DropEdge): SplitAxis {
  return edge === "top" || edge === "bottom" ? "row" : "col";
}

function wrapWithEdge(
  existing: LayoutNode,
  incoming: LayoutNode,
  edge: DropEdge,
  stripRatioBp: number
): LayoutNode {
  const axis = edgeToAxis(edge);
  const incomingFirst = edge === "top" || edge === "left";
  return {
    type: "split",
    axis,
    ratio_bp: clampRatioBp(incomingFirst ? stripRatioBp : 1000 - stripRatioBp),
    first: incomingFirst ? incoming : existing,
    second: incomingFirst ? existing : incoming,
  };
}

/** Moves `sourcePaneId` within `tree` according to `target` (swap, pane-edge, or canvas-edge). */
export function movePaneToTarget(
  tree: LayoutNode,
  sourcePaneId: string,
  target: DropTarget,
  paneCount: number
): LayoutNode {
  if (!containsPane(tree, sourcePaneId)) return tree;

  if (target.kind === "swap") {
    if (target.targetPaneId === sourcePaneId || !containsPane(tree, target.targetPaneId)) {
      return tree;
    }
    return swapLeaves(tree, sourcePaneId, target.targetPaneId);
  }

  if (target.kind === "pane-edge") {
    if (target.targetPaneId === sourcePaneId || !containsPane(tree, target.targetPaneId)) {
      return tree;
    }
    const withoutSource = removePaneFromTree(tree, sourcePaneId);
    if (!withoutSource) return tree;
    const replacement = wrapWithEdge(
      { type: "leaf", pane_id: target.targetPaneId },
      { type: "leaf", pane_id: sourcePaneId },
      target.edge,
      RATIO_BP_HALF
    );
    return replaceLeaf(withoutSource, target.targetPaneId, replacement);
  }

  if (paneCount < 2) return tree;
  const withoutSource = removePaneFromTree(tree, sourcePaneId);
  if (!withoutSource) return tree;
  const stripBp = clampRatioBp(Math.round(1000 / Math.max(2, paneCount)));
  return wrapWithEdge(
    withoutSource,
    { type: "leaf", pane_id: sourcePaneId },
    target.edge,
    stripBp
  );
}

/** Updates `ratio_bp` on the split node addressed by `splitPath` ("root", "root.first", etc.). */
export function updateSplitRatio(
  tree: LayoutNode,
  splitPath: string,
  ratioBp: number
): LayoutNode {
  const targetPath = splitPath === "" ? ROOT_SPLIT_PATH : splitPath;
  const clamped = clampRatioBp(ratioBp);

  const walk = (node: LayoutNode, currentPath: string): LayoutNode => {
    if (node.type === "leaf") return node;
    if (currentPath === targetPath) {
      return node.ratio_bp === clamped ? node : { ...node, ratio_bp: clamped };
    }
    if (!targetPath.startsWith(`${currentPath}.`)) {
      return node;
    }
    const nextFirst = walk(node.first, `${currentPath}.first`);
    const nextSecond = walk(node.second, `${currentPath}.second`);
    if (nextFirst === node.first && nextSecond === node.second) return node;
    return { ...node, first: nextFirst, second: nextSecond };
  };

  return walk(tree, ROOT_SPLIT_PATH);
}

/** Resets every split's `ratio_bp` proportionally to the leaf counts of its children. */
export function equalizeTree(tree: LayoutNode): LayoutNode {
  const walk = (node: LayoutNode): { node: LayoutNode; leaves: number } => {
    if (node.type === "leaf") {
      return { node, leaves: 1 };
    }
    const left = walk(node.first);
    const right = walk(node.second);
    const total = left.leaves + right.leaves;
    return {
      leaves: total,
      node: {
        type: "split",
        axis: node.axis,
        ratio_bp: clampRatioBp(Math.round((left.leaves * 1000) / total)),
        first: left.node,
        second: right.node,
      },
    };
  };

  return walk(tree).node;
}

/** Reorders `panes` according to `paneOrder`, keeping any omitted panes in relative order. */
export function reorderPanesByOrder<T extends { id: string }>(
  panes: T[],
  paneOrder: string[]
): T[] {
  const byId = new Map(panes.map((pane) => [pane.id, pane]));
  const ordered: T[] = [];
  const seen = new Set<string>();
  for (const id of paneOrder) {
    const pane = byId.get(id);
    if (pane && !seen.has(id)) {
      seen.add(id);
      ordered.push(pane);
    }
  }
  for (const pane of panes) {
    if (!seen.has(pane.id)) {
      ordered.push(pane);
    }
  }
  return ordered;
}

function countLeaves(node: LayoutNode): number {
  if (node.type === "leaf") return 1;
  return countLeaves(node.first) + countLeaves(node.second);
}

function findSplitNode(
  node: LayoutNode,
  targetPath: string,
  currentPath = ROOT_SPLIT_PATH
): Extract<LayoutNode, { type: "split" }> | null {
  if (node.type === "leaf") return null;
  if (currentPath === targetPath) return node;
  if (!targetPath.startsWith(`${currentPath}.`)) return null;
  return (
    findSplitNode(node.first, targetPath, `${currentPath}.first`) ??
    findSplitNode(node.second, targetPath, `${currentPath}.second`)
  );
}

/** Computes the default reset ratio (in basis points) for a split node path. */
export function defaultSplitRatioAtPath(
  tree: LayoutNode,
  splitPath: string,
  layout: LayoutPreset
): number {
  const splitNode = findSplitNode(tree, splitPath);
  if (!splitNode) return RATIO_BP_HALF;
  if (
    splitPath === ROOT_SPLIT_PATH &&
    layout === "split70_30" &&
    splitNode.first.type === "leaf"
  ) {
    return 700;
  }
  const leftLeaves = countLeaves(splitNode.first);
  const rightLeaves = countLeaves(splitNode.second);
  return clampRatioBp(Math.round((leftLeaves * 1000) / (leftLeaves + rightLeaves)));
}
