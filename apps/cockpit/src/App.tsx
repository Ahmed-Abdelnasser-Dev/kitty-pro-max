import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  type AgentKind,
  type BootstrapSnapshot,
  type DesktopPane,
  type DesktopWorkspace,
  type LayoutNode,
  type LayoutPreset,
  type PaneKind,
  type TelemetrySnapshot,
} from "./types";
import {
  RATIO_BP_HALF,
  ROOT_SPLIT_PATH,
  buildPresetTree,
  clampRatioBp,
  equalizeTree,
  getVisualLeafOrder,
  insertPaneAuto,
  movePaneToTarget,
  normalizeTree,
  updateSplitRatio,
  type DropTarget,
  type LayoutPresetId,
  type ViewportSize,
} from "./layout";
import { AGENT_BRAND } from "./components/BrandIcons";
import {
  AppsModal,
  CloseGuardModal,
  CommandPalette,
  NewWorkspaceModal,
  RemoveWorkspaceModal,
  SettingsModal,
  type PaletteAction,
} from "./components/Overlays";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { CockpitCanvas } from "./components/CockpitCanvas";
import { StatusBar } from "./components/StatusBar";

const DEFAULT_VIEWPORT: ViewportSize = { width: 1200, height: 800 };
const MISSING_LAYOUT_COMMAND_RE = /set_workspace_layout_tree.*not found|unknown command/i;

function measureCanvasViewport(): ViewportSize {
  if (typeof document === "undefined") return DEFAULT_VIEWPORT;
  const el = document.querySelector<HTMLElement>('[aria-label="Cockpit canvas"]');
  if (!el) return DEFAULT_VIEWPORT;
  const rect = el.getBoundingClientRect();
  const width = Math.round(rect.width);
  const height = Math.round(rect.height);
  return width > 0 && height > 0 ? { width, height } : DEFAULT_VIEWPORT;
}

function reorderPanesByOrder(panes: DesktopPane[], paneOrder: string[]): DesktopPane[] {
  const byId = new Map(panes.map((pane) => [pane.id, pane]));
  const ordered: DesktopPane[] = [];
  const seen = new Set<string>();
  for (const id of paneOrder) {
    const pane = byId.get(id);
    if (pane && !seen.has(id)) {
      seen.add(id);
      ordered.push(pane);
    }
  }
  for (const pane of panes) {
    if (!seen.has(pane.id)) {
      ordered.push(pane);
    }
  }
  return ordered;
}

function countLeaves(node: LayoutNode): number {
  if (node.type === "leaf") return 1;
  return countLeaves(node.first) + countLeaves(node.second);
}

function findSplitNode(
  node: LayoutNode,
  targetPath: string,
  currentPath = ROOT_SPLIT_PATH
): Extract<LayoutNode, { type: "split" }> | null {
  if (node.type === "leaf") return null;
  if (currentPath === targetPath) return node;
  if (!targetPath.startsWith(`${currentPath}.`)) return null;
  return (
    findSplitNode(node.first, targetPath, `${currentPath}.first`) ??
    findSplitNode(node.second, targetPath, `${currentPath}.second`)
  );
}

function defaultSplitRatioAtPath(
  tree: LayoutNode,
  splitPath: string,
  layout: LayoutPreset
): number {
  const splitNode = findSplitNode(tree, splitPath);
  if (!splitNode) return RATIO_BP_HALF;
  if (
    splitPath === ROOT_SPLIT_PATH &&
    layout === "split70_30" &&
    splitNode.first.type === "leaf"
  ) {
    return 700;
  }
  const leftLeaves = countLeaves(splitNode.first);
  const rightLeaves = countLeaves(splitNode.second);
  return clampRatioBp(Math.round((leftLeaves * 1000) / (leftLeaves + rightLeaves)));
}

function mergeSnapshotPreservingTrees(
  prevSnap: BootstrapSnapshot | null,
  nextSnap: BootstrapSnapshot
): BootstrapSnapshot {
  if (!prevSnap) return nextSnap;
  const prevById = new Map(prevSnap.workspaces.map((ws) => [ws.id, ws]));
  return {
    ...nextSnap,
    workspaces: nextSnap.workspaces.map((ws) => {
      if (ws.layout_tree !== undefined) return ws;
      const prevTree = prevById.get(ws.id)?.layout_tree;
      if (!prevTree) return ws;
      const fallbackLayout = ws.layout === "focus" ? "split70_30" : ws.layout;
      return {
        ...ws,
        layout_tree: normalizeTree(
          prevTree,
          ws.panes.map((p) => p.id),
          fallbackLayout,
          DEFAULT_VIEWPORT
        ),
      };
    }),
  };
}

export function App() {
  const [snap, setSnap] = useState<BootstrapSnapshot | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);
  const [theme, setTheme] = useState<"dark" | "light">(() =>
    localStorage.getItem("cockpit-theme") === "light" ? "light" : "dark"
  );
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [newWsOpen, setNewWsOpen] = useState(false);
  const [appsOpen, setAppsOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [pendingWorkspaceId, setPendingWorkspaceId] = useState<string | null>(null);
  const [removeCandidate, setRemoveCandidate] = useState<{
    workspace: DesktopWorkspace;
    activeProcessCount: number;
  } | null>(null);
  const [closeCandidate, setCloseCandidate] = useState<{
    pane: DesktopPane;
    reason: "process" | "unsaved";
  } | null>(null);
  const [dirtyPanes, setDirtyPanes] = useState<Record<string, boolean>>({});
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const snapRef = useRef<BootstrapSnapshot | null>(null);
  const lastSplitLayoutRef = useRef<Record<string, Exclude<LayoutPreset, "focus">>>({});
  const persistTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const persistSeqRef = useRef(0);
  const pendingPersistRef = useRef<{
    seq: number;
    workspaceId: string;
    layout: LayoutPreset;
    layoutTree: LayoutNode | null;
    paneOrder: string[] | null;
  } | null>(null);

  const commitSnap = useCallback((next: BootstrapSnapshot | null) => {
    snapRef.current = next;
    setSnap(next);
  }, []);

  useEffect(() => {
    const html = document.documentElement;
    if (theme === "light") {
      html.classList.add("light");
      html.classList.remove("dark");
    } else {
      html.classList.add("dark");
      html.classList.remove("light");
    }
    localStorage.setItem("cockpit-theme", theme);
  }, [theme]);

  useEffect(() => {
    api
      .getBootstrapState()
      .then(commitSnap)
      .catch((e) => setErrorBanner(String(e)));
    api
      .getTelemetry()
      .then(setTelemetry)
      .catch(() => {});

    let unlistenTel: (() => void) | undefined;
    void listen<TelemetrySnapshot>("telemetry-update", (ev) => {
      setTelemetry(ev.payload);
    }).then((fn) => {
      unlistenTel = fn;
    });
    return () => {
      unlistenTel?.();
      if (persistTimerRef.current !== null) {
        clearTimeout(persistTimerRef.current);
        persistTimerRef.current = null;
      }
    };
  }, []);

  const activeWs = useMemo(() => {
    if (!snap) return null;
    return (
      snap.workspaces.find((w) => w.id === snap.active_workspace_id) ??
      snap.workspaces[0] ??
      null
    );
  }, [snap]);

  useEffect(() => {
    if (activeWs && activeWs.layout !== "focus") {
      lastSplitLayoutRef.current[activeWs.id] = activeWs.layout;
    }
  }, [activeWs]);

  const activeLayoutTree = useMemo(() => {
    if (!activeWs || activeWs.panes.length === 0) return null;
    const fallbackLayout =
      activeWs.layout === "focus"
        ? (lastSplitLayoutRef.current[activeWs.id] ?? "split70_30")
        : activeWs.layout;
    return normalizeTree(
      activeWs.layout_tree,
      activeWs.panes.map((p) => p.id),
      fallbackLayout,
      measureCanvasViewport()
    );
  }, [activeWs]);

  const applyServerSnapshot = useCallback(
    (next: BootstrapSnapshot) => {
      persistSeqRef.current += 1;
      if (persistTimerRef.current !== null) {
        clearTimeout(persistTimerRef.current);
        persistTimerRef.current = null;
      }
      pendingPersistRef.current = null;
      commitSnap(mergeSnapshotPreservingTrees(snapRef.current, next));
    },
    [commitSnap]
  );

  const sendLayoutTreePersist = useCallback(
    (
      seq: number,
      workspaceId: string,
      layout: LayoutPreset,
      layoutTree: LayoutNode | null,
      paneOrder: string[] | null
    ) => {
      void api
        .setWorkspaceLayoutTree(workspaceId, layout, layoutTree, paneOrder)
        .then((next) => {
          if (seq === persistSeqRef.current && next && Array.isArray(next.workspaces)) {
            commitSnap(mergeSnapshotPreservingTrees(snapRef.current, next));
          }
        })
        .catch((e) => {
          if (!MISSING_LAYOUT_COMMAND_RE.test(String(e))) {
            setErrorBanner(String(e));
          }
        });
    },
    [commitSnap]
  );

  const flushPendingPersist = useCallback(() => {
    if (persistTimerRef.current !== null) {
      clearTimeout(persistTimerRef.current);
      persistTimerRef.current = null;
    }
    const pending = pendingPersistRef.current;
    if (!pending) return;
    pendingPersistRef.current = null;
    if (pending.seq !== persistSeqRef.current) return;
    sendLayoutTreePersist(
      pending.seq,
      pending.workspaceId,
      pending.layout,
      pending.layoutTree,
      pending.paneOrder
    );
  }, [sendLayoutTreePersist]);

  const commitWorkspaceLayoutState = useCallback(
    (
      workspaceId: string,
      layout: LayoutPreset,
      layoutTree: LayoutNode | null,
      options: { debounce?: boolean; paneOrder?: string[] | null } = {}
    ) => {
      const paneOrder = options.paneOrder ?? null;
      if (layout !== "focus") {
        lastSplitLayoutRef.current[workspaceId] = layout;
      }

      const prev = snapRef.current;
      if (prev) {
        commitSnap({
          ...prev,
          workspaces: prev.workspaces.map((ws) => {
            if (ws.id !== workspaceId) return ws;
            return {
              ...ws,
              layout,
              layout_tree: layoutTree,
              panes: paneOrder ? reorderPanesByOrder(ws.panes, paneOrder) : ws.panes,
            };
          }),
        });
      }

      const seq = ++persistSeqRef.current;
      if (persistTimerRef.current !== null) {
        clearTimeout(persistTimerRef.current);
        persistTimerRef.current = null;
      }

      if (options.debounce) {
        pendingPersistRef.current = {
          seq,
          workspaceId,
          layout,
          layoutTree,
          paneOrder,
        };
        persistTimerRef.current = setTimeout(() => {
          flushPendingPersist();
        }, 150);
      } else {
        pendingPersistRef.current = null;
        sendLayoutTreePersist(seq, workspaceId, layout, layoutTree, paneOrder);
      }
    },
    [commitSnap, flushPendingPersist, sendLayoutTreePersist]
  );

  const handleOpenPane = useCallback(
    async (kind: PaneKind, forceNew = false, title: string | null = null) => {
      if (!activeWs) return;
      const workspaceId = activeWs.id;
      const viewport = measureCanvasViewport();
      const wasFocusAtStart = activeWs.layout === "focus";
      const prevSplitAtStart = wasFocusAtStart
        ? (lastSplitLayoutRef.current[workspaceId] ?? "split70_30")
        : activeWs.layout;

      try {
        const res = await api.openPane(workspaceId, kind, forceNew, title);
        if (!res.created) {
          applyServerSnapshot(res.snapshot);
          return;
        }

        const currentSnap = snapRef.current;
        const wsBefore = currentSnap?.workspaces.find((w) => w.id === workspaceId) ?? null;
        const wsAfter = res.snapshot.workspaces.find((w) => w.id === workspaceId);
        const panesAfter = wsAfter?.panes ?? wsBefore?.panes ?? [];

        const wsWasFocus = wasFocusAtStart || wsBefore?.layout === "focus";
        const splitLayout =
          wsBefore && wsBefore.layout !== "focus"
            ? wsBefore.layout
            : prevSplitAtStart;
        const nextLayout: LayoutPreset = wsWasFocus
          ? splitLayout
          : wsAfter && wsAfter.layout !== "focus"
            ? wsAfter.layout
            : splitLayout;

        if (nextLayout !== "focus") {
          lastSplitLayoutRef.current[workspaceId] = nextLayout;
        }

        // Normalize against all Panes except res.pane_id so concurrent openPane calls never drop a sibling.
        const existingPaneIds = panesAfter
          .map((p) => p.id)
          .filter((id) => id !== res.pane_id);
        const rawBaseTree = wsBefore?.layout_tree ?? wsAfter?.layout_tree ?? null;
        const normalizedBaseTree =
          existingPaneIds.length > 0
            ? normalizeTree(
                rawBaseTree,
                existingPaneIds,
                nextLayout === "focus" ? splitLayout : nextLayout,
                viewport
              )
            : null;
        const nextTree = insertPaneAuto(normalizedBaseTree, res.pane_id, viewport);
        const paneOrder = getVisualLeafOrder(nextTree, panesAfter);

        const merged = mergeSnapshotPreservingTrees(currentSnap, res.snapshot);
        commitSnap({
          ...merged,
          workspaces: merged.workspaces.map((ws) => {
            if (ws.id !== workspaceId) return ws;
            return {
              ...ws,
              layout: nextLayout,
              layout_tree: nextTree,
              panes: reorderPanesByOrder(ws.panes, paneOrder),
            };
          }),
        });

        if (persistTimerRef.current !== null) {
          clearTimeout(persistTimerRef.current);
          persistTimerRef.current = null;
        }
        pendingPersistRef.current = null;
        const seq = ++persistSeqRef.current;
        sendLayoutTreePersist(seq, workspaceId, nextLayout, nextTree, paneOrder);
      } catch (e) {
        setErrorBanner(String(e));
      }
    },
    [activeWs, applyServerSnapshot, commitSnap, sendLayoutTreePersist]
  );

  const handleSwitchWorkspace = useCallback(
    async (workspaceId: string) => {
      flushPendingPersist();
      setPendingWorkspaceId(workspaceId);
      try {
        const next = await api.switchWorkspace(workspaceId);
        applyServerSnapshot(next);
      } catch (e) {
        setErrorBanner(String(e));
      } finally {
        setPendingWorkspaceId(null);
      }
    },
    [applyServerSnapshot, flushPendingPersist]
  );

  const handleRenameWorkspace = useCallback(
    async (workspaceId: string, newName: string) => {
      const next = await api.renameWorkspace(workspaceId, newName);
      applyServerSnapshot(next);
    },
    [applyServerSnapshot]
  );

  const handleRequestRemoveWorkspace = useCallback(async (workspace: DesktopWorkspace) => {
    const ptyPanes = workspace.panes.filter(
      (p) => p.kind.type === "terminal" || p.kind.type === "agent"
    );
    const activeFlags = await Promise.all(
      ptyPanes.map((p) => api.ptyHasActiveChild(p.id).catch(() => false))
    );
    const activeProcessCount = activeFlags.filter(Boolean).length;
    setRemoveCandidate({ workspace, activeProcessCount });
  }, []);

  const handleFocusPane = useCallback(
    async (workspaceId: string, paneId: string) => {
      try {
        const next = await api.focusPane(workspaceId, paneId);
        applyServerSnapshot(next);
      } catch (e) {
        setErrorBanner(String(e));
      }
    },
    [applyServerSnapshot]
  );

  const handleDirtyChange = useCallback((paneId: string, dirty: boolean) => {
    setDirtyPanes((prev) => {
      if (Boolean(prev[paneId]) === dirty) return prev;
      return { ...prev, [paneId]: dirty };
    });
  }, []);

  const handleRequestClosePane = useCallback(
    async (pane: DesktopPane) => {
      if (!activeWs) return;
      if (pane.kind.type === "editor" && dirtyPanes[pane.id]) {
        setCloseCandidate({ pane, reason: "unsaved" });
        return;
      }
      if (pane.kind.type === "terminal" || pane.kind.type === "agent") {
        const hasChild = await api.ptyHasActiveChild(pane.id).catch(() => false);
        if (hasChild) {
          setCloseCandidate({ pane, reason: "process" });
          return;
        }
      }
      try {
        const next = await api.closePane(activeWs.id, pane.id);
        applyServerSnapshot(next);
      } catch (e) {
        setErrorBanner(String(e));
      }
    },
    [activeWs, dirtyPanes, applyServerSnapshot]
  );

  const handleApplyLayoutPreset = useCallback(
    (preset: LayoutPresetId) => {
      if (!activeWs) return;
      const orderedIds = getVisualLeafOrder(activeLayoutTree, activeWs.panes);
      const nextTree = buildPresetTree(preset, orderedIds, measureCanvasViewport());
      const nextLayout: LayoutPreset = preset === "split70_30" ? "split70_30" : "split50_50";
      const paneOrder = getVisualLeafOrder(nextTree, activeWs.panes);
      commitWorkspaceLayoutState(activeWs.id, nextLayout, nextTree, { paneOrder });
    },
    [activeWs, activeLayoutTree, commitWorkspaceLayoutState]
  );

  const handleEqualizeLayout = useCallback(() => {
    if (!activeWs) return;
    const nextTree = activeLayoutTree ? equalizeTree(activeLayoutTree) : null;
    const nextLayout =
      activeWs.layout === "focus"
        ? (lastSplitLayoutRef.current[activeWs.id] ?? "split70_30")
        : activeWs.layout;
    const paneOrder = getVisualLeafOrder(nextTree, activeWs.panes);
    commitWorkspaceLayoutState(activeWs.id, nextLayout, nextTree, { paneOrder });
  }, [activeWs, activeLayoutTree, commitWorkspaceLayoutState]);

  const handleToggleFocus = useCallback(() => {
    if (!activeWs) return;
    if (activeWs.layout === "focus") {
      const nextLayout = lastSplitLayoutRef.current[activeWs.id] ?? "split70_30";
      commitWorkspaceLayoutState(activeWs.id, nextLayout, activeLayoutTree);
    } else {
      lastSplitLayoutRef.current[activeWs.id] = activeWs.layout;
      commitWorkspaceLayoutState(activeWs.id, "focus", activeLayoutTree);
    }
  }, [activeWs, activeLayoutTree, commitWorkspaceLayoutState]);

  const handleUpdateSplitRatio = useCallback(
    (splitPath: string, ratioBp: number) => {
      if (!activeWs || !activeLayoutTree) return;
      const nextTree = updateSplitRatio(activeLayoutTree, splitPath, ratioBp);
      const nextLayout =
        activeWs.layout === "focus"
          ? (lastSplitLayoutRef.current[activeWs.id] ?? "split70_30")
          : activeWs.layout;
      commitWorkspaceLayoutState(activeWs.id, nextLayout, nextTree, { debounce: true });
    },
    [activeWs, activeLayoutTree, commitWorkspaceLayoutState]
  );

  const handleResetSplitRatio = useCallback(
    (splitPath: string) => {
      if (!activeWs || !activeLayoutTree) return;
      const nextLayout =
        activeWs.layout === "focus"
          ? (lastSplitLayoutRef.current[activeWs.id] ?? "split70_30")
          : activeWs.layout;
      const defaultRatio = defaultSplitRatioAtPath(activeLayoutTree, splitPath, nextLayout);
      const nextTree = updateSplitRatio(activeLayoutTree, splitPath, defaultRatio);
      commitWorkspaceLayoutState(activeWs.id, nextLayout, nextTree);
    },
    [activeWs, activeLayoutTree, commitWorkspaceLayoutState]
  );

  const handleDropPane = useCallback(
    (sourcePaneId: string, target: DropTarget) => {
      if (!activeWs || !activeLayoutTree) return;
      const nextTree = movePaneToTarget(
        activeLayoutTree,
        sourcePaneId,
        target,
        activeWs.panes.length
      );
      const paneOrder = getVisualLeafOrder(nextTree, activeWs.panes);
      const nextLayout =
        activeWs.layout === "focus"
          ? (lastSplitLayoutRef.current[activeWs.id] ?? "split70_30")
          : activeWs.layout;
      commitWorkspaceLayoutState(activeWs.id, nextLayout, nextTree, { paneOrder });
    },
    [activeWs, activeLayoutTree, commitWorkspaceLayoutState]
  );

  const handleLayoutInteractingChange = useCallback(
    (interacting: boolean) => {
      if (!interacting) {
        flushPendingPersist();
      }
    },
    [flushPendingPersist]
  );

  // Global keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      } else if (e.ctrlKey && e.altKey && (e.key === "[" || e.key === "]")) {
        if (snap && snap.workspaces.length > 1 && activeWs) {
          e.preventDefault();
          const idx = snap.workspaces.findIndex((w) => w.id === activeWs.id);
          const delta = e.key === "]" ? 1 : -1;
          const nextIdx = (idx + delta + snap.workspaces.length) % snap.workspaces.length;
          void handleSwitchWorkspace(snap.workspaces[nextIdx].id);
        }
      } else if (e.ctrlKey && e.altKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        void handleOpenPane({ type: "system" }, false);
      } else if (e.ctrlKey && e.altKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        handleToggleFocus();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeWs, snap, handleOpenPane, handleSwitchWorkspace, handleToggleFocus]);

  const paletteActions = useMemo<PaletteAction[]>(() => {
    if (!snap) return [];
    const list: PaletteAction[] = [];
    for (const ws of snap.workspaces) {
      list.push({
        id: `ws-${ws.id}`,
        group: "Workspaces",
        label: `Switch to ${ws.name}`,
        hint: ws.root_dir,
        icon: "workspace",
        run: () => void handleSwitchWorkspace(ws.id),
      });
    }
    if (activeWs) {
      (["claude", "gemini", "codex"] as AgentKind[]).forEach((agent) => {
        list.push({
          id: `agent-${agent}`,
          group: "Agents",
          label: `Open ${AGENT_BRAND[agent].label} in Terminal`,
          hint: "CLI",
          icon: agent,
          run: () => void handleOpenPane({ type: "agent", agent }, false),
        });
      });
      list.push(
        {
          id: "new-term",
          group: "Panes",
          label: "New Terminal",
          icon: "terminal",
          run: () => void handleOpenPane({ type: "terminal", shell_id: null }, true),
        },
        {
          id: "open-files",
          group: "Panes",
          label: "Open File Explorer",
          icon: "workspace",
          run: () => void handleOpenPane({ type: "files" }, false),
        },
        {
          id: "open-system",
          group: "Panes",
          label: "Open System & Containers",
          hint: "Ctrl+Alt+R",
          icon: "terminal",
          run: () => void handleOpenPane({ type: "system" }, false),
        }
      );

      const layoutPresets: ReadonlyArray<{ id: LayoutPresetId; label: string }> = [
        { id: "auto", label: "Auto Balance" },
        { id: "one_plus_two", label: "1+2 Split" },
        { id: "two_plus_one", label: "2+1 (Wide Bottom)" },
        { id: "grid_2x2", label: "2x2 Grid" },
        { id: "columns", label: "Columns" },
        { id: "rows", label: "Rows" },
        { id: "split70_30", label: "70/30 Split" },
        { id: "split50_50", label: "50/50 Split" },
      ];
      for (const preset of layoutPresets) {
        list.push({
          id: `layout-${preset.id}`,
          group: "Layout",
          label: preset.label,
          icon: "settings",
          run: () => handleApplyLayoutPreset(preset.id),
        });
      }
      list.push(
        {
          id: "layout-equalize",
          group: "Layout",
          label: "Equalize Sizes",
          icon: "settings",
          run: () => handleEqualizeLayout(),
        },
        {
          id: "layout-focus",
          group: "Layout",
          label: "Toggle Focus",
          hint: "Ctrl+Alt+F",
          icon: "settings",
          run: () => handleToggleFocus(),
        }
      );
    }
    list.push(
      {
        id: "new-workspace",
        group: "Cockpit",
        label: "New Workspace",
        icon: "workspace",
        run: () => setNewWsOpen(true),
      },
      {
        id: "toggle-sidebar",
        group: "Cockpit",
        label: sidebarOpen ? "Hide Sidebar" : "Show Sidebar",
        hint: "Ctrl+B",
        icon: "settings",
        run: () => setSidebarOpen((v) => !v),
      },
      {
        id: "toggle-theme",
        group: "Cockpit",
        label: theme === "dark" ? "Switch to Light Theme" : "Switch to Dark Theme",
        icon: "settings",
        run: () => setTheme((t) => (t === "dark" ? "light" : "dark")),
      }
    );
    return list;
  }, [
    snap,
    activeWs,
    sidebarOpen,
    theme,
    handleOpenPane,
    handleSwitchWorkspace,
    handleApplyLayoutPreset,
    handleEqualizeLayout,
    handleToggleFocus,
  ]);

  const visiblePanes = useMemo(() => {
    if (!activeWs) return [];
    if (activeWs.layout === "focus") {
      const focused =
        activeWs.panes.find((p) => p.id === activeWs.focused_pane_id) ??
        activeWs.panes[0];
      return focused ? [focused] : [];
    }
    return activeWs.panes;
  }, [activeWs]);

  return (
    <div
      className="flex h-screen w-screen flex-col overflow-hidden"
      style={{ background: "var(--color-bg-canvas)", color: "var(--color-text-primary)" }}
    >
      {/* FIXED 1: TOP SECTION (44px) */}
      <TopBar
        sidebarOpen={sidebarOpen}
        workspaces={snap?.workspaces ?? []}
        activeWorkspace={activeWs}
        availableShells={snap?.available_shells ?? []}
        theme={theme}
        onToggleSidebar={() => setSidebarOpen((v) => !v)}
        onSwitchWorkspace={(id) => void handleSwitchWorkspace(id)}
        onNewWorkspace={() => setNewWsOpen(true)}
        onOpenPalette={() => setPaletteOpen(true)}
        onOpenPane={(kind, forceNew, title = null) => void handleOpenPane(kind, forceNew, title)}
        onApplyLayoutPreset={handleApplyLayoutPreset}
        onEqualizeLayout={handleEqualizeLayout}
        onToggleFocus={handleToggleFocus}
        onToggleTheme={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}
      />

      {/* MIDDLE AREA: SIDEBAR + COCKPIT CANVAS */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <Sidebar
          open={sidebarOpen}
          loading={snap === null}
          workspaces={snap?.workspaces ?? []}
          activeWorkspaceId={activeWs?.id ?? null}
          pendingWorkspaceId={pendingWorkspaceId}
          onNewWorkspace={() => setNewWsOpen(true)}
          onSwitchWorkspace={handleSwitchWorkspace}
          onRenameWorkspace={handleRenameWorkspace}
          onRequestRemoveWorkspace={(ws) => void handleRequestRemoveWorkspace(ws)}
          onFocusPane={handleFocusPane}
          onClosePane={(pane) => void handleRequestClosePane(pane)}
          onOpenApps={() => setAppsOpen(true)}
          onOpenSettings={() => setSettingsOpen(true)}
        />

        {/* COCKPIT CANVAS */}
        <CockpitCanvas
          workspace={activeWs}
          visiblePanes={visiblePanes}
          layoutTree={activeLayoutTree}
          onUpdateSplitRatio={handleUpdateSplitRatio}
          onResetSplitRatio={handleResetSplitRatio}
          onDropPane={handleDropPane}
          onLayoutInteractingChange={handleLayoutInteractingChange}
          theme={theme}
          telemetry={telemetry}
          onTelemetryUpdate={setTelemetry}
          errorBanner={errorBanner}
          onDismissError={() => setErrorBanner(null)}
          onNewWorkspace={() => setNewWsOpen(true)}
          onOpenDefaultTerminal={() =>
            void handleOpenPane({ type: "terminal", shell_id: null }, true)
          }
          onFocusPane={(paneId) => activeWs && void handleFocusPane(activeWs.id, paneId)}
          onToggleFocus={handleToggleFocus}
          onClosePane={(pane) => void handleRequestClosePane(pane)}
          onOpenFile={(path) =>
            void handleOpenPane({ type: "editor", file_path: path }, true)
          }
          onUpdatePaneUrl={(paneId, url) => {
            if (!activeWs) return;
            void api
              .updatePaneUrl(activeWs.id, paneId, url)
              .then(applyServerSnapshot)
              .catch(() => {});
          }}
          onDirtyChange={handleDirtyChange}
        />
      </div>

      {/* FIXED 3: BOTTOM SECTION (28px, quiet status bar) */}
      <StatusBar
        workspace={activeWs}
        telemetry={telemetry}
        onOpenSystem={() => void handleOpenPane({ type: "system" }, false)}
      />

      <CommandPalette
        open={paletteOpen}
        actions={paletteActions}
        onClose={() => setPaletteOpen(false)}
      />

      <NewWorkspaceModal
        open={newWsOpen}
        suggestions={snap?.suggested_folders ?? []}
        onClose={() => setNewWsOpen(false)}
        onBrowseFolder={() => api.pickWorkspaceFolder()}
        onCreate={async (rootDir, name) => {
          const next = await api.createWorkspace(rootDir, name);
          applyServerSnapshot(next);
        }}
      />

      <AppsModal
        open={appsOpen}
        workspace={activeWs}
        integrations={snap?.integrations ?? []}
        onClose={() => setAppsOpen(false)}
        onLaunchTool={(toolId) =>
          void api
            .launchIntegration(toolId, activeWs?.root_dir ?? null)
            .catch((e) => setErrorBanner(String(e)))
        }
        onOpenSurface={(kind) => void handleOpenPane(kind, true)}
      />

      <CloseGuardModal
        targetTitle={closeCandidate?.pane.title ?? null}
        reason={closeCandidate?.reason}
        onCancel={() => setCloseCandidate(null)}
        onConfirm={() => {
          if (activeWs && closeCandidate) {
            void api
              .closePane(activeWs.id, closeCandidate.pane.id)
              .then(applyServerSnapshot)
              .catch((e) => setErrorBanner(String(e)));
          }
          setCloseCandidate(null);
        }}
      />

      <RemoveWorkspaceModal
        workspaceName={removeCandidate?.workspace.name ?? null}
        paneCount={removeCandidate?.workspace.panes.length ?? 0}
        activeProcessCount={removeCandidate?.activeProcessCount ?? 0}
        onCancel={() => setRemoveCandidate(null)}
        onConfirm={() => {
          if (removeCandidate) {
            void api
              .removeWorkspace(removeCandidate.workspace.id)
              .then(applyServerSnapshot)
              .catch((e) => setErrorBanner(String(e)));
          }
          setRemoveCandidate(null);
        }}
      />

      <SettingsModal
        open={settingsOpen}
        theme={theme}
        onToggleTheme={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}
        onClose={() => setSettingsOpen(false)}
      />
    </div>
  );
}
