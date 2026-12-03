import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  type AgentKind,
  type BootstrapSnapshot,
  type DesktopPane,
  type DesktopWorkspace,
  type LayoutPreset,
  type PaneKind,
  type TelemetrySnapshot,
} from "./types";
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
import { WindowBar } from "./components/WindowBar";
import { WindowResizeHandles } from "./components/WindowResizeHandles";
import { appWindow } from "./lib/window";

export function App() {
  const [snap, setSnap] = useState<BootstrapSnapshot | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);
  const [theme, setTheme] = useState<"dark" | "light">(() =>
    localStorage.getItem("cockpit-theme") === "light" ? "light" : "dark"
  );
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [splitRatio, setSplitRatio] = useState(70);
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
  const [windowMaximized, setWindowMaximized] = useState(false);
  const [windowFocused, setWindowFocused] = useState(true);

  useEffect(() => {
    let mounted = true;
    void appWindow.isMaximized().then((maximized) => {
      if (mounted) {
        setWindowMaximized(maximized);
      }
    });
    const unsubscribe = appWindow.subscribeWindowState({
      onMaximizedChange: setWindowMaximized,
      onFocusChange: setWindowFocused,
    });
    return () => {
      mounted = false;
      unsubscribe();
    };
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
      .then(setSnap)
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
    return () => unlistenTel?.();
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
    if (!activeWs) return;
    if (activeWs.layout === "split70_30") setSplitRatio(70);
    else if (activeWs.layout === "split50_50") setSplitRatio(50);
  }, [activeWs?.id, activeWs?.layout]);

  const handleOpenPane = useCallback(
    async (kind: PaneKind, forceNew = false, title: string | null = null) => {
      if (!activeWs) return;
      try {
        const res = await api.openPane(activeWs.id, kind, forceNew, title);
        setSnap(res.snapshot);
      } catch (e) {
        setErrorBanner(String(e));
      }
    },
    [activeWs]
  );

  const handleSwitchWorkspace = useCallback(async (workspaceId: string) => {
    setPendingWorkspaceId(workspaceId);
    try {
      const next = await api.switchWorkspace(workspaceId);
      setSnap(next);
    } catch (e) {
      setErrorBanner(String(e));
    } finally {
      setPendingWorkspaceId(null);
    }
  }, []);

  const handleRenameWorkspace = useCallback(async (workspaceId: string, newName: string) => {
    const next = await api.renameWorkspace(workspaceId, newName);
    setSnap(next);
  }, []);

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

  const handleFocusPane = useCallback(async (workspaceId: string, paneId: string) => {
    try {
      const next = await api.focusPane(workspaceId, paneId);
      setSnap(next);
    } catch (e) {
      setErrorBanner(String(e));
    }
  }, []);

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
        setSnap(next);
      } catch (e) {
        setErrorBanner(String(e));
      }
    },
    [activeWs, dirtyPanes]
  );

  const handleCycleLayout = useCallback(async () => {
    if (!activeWs) return;
    const order: LayoutPreset[] = ["split70_30", "split50_50", "focus"];
    const nextLayout = order[(order.indexOf(activeWs.layout) + 1) % order.length];
    try {
      const next = await api.setWorkspaceLayout(activeWs.id, nextLayout);
      setSnap(next);
    } catch (e) {
      setErrorBanner(String(e));
    }
  }, [activeWs]);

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
        if (activeWs) {
          const target = activeWs.layout === "focus" ? "split70_30" : "focus";
          void api
            .setWorkspaceLayout(activeWs.id, target)
            .then(setSnap)
            .catch((err) => setErrorBanner(String(err)));
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeWs, snap, handleOpenPane, handleSwitchWorkspace]);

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
  }, [snap, activeWs, sidebarOpen, theme, handleOpenPane, handleSwitchWorkspace]);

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

  const anyModalOpen =
    paletteOpen ||
    newWsOpen ||
    appsOpen ||
    settingsOpen ||
    closeCandidate !== null ||
    removeCandidate !== null;

  return (
    <div
      className={`flex h-screen w-screen flex-col overflow-hidden ${windowMaximized ? "border-0" : "border"}`}
      style={{
        background: "var(--color-bg-canvas)",
        color: "var(--color-text-primary)",
        borderColor: windowMaximized ? undefined : "var(--color-border-strong)",
      }}
    >
      <WindowResizeHandles
        active={!windowMaximized && !anyModalOpen}
        onStartResize={(dir) => void appWindow.startResizeDragging(dir)}
      />

      <WindowBar
        activeWorkspace={activeWs}
        maximized={windowMaximized}
        focused={windowFocused}
        onClose={() => void appWindow.close()}
        onMinimize={() => void appWindow.minimize()}
        onToggleMaximize={() => void appWindow.toggleMaximize()}
        onStartDragging={() => void appWindow.startDragging()}
      />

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
        onCycleLayout={() => void handleCycleLayout()}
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
          splitRatio={splitRatio}
          onSplitRatioChange={setSplitRatio}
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
          onToggleFocus={() => {
            if (!activeWs) return;
            const target = activeWs.layout === "focus" ? "split70_30" : "focus";
            void api
              .setWorkspaceLayout(activeWs.id, target)
              .then(setSnap)
              .catch((e) => setErrorBanner(String(e)));
          }}
          onClosePane={(pane) => void handleRequestClosePane(pane)}
          onOpenFile={(path) =>
            void handleOpenPane({ type: "editor", file_path: path }, true)
          }
          onUpdatePaneUrl={(paneId, url) => {
            if (!activeWs) return;
            void api
              .updatePaneUrl(activeWs.id, paneId, url)
              .then(setSnap)
              .catch(() => {});
          }}
          onSwapPanes={(sourcePaneId, targetPaneId) => {
            if (!activeWs) return;
            void api
              .swapPanes(activeWs.id, sourcePaneId, targetPaneId)
              .then(setSnap)
              .catch((e) => setErrorBanner(String(e)));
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
          setSnap(next);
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
              .then(setSnap)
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
              .then(setSnap)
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
