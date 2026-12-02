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

export type BrowserNavPayload = { pane_id: string; url: string; loading: boolean };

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
  browserShow: (paneId: string, url: string, bounds: BrowserBounds) =>
    invoke<void>("browser_show", { paneId, url, bounds }),
  browserSetBounds: (paneId: string, bounds: BrowserBounds) =>
    invoke<void>("browser_set_bounds", { paneId, bounds }),
  browserHide: (paneId: string) => invoke<void>("browser_hide", { paneId }),
  browserNavigate: (paneId: string, url: string) =>
    invoke<void>("browser_navigate", { paneId, url }),
  browserReload: (paneId: string) => invoke<void>("browser_reload", { paneId }),
  browserGoBack: (paneId: string) => invoke<void>("browser_go_back", { paneId }),
  browserGoForward: (paneId: string) => invoke<void>("browser_go_forward", { paneId }),
  onBrowserNavigated: (handler: (payload: BrowserNavPayload) => void): Promise<UnlistenFn> =>
    listen<BrowserNavPayload>("browser-navigated", (event) => handler(event.payload)),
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
