import type { MouseEvent } from "react";
import type { WindowResizeDirection } from "../lib/window";

export interface WindowResizeHandlesProps {
  active: boolean;
  onStartResize: (direction: WindowResizeDirection) => void;
}

const RESIZE_ZONES: ReadonlyArray<{
  direction: WindowResizeDirection;
  className: string;
}> = [
  { direction: "North", className: "inset-x-2 top-0 h-1 cursor-ns-resize" },
  { direction: "South", className: "inset-x-2 bottom-0 h-1 cursor-ns-resize" },
  { direction: "West", className: "inset-y-2 left-0 w-1 cursor-ew-resize" },
  { direction: "East", className: "inset-y-2 right-0 w-1 cursor-ew-resize" },
  { direction: "NorthWest", className: "top-0 left-0 h-2 w-2 cursor-nwse-resize" },
  { direction: "NorthEast", className: "top-0 right-0 h-2 w-2 cursor-nesw-resize" },
  { direction: "SouthWest", className: "bottom-0 left-0 h-2 w-2 cursor-nesw-resize" },
  { direction: "SouthEast", className: "bottom-0 right-0 h-2 w-2 cursor-nwse-resize" },
];

export function WindowResizeHandles({ active, onStartResize }: WindowResizeHandlesProps) {
  if (!active) {
    return null;
  }

  const handleMouseDown = (direction: WindowResizeDirection) => (e: MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    onStartResize(direction);
  };

  return (
    <>
      {RESIZE_ZONES.map(({ direction, className }) => (
        <div
          key={direction}
          aria-hidden="true"
          data-resize-direction={direction}
          onMouseDown={handleMouseDown(direction)}
          className={`fixed z-30 select-none ${className}`}
        />
      ))}
    </>
  );
}
