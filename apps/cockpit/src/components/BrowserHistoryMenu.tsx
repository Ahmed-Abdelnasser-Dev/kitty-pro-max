import { useEffect, useMemo, useState } from "react";
import { Globe, Search, Trash2, X } from "lucide-react";
import type { BrowserHistoryEntry, BrowserHistoryKind } from "../types";

export interface BrowserHistoryMenuProps {
  entries: BrowserHistoryEntry[];
  query: string;
  open: boolean;
  selectedIndex: number;
  onSelect: (entry: BrowserHistoryEntry) => void;
  onDeleteEntry: (entryId: string) => void;
  onClearAll: () => void;
  onClose: () => void;
}

export function filterHistoryEntries(
  entries: BrowserHistoryEntry[],
  query: string
): BrowserHistoryEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return entries;
  return entries.filter(
    (entry) =>
      entry.query_or_url.toLowerCase().includes(q) ||
      entry.resolved_url.toLowerCase().includes(q) ||
      entry.title.toLowerCase().includes(q)
  );
}

function HistoryEntryIcon({
  faviconUrl,
  kind,
}: {
  faviconUrl: string | null;
  kind: BrowserHistoryKind;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [faviconUrl]);

  if (faviconUrl && !imgFailed) {
    return (
      <img
        src={faviconUrl}
        alt=""
        className="h-3.5 w-3.5 shrink-0 rounded-[2px] object-contain"
        onError={() => setImgFailed(true)}
      />
    );
  }

  if (kind === "search") {
    return (
      <Search
        size={12}
        aria-hidden="true"
        className="shrink-0"
        style={{ color: "var(--color-text-muted)" }}
      />
    );
  }

  return (
    <Globe
      size={12}
      aria-hidden="true"
      className="shrink-0"
      style={{ color: "var(--color-text-muted)" }}
    />
  );
}

/**
 * Workspace-scoped browser history suggestion menu.
 * Uses `role="menu"` so `BrowserPane` automatically hides native webviews while open.
 */
export function BrowserHistoryMenu({
  entries,
  query,
  open,
  selectedIndex,
  onSelect,
  onDeleteEntry,
  onClearAll,
  onClose,
}: BrowserHistoryMenuProps) {
  const filtered = useMemo(() => filterHistoryEntries(entries, query), [entries, query]);

  if (!open) return null;

  return (
    <div
      role="menu"
      aria-label="Workspace browser history"
      onMouseDown={(e) => {
        // Keep focus in the address bar while interacting with menu buttons.
        e.preventDefault();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
      className="menu-enter absolute left-0 right-0 top-[calc(100%+4px)] z-40 overflow-hidden rounded-[8px] shadow-lg"
      style={{
        background: "var(--color-bg-surface)",
        border: "1px solid var(--color-border-strong)",
      }}
    >
      <div
        className="flex items-center justify-between gap-2 px-2.5 py-1.5"
        style={{
          background: "var(--color-bg-shell)",
          borderBottom: "1px solid var(--color-border-subtle)",
        }}
      >
        <span
          className="text-[10.5px] font-medium uppercase tracking-wider"
          style={{ color: "var(--color-text-muted)" }}
        >
          {query.trim() ? "Matching History" : "Workspace History"}
        </span>
        {entries.length > 0 && (
          <button
            type="button"
            onClick={onClearAll}
            className="inline-flex items-center gap-1 rounded-[4px] px-1.5 py-0.5 text-[11px] font-medium transition-colors hover:bg-[var(--color-bg-hover)]"
            style={{ color: "var(--color-text-secondary)" }}
          >
            <Trash2 size={11} aria-hidden="true" />
            <span>Clear history</span>
          </button>
        )}
      </div>

      <div className="max-h-[260px] overflow-y-auto p-1">
        {filtered.length === 0 ? (
          <div
            className="px-2.5 py-3 text-center text-[11.5px]"
            style={{ color: "var(--color-text-muted)" }}
          >
            {entries.length === 0 ? "No workspace history yet" : "No matching history entries"}
          </div>
        ) : (
          filtered.map((entry, idx) => {
            const isSelected = idx === selectedIndex;
            const displayTitle =
              entry.title || (entry.kind === "search" ? entry.query_or_url : entry.resolved_url);
            const subtitle =
              entry.kind === "search" && entry.query_or_url !== displayTitle
                ? `${entry.query_or_url} · ${entry.resolved_url}`
                : entry.resolved_url;

            return (
              <div
                key={entry.id}
                data-highlighted={isSelected ? "true" : undefined}
                className="group flex items-center gap-1 rounded-[6px] pr-1 transition-colors hover:bg-[var(--color-bg-hover)]"
                style={{
                  background: isSelected ? "var(--color-bg-hover)" : "transparent",
                }}
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => onSelect(entry)}
                  className="flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5 text-left outline-none"
                >
                  <HistoryEntryIcon faviconUrl={entry.favicon_url} kind={entry.kind} />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span
                        className="truncate text-[12px] font-medium"
                        style={{ color: "var(--color-text-primary)" }}
                      >
                        {displayTitle}
                      </span>
                      {entry.kind === "search" && (
                        <span
                          className="shrink-0 rounded-[4px] px-1 py-0.5 text-[9.5px] font-medium uppercase tracking-wide"
                          style={{
                            background: "var(--color-bg-shell)",
                            color: "var(--color-text-muted)",
                          }}
                        >
                          Search
                        </span>
                      )}
                    </div>
                    <div
                      className="truncate text-[10.5px]"
                      style={{ color: "var(--color-text-muted)" }}
                    >
                      {subtitle}
                    </div>
                  </div>
                </button>
                <button
                  type="button"
                  aria-label={`Delete history entry ${displayTitle}`}
                  title="Remove from history"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteEntry(entry.id);
                  }}
                  className="flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-[4px] opacity-70 transition-opacity hover:bg-[var(--color-bg-active)] hover:opacity-100"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  <X size={12} aria-hidden="true" />
                </button>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
