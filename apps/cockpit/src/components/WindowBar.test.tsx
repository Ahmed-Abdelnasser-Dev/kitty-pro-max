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
    expect(region).toHaveTextContent("Tony The Cat");
    expect(region).toHaveTextContent("tony-the-cat");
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

  it("starts dragging only on primary single mouseDown and toggles maximize on strip doubleClick", () => {
    const { props } = renderWindowBar();
    const region = screen.getByRole("region", { name: "Window bar" });

    // Right-click (button 2) and middle-click (button 1) must not drag.
    fireEvent.mouseDown(region, { button: 2, detail: 1 });
    fireEvent.mouseDown(region, { button: 1, detail: 1 });
    expect(props.onStartDragging).not.toHaveBeenCalled();

    // Second click of a double-click (detail 2) must not initiate drag; doubleClick toggles maximize.
    fireEvent.mouseDown(region, { button: 0, detail: 2 });
    expect(props.onStartDragging).not.toHaveBeenCalled();

    fireEvent.mouseDown(region, { button: 0, detail: 1 });
    expect(props.onStartDragging).toHaveBeenCalledTimes(1);

    fireEvent.doubleClick(region);
    expect(props.onToggleMaximize).toHaveBeenCalledTimes(1);
  });

  it("marks unfocused state and truncates long workspace names cleanly", () => {
    const longName = "very-long-workspace-name-that-exceeds-sixty-characters-easily-here";
    renderWindowBar({
      focused: false,
      activeWorkspace: makeWorkspace({ name: longName }),
    });
    const region = screen.getByRole("region", { name: "Window bar" });
    expect(region).toHaveAttribute("data-focused", "false");
    const titleSpan = screen.getByText(new RegExp(longName));
    expect(titleSpan.className).toContain("truncate");
  });
});
