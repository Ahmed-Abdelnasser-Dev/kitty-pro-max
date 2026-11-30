import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Folder, FolderOpen, Search, Settings, Terminal, X } from "lucide-react";
import type {
  AgentKind,
  DesktopWorkspace,
  FolderSuggestion,
  IntegrationItem,
  PaneKind,
} from "../types";
import { AgentBrandIcon } from "./BrandIcons";
import { basename } from "../lib/paths";

function useDialogEscapeAndRestore(open: boolean, onClose: () => void) {
  const openerRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  if (open && !wasOpenRef.current && typeof document !== "undefined") {
    openerRef.current = document.activeElement as HTMLElement | null;
  }

  useEffect(() => {
    wasOpenRef.current = open;
    if (!open) return;

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseRef.current();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      wasOpenRef.current = false;
      if (openerRef.current && typeof openerRef.current.focus === "function") {
        openerRef.current.focus();
      }
    };
  }, [open]);
}

export interface PaletteAction {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon: "workspace" | "terminal" | "settings" | AgentKind;
  run: () => void;
}

export function CommandPalette({
  open,
  actions,
  onClose,
}: {
  open: boolean;
  actions: PaletteAction[];
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const listboxId = useId();
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  useDialogEscapeAndRestore(open, onClose);

  useEffect(() => {
    if (open) {
      setQuery("");
      setIndex(0);
    }
  }, [open]);

  const q = query.trim().toLowerCase();
  const filtered = useMemo(
    () =>
      q
        ? actions.filter(
            (a) =>
              a.label.toLowerCase().includes(q) ||
              a.group.toLowerCase().includes(q) ||
              (a.hint && a.hint.toLowerCase().includes(q))
          )
        : actions,
    [actions, q]
  );

  const clamped = Math.min(index, Math.max(0, filtered.length - 1));
  const activeItem = filtered[clamped] ?? null;

  const grouped = useMemo(() => {
    const groups: { name: string; items: { action: PaletteAction; flatIndex: number }[] }[] = [];
    const byName = new Map<string, { action: PaletteAction; flatIndex: number }[]>();
    filtered.forEach((action, flatIndex) => {
      let arr = byName.get(action.group);
      if (!arr) {
        arr = [];
        byName.set(action.group, arr);
        groups.push({ name: action.group, items: arr });
      }
      arr.push({ action, flatIndex });
    });
    return groups;
  }, [filtered]);

  useEffect(() => {
    if (!open || !activeItem || !listRef.current) return;
    const el = listRef.current.querySelector<HTMLElement>(`#palette-opt-${CSS.escape(activeItem.id)}`);
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ block: "nearest" });
    }
  }, [open, activeItem]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center pt-[14vh]"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        className="modal-enter w-[540px] max-w-[92vw] overflow-hidden rounded-[12px] shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setIndex((i) => Math.min(filtered.length - 1, i + 1));
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            setIndex((i) => Math.max(0, i - 1));
          } else if (e.key === "Home") {
            e.preventDefault();
            setIndex(0);
          } else if (e.key === "End") {
            e.preventDefault();
            setIndex(Math.max(0, filtered.length - 1));
          } else if (e.key === "Enter" && activeItem) {
            e.preventDefault();
            activeItem.run();
            onClose();
          }
        }}
      >
        <div
          className="flex items-center gap-2.5 px-4 py-3"
          style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
        >
          <Search size={15} aria-hidden="true" style={{ color: "var(--color-text-muted)" }} />
          <input
            ref={inputRef}
            autoFocus
            type="text"
            role="combobox"
            aria-label="Search commands"
            aria-expanded="true"
            aria-controls={listboxId}
            aria-activedescendant={activeItem ? `palette-opt-${activeItem.id}` : undefined}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setIndex(0);
            }}
            placeholder="Search workspaces, agents, or commands..."
            className="flex-1 bg-transparent text-[13.5px] outline-none select-text"
            style={{ color: "var(--color-text-primary)" }}
          />
          <span
            className="rounded px-1.5 py-0.5 text-[11px]"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-muted)",
            }}
          >
            Esc
          </span>
        </div>

        <div
          ref={listRef}
          id={listboxId}
          role="listbox"
          aria-label="Available commands"
          className="max-h-[340px] overflow-y-auto p-2"
        >
          {filtered.length === 0 ? (
            <div
              className="flex flex-col items-center gap-2 px-3 py-6 text-center text-[12.5px]"
              style={{ color: "var(--color-text-muted)" }}
            >
              <span>No matching commands.</span>
              {query && (
                <button
                  type="button"
                  onClick={() => {
                    setQuery("");
                    setIndex(0);
                    inputRef.current?.focus();
                  }}
                  className="min-h-[26px] rounded-[6px] px-2.5 py-1 text-[11.5px] font-medium hover:bg-[var(--color-bg-hover)]"
                  style={{
                    background: "var(--color-bg-canvas)",
                    color: "var(--color-text-primary)",
                  }}
                >
                  Clear search
                </button>
              )}
            </div>
          ) : (
            grouped.map((group) => (
              <div key={group.name} className="mb-1.5 last:mb-0">
                <div
                  className="px-3 py-1 text-[11px] font-medium"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  {group.name}
                </div>
                {group.items.map(({ action, flatIndex }) => {
                  const active = flatIndex === clamped;
                  return (
                    <button
                      key={action.id}
                      id={`palette-opt-${action.id}`}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onMouseEnter={() => setIndex(flatIndex)}
                      onClick={() => {
                        action.run();
                        onClose();
                      }}
                      className="flex min-h-[34px] w-full items-center gap-2.5 rounded-[7px] px-3 py-1.5 text-left transition-colors"
                      style={{
                        background: active ? "var(--color-bg-hover)" : "transparent",
                      }}
                    >
                      {action.icon === "workspace" ? (
                        <Folder
                          size={14}
                          aria-hidden="true"
                          style={{ color: "var(--color-text-secondary)" }}
                        />
                      ) : action.icon === "terminal" ? (
                        <Terminal
                          size={14}
                          aria-hidden="true"
                          style={{ color: "var(--color-text-secondary)" }}
                        />
                      ) : action.icon === "settings" ? (
                        <Settings
                          size={14}
                          aria-hidden="true"
                          style={{ color: "var(--color-text-secondary)" }}
                        />
                      ) : (
                        <AgentBrandIcon agent={action.icon} size={14} />
                      )}
                      <span className="min-w-0 flex-1 truncate text-[13px]">{action.label}</span>
                      {action.hint && (
                        <span
                          className="max-w-[200px] truncate text-[11.5px]"
                          style={{ color: "var(--color-text-muted)" }}
                        >
                          {action.hint}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

export function NewWorkspaceModal({
  open,
  suggestions,
  onClose,
  onBrowseFolder,
  onCreate,
}: {
  open: boolean;
  suggestions: FolderSuggestion[];
  onClose: () => void;
  onBrowseFolder?: () => Promise<string | null>;
  onCreate: (rootDir: string, name: string | null) => Promise<void>;
}) {
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [browsing, setBrowsing] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const wasOpenRef = useRef(false);
  const pathInputRef = useRef<HTMLInputElement | null>(null);
  const headingId = useId();
  const pathInputId = useId();
  const nameInputId = useId();
  const errorId = useId();

  useDialogEscapeAndRestore(open, onClose);

  useEffect(() => {
    if (open && !wasOpenRef.current) {
      setPath(suggestions[0]?.path ?? "");
      setName("");
      setError(null);
      setBrowsing(false);
      setSubmitting(false);
    }
    wasOpenRef.current = open;
  }, [open, suggestions]);

  if (!open) return null;

  const browseFolder = async () => {
    if (!onBrowseFolder || browsing || submitting) return;
    setBrowsing(true);
    setError(null);
    try {
      const picked = await onBrowseFolder();
      if (picked) {
        setPath(picked);
        const folderName = basename(picked);
        if (!name && folderName) setName(folderName);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setBrowsing(false);
    }
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (submitting) return;
    if (!path.trim()) {
      setError("Enter a folder path.");
      pathInputRef.current?.focus();
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      await onCreate(path.trim(), name.trim() || null);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onClose}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby={headingId}
        onSubmit={submit}
        onMouseDown={(e) => e.stopPropagation()}
        className="modal-enter w-[460px] max-w-[92vw] rounded-[12px] p-5 shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 id={headingId} className="text-[15px] font-semibold">
            New Workspace
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close dialog"
            className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded hover:bg-[var(--color-bg-hover)]"
            style={{ color: "var(--color-text-muted)" }}
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>

        <label
          htmlFor={pathInputId}
          className="mb-1 block text-[12px]"
          style={{ color: "var(--color-text-secondary)" }}
        >
          Folder Path
        </label>
        <div className="mb-3 flex items-center gap-2">
          <input
            ref={pathInputRef}
            id={pathInputId}
            autoFocus
            value={path}
            aria-invalid={error ? "true" : undefined}
            aria-describedby={error ? errorId : undefined}
            onChange={(e) => {
              setPath(e.target.value);
              if (error && e.target.value.trim()) setError(null);
            }}
            placeholder="~/Programming/my-project"
            className="min-w-0 flex-1 rounded-[7px] px-3 py-2 text-[13px] outline-none select-text"
            style={{
              background: "var(--color-bg-canvas)",
              border: `1px solid ${
                error ? "var(--color-status-danger)" : "var(--color-border-strong)"
              }`,
              color: "var(--color-text-primary)",
            }}
          />
          {onBrowseFolder && (
            <button
              type="button"
              disabled={browsing || submitting}
              onClick={() => void browseFolder()}
              aria-label="Browse for folder"
              title="Choose folder..."
              className="flex min-h-[36px] shrink-0 items-center gap-1.5 rounded-[7px] px-3 py-2 text-[12.5px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] disabled:opacity-50"
              style={{
                background: "var(--color-bg-canvas)",
                border: "1px solid var(--color-border-strong)",
                color: "var(--color-text-primary)",
              }}
            >
              <FolderOpen size={14} aria-hidden="true" />
              <span>{browsing ? "Opening..." : "Browse..."}</span>
            </button>
          )}
        </div>

        {suggestions.length > 0 && (
          <div className="mb-3">
            <div className="mb-1.5 text-[11.5px]" style={{ color: "var(--color-text-muted)" }}>
              Detected Folders
            </div>
            <div className="flex max-h-[120px] flex-wrap gap-1.5 overflow-y-auto">
              {suggestions.slice(0, 12).map((s) => (
                <button
                  key={s.path}
                  type="button"
                  onClick={() => {
                    setPath(s.path);
                    setError(null);
                    if (!name) setName(s.name);
                  }}
                  className="min-h-[26px] rounded-[6px] px-2.5 py-1 text-[11.5px] transition-colors hover:bg-[var(--color-bg-hover)]"
                  style={{
                    background:
                      path === s.path ? "var(--color-bg-hover)" : "var(--color-bg-canvas)",
                    border: "1px solid var(--color-border-subtle)",
                    color: "var(--color-text-secondary)",
                  }}
                >
                  {s.name}
                </button>
              ))}
            </div>
          </div>
        )}

        <label
          htmlFor={nameInputId}
          className="mb-1 block text-[12px]"
          style={{ color: "var(--color-text-secondary)" }}
        >
          Display Name (optional)
        </label>
        <input
          id={nameInputId}
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Defaults to folder name"
          className="mb-4 w-full rounded-[7px] px-3 py-2 text-[13px] outline-none select-text"
          style={{
            background: "var(--color-bg-canvas)",
            border: "1px solid var(--color-border-subtle)",
            color: "var(--color-text-primary)",
          }}
        />

        {error && (
          <div
            id={errorId}
            role="alert"
            className="mb-3 text-[12px]"
            style={{ color: "var(--color-status-danger)" }}
          >
            {error}
          </div>
        )}

        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="min-h-[30px] rounded-[7px] px-3 py-1.5 text-[12.5px] font-medium hover:brightness-110"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting}
            className="min-h-[30px] rounded-[7px] px-3.5 py-1.5 text-[12.5px] font-medium transition-opacity disabled:opacity-50"
            style={{
              background: "var(--color-bg-primary)",
              color: "var(--color-text-on-primary)",
            }}
          >
            {submitting ? "Creating..." : "Create Workspace"}
          </button>
        </div>
      </form>
    </div>
  );
}

export function CloseGuardModal({
  targetTitle,
  reason = "process",
  onCancel,
  onConfirm,
}: {
  targetTitle: string | null;
  reason?: "process" | "unsaved";
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const headingId = useId();
  useDialogEscapeAndRestore(Boolean(targetTitle), onCancel);

  if (!targetTitle) return null;

  const isUnsaved = reason === "unsaved";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onCancel}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={headingId}
        onMouseDown={(e) => e.stopPropagation()}
        className="modal-enter w-[400px] max-w-[92vw] rounded-[12px] p-5 shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
      >
        <h3 id={headingId} className="mb-2 text-[15px] font-semibold">
          {isUnsaved ? "Discard unsaved changes?" : "Close active process?"}
        </h3>
        <p className="mb-4 text-[13px]" style={{ color: "var(--color-text-secondary)" }}>
          {isUnsaved
            ? `"${targetTitle}" has unsaved edits. Closing it will discard your changes.`
            : `"${targetTitle}" still has a running process. Closing it will terminate the session.`}
        </p>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            autoFocus
            onClick={onCancel}
            className="min-h-[30px] rounded-[7px] px-3 py-1.5 text-[12.5px] font-medium"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            {isUnsaved ? "Keep Editing" : "Cancel"}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            className="min-h-[30px] rounded-[7px] px-3.5 py-1.5 text-[12.5px] font-medium text-white"
            style={{ background: "var(--color-status-danger)" }}
          >
            {isUnsaved ? "Discard & Close" : "Close Pane"}
          </button>
        </div>
      </div>
    </div>
  );
}

export function RemoveWorkspaceModal({
  workspaceName,
  paneCount,
  activeProcessCount,
  onCancel,
  onConfirm,
}: {
  workspaceName: string | null;
  paneCount: number;
  activeProcessCount: number;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const headingId = useId();
  useDialogEscapeAndRestore(Boolean(workspaceName), onCancel);

  if (!workspaceName) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onCancel}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={headingId}
        onMouseDown={(e) => e.stopPropagation()}
        className="modal-enter w-[410px] max-w-[92vw] rounded-[12px] p-5 shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
      >
        <h3 id={headingId} className="mb-2 text-[15px] font-semibold">
          Remove "{workspaceName}"?
        </h3>
        <p className="mb-4 text-[13px]" style={{ color: "var(--color-text-secondary)" }}>
          {activeProcessCount > 0
            ? `This workspace has ${activeProcessCount} active ${
                activeProcessCount === 1 ? "process" : "processes"
              } across ${paneCount} ${paneCount === 1 ? "pane" : "panes"}. Removing it terminates those sessions and removes it from your Cockpit.`
            : `This removes the workspace and closes its ${paneCount} ${
                paneCount === 1 ? "pane" : "panes"
              }. Files on disk are not deleted.`}
        </p>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            autoFocus
            onClick={onCancel}
            className="min-h-[30px] rounded-[7px] px-3 py-1.5 text-[12.5px] font-medium"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            Keep Workspace
          </button>
          <button
            type="button"
            onClick={onConfirm}
            className="min-h-[30px] rounded-[7px] px-3.5 py-1.5 text-[12.5px] font-medium text-white"
            style={{ background: "var(--color-status-danger)" }}
          >
            Remove Workspace
          </button>
        </div>
      </div>
    </div>
  );
}

export function AppsModal({
  open,
  workspace,
  integrations,
  onClose,
  onLaunchTool,
  onOpenSurface,
}: {
  open: boolean;
  workspace: DesktopWorkspace | null;
  integrations: IntegrationItem[];
  onClose: () => void;
  onLaunchTool: (toolId: string) => void;
  onOpenSurface: (kind: PaneKind) => void;
}) {
  const headingId = useId();
  useDialogEscapeAndRestore(open, onClose);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={headingId}
        onMouseDown={(e) => e.stopPropagation()}
        className="modal-enter w-[420px] max-w-[92vw] rounded-[12px] p-5 shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
      >
        <div className="mb-3 flex items-center justify-between">
          <h3 id={headingId} className="text-[15px] font-semibold">
            Apps & Tools
          </h3>
          <button
            type="button"
            autoFocus
            onClick={onClose}
            aria-label="Close dialog"
            className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded hover:bg-[var(--color-bg-hover)]"
            style={{ color: "var(--color-text-muted)" }}
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
        <p className="mb-3 text-[12px]" style={{ color: "var(--color-text-muted)" }}>
          Workspace: {workspace?.name ?? "No Workspace"}
        </p>
        <div className="flex flex-col gap-1.5">
          {integrations.map((tool) => (
            <button
              key={tool.id}
              type="button"
              disabled={!tool.available}
              onClick={() => {
                onLaunchTool(tool.id);
                onClose();
              }}
              className="flex min-h-[36px] items-center justify-between rounded-[7px] px-3 py-2 text-left text-[13px] transition-colors disabled:cursor-not-allowed disabled:opacity-40 hover:bg-[var(--color-bg-hover)]"
              style={{ border: "1px solid var(--color-border-subtle)" }}
            >
              <span>{tool.name}</span>
              <span className="text-[11.5px]" style={{ color: "var(--color-text-muted)" }}>
                {tool.available ? "Launch" : "Not installed"}
              </span>
            </button>
          ))}
          <button
            type="button"
            disabled={!workspace}
            title={workspace ? "Open Webpage Pane" : "Create a workspace first"}
            onClick={() => {
              onOpenSurface({ type: "webpage", url: "http://localhost:5173" });
              onClose();
            }}
            className="mt-1 flex min-h-[36px] items-center justify-between rounded-[7px] px-3 py-2 text-left text-[13px] transition-colors disabled:cursor-not-allowed disabled:opacity-40 hover:bg-[var(--color-bg-hover)]"
            style={{ border: "1px solid var(--color-border-subtle)" }}
          >
            <span>Webpage Pane</span>
            <span className="text-[11.5px]" style={{ color: "var(--color-text-muted)" }}>
              {workspace ? "Open" : "Requires workspace"}
            </span>
          </button>
        </div>
      </div>
    </div>
  );
}

export function SettingsModal({
  open,
  theme,
  onToggleTheme,
  onClose,
}: {
  open: boolean;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  onClose: () => void;
}) {
  const headingId = useId();
  useDialogEscapeAndRestore(open, onClose);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.55)" }}
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={headingId}
        onMouseDown={(e) => e.stopPropagation()}
        className="modal-enter w-[400px] max-w-[92vw] rounded-[12px] p-5 shadow-2xl"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-strong)",
        }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h3 id={headingId} className="text-[15px] font-semibold">
            Settings
          </h3>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close dialog"
            className="flex min-h-[26px] min-w-[26px] items-center justify-center rounded hover:bg-[var(--color-bg-hover)]"
            style={{ color: "var(--color-text-muted)" }}
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
        <div className="flex items-center justify-between py-2">
          <span className="text-[13px]">Appearance</span>
          <button
            type="button"
            onClick={onToggleTheme}
            className="min-h-[28px] rounded-[7px] px-3 py-1 text-[12px] font-medium transition-colors hover:brightness-110"
            style={{
              background: "var(--color-bg-hover)",
              color: "var(--color-text-primary)",
            }}
          >
            {theme === "dark" ? "Dark" : "Light"}
          </button>
        </div>
        <div className="mt-2 text-[12px]" style={{ color: "var(--color-text-muted)" }}>
          Workspaces are saved to workspaces.toml in the tony-the-cat config folder (~/.config on Linux, %APPDATA% on Windows).
        </div>
      </div>
    </div>
  );
}
