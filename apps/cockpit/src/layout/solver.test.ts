import { describe, expect, it } from "vitest";
import {
  type LayoutNode,
  type PaneRect,
  ROOT_SPLIT_PATH,
  buildPresetTree,
  hitTestDropZone,
  solveLayout,
  updateSplitRatio,
} from "./index";

function assertNonOverlappingWithGaps(rects: PaneRect[]) {
  for (let i = 0; i < rects.length; i += 1) {
    for (let j = i + 1; j < rects.length; j += 1) {
      const a = rects[i];
      const b = rects[j];
      const overlapsX = a.x < b.x + b.width && a.x + a.width > b.x;
      const overlapsY = a.y < b.y + b.height && a.y + a.height > b.y;
      expect(overlapsX && overlapsY).toBe(false);
    }
  }
}

describe("solveLayout", () => {
  it("computes non-overlapping rects with 8px gaps for 2x2 and 2+1 trees and emits 3 dividers for 2x2", () => {
    const gridTree = buildPresetTree("grid_2x2", ["p1", "p2", "p3", "p4"], {
      width: 1200,
      height: 800,
    });
    const gridSolved = solveLayout(gridTree, ["p1", "p2", "p3", "p4"], {
      width: 1200,
      height: 800,
    });

    expect(gridSolved.compact).toBe(false);
    expect(gridSolved.virtualWidth).toBe(1200);
    expect(gridSolved.virtualHeight).toBe(800);
    expect(gridSolved.dividers).toHaveLength(3);
    expect(gridSolved.dividers.map((d) => d.path).sort()).toEqual([
      ROOT_SPLIT_PATH,
      `${ROOT_SPLIT_PATH}.first`,
      `${ROOT_SPLIT_PATH}.second`,
    ]);

    const { p1, p2, p3, p4 } = gridSolved.paneRects;
    assertNonOverlappingWithGaps([p1, p2, p3, p4]);
    expect(p2.x - (p1.x + p1.width)).toBe(8);
    expect(p3.y - (p1.y + p1.height)).toBe(8);
    expect(p4.x - (p3.x + p3.width)).toBe(8);
    expect(p4.y - (p2.y + p2.height)).toBe(8);
    expect(p1).toEqual({ x: 0, y: 0, width: 596, height: 396 });
    expect(p4).toEqual({ x: 604, y: 404, width: 596, height: 396 });

    const twoPlusOne = buildPresetTree("two_plus_one", ["p1", "p2", "p3"], {
      width: 1200,
      height: 800,
    });
    const twoPlusOneSolved = solveLayout(twoPlusOne, ["p1", "p2", "p3"], {
      width: 1200,
      height: 800,
    });
    expect(twoPlusOneSolved.dividers).toHaveLength(2);
    const tpoRects = Object.values(twoPlusOneSolved.paneRects);
    assertNonOverlappingWithGaps(tpoRects);
    expect(twoPlusOneSolved.paneRects.p3.width).toBe(1200);
    expect(
      twoPlusOneSolved.paneRects.p3.y -
        (twoPlusOneSolved.paneRects.p1.y + twoPlusOneSolved.paneRects.p1.height)
    ).toBe(8);
    expect(
      twoPlusOneSolved.paneRects.p2.x -
        (twoPlusOneSolved.paneRects.p1.x + twoPlusOneSolved.paneRects.p1.width)
    ).toBe(8);
  });

  it("clamps minimum 200x140 Pane dimensions and reports minRatioBp/maxRatioBp on parent dividers", () => {
    const extremeTree: LayoutNode = {
      type: "split",
      axis: "col",
      ratio_bp: 100,
      first: { type: "leaf", pane_id: "p1" },
      second: {
        type: "split",
        axis: "row",
        ratio_bp: 900,
        first: { type: "leaf", pane_id: "p2" },
        second: { type: "leaf", pane_id: "p3" },
      },
    };

    const solved = solveLayout(extremeTree, ["p1", "p2", "p3"], {
      width: 1000,
      height: 600,
    });

    for (const rect of Object.values(solved.paneRects)) {
      expect(rect.width).toBeGreaterThanOrEqual(200);
      expect(rect.height).toBeGreaterThanOrEqual(140);
    }

    const rootDivider = solved.dividers.find((d) => d.path === ROOT_SPLIT_PATH);
    expect(rootDivider).toBeDefined();
    // availableWidth = 1000 - 8 = 992; min = 200/992 (~202 bp), max = 792/992 (~798 bp).
    expect(rootDivider!.minRatioBp).toBe(Math.ceil((200 / 992) * 1000));
    expect(rootDivider!.maxRatioBp).toBe(Math.floor((792 / 992) * 1000));
    expect(rootDivider!.ratioBp).toBe(rootDivider!.minRatioBp);
    expect(solved.paneRects.p1.width).toBe(200);

    const childDivider = solved.dividers.find((d) => d.path === `${ROOT_SPLIT_PATH}.second`);
    expect(childDivider).toBeDefined();
    // availableHeight = 600 - 8 = 592; min = 140/592 (~237 bp), max = 452/592 (~763 bp).
    expect(childDivider!.minRatioBp).toBe(Math.ceil((140 / 592) * 1000));
    expect(childDivider!.maxRatioBp).toBe(Math.floor((452 / 592) * 1000));
    expect(childDivider!.ratioBp).toBe(childDivider!.maxRatioBp);
    expect(solved.paneRects.p3.height).toBe(140);
  });

  it("expands virtualWidth to 1032px for 5 columns on a 900x700 viewport with compact=false", () => {
    const fiveCols = buildPresetTree("columns", ["p1", "p2", "p3", "p4", "p5"], {
      width: 900,
      height: 700,
    });
    const solved = solveLayout(fiveCols, ["p1", "p2", "p3", "p4", "p5"], {
      width: 900,
      height: 700,
    });

    expect(solved.compact).toBe(false);
    expect(solved.virtualWidth).toBe(1032);
    expect(solved.virtualHeight).toBe(700);
    for (const id of ["p1", "p2", "p3", "p4", "p5"]) {
      expect(solved.paneRects[id].width).toBe(200);
      expect(solved.paneRects[id].height).toBe(700);
    }
    assertNonOverlappingWithGaps(Object.values(solved.paneRects));
  });

  it("switches to compact vertical stack below 680px viewport width without dividers", () => {
    const gridTree = buildPresetTree("grid_2x2", ["p1", "p2", "p3", "p4"], {
      width: 640,
      height: 700,
    });
    const solved = solveLayout(gridTree, ["p1", "p2", "p3", "p4"], {
      width: 640,
      height: 700,
    });

    expect(solved.compact).toBe(true);
    expect(solved.virtualWidth).toBe(640);
    expect(solved.dividers).toEqual([]);

    const ordered = ["p1", "p2", "p3", "p4"].map((id) => solved.paneRects[id]);
    assertNonOverlappingWithGaps(ordered);
    for (let i = 0; i < ordered.length; i += 1) {
      expect(ordered[i].x).toBe(0);
      expect(ordered[i].width).toBe(640);
      expect(ordered[i].height).toBeGreaterThanOrEqual(140);
      if (i > 0) {
        expect(ordered[i].y - (ordered[i - 1].y + ordered[i - 1].height)).toBe(8);
      }
    }
  });

  it("handles null tree and empty pane lists safely", () => {
    const empty = solveLayout(null, [], { width: 1200, height: 800 });
    expect(empty.paneRects).toEqual({});
    expect(empty.dividers).toEqual([]);

    const fallback = solveLayout(null, ["p1", "p2"], { width: 1000, height: 600 });
    expect(Object.keys(fallback.paneRects)).toEqual(["p1", "p2"]);
    expect(fallback.dividers).toHaveLength(1);
  });

  it("emits divider paths compatible with updateSplitRatio", () => {
    const gridTree = buildPresetTree("grid_2x2", ["p1", "p2", "p3", "p4"], {
      width: 1200,
      height: 800,
    });
    expect(gridTree).not.toBeNull();
    if (!gridTree) return;

    const solved = solveLayout(gridTree, ["p1", "p2", "p3", "p4"], {
      width: 1200,
      height: 800,
    });
    const topColDivider = solved.dividers.find((d) => d.path === `${ROOT_SPLIT_PATH}.first`);
    expect(topColDivider).toBeDefined();

    const updated = updateSplitRatio(gridTree, topColDivider!.path, 650);
    const reSolved = solveLayout(updated, ["p1", "p2", "p3", "p4"], {
      width: 1200,
      height: 800,
    });
    expect(reSolved.paneRects.p1.width).toBeGreaterThan(reSolved.paneRects.p2.width);
    expect(reSolved.paneRects.p3.width).toBe(reSolved.paneRects.p4.width);
  });
});

describe("hitTestDropZone", () => {
  const paneRects: Record<string, PaneRect> = {
    p1: { x: 0, y: 0, width: 596, height: 800 },
    p2: { x: 604, y: 0, width: 596, height: 396 },
    p3: { x: 604, y: 404, width: 596, height: 396 },
  };

  it("detects outer 24px canvas edges for top, bottom, left, and right", () => {
    const bottom = hitTestDropZone({
      pointerX: 600,
      pointerY: 790,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p3",
      paneRects,
      paneCount: 3,
    });
    expect(bottom?.target).toEqual({ kind: "canvas-edge", edge: "bottom" });
    expect(bottom?.label).toBe("Split Bottom (Full Width)");
    expect(bottom?.rect.x).toBe(0);
    expect(bottom?.rect.width).toBe(1200);
    expect(bottom!.rect.y + bottom!.rect.height).toBe(800);

    const top = hitTestDropZone({
      pointerX: 600,
      pointerY: 12,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(top?.target).toEqual({ kind: "canvas-edge", edge: "top" });
    expect(top?.label).toBe("Split Top (Full Width)");
    expect(top?.rect.y).toBe(0);
    expect(top?.rect.width).toBe(1200);

    const left = hitTestDropZone({
      pointerX: 10,
      pointerY: 400,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p2",
      paneRects,
      paneCount: 3,
    });
    expect(left?.target).toEqual({ kind: "canvas-edge", edge: "left" });
    expect(left?.label).toBe("Split Left (Full Height)");
    expect(left?.rect.x).toBe(0);
    expect(left?.rect.height).toBe(800);

    const right = hitTestDropZone({
      pointerX: 1185,
      pointerY: 200,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(right?.target).toEqual({ kind: "canvas-edge", edge: "right" });
    expect(right?.label).toBe("Split Right (Full Height)");
    expect(right!.rect.x + right!.rect.width).toBe(1200);
    expect(right?.rect.height).toBe(800);
  });

  it("detects Pane 28% edges and inner center swap, and returns null over sourcePaneId inner region", () => {
    const leftEdge = hitTestDropZone({
      pointerX: 650,
      pointerY: 200,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(leftEdge).toEqual({
      target: { kind: "pane-edge", targetPaneId: "p2", edge: "left" },
      rect: { x: 604, y: 0, width: 298, height: 396 },
      label: "Split Left",
    });

    const topEdge = hitTestDropZone({
      pointerX: 900,
      pointerY: 450,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(topEdge).toEqual({
      target: { kind: "pane-edge", targetPaneId: "p3", edge: "top" },
      rect: { x: 604, y: 404, width: 596, height: 198 },
      label: "Split Top",
    });

    const swap = hitTestDropZone({
      pointerX: 900,
      pointerY: 200,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(swap).toEqual({
      target: { kind: "swap", targetPaneId: "p2" },
      rect: { x: 604, y: 0, width: 596, height: 396 },
      label: "Swap",
    });

    const overSelf = hitTestDropZone({
      pointerX: 300,
      pointerY: 400,
      scrollLeft: 0,
      scrollTop: 0,
      viewportWidth: 1200,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(overSelf).toBeNull();
  });

  it("accounts for scroll offsets when hit-testing scrolled canvases", () => {
    const scrolled = hitTestDropZone({
      pointerX: 300,
      pointerY: 200,
      scrollLeft: 604,
      scrollTop: 0,
      viewportWidth: 900,
      viewportHeight: 800,
      sourcePaneId: "p1",
      paneRects,
      paneCount: 3,
    });
    expect(scrolled?.target).toEqual({ kind: "swap", targetPaneId: "p2" });
  });
});
