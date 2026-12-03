import type { MouseEvent } from "react";
import appIconUrl from "../../src-tauri/icons/32x32.png";
import type { DesktopWorkspace } from "../types";

export interface WindowBarProps {
  activeWorkspace: DesktopWorkspace | null;
  maximized: boolean;
  focused: boolean;
  onClose: () => void;
  onMinimize: () => void;
  onToggleMaximize: () => void;
  onStartDragging: () => void;
}

type ControlKind = "close" | "minimize" | "maximize";

interface ControlSpec {
  kind: ControlKind;
  label: string;
  onClick: () => void;
}

function ControlGlyph({ kind, maximized }: { kind: ControlKind; maximized: boolean }) {
  if (kind === "close") {
    return (
      <svg className="window-dot-glyph h-2 w-2" viewBox="0 0 8 8" fill="none" aria-hidden="true">
        <path
          d="M1.75 1.75L6.25 6.25M6.25 1.75L1.75 6.25"
          stroke="currentColor"
          strokeWidth="1.25"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  if (kind === "minimize") {
    return (
      <svg className="window-dot-glyph h-2 w-2" viewBox="0 0 8 8" fill="none" aria-hidden="true">
        <path d="M1.5 4H6.5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
      </svg>
    );
  }
  if (maximized) {
    return (
      <svg className="window-dot-glyph h-2 w-2" viewBox="0 0 8 8" fill="none" aria-hidden="true">
        <path
          d="M2.25 2.25L4 4M4 4L2.25 4M4 4L4 2.25M5.75 5.75L4 4M4 4L5.75 4M4 4L4 5.75"
          stroke="currentColor"
          strokeWidth="1.1"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    );
  }
  return (
    <svg className="window-dot-glyph h-2 w-2" viewBox="0 0 8 8" fill="none" aria-hidden="true">
      <path d="M4 1.5V6.5M1.5 4H6.5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
    </svg>
  );
}

export function WindowBar({
  activeWorkspace,
  maximized,
  focused,
  onClose,
  onMinimize,
  onToggleMaximize,
  onStartDragging,
}: WindowBarProps) {
  const controls: ControlSpec[] = [
    { kind: "close", label: "Close window", onClick: onClose },
    { kind: "minimize", label: "Minimize window", onClick: onMinimize },
    {
      kind: "maximize",
      label: maximized ? "Restore window" : "Maximize window",
      onClick: onToggleMaximize,
    },
  ];

  const handleBarMouseDown = (e: MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0 || e.detail > 1) {
      return;
    }
    if ((e.target as HTMLElement).closest("[data-window-control]")) {
      return;
    }
    onStartDragging();
  };

  const handleBarDoubleClick = (e: MouseEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("[data-window-control]")) {
      return;
    }
    onToggleMaximize();
  };

  const titleText = activeWorkspace
    ? `Tony The Cat \u00b7 ${activeWorkspace.name}`
    : "Tony The Cat";

  const fullTooltip = activeWorkspace
    ? `${activeWorkspace.name} (${activeWorkspace.root_dir})`
    : "Tony The Cat";

  return (
    <div
      role="region"
      aria-label="Window bar"
      data-focused={focused ? "true" : "false"}
      data-tauri-drag-region
      onMouseDown={handleBarMouseDown}
      onDoubleClick={handleBarDoubleClick}
      className="relative z-20 grid h-[30px] shrink-0 select-none grid-cols-[1fr_minmax(0,auto)_1fr] items-center gap-2 px-2.5"
      style={{
        background: "var(--color-bg-titlebar)",
        borderBottom: "1px solid var(--color-border-subtle)",
      }}
    >
      <div
        role="group"
        aria-label="Window controls"
        className="window-controls flex items-center justify-self-start"
        onMouseDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        {controls.map(({ kind, label, onClick }) => (
          <button
            key={kind}
            type="button"
            data-window-control={kind}
            aria-label={label}
            title={label}
            onClick={onClick}
            className="flex h-6 w-6 items-center justify-center rounded-full"
          >
            <span className="window-dot" data-kind={kind}>
              <ControlGlyph kind={kind} maximized={maximized} />
            </span>
          </button>
        ))}
      </div>

      <div
        className="pointer-events-none flex min-w-0 items-center justify-self-center gap-1.5"
        title={fullTooltip}
      >
        <img
          src={appIconUrl}
          alt=""
          aria-hidden="true"
          className="h-3.5 w-3.5 shrink-0 rounded-[3px]"
        />
        <span
          className="truncate text-[11.5px] font-medium"
          style={{
            color: focused ? "var(--color-text-secondary)" : "var(--color-text-muted)",
          }}
        >
          {titleText}
        </span>
      </div>

      <div aria-hidden="true" className="justify-self-end" />
    </div>
  );
}
