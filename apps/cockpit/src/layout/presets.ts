import {
  RATIO_BP_HALF,
  buildPrimarySplitTree,
  buildProportionalChain,
  clampRatioBp,
  dedupeIds,
} from "./tree";
import type { LayoutNode, LayoutPresetId, SplitAxis, ViewportSize } from "./types";

function toLeaves(paneIds: string[]): LayoutNode[] {
  return paneIds.map((pane_id) => ({ type: "leaf", pane_id }));
}

function buildAutoBalancedTree(paneIds: string[], viewport: ViewportSize): LayoutNode {
  if (paneIds.length === 1) {
    return { type: "leaf", pane_id: paneIds[0] };
  }
  const width = Math.max(1, viewport.width);
  const height = Math.max(1, viewport.height);
  const axis: SplitAxis = width >= height ? "col" : "row";
  const mid = Math.ceil(paneIds.length / 2);
  const ratioBp = clampRatioBp(Math.round((mid * 1000) / paneIds.length));
  const ratio = ratioBp / 1000;

  const firstViewport: ViewportSize =
    axis === "col" ? { width: width * ratio, height } : { width, height: height * ratio };
  const secondViewport: ViewportSize =
    axis === "col"
      ? { width: width * (1 - ratio), height }
      : { width, height: height * (1 - ratio) };

  return {
    type: "split",
    axis,
    ratio_bp: ratioBp,
    first: buildAutoBalancedTree(paneIds.slice(0, mid), firstViewport),
    second: buildAutoBalancedTree(paneIds.slice(mid), secondViewport),
  };
}

function buildBalancedGridTree(paneIds: string[]): LayoutNode {
  const cols = Math.ceil(Math.sqrt(paneIds.length));
  const rowNodes: LayoutNode[] = [];
  for (let i = 0; i < paneIds.length; i += cols) {
    rowNodes.push(buildProportionalChain("col", toLeaves(paneIds.slice(i, i + cols))));
  }
  return buildProportionalChain("row", rowNodes);
}

/**
 * Builds a LayoutNode tree for the requested `preset` using `orderedPaneIds`
 * (typically in current visual leaf order).
 */
export function buildPresetTree(
  preset: LayoutPresetId,
  orderedPaneIds: string[],
  viewport: ViewportSize
): LayoutNode | null {
  const ids = dedupeIds(orderedPaneIds);
  if (ids.length === 0) return null;
  if (ids.length === 1) return { type: "leaf", pane_id: ids[0] };

  switch (preset) {
    case "auto":
      return buildAutoBalancedTree(ids, viewport);
    case "one_plus_two":
    case "split50_50":
      return buildPrimarySplitTree(ids, RATIO_BP_HALF);
    case "split70_30":
      return buildPrimarySplitTree(ids, 700);
    case "two_plus_one": {
      if (ids.length < 3) {
        return buildProportionalChain("col", toLeaves(ids));
      }
      const topRow = buildProportionalChain("col", toLeaves(ids.slice(0, -1)));
      const bottomPane: LayoutNode = { type: "leaf", pane_id: ids[ids.length - 1] };
      return {
        type: "split",
        axis: "row",
        ratio_bp: 550,
        first: topRow,
        second: bottomPane,
      };
    }
    case "grid_2x2":
      return buildBalancedGridTree(ids);
    case "columns":
      return buildProportionalChain("col", toLeaves(ids));
    case "rows":
      return buildProportionalChain("row", toLeaves(ids));
  }
}
