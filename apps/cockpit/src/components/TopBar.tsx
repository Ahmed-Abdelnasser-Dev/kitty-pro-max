import { useEffect, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Cpu,
  Folder,
  Globe,
  Moon,
  PanelLeft,
  Plus,
  Search,
  Sun,
  Terminal as TerminalIcon,
} from "lucide-react";
import type {
  AgentKind,
  DesktopWorkspace,
  LayoutPreset,
  PaneKind,
  ShellOption,
} from "../types";
import type { LayoutPresetId } from "../layout";
import { AGENT_BRAND, AgentBrandIcon } from "./BrandIcons";
import { LayoutPicker } from "./LayoutPicker";

export interface TopBarProps {
  sidebarOpen: boolean;
  workspaces: DesktopWorkspace[];
  activeWorkspace: DesktopWorkspace | null;
  availableShells: ShellOption[];
  theme: "dark" | "light";
  onToggleSidebar: () => void;
  onSwitchWorkspace: (workspaceId: string) => void;
  onNewWorkspace: () => void;
  onOpenPalette: () => void;
  onOpenPane: (kind: PaneKind, forceNew: boolean, title?: string | null) => void;
  onApplyLayoutPreset?: (preset: LayoutPresetId) => void;
  onEqualizeLayout?: () => void;
  onToggleFocus?: () => void;
  onCycleLayout?: () => void;
  onToggleTheme: () => void;
}

type OpenMenu = "workspaces" | "new" | "layout" | null;

function handleMenuKeyNavigation(
  e: React.KeyboardEvent<HTMLDivElement>,
  menuEl: HTMLDivElement | null,
  closeAndRestore: () => void
) {
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    closeAndRestore();
    return;
  }
  if (!menuEl) return;
  const items = Array.from(menuEl.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)'));
  if (items.length === 0) return;

  const currentIdx = items.indexOf(document.activeElement as HTMLButtonElement);
  if (e.key === "ArrowDown") {
    e.preventDefault();
    items[(currentIdx + 1) % items.length]?.focus();
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    items[(currentIdx - 1 + items.length) % items.length]?.focus();
  } else if (e.key === "Home") {
    e.preventDefault();
    items[0]?.focus();
  } else if (e.key === "End") {
    e.preventDefault();
    items[items.length - 1]?.focus();
  }
}

export function TopBar({
  sidebarOpen,
  workspaces,
  activeWorkspace,
  availableShells,
  theme,
  onToggleSidebar,
  onSwitchWorkspace,
  onNewWorkspace,
  onOpenPalette,
  onOpenPane,
  onApplyLayoutPreset,
  onEqualizeLayout,
  onToggleFocus,
  onCycleLayout,
  onToggleTheme,
}: TopBarProps) {
  const [openMenu, setOpenMenu] = useState<OpenMenu>(null);
  const wsContainerRef = useRef<HTMLDivElement | null>(null);
  const newContainerRef = useRef<HTMLDivElement | null>(null);
  const layoutContainerRef = useRef<HTMLDivElement | null>(null);
  const wsTriggerRef = useRef<HTMLButtonElement | null>(null);
  const newTriggerRef = useRef<HTMLButtonElement | null>(null);
  const layoutTriggerRef = useRef<HTMLButtonElement | null>(null);
  const wsMenuRef = useRef<HTMLDivElement | null>(null);
  const newMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!openMenu) return;

    const containerRefs: Record<
      Exclude<OpenMenu, null>,
      React.RefObject<HTMLDivElement | null>
    > = {
      workspaces: wsContainerRef,
      new: newContainerRef,
      layout: layoutContainerRef,
    };
    const triggerRefs: Record<
      Exclude<OpenMenu, null>,
      React.RefObject<HTMLButtonElement | null>
    > = {
      workspaces: wsTriggerRef,
      new: newTriggerRef,
      layout: layoutTriggerRef,
    };

    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      const activeContainer = containerRefs[openMenu].current;
      if (activeContainer && !activeContainer.contains(target)) {
        setOpenMenu(null);
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        const prev = openMenu;
        setOpenMenu(null);
        triggerRefs[prev].current?.focus();
      }
    };

    document.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu]);

  const activeAgentRunning = (agent: AgentKind): boolean =>
    Boolean(
      activeWorkspace?.panes.some((p) => p.kind.type === "agent" && p.kind.agent === agent)
    );

  const hasWorkspace = activeWorkspace !== null;
  const layoutKey: LayoutPreset = activeWorkspace?.layout ?? "split70_30";
  const themeLabel = theme === "dark" ? "Switch to light theme" : "Switch to dark theme";
  const shells = availableShells.length > 0
    ? availableShells
    : [{ id: "default", name: "Default Shell", program: "", args: [], is_default: true }];

  return (
    <header
      className="relative z-20 flex h-[44px] min-w-0 shrink-0 items-center justify-between gap-2 px-3"
      style={{
        background: "var(--color-bg-shell)",
        borderBottom: "1px solid var(--color-border-subtle)",
      }}
    >
      {/* Left: Sidebar Toggle + Workspace Switcher */}
      <div className="flex min-w-0 shrink items-center gap-1.5">
        <button
          type="button"
          onClick={onToggleSidebar}
          aria-label="Toggle sidebar"
          aria-expanded={sidebarOpen}
          title="Toggle sidebar (Ctrl+B)"
          className="flex min-h-[28px] min-w-[28px] shrink-0 items-center justify-center rounded-[6px] p-1.5 transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97]"
          style={{ color: "var(--color-text-secondary)" }}
        >
          <PanelLeft size={15} aria-hidden="true" />
        </button>

        <div ref={wsContainerRef} className="relative min-w-0">
          <button
            ref={wsTriggerRef}
            type="button"
            onClick={() => setOpenMenu((m) => (m === "workspaces" ? null : "workspaces"))}
            aria-label={`Switch workspace: ${activeWorkspace?.name ?? "No Workspace"}`}
            aria-haspopup="menu"
            aria-expanded={openMenu === "workspaces"}
            title={
              activeWorkspace
                ? `${activeWorkspace.name} (${activeWorkspace.root_dir})`
                : "No Workspace"
            }
            className="flex min-h-[28px] max-w-[130px] sm:max-w-[180px] md:max-w-[240px] items-center gap-1.5 rounded-[7px] px-2.5 py-1 text-[13px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.99]"
          >
            <span className="truncate">
              {activeWorkspace?.name ?? "No Workspace"}
            </span>
            <ChevronDown
              size={13}
              aria-hidden="true"
              className={`shrink-0 transition-transform duration-150 ${
                openMenu === "workspaces" ? "rotate-180" : ""
              }`}
              style={{ color: "var(--color-text-muted)" }}
            />
          </button>

          {openMenu === "workspaces" && (
            <div
              ref={wsMenuRef}
              role="menu"
              aria-label="Workspaces"
              onKeyDown={(e) =>
                handleMenuKeyNavigation(e, wsMenuRef.current, () => {
                  setOpenMenu(null);
                  wsTriggerRef.current?.focus();
                })
              }
              className="menu-enter absolute left-0 top-9 z-40 w-[250px] rounded-[10px] p-1.5 shadow-xl"
              style={{
                background: "var(--color-bg-surface)",
                border: "1px solid var(--color-border-strong)",
              }}
            >
              <div className="max-h-[260px] overflow-y-auto">
                {workspaces.map((ws) => {
                  const isCurrent = ws.id === activeWorkspace?.id;
                  return (
                    <button
                      key={ws.id}
                      type="button"
                      role="menuitem"
                      aria-current={isCurrent ? "true" : undefined}
                      title={`${ws.name} (${ws.root_dir})`}
                      onClick={() => {
                        onSwitchWorkspace(ws.id);
                        setOpenMenu(null);
                      }}
                      className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
                      style={{
                        background: isCurrent ? "var(--color-bg-hover)" : "transparent",
                      }}
                    >
                      <Folder
                        size={13}
                        aria-hidden="true"
                        className="shrink-0"
                        style={{ color: "var(--color-text-muted)" }}
                      />
                      <span className="min-w-0 flex-1 truncate">{ws.name}</span>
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
              </div>
              {workspaces.length > 0 && (
                <div
                  className="my-1 h-[1px]"
                  style={{ background: "var(--color-border-subtle)" }}
                />
              )}
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  setOpenMenu(null);
                  onNewWorkspace();
                }}
                className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
              >
                <Plus
                  size={13}
                  aria-hidden="true"
                  className="shrink-0"
                  style={{ color: "var(--color-text-muted)" }}
                />
                <span>New Workspace</span>
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Center: Command Palette Trigger */}
      <button
        type="button"
        onClick={onOpenPalette}
        aria-label="Open command palette"
        aria-keyshortcuts="Control+K"
        title="Search commands (Ctrl+K)"
        className="flex h-[30px] min-w-[40px] flex-1 max-w-[300px] items-center gap-2 rounded-[7px] px-2.5 sm:px-3 text-left transition-colors hover:border-[var(--color-border-strong)] active:scale-[0.99]"
        style={{
          background: "var(--color-bg-canvas)",
          border: "1px solid var(--color-border-subtle)",
          color: "var(--color-text-muted)",
        }}
      >
        <Search size={13} aria-hidden="true" className="shrink-0" />
        <span className="hidden sm:inline flex-1 truncate text-[12px]">
          Search commands...
        </span>
        <span
          className="hidden md:inline-block shrink-0 rounded-[4px] px-1.5 py-0.5 text-[10.5px] font-medium"
          style={{
            background: "var(--color-bg-hover)",
            color: "var(--color-text-secondary)",
          }}
        >
          Ctrl+K
        </span>
      </button>

      {/* Right: Agents + New Pane + Layout + Theme */}
      <div className="flex shrink-0 items-center gap-1.5">
        {(["claude", "gemini", "codex"] as AgentKind[]).map((agent) => {
          const active = activeAgentRunning(agent);
          const brand = AGENT_BRAND[agent];
          return (
            <button
              key={agent}
              type="button"
              disabled={!hasWorkspace}
              aria-label={brand.label}
              aria-pressed={active}
              title={
                hasWorkspace
                  ? `Focus ${brand.label} (Shift+Click for new terminal)`
                  : "Create a workspace first"
              }
              onClick={(e) => onOpenPane({ type: "agent", agent }, e.shiftKey)}
              className="flex min-h-[28px] min-w-[28px] items-center justify-center gap-1.5 rounded-[7px] px-2 lg:px-2.5 py-1 text-[12px] font-medium transition-colors hover:brightness-110 active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
              style={{
                background: active ? brand.softBg : "var(--color-bg-surface)",
                border: `1px solid ${active ? brand.color : "var(--color-border-subtle)"}`,
                color: active ? "var(--color-text-primary)" : "var(--color-text-secondary)",
              }}
            >
              <AgentBrandIcon agent={agent} size={14} />
              <span className="hidden lg:inline">{brand.label}</span>
            </button>
          );
        })}

        <div
          className="mx-0.5 h-[18px] w-[1px]"
          style={{ background: "var(--color-border-subtle)" }}
        />

        <div ref={newContainerRef} className="relative">
          <button
            ref={newTriggerRef}
            type="button"
            disabled={!hasWorkspace}
            onClick={() => setOpenMenu((m) => (m === "new" ? null : "new"))}
            aria-label="New Pane"
            aria-haspopup="menu"
            aria-expanded={openMenu === "new"}
            title={hasWorkspace ? "New Pane" : "Create a workspace first"}
            className="flex min-h-[28px] items-center gap-1 rounded-[7px] px-2.5 py-1 text-[12px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
            style={{
              background: "var(--color-bg-surface)",
              border: "1px solid var(--color-border-subtle)",
            }}
          >
            <Plus size={13} aria-hidden="true" />
            <span className="hidden sm:inline">New</span>
          </button>

          {openMenu === "new" && hasWorkspace && (
            <div
              ref={newMenuRef}
              role="menu"
              aria-label="New Pane"
              onKeyDown={(e) =>
                handleMenuKeyNavigation(e, newMenuRef.current, () => {
                  setOpenMenu(null);
                  newTriggerRef.current?.focus();
                })
              }
              className="menu-enter absolute right-0 top-9 z-40 w-[220px] rounded-[10px] p-1.5 shadow-xl"
              style={{
                background: "var(--color-bg-surface)",
                border: "1px solid var(--color-border-strong)",
              }}
            >
              {shells.map((sh) => (
                <button
                  key={sh.id}
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    onOpenPane(
                      { type: "terminal", shell_id: sh.id === "default" ? null : sh.id },
                      true,
                      `Terminal · ${sh.name}`
                    );
                    setOpenMenu(null);
                  }}
                  className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
                >
                  <TerminalIcon
                    size={14}
                    aria-hidden="true"
                    style={{ color: "var(--color-text-secondary)" }}
                  />
                  <span className="flex-1">{sh.name}</span>
                </button>
              ))}
              <div
                className="my-1 h-[1px]"
                style={{ background: "var(--color-border-subtle)" }}
              />
              {(["claude", "gemini", "codex"] as AgentKind[]).map((agent) => (
                <button
                  key={agent}
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    onOpenPane({ type: "agent", agent }, true);
                    setOpenMenu(null);
                  }}
                  className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
                >
                  <AgentBrandIcon agent={agent} size={14} />
                  <span className="flex-1">{AGENT_BRAND[agent].label}</span>
                  <span className="text-[11px]" style={{ color: "var(--color-text-muted)" }}>
                    CLI
                  </span>
                </button>
              ))}
              <div
                className="my-1 h-[1px]"
                style={{ background: "var(--color-border-subtle)" }}
              />
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onOpenPane({ type: "files" }, false);
                  setOpenMenu(null);
                }}
                className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
              >
                <Folder
                  size={14}
                  aria-hidden="true"
                  style={{ color: "var(--color-text-secondary)" }}
                />
                <span>File Explorer</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onOpenPane({ type: "webpage", url: "http://localhost:5173" }, true);
                  setOpenMenu(null);
                }}
                className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
              >
                <Globe
                  size={14}
                  aria-hidden="true"
                  style={{ color: "var(--color-text-secondary)" }}
                />
                <span>Webpage</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onOpenPane({ type: "system" }, false);
                  setOpenMenu(null);
                }}
                className="flex min-h-[30px] w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
              >
                <Cpu
                  size={14}
                  aria-hidden="true"
                  style={{ color: "var(--color-text-secondary)" }}
                />
                <span>System & Containers</span>
              </button>
            </div>
          )}
        </div>

        <LayoutPicker
          hasWorkspace={hasWorkspace}
          activeLayout={layoutKey}
          isOpen={openMenu === "layout"}
          onToggleOpen={() => setOpenMenu((m) => (m === "layout" ? null : "layout"))}
          onClose={() => setOpenMenu(null)}
          onMenuKeyDown={(e, menuEl) =>
            handleMenuKeyNavigation(e, menuEl, () => {
              setOpenMenu(null);
              layoutTriggerRef.current?.focus();
            })
          }
          onApplyLayoutPreset={onApplyLayoutPreset}
          onEqualizeLayout={onEqualizeLayout}
          onToggleFocus={onToggleFocus}
          onCycleLayout={onCycleLayout}
          containerRef={layoutContainerRef}
          triggerRef={layoutTriggerRef}
        />

        <button
          type="button"
          onClick={onToggleTheme}
          aria-label={themeLabel}
          title={themeLabel}
          className="flex min-h-[28px] min-w-[28px] items-center justify-center rounded-[7px] p-1.5 transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97]"
          style={{ color: "var(--color-text-secondary)" }}
        >
          {theme === "dark" ? (
            <Sun size={15} aria-hidden="true" />
          ) : (
            <Moon size={15} aria-hidden="true" />
          )}
        </button>
      </div>
    </header>
  );
}
