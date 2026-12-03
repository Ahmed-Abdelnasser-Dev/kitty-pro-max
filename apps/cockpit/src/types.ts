import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type AgentKind = "claude" | "gemini" | "codex";
export type LayoutPreset = "split70_30" | "split50_50" | "focus";
export type SplitAxis = "row" | "col";
export type LayoutNode =
  | { type: "leaf"; pane_id: string }
  | {
      type: "split";
      axis: SplitAxis;
      ratio_bp: number;
      first: LayoutNode;
      second: LayoutNode;
    };

export type PaneKind =
  | { type: "terminal"; shell_id: string | null }
  | { type: "agent"; agent: AgentKind }
  | { type: "files" }
  | { type: "editor"; file_path: string | null }
  | { type: "system" }
  | { type: "webpage"; url: string };

export interface DesktopPane {
  id: string;
  title: string;
  kind: PaneKind;
  cwd: string | null;
  running: boolean;
  needs_attention: boolean;
}

export interface DesktopWorkspace {
  id: string;
  name: string;
  root_dir: string;
  git_branch: string | null;
  layout: LayoutPreset;
  layout_tree?: LayoutNode | null;
  focused_pane_id: string | null;
  panes: DesktopPane[];
}

export interface ShellOption {
  id: string;
  name: string;
  program: string;
  args: string[];
  is_default: boolean;
}

export interface FolderSuggestion {
  name: string;
  path: string;
  source_root: string;
}

export interface IntegrationItem {
  id: string;
  name: string;
  command: string;
  available: boolean;
}

export interface BootstrapSnapshot {
  workspaces: DesktopWorkspace[];
  active_workspace_id: string | null;
  available_shells: ShellOption[];
  suggested_folders: FolderSuggestion[];
  integrations: IntegrationItem[];
}

export interface DirEntryItem {
  name: string;
  path: string;
  is_dir: boolean;
  size_bytes: number;
}

export interface ContainerSummary {
  id: string;
  name: string;
  image: string;
  status: string;
  state: string;
}

export type DockerTelemetry =
  | { status: "off" }
  | {
      status: "running";
      running_count: number;
      total_count: number;
      containers: ContainerSummary[];
    };

export type GpuTelemetry =
  | { status: "unavailable" }
  | {
      status: "available";
      name: string;
      // Mirrors tony_core::GpuTelemetry; Rust `Option`s arrive as `null`.
      util_percent: number | null;
      vram_used_mb: number | null;
      vram_total_mb: number | null;
      temp_c?: number | null;
      power_watts?: number | null;
    };

export interface ProcessMetrics {
  pid: number;
  name: string;
  cpu_percent: number;
  rss_bytes: number;
}

export interface TelemetrySnapshot {
  /** `null` until the host Adapter has two samples to diff (Rust `Option<f32>`). */
  cpu_percent: number | null;
  ram_used_bytes: number;
  ram_total_bytes: number;
  gpu: GpuTelemetry;
  net_rx_bytes_per_sec: number;
  net_tx_bytes_per_sec: number;
  docker: DockerTelemetry;
  top_processes: ProcessMetrics[];
}

export interface OpenPaneResult {
  snapshot: BootstrapSnapshot;
  pane_id: string;
  created: boolean;
}

export interface EnsurePtyResult {
  started: boolean;
  backlog_b64: string;
}

/** Logical (CSS px) rectangle of a native browser webview inside the main window. */
export type BrowserBounds = { x: number; y: number; width: number; height: number };

export type BrowserErrorCategory =
  | "connection_refused"
  | "offline"
  | "dns"
  | "timeout"
  | "tls"
  | "unknown";

export interface BrowserTabState {
  id: string;
  url: string | null;
  title: string;
  favicon_url: string | null;
}

export interface BrowserPaneState {
  tabs_visible: boolean;
  active_tab_id: string;
  tabs: BrowserTabState[];
}

export type BrowserHistoryKind = "search" | "url";

export interface BrowserHistoryEntry {
  id: string;
  kind: BrowserHistoryKind;
  query_or_url: string;
  resolved_url: string;
  title: string;
  favicon_url: string | null;
  last_visited_ms: number;
  visit_count: number;
}

export interface BrowserStateSnapshot {
  panes: Record<string, BrowserPaneState>;
  history_by_workspace: Record<string, BrowserHistoryEntry[]>;
}

export type BrowserNavPayload = {
  pane_id: string;
  tab_id: string;
  url: string;
  loading: boolean;
  can_go_back: boolean;
  can_go_forward: boolean;
  progress: number;
};

export type BrowserTabMetaPayload = {
  pane_id: string;
  tab_id: string;
  title?: string | null;
  favicon_url?: string | null;
};

export type BrowserLoadErrorPayload = {
  pane_id: string;
  tab_id: string;
  url: string;
  category: BrowserErrorCategory;
  code: string;
  message: string;
};

export type BrowserNewTabPayload = {
  pane_id: string;
  source_tab_id: string;
  url: string;
};

export type BrowserFindResultPayload = {
  pane_id: string;
  tab_id: string;
  active_match: number;
  total_matches: number;
};

export const api = {
  getBootstrapState: () => invoke<BootstrapSnapshot>("get_bootstrap_state"),
  ensurePtyStarted: (paneId: string, cols: number, rows: number) =>
    invoke<EnsurePtyResult>("ensure_pty_started", { paneId, cols, rows }),
  ptyWrite: (paneId: string, dataB64: string) =>
    invoke<void>("pty_write", { paneId, dataB64 }),
  ptyResize: (paneId: string, cols: number, rows: number) =>
    invoke<void>("pty_resize", { paneId, cols, rows }),
  ptyHasActiveChild: (paneId: string) =>
    invoke<boolean>("pty_has_active_child", { paneId }),
  pickWorkspaceFolder: () => invoke<string | null>("pick_workspace_folder"),
  createWorkspace: (rootDir: string, name: string | null) =>
    invoke<BootstrapSnapshot>("create_workspace", { rootDir, name }),
  switchWorkspace: (workspaceId: string) =>
    invoke<BootstrapSnapshot>("switch_workspace", { workspaceId }),
  renameWorkspace: (workspaceId: string, newName: string) =>
    invoke<BootstrapSnapshot>("rename_workspace", { workspaceId, newName }),
  removeWorkspace: (workspaceId: string) =>
    invoke<BootstrapSnapshot>("remove_workspace", { workspaceId }),
  setWorkspaceLayout: (workspaceId: string, layout: LayoutPreset) =>
    invoke<BootstrapSnapshot>("set_workspace_layout", { workspaceId, layout }),
  setWorkspaceLayoutTree: (
    workspaceId: string,
    layout: LayoutPreset,
    layoutTree: LayoutNode | null,
    paneOrder: string[] | null = null
  ) =>
    invoke<BootstrapSnapshot>("set_workspace_layout_tree", {
      workspaceId,
      layout,
      layoutTree,
      paneOrder,
    }),
  openPane: (
    workspaceId: string,
    kind: PaneKind,
    forceNew: boolean,
    title: string | null = null
  ) => invoke<OpenPaneResult>("open_pane", { workspaceId, kind, forceNew, title }),
  focusPane: (workspaceId: string, paneId: string) =>
    invoke<BootstrapSnapshot>("focus_pane", { workspaceId, paneId }),
  closePane: (workspaceId: string, paneId: string) =>
    invoke<BootstrapSnapshot>("close_pane", { workspaceId, paneId }),
  updatePaneUrl: (workspaceId: string, paneId: string, url: string) =>
    invoke<BootstrapSnapshot>("update_pane_url", { workspaceId, paneId, url }),
  swapPanes: (workspaceId: string, sourcePaneId: string, targetPaneId: string) =>
    invoke<BootstrapSnapshot>("swap_panes", { workspaceId, sourcePaneId, targetPaneId }),
  browserGetState: () => invoke<BrowserStateSnapshot>("browser_get_state"),
  browserSavePaneState: (paneId: string, paneState: BrowserPaneState) =>
    invoke<void>("browser_save_pane_state", { paneId, paneState }),
  browserRecordHistory: (
    workspaceId: string,
    kind: BrowserHistoryKind,
    queryOrUrl: string,
    resolvedUrl: string,
    title: string,
    faviconUrl: string | null = null
  ) =>
    invoke<BrowserHistoryEntry[]>("browser_record_history", {
      workspaceId,
      kind,
      queryOrUrl,
      resolvedUrl,
      title,
      faviconUrl,
    }),
  browserUpdateHistoryMeta: (
    workspaceId: string,
    resolvedUrl: string,
    title: string | null = null,
    faviconUrl: string | null = null
  ) =>
    invoke<BrowserHistoryEntry[]>("browser_update_history_meta", {
      workspaceId,
      resolvedUrl,
      title,
      faviconUrl,
    }),
  browserDeleteHistoryEntry: (workspaceId: string, entryId: string) =>
    invoke<BrowserHistoryEntry[]>("browser_delete_history_entry", { workspaceId, entryId }),
  browserClearWorkspaceHistory: (workspaceId: string) =>
    invoke<void>("browser_clear_workspace_history", { workspaceId }),
  browserShow: (paneId: string, tabId: string, url: string, bounds: BrowserBounds) =>
    invoke<void>("browser_show", { paneId, tabId, url, bounds }),
  browserSetBounds: (paneId: string, tabId: string, bounds: BrowserBounds) =>
    invoke<void>("browser_set_bounds", { paneId, tabId, bounds }),
  browserHide: (paneId: string, tabId: string) =>
    invoke<void>("browser_hide", { paneId, tabId }),
  browserHidePane: (paneId: string) => invoke<void>("browser_hide_pane", { paneId }),
  browserNavigate: (paneId: string, tabId: string, url: string) =>
    invoke<void>("browser_navigate", { paneId, tabId, url }),
  browserReload: (paneId: string, tabId: string) =>
    invoke<void>("browser_reload", { paneId, tabId }),
  browserStop: (paneId: string, tabId: string) =>
    invoke<void>("browser_stop", { paneId, tabId }),
  browserGoBack: (paneId: string, tabId: string) =>
    invoke<void>("browser_go_back", { paneId, tabId }),
  browserGoForward: (paneId: string, tabId: string) =>
    invoke<void>("browser_go_forward", { paneId, tabId }),
  browserSetZoom: (paneId: string, tabId: string, scaleFactor: number) =>
    invoke<void>("browser_set_zoom", { paneId, tabId, scaleFactor }),
  browserToggleDevtools: (paneId: string, tabId: string) =>
    invoke<boolean>("browser_toggle_devtools", { paneId, tabId }),
  browserFind: (
    paneId: string,
    tabId: string,
    query: string,
    forward: boolean,
    findNext: boolean
  ) => invoke<void>("browser_find", { paneId, tabId, query, forward, findNext }),
  browserClearFind: (paneId: string, tabId: string) =>
    invoke<void>("browser_clear_find", { paneId, tabId }),
  browserProbeLocal: (url: string) => invoke<boolean>("browser_probe_local", { url }),
  browserCloseTab: (paneId: string, tabId: string) =>
    invoke<void>("browser_close_tab", { paneId, tabId }),
  onBrowserNavigated: (handler: (payload: BrowserNavPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserNavPayload>("browser-navigated", (event) => handler(event.payload)),
  onBrowserTabMeta: (handler: (payload: BrowserTabMetaPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserTabMetaPayload>("browser-tab-meta", (event) => handler(event.payload)),
  onBrowserLoadError: (handler: (payload: BrowserLoadErrorPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserLoadErrorPayload>("browser-load-error", (event) => handler(event.payload)),
  onBrowserNewTabRequested: (handler: (payload: BrowserNewTabPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserNewTabPayload>("browser-new-tab-requested", (event) => handler(event.payload)),
  onBrowserFindResult: (handler: (payload: BrowserFindResultPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserFindResultPayload>("browser-find-result", (event) => handler(event.payload)),
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
  getTelemetry: () => invoke<TelemetrySnapshot>("get_telemetry"),
  startContainer: (idOrName: string) =>
    invoke<TelemetrySnapshot>("start_container", { idOrName }),
  stopContainer: (idOrName: string) =>
    invoke<TelemetrySnapshot>("stop_container", { idOrName }),
  listDirEntries: (path: string) => invoke<DirEntryItem[]>("list_dir_entries", { path }),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
  writeTextFile: (path: string, content: string) =>
    invoke<void>("write_text_file", { path, content }),
  launchIntegration: (toolId: string, cwd: string | null) =>
    invoke<void>("launch_integration", { toolId, cwd }),
};
