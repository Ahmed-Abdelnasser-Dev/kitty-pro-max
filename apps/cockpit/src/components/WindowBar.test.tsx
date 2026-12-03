import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { DesktopWorkspace } from "../types";
import { WindowBar, type WindowBarProps } from "./WindowBar";

function makeWorkspace(overrides: Partial<DesktopWorkspace> = {}): DesktopWorkspace {
  return {
    id: "ws-1",
    name: "tony-the-cat",
    root_dir: "/home/dev/tony-the-cat",
    git_branch: "main",
    layout: "split70_30",
    focused_pane_id: null,
    panes: [],
    ...overrides,
  };
}

function renderWindowBar(overrides: Partial<WindowBarProps> = {}) {
  const props: WindowBarProps = {
    activeWorkspace: makeWorkspace(),
    maximized: false,
    focused: true,
    onClose: vi.fn(),
    onMinimize: vi.fn(),
    onToggleMaximize: vi.fn(),
    onStartDragging: vi.fn(),
    ...overrides,
  };
  return { ...render(<WindowBar {...props} />), props };
}

describe("WindowBar", () => {
  it("renders Close, Minimize, Maximize in macOS order on the left and app icon + workspace context in center", () => {
    renderWindowBar();
    const region = screen.getByRole("region", { name: "Window bar" });
    const buttons = screen.getAllByRole("button");
    expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual([
      "Close window",
      "Minimize window",
      "Maximize window",
    ]);
    for (const btn of buttons) {
      expect(btn.className).toContain("h-[24px]");
      expect(btn.className).toContain("w-[24px]");
    }
    const controls = region.querySelector(".window-controls");
    expect(controls).not.toBeNull();
    const dots = Array.from(region.querySelectorAll(".window-dot"));
    expect(dots.map((d) => d.getAttribute("data-kind"))).toEqual([
      "close",
      "minimize",
      "maximize",
    ]);
    expect(region.querySelectorAll(".window-dot-glyph")).toHaveLength(3);
    expect(region).toHaveTextContent("Tony The Cat");
    expect(region).toHaveTextContent("tony-the-cat");
    const titleBox = region.querySelector("[title*='tony-the-cat']");
    expect(titleBox).toHaveAttribute("title", "tony-the-cat (/home/dev/tony-the-cat)");
    const img = region.querySelector("img");
    expect(img).not.toBeNull();
    expect(img).toHaveAttribute("aria-hidden", "true");
  });

  it("switches maximize label and tooltip when maximized, and omits workspace suffix when null", () => {
    renderWindowBar({ maximized: true, activeWorkspace: null });
    expect(screen.getByRole("button", { name: "Restore window" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Window bar" })).toHaveTextContent("Tony The Cat");
  });

  it("triggers button callbacks without bubbling into startDragging or double-click maximize", async () => {
    const user = userEvent.setup();
    const { props } = renderWindowBar();

    const closeBtn = screen.getByRole("button", { name: "Close window" });
    const minBtn = screen.getByRole("button", { name: "Minimize window" });
    const maxBtn = screen.getByRole("button", { name: "Maximize window" });

    await user.click(closeBtn);
    await user.click(minBtn);
    await user.click(maxBtn);
    fireEvent.doubleClick(minBtn);

    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(props.onMinimize).toHaveBeenCalledTimes(1);
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(1);
    expect(props.onStartDragging).not.toHaveBeenCalled();
  });

  it("does not expose data-tauri-drag-region alongside React mouse handlers and preserves center tooltip hit-testing", () => {
    const longName = "very-long-workspace-name-that-exceeds-sixty-characters-easily-here";
    const { props } = renderWindowBar({
      focused: false,
      activeWorkspace: makeWorkspace({ name: longName }),
    });
    const region = screen.getByRole("region", { name: "Window bar" });
    expect(region).not.toHaveAttribute("data-tauri-drag-region");
    expect(region).toHaveAttribute("data-focused", "false");

    const titleSpan = screen.getByText(new RegExp(longName));
    expect(titleSpan.className).toContain("truncate");
    const titleBox = titleSpan.closest("[title]")!;
    expect(titleBox.className).not.toContain("pointer-events-none");

    const img = region.querySelector("img")!;
    expect(img).toHaveAttribute("draggable", "false");

    fireEvent.mouseDown(titleSpan, { button: 0, detail: 1 });
    expect(props.onStartDragging).toHaveBeenCalledTimes(1);
  });

  it("starts dragging on single primary mouseDown and toggles maximize once on double-click without double firing", async () => {
    const user = userEvent.setup();
    const { props } = renderWindowBar();
    const region = screen.getByRole("region", { name: "Window bar" });

    // Right-click (button 2) and middle-click (button 1) must not drag or maximize.
    fireEvent.mouseDown(region, { button: 2, detail: 1 });
    fireEvent.mouseDown(region, { button: 1, detail: 1 });
    fireEvent.mouseDown(region, { button: 2, detail: 2 });
    expect(props.onStartDragging).not.toHaveBeenCalled();
    expect(props.onToggleMaximize).not.toHaveBeenCalled();

    // Second click of a double-click (detail 2) toggles maximize immediately without starting drag.
    fireEvent.mouseDown(region, { button: 0, detail: 2 });
    expect(props.onStartDragging).not.toHaveBeenCalled();
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(1);

    // Real user double-click sequence triggers drag on click 1 and maximizes once on click 2.
    await user.dblClick(region);
    expect(props.onStartDragging).toHaveBeenCalledTimes(1);
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(2);
  });
});
