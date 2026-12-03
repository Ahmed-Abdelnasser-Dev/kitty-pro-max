import type { LayoutNode, SplitAxis } from "../types";

export type { LayoutNode, SplitAxis };

export type LayoutPresetId =
  | "auto"
  | "one_plus_two"
  | "two_plus_one"
  | "grid_2x2"
  | "columns"
  | "rows"
  | "split70_30"
  | "split50_50";

export type DropEdge = "top" | "bottom" | "left" | "right";

export type DropTarget =
  | { kind: "swap"; targetPaneId: string }
  | { kind: "pane-edge"; targetPaneId: string; edge: DropEdge }
  | { kind: "canvas-edge"; edge: DropEdge };

export interface ViewportSize {
  width: number;
  height: number;
}
