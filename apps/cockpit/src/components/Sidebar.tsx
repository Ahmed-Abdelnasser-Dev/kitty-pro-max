import { useEffect, useRef, useState } from "react";
import {
  Cpu,
  FileCode2,
  Folder,
  GitBranch,
  Globe,
  Grid2X2,
  Pencil,
  Plus,
  Search,
  Settings,
  Terminal as TerminalIcon,
  Trash2,
  X,
} from "lucide-react";
import type { DesktopPane, DesktopWorkspace, PaneKind } from "../types";
import { AgentBrandIcon } from "./BrandIcons";

export function PaneKindIcon({ kind }: { kind: PaneKind }) {
  if (kind.type === "agent") return <AgentBrandIcon agent={kind.agent} size={14} />;
  if (kind.type === "files") return <Folder size={14} />;
  if (kind.type === "editor") return <FileCode2 size={14} />;
  if (kind.type === "system") return <Cpu size={14} />;
  if (kind.type === "webpage") return <Globe size={14} />;
  return <TerminalIcon size={14} />;
}

export interface SidebarProps {
  open: boolean;
  loading: boolean;
  workspaces: DesktopWorkspace[];
  activeWorkspaceId: string | null;
  pendingWorkspaceId: string | null;
  onNewWorkspace: () => void;
  onSwitchWorkspace: (workspaceId: string) => Promise<void> | void;
  onRenameWorkspace: (workspaceId: string, newName: string) => Promise<void>;
  onRequestRemoveWorkspace: (workspace: DesktopWorkspace) => void;
  onFocusPane: (workspaceId: string, paneId: string) => Promise<void> | void;
  onClosePane: (pane: DesktopPane) => void;
  onOpenApps: () => void;
  onOpenSettings: () => void;
}

export function Sidebar({
  open,
  loading,
  workspaces,
  activeWorkspaceId,
  pendingWorkspaceId,
  onNewWorkspace,
  onSwitchWorkspace,
  onRenameWorkspace,
  onRequestRemoveWorkspace,
  onFocusPane,
  onClosePane,
  onOpenApps,
  onOpenSettings,
}: SidebarProps) {
  const [filterQuery, setFilterQuery] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftName, setDraftName] = useState("");
  const [renameError, setRenameError] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const renameInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (editingId) {
      renameInputRef.current?.focus();
      renameInputRef.current?.select();
    }
  }, [editingId]);

  const beginRename = (ws: DesktopWorkspace) => {
    setEditingId(ws.id);
    setDraftName(ws.name);
    setRenameError(null);
  };

  const cancelRename = () => {
    setEditingId(null);
    setDraftName("");
    setRenameError(null);
  };

  const commitRename = async (ws: DesktopWorkspace) => {
    const trimmed = draftName.trim();
    if (!trimmed) {
      setRenameError("Workspace name cannot be empty");
      renameInputRef.current?.focus();
      return;
    }
    if (trimmed === ws.name) {
      cancelRename();
      return;
    }
    setRenaming(true);
    setRenameError(null);
    try {
      await onRenameWorkspace(ws.id, trimmed);
      setEditingId(null);
      setDraftName("");
      setAnnouncement(`Renamed workspace to ${trimmed}`);
    } catch (err) {
      setRenameError(String(err));
    } finally {
      setRenaming(false);
    }
  };

  const showFilter = workspaces.length >= 5;
  const normalizedQuery = filterQuery.trim().toLowerCase();
  const visibleWorkspaces =
    showFilter && normalizedQuery
      ? workspaces.filter(
          (ws) =>
            ws.name.toLowerCase().includes(normalizedQuery) ||
            ws.root_dir.toLowerCase().includes(normalizedQuery) ||
            (ws.git_branch && ws.git_branch.toLowerCase().includes(normalizedQuery))
        )
      : workspaces;

  return (
    <aside
      aria-label="Workspace navigation"
      aria-busy={loading}
      aria-hidden={!open}
      inert={!open ? true : undefined}
      data-open={open ? "true" : "false"}
      className="sidebar-shell flex shrink-0 flex-col overflow-hidden"
      style={{
        background: "var(--color-bg-shell)",
        borderRight: "1px solid var(--color-border-subtle)",
      }}
    >
      <div className="flex min-h-0 flex-1 flex-col justify-between overflow-hidden px-2.5 py-3">
        {/* Pinned Header + Optional Filter */}
        <div className="flex min-h-0 flex-1 flex-col gap-2">
          <div className="flex shrink-0 items-center justify-between px-1.5">
            <div className="flex items-center gap-1.5">
              <h2
                className="text-[11.5px] font-semibold tracking-wide"
                style={{ color: "var(--color-text-muted)" }}
              >
                Workspaces
              </h2>
              {!loading && (
                <span
                  className="rounded-full px-1.5 py-0.5 text-[10.5px] font-medium tabular-nums"
                  style={{
                    background: "var(--color-bg-surface)",
                    color: "var(--color-text-muted)",
                  }}
                >
                  {workspaces.length}
                </span>
              )}
            </div>
            <button
              type="button"
              onClick={onNewWorkspace}
              aria-label="New Workspace"
              title="New Workspace"
              className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[6px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97]"
              style={{ color: "var(--color-text-secondary)" }}
            >
              <Plus size={14} aria-hidden="true" />
            </button>
          </div>

          {showFilter && (
            <div className="relative shrink-0 px-0.5">
              <Search
                size={12}
                aria-hidden="true"
                className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2"
                style={{ color: "var(--color-text-muted)" }}
              />
              <input
                type="search"
                value={filterQuery}
                onChange={(e) => setFilterQuery(e.target.value)}
                aria-label="Filter workspaces"
                placeholder="Filter workspaces..."
                className="h-[28px] w-full rounded-[6px] pl-7 pr-7 text-[12px] outline-none select-text"
                style={{
                  background: "var(--color-bg-canvas)",
                  border: "1px solid var(--color-border-subtle)",
                  color: "var(--color-text-primary)",
                }}
              />
              {filterQuery && (
                <button
                  type="button"
                  onClick={() => setFilterQuery("")}
                  aria-label="Clear workspace filter"
                  className="absolute right-1.5 top-1/2 flex h-[20px] w-[20px] -translate-y-1/2 items-center justify-center rounded hover:bg-[var(--color-bg-hover)]"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  <X size={12} aria-hidden="true" />
                </button>
              )}
            </div>
          )}

          {/* Scrollable Workspace & Pane Tree */}
          <nav
            aria-label="Workspaces"
            className="min-h-0 flex-1 overflow-y-auto pr-0.5"
          >
            {loading ? (
              <div className="flex flex-col gap-1.5 px-1" aria-label="Loading workspaces">
                {[0, 1, 2].map((i) => (
                  <div
                    key={i}
                    className="h-[30px] rounded-[7px]"
                    style={{
                      background: "var(--color-bg-surface)",
                      opacity: 0.7 - i * 0.15,
                    }}
                  />
                ))}
              </div>
            ) : visibleWorkspaces.length === 0 ? (
              <div
                className="flex flex-col items-center gap-2 rounded-[8px] px-3 py-5 text-center text-[12px]"
                style={{ color: "var(--color-text-muted)" }}
              >
                {normalizedQuery ? (
                  <>
                    <span>No workspaces match "{filterQuery.trim()}"</span>
                    <button
                      type="button"
                      onClick={() => setFilterQuery("")}
                      className="min-h-[26px] rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium transition-colors hover:bg-[var(--color-bg-hover)]"
                      style={{
                        background: "var(--color-bg-surface)",
                        color: "var(--color-text-primary)",
                      }}
                    >
                      Clear filter
                    </button>
                  </>
                ) : (
                  <>
                    <span>No workspaces open</span>
                    <button
                      type="button"
                      onClick={onNewWorkspace}
                      className="min-h-[26px] rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium"
                      style={{
                        background: "var(--color-bg-primary)",
                        color: "var(--color-text-on-primary)",
                      }}
                    >
                      Create Workspace
                    </button>
                  </>
                )}
              </div>
            ) : (
              <ul className="flex flex-col gap-1">
                {visibleWorkspaces.map((ws) => {
                  const isActive = ws.id === activeWorkspaceId;
                  const isEditing = editingId === ws.id;
                  const isPending = pendingWorkspaceId === ws.id;

                  return (
                    <li key={ws.id} className="flex flex-col gap-0.5">
                      {isEditing ? (
                        <form
                          onSubmit={(e) => {
                            e.preventDefault();
                            void commitRename(ws);
                          }}
                          className="flex flex-col gap-1 rounded-[7px] p-1.5"
                          style={{
                            background: "var(--color-bg-surface)",
                            border: "1px solid var(--color-border-strong)",
                          }}
                        >
                          <div className="flex items-center gap-1">
                            <input
                              ref={renameInputRef}
                              type="text"
                              value={draftName}
                              disabled={renaming}
                              aria-label="Workspace name"
                              aria-invalid={renameError ? "true" : undefined}
                              onChange={(e) => {
                                setDraftName(e.target.value);
                                if (renameError && e.target.value.trim()) {
                                  setRenameError(null);
                                }
                              }}
                              onKeyDown={(e) => {
                                if (e.key === "Escape") {
                                  e.preventDefault();
                                  cancelRename();
                                }
                              }}
                              className="min-w-0 flex-1 rounded-[5px] px-2 py-1 text-[12.5px] outline-none select-text"
                              style={{
                                background: "var(--color-bg-canvas)",
                                border: `1px solid ${
                                  renameError
                                    ? "var(--color-status-danger)"
                                    : "var(--color-border-subtle)"
                                }`,
                                color: "var(--color-text-primary)",
                              }}
                            />
                            <button
                              type="button"
                              onClick={cancelRename}
                              aria-label="Cancel rename"
                              title="Cancel (Esc)"
                              className="flex min-h-[24px] min-w-[24px] items-center justify-center rounded-[5px] hover:bg-[var(--color-bg-hover)]"
                              style={{ color: "var(--color-text-muted)" }}
                            >
                              <X size={12} aria-hidden="true" />
                            </button>
                          </div>
                          {renameError && (
                            <span
                              role="alert"
                              className="px-0.5 text-[11px]"
                              style={{ color: "var(--color-status-danger)" }}
                            >
                              {renameError}
                            </span>
                          )}
                        </form>
                      ) : (
                        <div
                          className="group relative flex items-center gap-1 rounded-[7px] px-2 py-1 transition-colors hover:bg-[var(--color-bg-hover)]"
                          style={{
                            background: isActive ? "var(--color-bg-active)" : undefined,
                            borderLeft: isActive
                              ? "2px solid var(--color-accent)"
                              : "2px solid transparent",
                          }}
                        >
                          <button
                            type="button"
                            disabled={isPending}
                            aria-current={isActive ? "true" : undefined}
                            aria-expanded={isActive}
                            title={`${ws.name} (${ws.root_dir})`}
                            onClick={() => {
                              void Promise.resolve(onSwitchWorkspace(ws.id)).then(() => {
                                setAnnouncement(`Switched to ${ws.name}`);
                              });
                            }}
                            onDoubleClick={() => beginRename(ws)}
                            onKeyDown={(e) => {
                              if (e.key === "F2") {
                                e.preventDefault();
                                beginRename(ws);
                              }
                            }}
                            className="flex min-h-[26px] min-w-0 flex-1 items-center gap-2 rounded-[5px] text-left active:scale-[0.99] disabled:opacity-60"
                          >
                            <Folder
                              size={14}
                              aria-hidden="true"
                              className="shrink-0"
                              style={{
                                color: isActive
                                  ? "var(--color-text-primary)"
                                  : "var(--color-text-muted)",
                              }}
                            />
                            <div className="min-w-0 flex-1">
                              <div
                                className="truncate text-[13px] leading-tight"
                                style={{
                                  fontWeight: isActive ? 500 : 400,
                                  color: isActive
                                    ? "var(--color-text-primary)"
                                    : "var(--color-text-secondary)",
                                }}
                              >
                                {ws.name}
                              </div>
                              {isActive && ws.git_branch && (
                                <div
                                  className="mt-0.5 flex items-center gap-1 truncate text-[10.5px] leading-none"
                                  style={{ color: "var(--color-text-muted)" }}
                                >
                                  <GitBranch size={10} aria-hidden="true" className="shrink-0" />
                                  <span className="truncate">{ws.git_branch}</span>
                                </div>
                              )}
                            </div>
                            {!isActive && ws.panes.length > 0 && (
                              <span
                                className="shrink-0 rounded px-1 py-0.5 text-[10px] tabular-nums"
                                style={{ color: "var(--color-text-muted)" }}
                              >
                                {ws.panes.length}
                              </span>
                            )}
                          </button>

                          <div
                            className={`flex shrink-0 items-center gap-0.5 transition-opacity ${
                              isActive
                                ? "opacity-80 group-hover:opacity-100 group-focus-within:opacity-100"
                                : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-within:opacity-100"
                            }`}
                          >
                            <button
                              type="button"
                              onClick={() => beginRename(ws)}
                              aria-label={`Rename ${ws.name}`}
                              title={`Rename ${ws.name} (F2)`}
                              className="flex min-h-[24px] min-w-[24px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-surface)]"
                              style={{ color: "var(--color-text-secondary)" }}
                            >
                              <Pencil size={12} aria-hidden="true" />
                            </button>
                            <button
                              type="button"
                              onClick={() => onRequestRemoveWorkspace(ws)}
                              aria-label={`Remove ${ws.name}`}
                              title={`Remove ${ws.name}`}
                              className="flex min-h-[24px] min-w-[24px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-surface)]"
                              style={{ color: "var(--color-text-secondary)" }}
                            >
                              <Trash2 size={12} aria-hidden="true" />
                            </button>
                          </div>
                        </div>
                      )}

                      {isActive && ws.panes.length > 0 && (
                        <ul
                          aria-label={`${ws.name} panes`}
                          className="pane-tree-enter ml-3.5 mt-0.5 flex flex-col gap-0.5 border-l pl-2"
                          style={{ borderColor: "var(--color-border-subtle)" }}
                        >
                          {ws.panes.map((pane) => {
                            const paneFocused = ws.focused_pane_id === pane.id;
                            return (
                              <li
                                key={pane.id}
                                className="group/pane flex items-center gap-1 rounded-[6px] transition-colors hover:bg-[var(--color-bg-hover)]"
                                style={{
                                  background: paneFocused
                                    ? "var(--color-bg-surface)"
                                    : "transparent",
                                }}
                              >
                                <button
                                  type="button"
                                  aria-current={paneFocused ? "true" : undefined}
                                  title={pane.title}
                                  onClick={() => void onFocusPane(ws.id, pane.id)}
                                  className="flex min-h-[26px] min-w-0 flex-1 items-center gap-2 rounded-[6px] px-2 py-1 text-left text-[12px] active:scale-[0.99]"
                                  style={{
                                    fontWeight: paneFocused ? 500 : 400,
                                    color: paneFocused
                                      ? "var(--color-text-primary)"
                                      : "var(--color-text-secondary)",
                                  }}
                                >
                                  <PaneKindIcon kind={pane.kind} />
                                  <span className="min-w-0 flex-1 truncate">{pane.title}</span>
                                  {pane.needs_attention ? (
                                    <span
                                      role="status"
                                      aria-label="Needs attention"
                                      title="Needs attention"
                                      className="h-2 w-2 shrink-0 rounded-full"
                                      style={{ background: "var(--color-status-warn)" }}
                                    />
                                  ) : pane.running ? (
                                    <span
                                      role="status"
                                      aria-label="Running"
                                      title="Running"
                                      className="h-1.5 w-1.5 shrink-0 rounded-full"
                                      style={{ background: "var(--color-status-ok)" }}
                                    />
                                  ) : null}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => onClosePane(pane)}
                                  aria-label={`Close ${pane.title}`}
                                  title={`Close ${pane.title}`}
                                  className="mr-0.5 flex min-h-[24px] min-w-[24px] shrink-0 items-center justify-center rounded-[5px] opacity-0 transition-opacity hover:bg-[var(--color-bg-hover)] group-hover/pane:opacity-100 group-focus-within/pane:opacity-100 focus-visible:opacity-100"
                                  style={{ color: "var(--color-text-muted)" }}
                                >
                                  <X size={11} aria-hidden="true" />
                                </button>
                              </li>
                            );
                          })}
                        </ul>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </nav>
        </div>

        {/* Footer Utilities */}
        <div
          className="mt-2 flex shrink-0 flex-col gap-0.5 pt-2"
          style={{ borderTop: "1px solid var(--color-border-subtle)" }}
        >
          <button
            type="button"
            onClick={onOpenApps}
            className="flex min-h-[30px] items-center gap-2 rounded-[7px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.99]"
            style={{ color: "var(--color-text-secondary)" }}
          >
            <Grid2X2 size={14} aria-hidden="true" />
            <span>Apps & Tools</span>
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="flex min-h-[30px] items-center gap-2 rounded-[7px] px-2.5 py-1.5 text-left text-[12.5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.99]"
            style={{ color: "var(--color-text-secondary)" }}
          >
            <Settings size={14} aria-hidden="true" />
            <span>Settings</span>
          </button>
        </div>
      </div>

      <div className="sr-only" aria-live="polite">
        {announcement}
      </div>
    </aside>
  );
}
