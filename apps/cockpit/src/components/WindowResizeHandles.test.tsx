import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { WindowResizeHandles } from "./WindowResizeHandles";

describe("WindowResizeHandles", () => {
  it("renders nothing when inactive", () => {
    const { container } = render(
      <WindowResizeHandles active={false} onStartResize={vi.fn()} />
    );
    expect(container.querySelectorAll("[data-resize-direction]")).toHaveLength(0);
  });

  it("renders all 8 directions and starts resize only on primary mouseDown", () => {
    const onStartResize = vi.fn();
    const { container } = render(
      <WindowResizeHandles active={true} onStartResize={onStartResize} />
    );
    const handles = container.querySelectorAll("[data-resize-direction]");
    expect(handles).toHaveLength(8);

    const nw = container.querySelector('[data-resize-direction="NorthWest"]')!;
    fireEvent.mouseDown(nw, { button: 2 });
    fireEvent.mouseDown(nw, { button: 1 });
    expect(onStartResize).not.toHaveBeenCalled();

    fireEvent.mouseDown(nw, { button: 0 });
    expect(onStartResize).toHaveBeenCalledWith("NorthWest");
  });
});
