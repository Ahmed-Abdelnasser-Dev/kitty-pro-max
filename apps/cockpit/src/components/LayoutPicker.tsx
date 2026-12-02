import { useRef } from "react";
import { Check, ChevronDown, Columns2, Maximize2 } from "lucide-react";
import type { LayoutPreset } from "../types";
import type { LayoutPresetId } from "../layout";

export const LAYOUT_META: Record<LayoutPreset, { label: string; short: string }> = {
  split70_30: { label: "70/30 Split", short: "70/30" },
  split50_50: { label: "50/50 Split", short: "50/50" },
  focus: { label: "Focus", short: "Focus" },
};

interface PresetItem {
  id: LayoutPresetId;
  label: string;
  legacyPreset?: LayoutPreset;
}

const PRESET_ITEMS: readonly PresetItem[] = [
  { id: "auto", label: "Auto Balance" },
  { id: "one_plus_two", label: "1+2 Split" },
  { id: "two_plus_one", label: "2+1 (Wide Bottom)" },
  { id: "grid_2x2", label: "2x2 Grid" },
  { id: "columns", label: "Columns" },
  { id: "rows", label: "Rows" },
  { id: "split70_30", label: "70/30 Split", legacyPreset: "split70_30" },
  { id: "split50_50", label: "50/50 Split", legacyPreset: "split50_50" },
];

type DiagramKind = LayoutPresetId | "equalize" | "focus";

interface RectSpec {
  x: number;
  y: number;
  w: number;
  h: number;
}

const DIAGRAM_RECTS: Record<DiagramKind, readonly RectSpec[]> = {
  auto: [
    { x: 1, y: 1, w: 6, h: 12 },
    { x: 9, y: 1, w: 6, h: 5 },
    { x: 9, y: 8, w: 2.5, h: 5 },
    { x: 12.5, y: 8, w: 2.5, h: 5 },
  ],
  one_plus_two: [
    { x: 1, y: 1, w: 6, h: 12 },
    { x: 9, y: 1, w: 6, h: 5 },
    { x: 9, y: 8, w: 6, h: 5 },
  ],
  two_plus_one: [
    { x: 1, y: 1, w: 6, h: 5 },
    { x: 9, y: 1, w: 6, h: 5 },
    { x: 1, y: 8, w: 14, h: 5 },
  ],
  grid_2x2: [
    { x: 1, y: 1, w: 6, h: 5 },
    { x: 9, y: 1, w: 6, h: 5 },
    { x: 1, y: 8, w: 6, h: 5 },
    { x: 9, y: 8, w: 6, h: 5 },
  ],
  columns: [
    { x: 1, y: 1, w: 3.5, h: 12 },
    { x: 6.25, y: 1, w: 3.5, h: 12 },
    { x: 11.5, y: 1, w: 3.5, h: 12 },
  ],
  rows: [
    { x: 1, y: 1, w: 14, h: 3 },
    { x: 1, y: 5.5, w: 14, h: 3 },
    { x: 1, y: 10, w: 14, h: 3 },
  ],
  split70_30: [
    { x: 1, y: 1, w: 9, h: 12 },
    { x: 11.5, y: 1, w: 3.5, h: 12 },
  ],
  split50_50: [
    { x: 1, y: 1, w: 6, h: 12 },
    { x: 9, y: 1, w: 6, h: 12 },
  ],
  equalize: [
    { x: 1, y: 1, w: 6, h: 12 },
    { x: 9, y: 1, w: 6, h: 12 },
  ],
  focus: [{ x: 1, y: 1, w: 14, h: 12 }],
};

function PresetDiagram({ kind }: { kind: DiagramKind }) {
  const rects = DIAGRAM_RECTS[kind];
  return (
    <svg
      width="16"
      height="14"
      viewBox="0 0 16 14"
      fill="none"
      aria-hidden="true"
      className="shrink-0"
      style={{ color: "var(--color-text-secondary)" }}
    >
      {rects.map((rect, idx) => (
        <rect
          key={idx}
          x={rect.x}
          y={rect.y}
          width={rect.w}
          height={rect.h}
          rx="1"
          fill="currentColor"
          fillOpacity="0.16"
          stroke="currentColor"
          strokeWidth="1.2"
        />
      ))}
      {kind === "equalize" && (
        <path
          d="M3 6h2M3 8h2M11 6h2M11 8h2"
          stroke="currentColor"
          strokeWidth="1.2"
          strokeLinecap="round"
        />
      )}
      {kind === "focus" && (
        <rect
          x="3.5"
          y="3.5"
          width="9"
          height="7"
          rx="0.75"
          stroke="currentColor"
          strokeWidth="1"
          strokeDasharray="1.5 1.5"
        />
      )}
    </svg>
  );
}

export interface LayoutPickerProps {
  hasWorkspace: boolean;
  activeLayout: LayoutPreset;
  isOpen: boolean;
  onToggleOpen: () => void;
  onClose: () => void;
  onMenuKeyDown: (e: React.KeyboardEvent<HTMLDivElement>, menuEl: HTMLDivElement | null) => void;
  onApplyLayoutPreset?: (preset: LayoutPresetId) => void;
  onEqualizeLayout?: () => void;
  onToggleFocus?: () => void;
  onCycleLayout?: () => void;
  containerRef: React.RefObject<HTMLDivElement | null>;
  triggerRef: React.RefObject<HTMLButtonElement | null>;
}

export function LayoutPicker({
  hasWorkspace,
  activeLayout,
  isOpen,
  onToggleOpen,
  onClose,
  onMenuKeyDown,
  onApplyLayoutPreset,
  onEqualizeLayout,
  onToggleFocus,
  onCycleLayout,
  containerRef,
  triggerRef,
}: LayoutPickerProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const layoutMeta = LAYOUT_META[activeLayout];
  const isFocusActive = activeLayout === "focus";

  return (
    <div ref={containerRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        disabled={!hasWorkspace}
        onClick={onToggleOpen}
        aria-label={`Layout: ${layoutMeta.label}`}
        aria-haspopup="menu"
        aria-expanded={isOpen}
        title={
          hasWorkspace
            ? `Layout: ${layoutMeta.label} (Ctrl+Alt+F)`
            : "Create a workspace first"
        }
        className="flex min-h-[28px] min-w-[28px] items-center justify-center gap-1 rounded-[7px] px-2 py-1 text-[11.5px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
        style={{ color: "var(--color-text-secondary)" }}
      >
        {isFocusActive ? (
          <Maximize2 size={14} aria-hidden="true" />
        ) : (
          <Columns2 size={14} aria-hidden="true" />
        )}
        <span className="hidden xl:inline">{layoutMeta.short}</span>
        <ChevronDown
          size={11}
          aria-hidden="true"
          className={`hidden xl:inline shrink-0 transition-transform duration-150 ${
            isOpen ? "rotate-180" : ""
          }`}
          style={{ color: "var(--color-text-muted)" }}
        />
      </button>

      {isOpen && hasWorkspace && (
        <div
          ref={menuRef}
          role="menu"
          aria-label="Layout presets"
          onKeyDown={(e) => onMenuKeyDown(e, menuRef.current)}
          className="menu-enter absolute right-0 top-9 z-40 w-[236px] rounded-[10px] p-1.5 shadow-xl"
          style={{
            background: "var(--color-bg-surface)",
            border: "1px solid var(--color-border-strong)",
          }}
        >
          {PRESET_ITEMS.map((preset) => {
            const isCurrent = preset.legacyPreset === activeLayout;
            return (
              <button
                key={preset.id}
                type="button"
                role="menuitem"
                aria-current={isCurrent ? "true" : undefined}
                onClick={() => {
                  onApplyLayoutPreset?.(preset.id);
                  onClose();
                }}
                className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
                style={{
                  background: isCurrent ? "var(--color-bg-hover)" : "transparent",
                }}
              >
                <PresetDiagram kind={preset.id} />
                <span className="min-w-0 flex-1 truncate">{preset.label}</span>
                {isCurrent && (
                  <Check
                    size={13}
                    aria-hidden="true"
                    className="shrink-0"
                    style={{ color: "var(--color-accent)" }}
                  />
                )}
              </button>
            );
          })}

          <div
            className="my-1 h-[1px]"
            style={{ background: "var(--color-border-subtle)" }}
          />

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onEqualizeLayout?.();
              onClose();
            }}
            className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
          >
            <PresetDiagram kind="equalize" />
            <span className="min-w-0 flex-1 truncate">Equalize Sizes</span>
          </button>

          <button
            type="button"
            role="menuitem"
            aria-label="Focus"
            aria-keyshortcuts="Control+Alt+F"
            aria-current={isFocusActive ? "true" : undefined}
            onClick={() => {
              if (onToggleFocus) {
                onToggleFocus();
              } else {
                onCycleLayout?.();
              }
              onClose();
            }}
            className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
            style={{
              background: isFocusActive ? "var(--color-bg-hover)" : "transparent",
            }}
          >
            <PresetDiagram kind="focus" />
            <span className="min-w-0 flex-1 truncate">Focus</span>
            <span
              aria-hidden="true"
              className="shrink-0 text-[11px]"
              style={{ color: "var(--color-text-muted)" }}
            >
              Ctrl+Alt+F
            </span>
            {isFocusActive && (
              <Check
                size={13}
                aria-hidden="true"
                className="shrink-0"
                style={{ color: "var(--color-accent)" }}
              />
            )}
          </button>
        </div>
      )}
    </div>
  );
}
