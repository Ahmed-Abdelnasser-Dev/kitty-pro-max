import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  ChevronDown,
  ChevronUp,
  Code2,
  Copy,
  ExternalLink,
  Globe,
  Loader2,
  Lock,
  Minus,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import {
  classifyUrlTrust,
  isLocalDevUrl,
  isSearchUrl,
  parseBrowserInput,
} from "../lib/browserUrl";
import {
  api,
  type BrowserFindResultPayload,
  type BrowserHistoryEntry,
  type BrowserHistoryKind,
  type BrowserPaneState,
  type BrowserTabState,
} from "../types";
import { BrowserErrorCard, type BrowserErrorInfo } from "./BrowserErrorCard";
import { BrowserHistoryMenu, filterHistoryEntries } from "./BrowserHistoryMenu";

/** Native webviews draw above all HTML, so hide them while these are open. */
const OVERLAY_SELECTOR = '[aria-modal="true"], [role="menu"]';
const LAYOUT_INTERACTING_SELECTOR = '[data-layout-interacting="true"]';

const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2.5;
const ZOOM_STEP = 0.1;
const QUICK_LOCAL_PORTS = [5173, 3000, 8080, 1420] as const;

interface TabRuntimeState {
  loading: boolean;
  progress: number;
  canGoBack: boolean;
  canGoForward: boolean;
  zoom: number;
  error: BrowserErrorInfo | null;
  hasCommittedFirstPaint: boolean;
}

const DEFAULT_RUNTIME: TabRuntimeState = {
  loading: false,
  progress: 0,
  canGoBack: false,
  canGoForward: false,
  zoom: 1,
  error: null,
  hasCommittedFirstPaint: false,
};

let nextTabCounter = 1;
function createTabId(): string {
  nextTabCounter += 1;
  return `tab-${nextTabCounter}-${Math.random().toString(36).slice(2, 7)}`;
}

function clampZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return Math.round(Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, value)) * 10) / 10;
}

function deriveFallbackTitle(url: string | null): string {
  if (!url) return "New Tab";
  try {
    const parsed = new URL(url);
    return parsed.host || url;
  } catch {
    return url;
  }
}

function normalizeUrlForCompare(url: string | null): string {
  if (!url) return "";
  const trimmed = url.trim();
  if (!trimmed) return "";
  try {
    return new URL(trimmed).href;
  } catch {
    return trimmed.toLowerCase();
  }
}

function updateLocalHistoryMeta(
  entries: BrowserHistoryEntry[],
  resolvedUrl: string,
  title: string | null,
  faviconUrl: string | null
): BrowserHistoryEntry[] {
  const targetKey = normalizeUrlForCompare(resolvedUrl);
  if (!targetKey) return entries;
  let changed = false;
  const next = entries.map((entry) => {
    if (normalizeUrlForCompare(entry.resolved_url) !== targetKey) return entry;
    const nextTitle = title && title.trim() ? title.trim() : entry.title;
    const nextFavicon = faviconUrl ?? entry.favicon_url;
    if (nextTitle === entry.title && nextFavicon === entry.favicon_url) return entry;
    changed = true;
    return { ...entry, title: nextTitle, favicon_url: nextFavicon };
  });
  return changed ? next : entries;
}

function upsertLocalHistoryUrl(
  entries: BrowserHistoryEntry[],
  kind: BrowserHistoryKind,
  queryOrUrl: string,
  resolvedUrl: string,
  title: string,
  faviconUrl: string | null
): BrowserHistoryEntry[] {
  const key =
    kind === "search"
      ? queryOrUrl.trim().replace(/\s+/g, " ").toLowerCase()
      : normalizeUrlForCompare(resolvedUrl);
  if (!key) return entries;
  const now = Date.now();
  const idx = entries.findIndex((e) => {
    if (e.kind !== kind) return false;
    const eKey =
      e.kind === "search"
        ? e.query_or_url.trim().replace(/\s+/g, " ").toLowerCase()
        : normalizeUrlForCompare(e.resolved_url);
    return eKey === key;
  });
  if (idx >= 0) {
    const existing = entries[idx];
    const updated: BrowserHistoryEntry = {
      ...existing,
      query_or_url: queryOrUrl,
      resolved_url: resolvedUrl,
      title: title.trim() || existing.title,
      favicon_url: faviconUrl ?? existing.favicon_url,
      last_visited_ms: now,
      visit_count: existing.visit_count + 1,
    };
    return [updated, ...entries.slice(0, idx), ...entries.slice(idx + 1)];
  }
  const created: BrowserHistoryEntry = {
    id: `local-${now}-${Math.random().toString(36).slice(2, 7)}`,
    kind,
    query_or_url: queryOrUrl,
    resolved_url: resolvedUrl,
    title: title.trim() || deriveFallbackTitle(resolvedUrl),
    favicon_url: faviconUrl,
    last_visited_ms: now,
    visit_count: 1,
  };
  return [created, ...entries];
}

function createInitialTab(initialUrl: string): BrowserTabState {
  const trimmed = initialUrl.trim();
  if (!trimmed) {
    return {
      id: "tab-1",
      url: null,
      title: "New Tab",
      favicon_url: null,
    };
  }
  return {
    id: "tab-1",
    url: trimmed,
    title: deriveFallbackTitle(trimmed),
    favicon_url: null,
  };
}

function createNewTabState(url: string | null = null): BrowserTabState {
  return {
    id: createTabId(),
    url,
    title: deriveFallbackTitle(url),
    favicon_url: null,
  };
}

function TabFavicon({
  faviconUrl,
  loading = false,
  hasError = false,
  isSearch = false,
}: {
  faviconUrl: string | null;
  loading?: boolean;
  hasError?: boolean;
  isSearch?: boolean;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [faviconUrl]);

  if (loading) {
    return <Loader2 size={12} aria-hidden="true" className="shrink-0 animate-spin" />;
  }
  if (hasError) {
    return (
      <span
        aria-hidden="true"
        className="h-2 w-2 shrink-0 rounded-full"
        style={{ background: "var(--color-status-danger)" }}
      />
    );
  }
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
  if (isSearch) {
    return <Search size={12} aria-hidden="true" className="shrink-0" />;
  }
  return <Globe size={12} aria-hidden="true" className="shrink-0" />;
}

export interface WebpageViewProps {
  workspaceId?: string;
  paneId: string;
  initialUrl: string;
  onNavigate?: (url: string) => void;
  onTabMetaChange?: (meta: { title: string; faviconUrl: string | null }) => void;
}

export function WebpageView({
  workspaceId = "default",
  paneId,
  initialUrl,
  onNavigate,
  onTabMetaChange,
}: WebpageViewProps) {
  const initialTab = useMemo(() => createInitialTab(initialUrl), [initialUrl]);

  const [tabs, setTabs] = useState<BrowserTabState[]>(() => [initialTab]);
  const [tabsVisible, setTabsVisible] = useState(true);
  const [activeTabId, setActiveTabId] = useState<string>(() => initialTab.id);
  const [runtimes, setRuntimes] = useState<Record<string, TabRuntimeState>>({});
  const [historyEntries, setHistoryEntries] = useState<BrowserHistoryEntry[]>([]);

  const [urlInput, setUrlInput] = useState<string>(initialTab.url ?? "");
  const [addressFocused, setAddressFocused] = useState(false);
  const [coveringKind, setCoveringKind] = useState<"layout" | "overlay" | null>(null);
  const [urlError, setUrlError] = useState<string | null>(null);
  const [commandError, setCommandError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findResult, setFindResult] = useState<BrowserFindResultPayload | null>(null);

  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyFilterActive, setHistoryFilterActive] = useState(false);
  const [historySelectedIndex, setHistorySelectedIndex] = useState(-1);

  const [autoRetryByTab, setAutoRetryByTab] = useState<Record<string, boolean>>({});
  const [retryingTabId, setRetryingTabId] = useState<string | null>(null);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const hostRef = useRef<HTMLDivElement | null>(null);
  const addressBoxRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const findInputRef = useRef<HTMLInputElement | null>(null);

  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;
  const tabsVisibleRef = useRef(tabsVisible);
  tabsVisibleRef.current = tabsVisible;
  const activeTabIdRef = useRef(activeTabId);
  activeTabIdRef.current = activeTabId;

  const [hydrated, setHydrated] = useState<boolean>(
    () => typeof api.browserGetState !== "function"
  );
  const mutatedTabsRef = useRef(false);
  const createdTabsRef = useRef<Set<string>>(new Set());
  const closedTabsRef = useRef<Set<string>>(new Set());
  const erroredTabsRef = useRef<Set<string>>(new Set());
  const lastRecordedUrlByTabRef = useRef<Map<string, string>>(
    initialTab.url ? new Map([[initialTab.id, normalizeUrlForCompare(initialTab.url)]]) : new Map()
  );
  const nativeQueueRef = useRef<Promise<unknown>>(Promise.resolve());
  const mountedRef = useRef(true);
  const syncRef = useRef<(() => void) | null>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const onTabMetaChangeRef = useRef(onTabMetaChange);
  onTabMetaChangeRef.current = onTabMetaChange;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const enqueueNative = useCallback(
    (
      fn: () => Promise<unknown> | undefined,
      onError?: (err: unknown) => void
    ): Promise<void> => {
      const next = nativeQueueRef.current
        .then(() => fn() ?? Promise.resolve())
        .then(() => undefined)
        .catch((err) => {
          onError?.(err);
        });
      nativeQueueRef.current = next;
      return next;
    },
    []
  );

  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId) ?? tabs[0] ?? initialTab,
    [tabs, activeTabId, initialTab]
  );
  const activeRuntime = runtimes[activeTab.id] ?? DEFAULT_RUNTIME;
  const activeError = activeRuntime.error;
  const activeAutoRetry = Boolean(autoRetryByTab[activeTab.id]);

  const activeUrlRef = useRef<string | null>(activeTab.url);
  activeUrlRef.current = activeTab.url;
  const activeErrorRef = useRef<BrowserErrorInfo | null>(activeError);
  activeErrorRef.current = activeError;

  const persistPaneState = useCallback(
    (nextTabs: BrowserTabState[], nextActiveId: string, nextVisible: boolean) => {
      const payload: BrowserPaneState = {
        tabs_visible: nextVisible,
        active_tab_id: nextActiveId,
        tabs: nextTabs,
      };
      void api.browserSavePaneState?.(paneId, payload)?.catch(() => {});
    },
    [paneId]
  );

  // Hydrate persisted pane tabs and Workspace history safely on mount.
  useEffect(() => {
    let cancelled = false;
    mutatedTabsRef.current = false;
    const getState = api.browserGetState;
    if (typeof getState !== "function") {
      setHydrated(true);
      return;
    }
    setHydrated(false);

    let pending: ReturnType<typeof getState> | undefined;
    try {
      pending = getState();
    } catch {
      setHydrated(true);
      return;
    }

    void Promise.resolve(pending)
      .then((snapshot) => {
        if (cancelled) return;
        if (snapshot) {
          const wsHistory = snapshot.history_by_workspace?.[workspaceId];
          setHistoryEntries(Array.isArray(wsHistory) ? wsHistory : []);
          const savedPane = snapshot.panes?.[paneId];
          if (!mutatedTabsRef.current && savedPane && savedPane.tabs.length > 0) {
            const nextIds = new Set(savedPane.tabs.map((t) => t.id));
            for (const oldTab of tabsRef.current) {
              if (!nextIds.has(oldTab.id) && createdTabsRef.current.has(oldTab.id)) {
                closedTabsRef.current.add(oldTab.id);
                createdTabsRef.current.delete(oldTab.id);
                void enqueueNative(() => api.browserHide?.(paneId, oldTab.id));
                void enqueueNative(() => api.browserCloseTab?.(paneId, oldTab.id));
              }
            }
            const validActive = savedPane.tabs.some((t) => t.id === savedPane.active_tab_id)
              ? savedPane.active_tab_id
              : savedPane.tabs[0].id;
            erroredTabsRef.current.clear();
            lastRecordedUrlByTabRef.current.clear();
            for (const savedTab of savedPane.tabs) {
              if (savedTab.url) {
                lastRecordedUrlByTabRef.current.set(
                  savedTab.id,
                  normalizeUrlForCompare(savedTab.url)
                );
              }
            }
            tabsRef.current = savedPane.tabs;
            setTabs(savedPane.tabs);
            setTabsVisible(savedPane.tabs_visible);
            setActiveTabId(validActive);
            const hydratedActive =
              savedPane.tabs.find((t) => t.id === validActive) ?? savedPane.tabs[0];
            if (document.activeElement !== inputRef.current) {
              setUrlInput(hydratedActive?.url ?? "");
            }
          }
        }
        setHydrated(true);
      })
      .catch(() => {
        if (!cancelled) setHydrated(true);
      });
    return () => {
      cancelled = true;
    };
  }, [paneId, workspaceId]);

  // Keep address bar input aligned with the active tab when switching tabs.
  useEffect(() => {
    setUrlError(null);
    setCommandError(null);
    setFindResult(null);
    if (document.activeElement !== inputRef.current) {
      setUrlInput(activeTab.url ?? "");
    }
  }, [activeTab.id]);

  // Notify parent pane container of active tab title & favicon updates.
  useEffect(() => {
    onTabMetaChangeRef.current?.({
      title: activeTab.title || "New Tab",
      faviconUrl: activeTab.favicon_url,
    });
  }, [activeTab.title, activeTab.favicon_url]);

  // Subscribe to native browser events with strict pane_id & tab_id scoping.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];

    const register = (promise: Promise<() => void> | undefined) => {
      if (!promise) return;
      void promise
        .then((fn) => {
          if (cancelled) fn();
          else unlisteners.push(fn);
        })
        .catch(() => {});
    };

    register(
      api.onBrowserNavigated?.((payload) => {
        if (payload.pane_id !== paneId) return;
        const knownTab = tabsRef.current.some((t) => t.id === payload.tab_id);
        if (!knownTab) return;

        if (payload.loading) {
          erroredTabsRef.current.delete(payload.tab_id);
        }
        const isErrored = !payload.loading && erroredTabsRef.current.has(payload.tab_id);

        setRuntimes((prev) => {
          const cur = prev[payload.tab_id] ?? DEFAULT_RUNTIME;
          return {
            ...prev,
            [payload.tab_id]: {
              ...cur,
              loading: payload.loading,
              progress: payload.progress,
              canGoBack: payload.can_go_back,
              canGoForward: payload.can_go_forward,
              error: payload.loading ? null : cur.error,
              hasCommittedFirstPaint:
                cur.hasCommittedFirstPaint ||
                (!payload.loading && cur.error === null) ||
                payload.progress >= 0.9,
            },
          };
        });

        const nextUrl = payload.url && payload.url.trim().length > 0 ? payload.url : null;
        if (nextUrl && !isErrored) {
          let changed = false;
          let updatedTab: BrowserTabState | undefined;
          const nextTabs = tabsRef.current.map((t) => {
            if (t.id !== payload.tab_id) return t;
            const prevNorm = normalizeUrlForCompare(t.url);
            const nextNorm = normalizeUrlForCompare(nextUrl);
            const urlChanged = t.url !== nextUrl;
            const navigatedToNewPage = t.url !== null && prevNorm !== nextNorm;
            if (!urlChanged) {
              updatedTab = t;
              return t;
            }
            changed = true;
            const nextTitle =
              payload.loading && navigatedToNewPage
                ? deriveFallbackTitle(nextUrl)
                : t.title === "New Tab"
                  ? deriveFallbackTitle(nextUrl)
                  : t.title;
            const nextFavicon = payload.loading && navigatedToNewPage ? null : t.favicon_url;
            updatedTab = {
              ...t,
              url: nextUrl,
              title: nextTitle,
              favicon_url: nextFavicon,
            };
            return updatedTab;
          });
          if (changed) {
            tabsRef.current = nextTabs;
            setTabs(nextTabs);
            persistPaneState(nextTabs, activeTabIdRef.current, tabsVisibleRef.current);
          }

          if (
            payload.tab_id === activeTabIdRef.current &&
            document.activeElement !== inputRef.current
          ) {
            setUrlInput(nextUrl);
          }

          if (!payload.loading && !isSearchUrl(nextUrl)) {
            const normalizedNext = normalizeUrlForCompare(nextUrl);
            if (lastRecordedUrlByTabRef.current.get(payload.tab_id) !== normalizedNext) {
              lastRecordedUrlByTabRef.current.set(payload.tab_id, normalizedNext);
              const recordedTitle = updatedTab?.title || deriveFallbackTitle(nextUrl);
              const recordedFavicon = updatedTab?.favicon_url ?? null;
              setHistoryEntries((prev) =>
                upsertLocalHistoryUrl(
                  prev,
                  "url",
                  nextUrl,
                  nextUrl,
                  recordedTitle,
                  recordedFavicon
                )
              );
              void api
                .browserRecordHistory?.(
                  workspaceId,
                  "url",
                  nextUrl,
                  nextUrl,
                  recordedTitle,
                  recordedFavicon
                )
                ?.then((entries) => {
                  if (Array.isArray(entries) && entries.length > 0) {
                    setHistoryEntries(entries);
                  }
                })
                .catch(() => {});
            }
          }
        }
      })
    );

    register(
      api.onBrowserTabMeta?.((payload) => {
        if (payload.pane_id !== paneId) return;
        const currentTab = tabsRef.current.find((t) => t.id === payload.tab_id);
        if (!currentTab) return;

        const cleanTitle =
          payload.title && payload.title.trim().length > 0 ? payload.title.trim() : null;
        const cleanFavicon =
          payload.favicon_url !== undefined ? payload.favicon_url : undefined;

        let changed = false;
        const nextTabs = tabsRef.current.map((t) => {
          if (t.id !== payload.tab_id) return t;
          const nextTitle = cleanTitle ?? t.title;
          const nextFavicon = cleanFavicon !== undefined ? cleanFavicon : t.favicon_url;
          if (nextTitle === t.title && nextFavicon === t.favicon_url) return t;
          changed = true;
          return { ...t, title: nextTitle, favicon_url: nextFavicon };
        });
        if (changed) {
          tabsRef.current = nextTabs;
          setTabs(nextTabs);
          persistPaneState(nextTabs, activeTabIdRef.current, tabsVisibleRef.current);
        }

        if (
          currentTab.url &&
          !isSearchUrl(currentTab.url) &&
          (cleanTitle !== null || (cleanFavicon !== undefined && cleanFavicon !== null))
        ) {
          const targetUrl = currentTab.url;
          const metaFavicon = cleanFavicon ?? null;
          setHistoryEntries((prev) =>
            updateLocalHistoryMeta(prev, targetUrl, cleanTitle, metaFavicon)
          );
          void api
            .browserUpdateHistoryMeta?.(workspaceId, targetUrl, cleanTitle, metaFavicon)
            ?.then((entries) => {
              if (Array.isArray(entries) && entries.length > 0) {
                setHistoryEntries(entries);
              }
            })
            .catch(() => {});
        }
      })
    );

    register(
      api.onBrowserLoadError?.((payload) => {
        if (payload.pane_id !== paneId) return;
        const knownTab = tabsRef.current.some((t) => t.id === payload.tab_id);
        if (!knownTab) return;

        erroredTabsRef.current.add(payload.tab_id);
        setRetryingTabId((cur) => (cur === payload.tab_id ? null : cur));
        setRuntimes((prev) => {
          const cur = prev[payload.tab_id] ?? DEFAULT_RUNTIME;
          return {
            ...prev,
            [payload.tab_id]: {
              ...cur,
              loading: false,
              progress: 0,
              error: {
                url: payload.url,
                category: payload.category,
                code: payload.code,
                message: payload.message,
              },
            },
          };
        });
      })
    );

    register(
      api.onBrowserNewTabRequested?.((payload) => {
        if (payload.pane_id !== paneId) return;
        mutatedTabsRef.current = true;
        setHydrated(true);
        const created = createNewTabState(payload.url);
        const currentTabs = tabsRef.current;
        const sourceIdx = currentTabs.findIndex((t) => t.id === payload.source_tab_id);
        const nextTabs =
          sourceIdx >= 0
            ? [
                ...currentTabs.slice(0, sourceIdx + 1),
                created,
                ...currentTabs.slice(sourceIdx + 1),
              ]
            : [...currentTabs, created];

        tabsRef.current = nextTabs;
        setTabs(nextTabs);
        setActiveTabId(created.id);
        setRuntimes((prev) => ({
          ...prev,
          [created.id]: { ...DEFAULT_RUNTIME, loading: true, progress: 0.1 },
        }));
        if (document.activeElement !== inputRef.current) {
          setUrlInput(payload.url);
        }
        persistPaneState(nextTabs, created.id, tabsVisibleRef.current);
      })
    );

    register(
      api.onBrowserFindResult?.((payload) => {
        if (payload.pane_id !== paneId) return;
        if (payload.tab_id !== activeTabIdRef.current) return;
        setFindResult(payload);
      })
    );

    return () => {
      cancelled = true;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [paneId, persistPaneState, workspaceId]);

  // Glue the active tab's native webview to hostRef bounds, hiding it when
  // showing Quick-Jump New Tab, BrowserErrorCard, or any covering overlay.
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const tabId = activeTabId;
    let frame = 0;
    let disposed = false;
    let shown = false;
    let lastKey = "";
    let lastCoveringKind: "layout" | "overlay" | null = null;

    const handleVisibilityError = (err: unknown) => {
      if (!disposed) setCommandError(String(err));
    };

    const syncVisibility = () => {
      if (disposed || !hydrated || closedTabsRef.current.has(tabId)) return;
      const r = host.getBoundingClientRect();
      const layoutInteracting = document.querySelector(LAYOUT_INTERACTING_SELECTOR) !== null;
      const overlayCovered = document.querySelector(OVERLAY_SELECTOR) !== null;
      const nextCoveringKind: "layout" | "overlay" | null = layoutInteracting
        ? "layout"
        : overlayCovered
          ? "overlay"
          : null;
      if (nextCoveringKind !== lastCoveringKind) {
        lastCoveringKind = nextCoveringKind;
        setCoveringKind(nextCoveringKind);
      }
      const covered = nextCoveringKind !== null;
      const targetUrl = activeUrlRef.current;
      const hasErr = activeErrorRef.current !== null;
      const visible = targetUrl !== null && !hasErr && !covered && r.width >= 2 && r.height >= 2;

      if (!visible) {
        if (shown) {
          shown = false;
          lastKey = "";
          void enqueueNative(
            () => {
              if (disposed || closedTabsRef.current.has(tabId)) return;
              return api.browserHide(paneId, tabId);
            },
            handleVisibilityError
          );
        }
      } else {
        const bounds = { x: r.left, y: r.top, width: r.width, height: r.height };
        const key = `${bounds.x}:${bounds.y}:${bounds.width}:${bounds.height}`;
        if (!shown) {
          shown = true;
          lastKey = key;
          void enqueueNative(
            () => {
              if (disposed || closedTabsRef.current.has(tabId)) return;
              createdTabsRef.current.add(tabId);
              return api.browserShow(paneId, tabId, targetUrl, bounds);
            },
            handleVisibilityError
          );
        } else if (key !== lastKey) {
          lastKey = key;
          void enqueueNative(
            () => {
              if (disposed || closedTabsRef.current.has(tabId)) return;
              return api.browserSetBounds(paneId, tabId, bounds);
            },
            handleVisibilityError
          );
        }
      }
    };

    syncRef.current = syncVisibility;
    const tick = () => {
      if (disposed) return;
      syncVisibility();
      frame = requestAnimationFrame(tick);
    };
    tick();

    return () => {
      disposed = true;
      syncRef.current = null;
      cancelAnimationFrame(frame);
      if (createdTabsRef.current.has(tabId) && !closedTabsRef.current.has(tabId)) {
        void enqueueNative(() => {
          if (closedTabsRef.current.has(tabId)) return;
          return api.browserHide(paneId, tabId);
        });
      }
    };
  }, [paneId, activeTabId, hydrated, enqueueNative]);

  useEffect(() => {
    syncRef.current?.();
  }, [activeTab.url, activeError, historyOpen]);

  useEffect(() => {
    if (!historyOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (!addressBoxRef.current?.contains(e.target as Node)) {
        setHistoryOpen(false);
        setHistorySelectedIndex(-1);
      }
    };
    document.addEventListener("mousedown", onMouseDown);
    return () => document.removeEventListener("mousedown", onMouseDown);
  }, [historyOpen]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
    };
  }, []);

  const retryTabNavigation = useCallback(
    (tabId: string, targetUrl: string, onDone?: () => void) => {
      erroredTabsRef.current.delete(tabId);
      setRuntimes((prev) => {
        const cur = prev[tabId] ?? DEFAULT_RUNTIME;
        return {
          ...prev,
          [tabId]: { ...cur, error: null, loading: true, progress: 0.1 },
        };
      });
      let changed = false;
      const nextTabs = tabsRef.current.map((t) => {
        if (t.id !== tabId || t.url === targetUrl) return t;
        changed = true;
        return {
          ...t,
          url: targetUrl,
          title: t.title === "New Tab" ? deriveFallbackTitle(targetUrl) : t.title,
        };
      });
      if (changed) {
        tabsRef.current = nextTabs;
        setTabs(nextTabs);
        persistPaneState(nextTabs, activeTabIdRef.current, tabsVisibleRef.current);
      }
      if (tabId === activeTabIdRef.current && document.activeElement !== inputRef.current) {
        setUrlInput(targetUrl);
      }
      const queued = enqueueNative(
        () => {
          if (closedTabsRef.current.has(tabId) || !createdTabsRef.current.has(tabId)) {
            return;
          }
          return api.browserNavigate(paneId, tabId, targetUrl);
        },
        (err) => {
          if (mountedRef.current) setCommandError(String(err));
        }
      );
      if (onDone) {
        void queued.finally(onDone);
      }
    },
    [enqueueNative, paneId, persistPaneState]
  );

  // Localhost TCP auto-retry polling when enabled on an error screen.
  useEffect(() => {
    if (!activeError || !activeAutoRetry || !isLocalDevUrl(activeError.url)) {
      return;
    }
    let cancelled = false;
    const tabId = activeTab.id;
    const errorUrl = activeError.url;

    const timer = setInterval(() => {
      void api
        .browserProbeLocal(errorUrl)
        .then((reachable) => {
          if (cancelled || !reachable) return;
          setAutoRetryByTab((prev) => ({ ...prev, [tabId]: false }));
          retryTabNavigation(tabId, errorUrl);
        })
        .catch(() => {});
    }, 2000);

    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [activeError, activeAutoRetry, activeTab.id, retryTabNavigation]);

  const navigateTabTo = useCallback(
    (
      url: string,
      historyKind: BrowserHistoryKind = "url",
      queryOrUrl: string = url,
      presetMeta?: { title?: string | null; faviconUrl?: string | null }
    ) => {
      mutatedTabsRef.current = true;
      setHydrated(true);
      const targetTab = tabsRef.current.find((t) => t.id === activeTabIdRef.current) ?? activeTab;
      const prevUrl = targetTab.url;
      const fallbackTitle =
        presetMeta?.title?.trim() ||
        (historyKind === "search" ? queryOrUrl : deriveFallbackTitle(url));
      const initialFavicon =
        presetMeta?.faviconUrl !== undefined
          ? presetMeta.faviconUrl
          : prevUrl === url
            ? targetTab.favicon_url
            : null;

      erroredTabsRef.current.delete(targetTab.id);
      lastRecordedUrlByTabRef.current.set(targetTab.id, normalizeUrlForCompare(url));
      setUrlError(null);
      setCommandError(null);
      setUrlInput(url);

      const nextTabs = tabsRef.current.map((t) =>
        t.id === targetTab.id
          ? { ...t, url, title: fallbackTitle, favicon_url: initialFavicon }
          : t
      );
      tabsRef.current = nextTabs;
      setTabs(nextTabs);
      setRuntimes((prev) => ({
        ...prev,
        [targetTab.id]: {
          ...(prev[targetTab.id] ?? DEFAULT_RUNTIME),
          error: null,
          loading: true,
          progress: 0.1,
        },
      }));
      persistPaneState(nextTabs, targetTab.id, tabsVisibleRef.current);

      if (prevUrl !== null) {
        void enqueueNative(
          () => {
            if (
              closedTabsRef.current.has(targetTab.id) ||
              !createdTabsRef.current.has(targetTab.id)
            ) {
              return;
            }
            return api.browserNavigate(paneId, targetTab.id, url);
          },
          (err) => {
            if (mountedRef.current) setCommandError(String(err));
          }
        );
      }

      setHistoryEntries((prev) =>
        upsertLocalHistoryUrl(
          prev,
          historyKind,
          queryOrUrl,
          url,
          fallbackTitle,
          initialFavicon
        )
      );
      void api
        .browserRecordHistory?.(
          workspaceId,
          historyKind,
          queryOrUrl,
          url,
          fallbackTitle,
          initialFavicon
        )
        ?.then((entries) => {
          if (Array.isArray(entries) && entries.length > 0) {
            setHistoryEntries(entries);
          }
        })
        .catch(() => {});

      onNavigate?.(url);
    },
    [activeTab, enqueueNative, onNavigate, paneId, persistPaneState, workspaceId]
  );

  const handleSubmitUrl = (e: React.FormEvent) => {
    e.preventDefault();
    const parsed = parseBrowserInput(urlInput);
    if (!parsed.ok) {
      setUrlError(parsed.error);
      return;
    }
    setHistoryOpen(false);
    setHistorySelectedIndex(-1);
    inputRef.current?.blur();
    navigateTabTo(parsed.url, parsed.kind, parsed.displayInput);
  };

  const historyQuery = historyFilterActive ? urlInput : "";
  const filteredHistory = useMemo(
    () => filterHistoryEntries(historyEntries, historyQuery),
    [historyEntries, historyQuery]
  );

  const handleSelectHistoryEntry = useCallback(
    (entry: BrowserHistoryEntry) => {
      setHistoryOpen(false);
      setHistorySelectedIndex(-1);
      inputRef.current?.blur();
      navigateTabTo(entry.resolved_url, entry.kind, entry.query_or_url, {
        title: entry.title || deriveFallbackTitle(entry.resolved_url),
        faviconUrl: entry.favicon_url,
      });
    },
    [navigateTabTo]
  );

  const handleDeleteHistoryEntry = useCallback(
    (entryId: string) => {
      void api
        .browserDeleteHistoryEntry?.(workspaceId, entryId)
        ?.then((entries) => {
          if (Array.isArray(entries)) {
            setHistoryEntries(entries);
          } else {
            setHistoryEntries((prev) => prev.filter((e) => e.id !== entryId));
          }
          setHistorySelectedIndex(-1);
        })
        .catch((err) => {
          setCommandError(String(err));
        });
    },
    [workspaceId]
  );

  const handleClearWorkspaceHistory = useCallback(() => {
    void api
      .browserClearWorkspaceHistory?.(workspaceId)
      ?.then(() => {
        setHistoryEntries([]);
        setHistorySelectedIndex(-1);
      })
      .catch((err) => {
        setCommandError(String(err));
      });
  }, [workspaceId]);

  const openBlankTab = useCallback(() => {
    mutatedTabsRef.current = true;
    setHydrated(true);
    const created = createNewTabState(null);
    const nextTabs = [...tabsRef.current, created];
    tabsRef.current = nextTabs;
    setTabs(nextTabs);
    setActiveTabId(created.id);
    setFindOpen(false);
    setFindQuery("");
    setFindResult(null);
    setUrlInput("");
    persistPaneState(nextTabs, created.id, tabsVisibleRef.current);
  }, [persistPaneState]);

  const closeTab = useCallback(
    (tabId: string) => {
      mutatedTabsRef.current = true;
      setHydrated(true);
      const currentTabs = tabsRef.current;
      const idx = currentTabs.findIndex((t) => t.id === tabId);
      if (idx < 0) return;

      closedTabsRef.current.add(tabId);
      erroredTabsRef.current.delete(tabId);
      lastRecordedUrlByTabRef.current.delete(tabId);
      if (createdTabsRef.current.has(tabId)) {
        createdTabsRef.current.delete(tabId);
      }

      if (currentTabs.length === 1) {
        // Last-tab reset invariant: keep pane open with a fresh Quick-Jump New Tab.
        void enqueueNative(() => api.browserHide?.(paneId, tabId));
        void enqueueNative(() => api.browserCloseTab?.(paneId, tabId));
        const resetTab = createNewTabState(null);
        const nextTabs = [resetTab];
        tabsRef.current = nextTabs;
        setTabs(nextTabs);
        setActiveTabId(resetTab.id);
        setRuntimes({});
        setAutoRetryByTab({});
        setFindOpen(false);
        setFindQuery("");
        setFindResult(null);
        setUrlInput("");
        persistPaneState(nextTabs, resetTab.id, tabsVisibleRef.current);
        return;
      }

      void enqueueNative(() => api.browserCloseTab?.(paneId, tabId));
      const nextTabs = currentTabs.filter((t) => t.id !== tabId);
      let nextActiveId = activeTabIdRef.current;
      if (tabId === activeTabIdRef.current) {
        const adjacent = nextTabs[Math.min(idx, nextTabs.length - 1)] ?? nextTabs[0];
        nextActiveId = adjacent.id;
      }
      tabsRef.current = nextTabs;
      setTabs(nextTabs);
      setActiveTabId(nextActiveId);
      setRuntimes((prev) => {
        const copy = { ...prev };
        delete copy[tabId];
        return copy;
      });
      setAutoRetryByTab((prev) => {
        const copy = { ...prev };
        delete copy[tabId];
        return copy;
      });
      persistPaneState(nextTabs, nextActiveId, tabsVisibleRef.current);
    },
    [enqueueNative, paneId, persistPaneState]
  );

  const toggleTabsVisible = useCallback(() => {
    const next = !tabsVisibleRef.current;
    setTabsVisible(next);
    persistPaneState(tabsRef.current, activeTabIdRef.current, next);
  }, [persistPaneState]);

  const applyZoom = useCallback(
    (nextZoom: number) => {
      const clamped = clampZoom(nextZoom);
      const tabId = activeTabIdRef.current;
      setRuntimes((prev) => ({
        ...prev,
        [tabId]: { ...(prev[tabId] ?? DEFAULT_RUNTIME), zoom: clamped },
      }));
      void api.browserSetZoom?.(paneId, tabId, clamped)?.catch((err) => {
        setCommandError(String(err));
      });
    },
    [paneId]
  );

  const closeFindBar = useCallback(() => {
    setFindOpen(false);
    setFindQuery("");
    setFindResult(null);
    void api.browserClearFind?.(paneId, activeTabIdRef.current)?.catch(() => {});
  }, [paneId]);

  const openFindBar = useCallback(() => {
    setFindOpen(true);
    setTimeout(() => {
      findInputRef.current?.focus();
      findInputRef.current?.select();
    }, 0);
  }, []);

  const handleCopyUrl = useCallback(() => {
    if (!activeTab.url) return;
    if (navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(activeTab.url).catch(() => {});
    }
    setCopied(true);
    if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
    copyTimerRef.current = setTimeout(() => setCopied(false), 1500);
  }, [activeTab.url]);

  const handleRetryError = useCallback(() => {
    const tabId = activeTab.id;
    const errorUrl = activeError?.url ?? activeTab.url;
    if (!errorUrl) {
      setRetryingTabId(null);
      return;
    }
    setRetryingTabId(tabId);
    retryTabNavigation(tabId, errorUrl, () => {
      if (mountedRef.current) {
        setRetryingTabId((cur) => (cur === tabId ? null : cur));
      }
    });
  }, [activeError?.url, activeTab.id, activeTab.url, retryTabNavigation]);

  const handlePaneKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    const key = e.key.toLowerCase();
    if (key === "l") {
      e.preventDefault();
      inputRef.current?.focus();
      inputRef.current?.select();
    } else if (key === "f") {
      e.preventDefault();
      openFindBar();
    } else if (key === "t") {
      e.preventDefault();
      openBlankTab();
    } else if (key === "w") {
      e.preventDefault();
      closeTab(activeTab.id);
    } else if (key === "=" || key === "+") {
      e.preventDefault();
      applyZoom(activeRuntime.zoom + ZOOM_STEP);
    } else if (key === "-") {
      e.preventDefault();
      applyZoom(activeRuntime.zoom - ZOOM_STEP);
    } else if (key === "0") {
      e.preventDefault();
      applyZoom(1);
    }
  };

  const trust = classifyUrlTrust(activeTab.url);
  const recentSearches = useMemo(
    () => historyEntries.filter((e) => e.kind === "search").slice(0, 6),
    [historyEntries]
  );
  const recentLinks = useMemo(
    () => historyEntries.filter((e) => e.kind === "url").slice(0, 8),
    [historyEntries]
  );

  const iconButtonClass =
    "flex min-h-[26px] min-w-[26px] items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.94] disabled:cursor-not-allowed disabled:opacity-40";

  return (
    <div
      ref={containerRef}
      onKeyDown={handlePaneKeyDown}
      className="flex h-full flex-col overflow-hidden"
    >
      {/* Collapsible Tab Strip */}
      <div
        className="browser-tab-strip shrink-0"
        data-open={tabsVisible ? "true" : "false"}
        aria-hidden={!tabsVisible}
        style={{
          background: "var(--color-bg-shell)",
          borderBottom: "1px solid var(--color-border-subtle)",
        }}
      >
        <div className="flex h-[32px] items-center gap-1 px-2 py-0.5">
          <div
            role="tablist"
            aria-label="Browser tabs"
            className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto"
          >
            {tabs.map((tab) => {
              const isSelected = tab.id === activeTab.id;
              const rt = runtimes[tab.id] ?? DEFAULT_RUNTIME;
              return (
                <div
                  key={tab.id}
                  className="browser-tab-enter group flex h-[24px] max-w-[170px] min-w-[80px] shrink-0 items-center rounded-[6px] pl-2 pr-1 transition-colors"
                  style={{
                    background: isSelected ? "var(--color-bg-surface)" : "transparent",
                    border: `1px solid ${
                      isSelected ? "var(--color-border-strong)" : "transparent"
                    }`,
                    color: isSelected
                      ? "var(--color-text-primary)"
                      : "var(--color-text-secondary)",
                  }}
                >
                  <button
                    type="button"
                    role="tab"
                    aria-selected={isSelected}
                    tabIndex={tabsVisible ? 0 : -1}
                    onClick={() => setActiveTabId(tab.id)}
                    onMouseDown={(e) => {
                      if (e.button === 1) {
                        e.preventDefault();
                        closeTab(tab.id);
                      }
                    }}
                    title={tab.title || "New Tab"}
                    className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[11.5px] font-medium outline-none"
                  >
                    <TabFavicon
                      faviconUrl={tab.favicon_url}
                      loading={rt.loading}
                      hasError={rt.error !== null}
                      isSearch={tab.url === null}
                    />
                    <span className="truncate">{tab.title || "New Tab"}</span>
                  </button>
                  <button
                    type="button"
                    tabIndex={tabsVisible ? 0 : -1}
                    aria-label={`Close tab ${tab.title || "New Tab"}`}
                    title="Close tab"
                    onClick={(e) => {
                      e.stopPropagation();
                      closeTab(tab.id);
                    }}
                    className="ml-0.5 flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-[4px] opacity-70 transition-opacity hover:bg-[var(--color-bg-hover)] hover:opacity-100"
                  >
                    <X size={11} aria-hidden="true" />
                  </button>
                </div>
              );
            })}

            <button
              type="button"
              tabIndex={tabsVisible ? 0 : -1}
              aria-label="New tab"
              title="New tab (Ctrl+T)"
              onClick={openBlankTab}
              className="flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.94]"
              style={{ color: "var(--color-text-muted)" }}
            >
              <Plus size={13} aria-hidden="true" />
            </button>
          </div>

          <button
            type="button"
            tabIndex={tabsVisible ? 0 : -1}
            aria-label="Collapse tabs"
            title="Collapse tab strip"
            onClick={toggleTabsVisible}
            className="flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-[5px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.94]"
            style={{ color: "var(--color-text-muted)" }}
          >
            <ChevronUp size={13} aria-hidden="true" />
          </button>
        </div>
      </div>

      {/* Browser Toolbar */}
      <form
        onSubmit={handleSubmitUrl}
        className="flex h-[38px] shrink-0 items-center gap-1 px-2.5"
        style={{
          background: "var(--color-bg-surface)",
          borderBottom: "1px solid var(--color-border-subtle)",
        }}
      >
        <button
          type="button"
          onClick={() => {
            const tabId = activeTab.id;
            erroredTabsRef.current.delete(tabId);
            setRuntimes((prev) => {
              const cur = prev[tabId];
              if (!cur?.error) return prev;
              return { ...prev, [tabId]: { ...cur, error: null } };
            });
            void api
              .browserGoBack(paneId, tabId)
              .catch((err) => setCommandError(String(err)));
          }}
          disabled={!activeRuntime.canGoBack || activeTab.url === null}
          aria-label="Back"
          title="Back"
          className={iconButtonClass}
          style={{ color: "var(--color-text-muted)" }}
        >
          <ArrowLeft size={13} aria-hidden="true" />
        </button>

        <button
          type="button"
          onClick={() => {
            const tabId = activeTab.id;
            erroredTabsRef.current.delete(tabId);
            setRuntimes((prev) => {
              const cur = prev[tabId];
              if (!cur?.error) return prev;
              return { ...prev, [tabId]: { ...cur, error: null } };
            });
            void api
              .browserGoForward(paneId, tabId)
              .catch((err) => setCommandError(String(err)));
          }}
          disabled={!activeRuntime.canGoForward || activeTab.url === null}
          aria-label="Forward"
          title="Forward"
          className={iconButtonClass}
          style={{ color: "var(--color-text-muted)" }}
        >
          <ArrowRight size={13} aria-hidden="true" />
        </button>

        {activeRuntime.loading ? (
          <button
            type="button"
            onClick={() =>
              void api
                .browserStop(paneId, activeTab.id)
                .catch((err) => setCommandError(String(err)))
            }
            aria-label="Stop loading"
            title="Stop loading"
            className={iconButtonClass}
            style={{ color: "var(--color-text-primary)" }}
          >
            <X size={13} aria-hidden="true" />
          </button>
        ) : (
          <button
            type="button"
            onClick={() => {
              const tabId = activeTab.id;
              erroredTabsRef.current.delete(tabId);
              setRuntimes((prev) => ({
                ...prev,
                [tabId]: {
                  ...(prev[tabId] ?? DEFAULT_RUNTIME),
                  error: null,
                  loading: true,
                  progress: 0.1,
                },
              }));
              void api
                .browserReload(paneId, tabId)
                .catch((err) => setCommandError(String(err)));
            }}
            disabled={activeTab.url === null}
            aria-label="Reload page"
            title="Reload page"
            className={iconButtonClass}
            style={{ color: "var(--color-text-muted)" }}
          >
            <RefreshCw size={13} aria-hidden="true" />
          </button>
        )}

        {/* Smart Address Bar */}
        <div
          ref={addressBoxRef}
          onBlur={(e) => {
            if (!addressBoxRef.current?.contains(e.relatedTarget as Node | null)) {
              setAddressFocused(false);
              setHistoryOpen(false);
              setHistorySelectedIndex(-1);
            }
          }}
          className="relative ml-1 flex h-[28px] min-w-0 flex-1 items-center gap-1.5 rounded-[6px] px-2"
          style={{
            background: "var(--color-bg-canvas)",
            border: `1px solid ${
              urlError ? "var(--color-status-danger)" : "var(--color-border-subtle)"
            }`,
          }}
        >
          {trust === "local" ? (
            <span
              title="Local development server"
              className="inline-flex shrink-0 items-center gap-1 rounded-[4px] px-1.5 py-0.5 text-[10px] font-semibold tracking-wide"
              style={{
                background: "var(--color-bg-hover)",
                color: "var(--color-status-ok)",
              }}
            >
              <span
                aria-hidden="true"
                className="h-1.5 w-1.5 rounded-full animate-pulse"
                style={{ background: "var(--color-status-ok)" }}
              />
              LOCAL
            </span>
          ) : trust === "https" ? (
            <Lock
              size={12}
              aria-hidden="true"
              className="shrink-0"
              style={{ color: "var(--color-status-ok)" }}
            />
          ) : trust === "http" ? (
            <AlertTriangle
              size={12}
              aria-hidden="true"
              className="shrink-0"
              style={{ color: "var(--color-status-warn)" }}
            />
          ) : (
            <Search
              size={12}
              aria-hidden="true"
              className="shrink-0"
              style={{ color: "var(--color-text-muted)" }}
            />
          )}

          <input
            ref={inputRef}
            type="text"
            aria-label="Page URL"
            aria-invalid={urlError ? "true" : undefined}
            aria-expanded={historyOpen}
            aria-haspopup="menu"
            value={urlInput}
            onFocus={(e) => {
              e.currentTarget.select();
              setAddressFocused(true);
              setHistoryFilterActive(false);
              setHistorySelectedIndex(-1);
              setHistoryOpen(true);
            }}
            onChange={(e) => {
              setUrlInput(e.target.value);
              if (urlError) setUrlError(null);
              setHistoryFilterActive(true);
              setHistorySelectedIndex(-1);
              setHistoryOpen(true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                if (historyOpen) {
                  e.preventDefault();
                  e.stopPropagation();
                  setHistoryOpen(false);
                  setHistorySelectedIndex(-1);
                }
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                if (!historyOpen) {
                  setHistoryOpen(true);
                  setHistorySelectedIndex(filteredHistory.length > 0 ? 0 : -1);
                } else if (filteredHistory.length > 0) {
                  setHistorySelectedIndex((idx) => (idx + 1) % filteredHistory.length);
                }
              } else if (e.key === "ArrowUp") {
                if (historyOpen && filteredHistory.length > 0) {
                  e.preventDefault();
                  setHistorySelectedIndex((idx) =>
                    idx <= 0 ? filteredHistory.length - 1 : idx - 1
                  );
                }
              } else if (e.key === "Enter") {
                if (
                  historyOpen &&
                  historySelectedIndex >= 0 &&
                  historySelectedIndex < filteredHistory.length
                ) {
                  e.preventDefault();
                  handleSelectHistoryEntry(filteredHistory[historySelectedIndex]);
                }
              }
            }}
            placeholder="Search or enter URL (e.g. localhost:5173)"
            className="min-w-0 flex-1 bg-transparent text-[12px] outline-none select-text"
            style={{ color: "var(--color-text-primary)" }}
          />

          {addressFocused && urlInput.length > 0 && (
            <button
              type="button"
              tabIndex={-1}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                setUrlInput("");
                setUrlError(null);
                setHistoryFilterActive(false);
                setHistorySelectedIndex(-1);
                setHistoryOpen(true);
                inputRef.current?.focus();
              }}
              aria-label="Clear URL"
              title="Clear URL"
              className="flex h-[20px] w-[20px] shrink-0 items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)]"
              style={{ color: "var(--color-text-muted)" }}
            >
              <X size={11} aria-hidden="true" />
            </button>
          )}

          <button
            type="button"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              if (historyOpen) {
                setHistoryOpen(false);
                setHistorySelectedIndex(-1);
              } else {
                setHistoryFilterActive(false);
                setHistorySelectedIndex(-1);
                setHistoryOpen(true);
                inputRef.current?.focus();
              }
            }}
            aria-label="Workspace history"
            aria-expanded={historyOpen}
            aria-haspopup="menu"
            title="Workspace history"
            className="flex h-[20px] w-[20px] shrink-0 items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)]"
            style={{ color: "var(--color-text-muted)" }}
          >
            <ChevronDown size={11} aria-hidden="true" />
          </button>

          {activeTab.url !== null && (
            <button
              type="button"
              onClick={handleCopyUrl}
              aria-label={copied ? "Copied URL" : "Copy URL"}
              title="Copy URL"
              className="flex h-[20px] shrink-0 items-center gap-1 rounded-[4px] px-1 text-[11px] transition-colors hover:bg-[var(--color-bg-hover)]"
              style={{
                color: copied ? "var(--color-status-ok)" : "var(--color-text-muted)",
              }}
            >
              {copied ? (
                <>
                  <Check size={11} aria-hidden="true" />
                  <span aria-live="polite">Copied</span>
                </>
              ) : (
                <Copy size={11} aria-hidden="true" />
              )}
            </button>
          )}

          <BrowserHistoryMenu
            entries={historyEntries}
            query={historyQuery}
            open={historyOpen}
            selectedIndex={historySelectedIndex}
            onSelect={handleSelectHistoryEntry}
            onDeleteEntry={handleDeleteHistoryEntry}
            onClearAll={handleClearWorkspaceHistory}
            onClose={() => {
              setHistoryOpen(false);
              setHistorySelectedIndex(-1);
            }}
          />
        </div>

        {/* Right Controls Cluster */}
        {!tabsVisible && (
          <button
            type="button"
            onClick={toggleTabsVisible}
            aria-label="Show tabs"
            aria-expanded={false}
            title="Show tab strip"
            className="inline-flex h-[24px] shrink-0 items-center gap-1 rounded-[5px] px-2 text-[11px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.96]"
            style={{
              background: "var(--color-bg-shell)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-secondary)",
            }}
          >
            <span>
              {tabs.length} {tabs.length === 1 ? "tab" : "tabs"}
            </span>
            <ChevronDown size={11} aria-hidden="true" />
          </button>
        )}

        <div
          className="hidden sm:flex items-center rounded-[5px] px-0.5"
          style={{
            background: "var(--color-bg-shell)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <button
            type="button"
            onClick={() => applyZoom(activeRuntime.zoom - ZOOM_STEP)}
            disabled={activeTab.url === null || activeRuntime.zoom <= MIN_ZOOM}
            aria-label="Zoom out"
            title="Zoom out (Ctrl+-)"
            className="flex h-[22px] w-[20px] items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)] disabled:opacity-40"
            style={{ color: "var(--color-text-muted)" }}
          >
            <Minus size={11} aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={() => applyZoom(1)}
            disabled={activeTab.url === null}
            aria-label="Reset zoom"
            title="Reset zoom (Ctrl+0)"
            className="h-[22px] px-1 text-[10.5px] font-medium tabular-nums transition-colors hover:bg-[var(--color-bg-hover)] disabled:opacity-40"
            style={{ color: "var(--color-text-secondary)" }}
          >
            {Math.round(activeRuntime.zoom * 100)}%
          </button>
          <button
            type="button"
            onClick={() => applyZoom(activeRuntime.zoom + ZOOM_STEP)}
            disabled={activeTab.url === null || activeRuntime.zoom >= MAX_ZOOM}
            aria-label="Zoom in"
            title="Zoom in (Ctrl++)"
            className="flex h-[22px] w-[20px] items-center justify-center rounded-[4px] transition-colors hover:bg-[var(--color-bg-hover)] disabled:opacity-40"
            style={{ color: "var(--color-text-muted)" }}
          >
            <Plus size={11} aria-hidden="true" />
          </button>
        </div>

        <button
          type="button"
          onClick={() => (findOpen ? closeFindBar() : openFindBar())}
          disabled={activeTab.url === null}
          aria-label="Toggle find in page"
          aria-pressed={findOpen}
          title="Find in page (Ctrl+F)"
          className={iconButtonClass}
          style={{
            color: findOpen ? "var(--color-accent)" : "var(--color-text-muted)",
          }}
        >
          <Search size={13} aria-hidden="true" />
        </button>

        <button
          type="button"
          onClick={() =>
            void api
              .browserToggleDevtools?.(paneId, activeTab.id)
              ?.catch((err) => setCommandError(String(err)))
          }
          disabled={activeTab.url === null}
          aria-label="Toggle DevTools"
          title="Toggle DevTools"
          className={iconButtonClass}
          style={{ color: "var(--color-text-muted)" }}
        >
          <Code2 size={13} aria-hidden="true" />
        </button>

        <button
          type="button"
          onClick={() => {
            if (activeTab.url) {
              void api
                .openExternalUrl(activeTab.url)
                .catch((err) => setCommandError(String(err)));
            }
          }}
          disabled={activeTab.url === null}
          aria-label="Open in external browser"
          title="Open in external browser"
          className={iconButtonClass}
          style={{ color: "var(--color-text-muted)" }}
        >
          <ExternalLink size={13} aria-hidden="true" />
        </button>
      </form>

      {/* Edge-anchored Loading Progress Bar */}
      <div
        aria-hidden="true"
        className="relative h-[2px] w-full shrink-0 overflow-hidden"
        style={{ background: "transparent" }}
      >
        {activeRuntime.loading &&
          (activeRuntime.progress > 0 && activeRuntime.progress < 1 ? (
            <div
              className="h-full transition-[width,opacity] duration-150 ease-out"
              style={{
                width: `${Math.max(8, Math.round(activeRuntime.progress * 100))}%`,
                background: "var(--color-accent)",
              }}
            />
          ) : (
            <div className="browser-progress-indeterminate h-full w-full" />
          ))}
      </div>

      {/* Inline Find-in-Page Strip */}
      {findOpen && (
        <div
          className="flex h-[34px] shrink-0 items-center gap-1.5 px-3"
          style={{
            background: "var(--color-bg-shell)",
            borderBottom: "1px solid var(--color-border-subtle)",
          }}
        >
          <Search
            size={12}
            aria-hidden="true"
            className="shrink-0"
            style={{ color: "var(--color-text-muted)" }}
          />
          <input
            ref={findInputRef}
            type="text"
            aria-label="Find in page"
            value={findQuery}
            onChange={(e) => {
              const q = e.target.value;
              setFindQuery(q);
              if (!q.trim()) {
                setFindResult(null);
                void api.browserClearFind?.(paneId, activeTab.id)?.catch(() => {});
              } else {
                void api
                  .browserFind?.(paneId, activeTab.id, q, true, false)
                  ?.catch(() => {});
              }
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                closeFindBar();
              } else if (e.key === "Enter" && findQuery.trim()) {
                e.preventDefault();
                void api
                  .browserFind?.(paneId, activeTab.id, findQuery, !e.shiftKey, true)
                  ?.catch(() => {});
              }
            }}
            placeholder="Find in page..."
            className="min-w-0 flex-1 bg-transparent text-[12px] outline-none select-text"
            style={{ color: "var(--color-text-primary)" }}
          />
          {findResult && findQuery.trim() && (
            <span
              aria-live="polite"
              className="shrink-0 text-[11px] tabular-nums"
              style={{ color: "var(--color-text-muted)" }}
            >
              {findResult.active_match} / {findResult.total_matches}
            </span>
          )}
          <button
            type="button"
            aria-label="Previous match"
            disabled={!findQuery.trim()}
            onClick={() =>
              void api
                .browserFind?.(paneId, activeTab.id, findQuery, false, true)
                ?.catch(() => {})
            }
            className={iconButtonClass}
            style={{ color: "var(--color-text-muted)" }}
          >
            <ChevronUp size={13} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Next match"
            disabled={!findQuery.trim()}
            onClick={() =>
              void api
                .browserFind?.(paneId, activeTab.id, findQuery, true, true)
                ?.catch(() => {})
            }
            className={iconButtonClass}
            style={{ color: "var(--color-text-muted)" }}
          >
            <ChevronDown size={13} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Close find"
            onClick={closeFindBar}
            className={iconButtonClass}
            style={{ color: "var(--color-text-muted)" }}
          >
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      )}

      {/* Validation / Command Alert Banner */}
      {(urlError ?? commandError) && (
        <div
          role="alert"
          className="shrink-0 px-3 py-1.5 text-[11.5px]"
          style={{
            background: "var(--color-bg-canvas)",
            borderBottom: "1px solid var(--color-border-subtle)",
            color: "var(--color-status-danger)",
          }}
        >
          {urlError ?? commandError}
        </div>
      )}

      {/* Viewport Host (Quick-Jump New Tab, BrowserErrorCard, Skeleton, or Native Webview) */}
      <div
        ref={hostRef}
        data-testid="browser-host"
        className="relative min-h-0 w-full flex-1 overflow-hidden"
        style={{ background: "var(--color-bg-canvas)" }}
      >
        {activeTab.url === null ? (
          <div className="pane-enter flex h-full w-full flex-col overflow-y-auto p-6">
            <div className="mx-auto w-full max-w-[520px] space-y-5">
              <div>
                <h2
                  className="text-[14px] font-semibold"
                  style={{ color: "var(--color-text-primary)" }}
                >
                  Quick Jump
                </h2>
                <p
                  className="mt-0.5 text-[12px]"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  Local development ports and recent activity in this workspace
                </p>
              </div>

              <div>
                <div
                  className="mb-2 text-[11px] font-medium uppercase tracking-wider"
                  style={{ color: "var(--color-text-muted)" }}
                >
                  Local Servers
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {QUICK_LOCAL_PORTS.map((port) => {
                    const url = `http://localhost:${port}`;
                    return (
                      <button
                        key={port}
                        type="button"
                        onClick={() => navigateTabTo(url, "url", url)}
                        className="flex items-center gap-2 rounded-[8px] px-3 py-2 text-left text-[12px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.98]"
                        style={{
                          background: "var(--color-bg-surface)",
                          border: "1px solid var(--color-border-subtle)",
                          color: "var(--color-text-primary)",
                        }}
                      >
                        <span
                          aria-hidden="true"
                          className="h-2 w-2 shrink-0 rounded-full"
                          style={{ background: "var(--color-status-ok)" }}
                        />
                        <span className="truncate font-mono-code text-[11.5px]">
                          localhost:{port}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>

              {recentLinks.length > 0 && (
                <div>
                  <div
                    className="mb-2 text-[11px] font-medium uppercase tracking-wider"
                    style={{ color: "var(--color-text-muted)" }}
                  >
                    Recent Visited Links
                  </div>
                  <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                    {recentLinks.map((entry) => (
                      <button
                        key={entry.id}
                        type="button"
                        onClick={() => handleSelectHistoryEntry(entry)}
                        className="flex min-w-0 items-center gap-2.5 rounded-[8px] px-3 py-2 text-left transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.99]"
                        style={{
                          background: "var(--color-bg-surface)",
                          border: "1px solid var(--color-border-subtle)",
                        }}
                      >
                        <TabFavicon faviconUrl={entry.favicon_url} />
                        <div className="min-w-0 flex-1">
                          <div
                            className="truncate text-[12px] font-medium"
                            style={{ color: "var(--color-text-primary)" }}
                          >
                            {entry.title || entry.query_or_url}
                          </div>
                          <div
                            className="truncate text-[11px]"
                            style={{ color: "var(--color-text-muted)" }}
                          >
                            {entry.resolved_url}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {recentSearches.length > 0 && (
                <div>
                  <div
                    className="mb-2 text-[11px] font-medium uppercase tracking-wider"
                    style={{ color: "var(--color-text-muted)" }}
                  >
                    Recent Searches
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {recentSearches.map((entry) => (
                      <button
                        key={entry.id}
                        type="button"
                        onClick={() => handleSelectHistoryEntry(entry)}
                        className="inline-flex max-w-full items-center gap-1.5 rounded-[9999px] px-3 py-1.5 text-[12px] transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.98]"
                        style={{
                          background: "var(--color-bg-surface)",
                          border: "1px solid var(--color-border-subtle)",
                          color: "var(--color-text-secondary)",
                        }}
                      >
                        <Search size={11} aria-hidden="true" className="shrink-0" />
                        <span className="truncate">{entry.query_or_url}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>
        ) : activeError !== null ? (
          <BrowserErrorCard
            error={activeError}
            autoRetry={activeAutoRetry}
            retrying={retryingTabId === activeTab.id}
            onToggleAutoRetry={() =>
              setAutoRetryByTab((prev) => ({
                ...prev,
                [activeTab.id]: !prev[activeTab.id],
              }))
            }
            onRetry={handleRetryError}
            onFocusUrl={() => {
              inputRef.current?.focus();
              inputRef.current?.select();
            }}
            onOpenExternal={() => {
              void api
                .openExternalUrl(activeError.url)
                .catch((err) => setCommandError(String(err)));
            }}
          />
        ) : coveringKind !== null ? (
          <div
            className="flex h-full w-full flex-col items-center justify-center gap-2 px-6 text-center"
            style={{
              background: "var(--color-bg-canvas)",
              color: "var(--color-text-muted)",
            }}
          >
            <Globe size={20} aria-hidden="true" style={{ color: "var(--color-accent)" }} />
            <div className="max-w-full truncate text-[12px] font-medium" style={{ color: "var(--color-text-primary)" }}>
              {activeTab.url}
            </div>
            <div className="text-[11px]">
              {coveringKind === "layout" ? "Adjusting layout..." : "Menu open..."}
            </div>
          </div>
        ) : (
          activeRuntime.loading &&
          !activeRuntime.hasCommittedFirstPaint && (
            <div className="flex h-full w-full flex-col items-center justify-center gap-2 p-6">
              <div
                className="browser-skeleton h-3 w-48 rounded-full"
                style={{ background: "var(--color-bg-hover)" }}
              />
              <div className="text-[12px]" style={{ color: "var(--color-text-muted)" }}>
                Connecting to {deriveFallbackTitle(activeTab.url)}...
              </div>
            </div>
          )
        )}
      </div>
    </div>
  );
}
