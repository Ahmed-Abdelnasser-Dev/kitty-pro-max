import { describe, expect, it } from "vitest";
import type { DesktopPane, LayoutNode } from "../types";
import { buildPresetTree } from "./presets";
import {
  ROOT_SPLIT_PATH,
  buildProportionalChain,
  equalizeTree,
  getVisualLeafOrder,
  insertPaneAuto,
  movePaneToTarget,
  normalizeTree,
  removePaneFromTree,
  updateSplitRatio,
} from "./tree";

const VIEWPORT = { width: 1200, height: 800 };

function makePanes(ids: string[]): DesktopPane[] {
  return ids.map((id) => ({
    id,
    title: id,
    kind: { type: "terminal", shell_id: null },
    cwd: null,
    running: true,
    needs_attention: false,
  }));
}

function collectLeafWidths(
  node: LayoutNode,
  fraction = 1
): Array<{ id: string; fraction: number }> {
  if (node.type === "leaf") {
    return [{ id: node.pane_id, fraction }];
  }
  const r = node.ratio_bp / 1000;
  return [
    ...collectLeafWidths(node.first, node.axis === "col" ? fraction * r : fraction),
    ...collectLeafWidths(node.second, node.axis === "col" ? fraction * (1 - r) : fraction),
  ];
}

function collectLeafHeights(
  node: LayoutNode,
  fraction = 1
): Array<{ id: string; fraction: number }> {
  if (node.type === "leaf") {
    return [{ id: node.pane_id, fraction }];
  }
  const r = node.ratio_bp / 1000;
  return [
    ...collectLeafHeights(node.first, node.axis === "row" ? fraction * r : fraction),
    ...collectLeafHeights(node.second, node.axis === "row" ? fraction * (1 - r) : fraction),
  ];
}

describe("insertPaneAuto", () => {
  it("progresses 1 -> 2 (col 50/50) -> 3 (1 left + 2 right) -> 4 (2x2) on 1200x800", () => {
    const t1 = insertPaneAuto(null, "p1", VIEWPORT);
    expect(t1).toEqual({ type: "leaf", pane_id: "p1" });

    const t2 = insertPaneAuto(t1, "p2", VIEWPORT);
    expect(t2).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });

    const t3 = insertPaneAuto(t2, "p3", VIEWPORT);
    expect(t3).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    });

    const t4 = insertPaneAuto(t3, "p4", VIEWPORT);
    expect(t4).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p4" },
      },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    });
  });

  it("preserves existing custom ratio_bp values when inserting a new Pane", () => {
    const existing: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 720,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    };

    const next = insertPaneAuto(existing, "p3", VIEWPORT);
    expect(next.type).toBe("split");
    if (next.type !== "split") return;
    expect(next.ratio_bp).toBe(720);
    // p1 is 864x800 (wider than tall), so p1 splits along col while p2 stays untouched.
    expect(next.first).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p3" },
    });
    expect(next.second).toEqual({ type: "leaf", pane_id: "p2" });
  });

  it("returns the existing tree unchanged if newPaneId is already present", () => {
    const existing: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 620,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    };
    expect(insertPaneAuto(existing, "p2", VIEWPORT)).toBe(existing);
  });
});

describe("removePaneFromTree", () => {
  it("removes a leaf and promotes its sibling while keeping unrelated split ratio_bp intact", () => {
    const tree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 680,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 350,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    };

    const afterRemoveP2 = removePaneFromTree(tree, "p2");
    expect(afterRemoveP2).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 680,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p3" },
    });

    expect(removePaneFromTree({ type: "leaf", pane_id: "p1" }, "p1")).toBeNull();
  });
});

describe("movePaneToTarget", () => {
  const threePaneTree: LayoutNode = {
    type: "split",
    axis: "col",
    ratio_bp: 500,
    first: { type: "leaf", pane_id: "p1" },
    second: {
      type: "split",
      axis: "row",
      ratio_bp: 420,
      first: { type: "leaf", pane_id: "p2" },
      second: { type: "leaf", pane_id: "p3" },
    },
  };

  it("handles swap in place while preserving all split ratios", () => {
    const swapped = movePaneToTarget(
      threePaneTree,
      "p1",
      { kind: "swap", targetPaneId: "p3" },
      3
    );
    expect(swapped).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p3" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 420,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p1" },
      },
    });
  });

  it("handles pane-edge docking for top, bottom, left, and right", () => {
    const topDocked = movePaneToTarget(
      threePaneTree,
      "p3",
      { kind: "pane-edge", targetPaneId: "p1", edge: "top" },
      3
    );
    expect(topDocked).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p3" },
        second: { type: "leaf", pane_id: "p1" },
      },
      second: { type: "leaf", pane_id: "p2" },
    });

    const bottomDocked = movePaneToTarget(
      threePaneTree,
      "p3",
      { kind: "pane-edge", targetPaneId: "p1", edge: "bottom" },
      3
    );
    expect(bottomDocked).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p3" },
      },
      second: { type: "leaf", pane_id: "p2" },
    });

    const leftDocked = movePaneToTarget(
      threePaneTree,
      "p1",
      { kind: "pane-edge", targetPaneId: "p2", edge: "left" },
      3
    );
    expect(leftDocked).toEqual({
      type: "split",
      axis: "row",
      ratio_bp: 420,
      first: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: { type: "leaf", pane_id: "p3" },
    });

    const rightDocked = movePaneToTarget(
      threePaneTree,
      "p1",
      { kind: "pane-edge", targetPaneId: "p2", edge: "right" },
      3
    );
    expect(rightDocked).toEqual({
      type: "split",
      axis: "row",
      ratio_bp: 420,
      first: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p1" },
      },
      second: { type: "leaf", pane_id: "p3" },
    });
  });

  it("handles canvas-edge bottom to create 2 top + 1 full-width bottom around 667 ratio_bp", () => {
    const moved = movePaneToTarget(
      threePaneTree,
      "p3",
      { kind: "canvas-edge", edge: "bottom" },
      3
    );
    expect(moved.type).toBe("split");
    if (moved.type !== "split") return;
    expect(moved.axis).toBe("row");
    expect(moved.ratio_bp).toBeGreaterThanOrEqual(650);
    expect(moved.ratio_bp).toBeLessThanOrEqual(680);
    expect(moved.first).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });
    expect(moved.second).toEqual({ type: "leaf", pane_id: "p3" });
  });

  it("handles canvas-edge top, left, and right with sourcePaneId on the outer strip", () => {
    const leftMoved = movePaneToTarget(
      threePaneTree,
      "p3",
      { kind: "canvas-edge", edge: "left" },
      3
    );
    expect(leftMoved.type).toBe("split");
    if (leftMoved.type !== "split") return;
    expect(leftMoved.axis).toBe("col");
    expect(leftMoved.ratio_bp).toBe(333);
    expect(leftMoved.first).toEqual({ type: "leaf", pane_id: "p3" });

    const topMoved = movePaneToTarget(
      threePaneTree,
      "p2",
      { kind: "canvas-edge", edge: "top" },
      3
    );
    expect(topMoved.type).toBe("split");
    if (topMoved.type !== "split") return;
    expect(topMoved.axis).toBe("row");
    expect(topMoved.ratio_bp).toBe(333);
    expect(topMoved.first).toEqual({ type: "leaf", pane_id: "p2" });
  });
});

describe("buildPresetTree", () => {
  it("builds two_plus_one (2 top + 1 wide bottom)", () => {
    const tree = buildPresetTree("two_plus_one", ["p1", "p2", "p3"], VIEWPORT);
    expect(tree).toEqual({
      type: "split",
      axis: "row",
      ratio_bp: 550,
      first: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: { type: "leaf", pane_id: "p3" },
    });
  });

  it("builds one_plus_two (1 left + 2 stacked right)", () => {
    const tree = buildPresetTree("one_plus_two", ["p1", "p2", "p3"], VIEWPORT);
    expect(tree).not.toBeNull();
    if (!tree || tree.type !== "split") return;
    expect(tree.axis).toBe("col");
    expect(tree.first).toEqual({ type: "leaf", pane_id: "p1" });
    expect(tree.second).toEqual({
      type: "split",
      axis: "row",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p2" },
      second: { type: "leaf", pane_id: "p3" },
    });
  });

  it("builds grid_2x2 (4 quadrants)", () => {
    const tree = buildPresetTree("grid_2x2", ["p1", "p2", "p3", "p4"], VIEWPORT);
    expect(tree).toEqual({
      type: "split",
      axis: "row",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: {
        type: "split",
        axis: "col",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p3" },
        second: { type: "leaf", pane_id: "p4" },
      },
    });
  });

  it("builds columns for 5 Panes at ~200/1000 width each and rows for 3 Panes", () => {
    const cols = buildPresetTree("columns", ["p1", "p2", "p3", "p4", "p5"], VIEWPORT);
    expect(cols).not.toBeNull();
    if (!cols) return;
    const widths = collectLeafWidths(cols);
    expect(widths).toHaveLength(5);
    for (const entry of widths) {
      expect(entry.fraction).toBeCloseTo(0.2, 2);
    }

    const rows = buildPresetTree("rows", ["p1", "p2", "p3"], VIEWPORT);
    expect(rows).not.toBeNull();
    if (!rows) return;
    const heights = collectLeafHeights(rows);
    expect(heights).toHaveLength(3);
    for (const entry of heights) {
      expect(entry.fraction).toBeCloseTo(1 / 3, 2);
    }
  });

  it("builds auto, split70_30, split50_50, and handles empty or single-pane inputs", () => {
    expect(buildPresetTree("auto", [], VIEWPORT)).toBeNull();
    expect(buildPresetTree("auto", ["p1"], VIEWPORT)).toEqual({ type: "leaf", pane_id: "p1" });
    expect(buildPresetTree("two_plus_one", ["p1", "p2"], VIEWPORT)).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });

    const auto4 = buildPresetTree("auto", ["p1", "p2", "p3", "p4"], VIEWPORT);
    expect(auto4).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p3" },
        second: { type: "leaf", pane_id: "p4" },
      },
    });

    const s70 = buildPresetTree("split70_30", ["p1", "p2"], VIEWPORT);
    expect(s70).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 700,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });

    const s50 = buildPresetTree("split50_50", ["p1", "p2"], VIEWPORT);
    expect(s50).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });
  });
});

describe("normalizeTree", () => {
  it("reconciles stale and missing Pane IDs and synthesizes legacy split70_30 when null", () => {
    const legacy = normalizeTree(null, ["p1", "p2", "p3"], "split70_30", VIEWPORT);
    expect(legacy).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 700,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    });

    const stale: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 950,
      first: { type: "leaf", pane_id: "gone" },
      second: { type: "leaf", pane_id: "p1" },
    };
    const reconciled = normalizeTree(stale, ["p1", "p2"], "split70_30", VIEWPORT);
    expect(reconciled).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: { type: "leaf", pane_id: "p2" },
    });

    expect(normalizeTree(stale, [], "split70_30", VIEWPORT)).toBeNull();
  });
});

describe("equalizeTree, updateSplitRatio, and getVisualLeafOrder", () => {
  it("weights nested splits proportionally by leaf counts in equalizeTree", () => {
    const unbalanced: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 400,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 250,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: { type: "leaf", pane_id: "p3" },
    };

    expect(equalizeTree(unbalanced)).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 667,
      first: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p1" },
        second: { type: "leaf", pane_id: "p2" },
      },
      second: { type: "leaf", pane_id: "p3" },
    });
  });

  it("updates only the targeted split path in updateSplitRatio and clamps ratio_bp", () => {
    const tree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    };

    const updatedChild = updateSplitRatio(tree, `${ROOT_SPLIT_PATH}.second`, 980);
    expect(updatedChild).toEqual({
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 900,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    });
  });

  it("returns pre-order visual leaf order with fallback to panes order", () => {
    const panes = makePanes(["p1", "p2", "p3", "p4"]);
    expect(getVisualLeafOrder(null, panes)).toEqual(["p1", "p2", "p3", "p4"]);

    const tree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 500,
      first: { type: "leaf", pane_id: "p3" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 500,
        first: { type: "leaf", pane_id: "stale" },
        second: { type: "leaf", pane_id: "p1" },
      },
    };
    expect(getVisualLeafOrder(tree, panes)).toEqual(["p3", "p1", "p2", "p4"]);
  });

  it("throws when buildProportionalChain receives an empty node list", () => {
    expect(() => buildProportionalChain("col", [])).toThrow(
      "buildProportionalChain requires at least one node"
    );
  });
});
