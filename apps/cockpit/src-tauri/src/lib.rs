pub mod cockpit;
pub mod external_url;
pub mod browser;
pub mod browser_store;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use browser_store::{BrowserStore, default_browser_state_path};
use external_url::validate_external_url;
use cockpit::{
    BootstrapSnapshot, CockpitManager, DirEntryItem, PaneKind, list_directory, system_tool_resolver,
};
use tony_core::process::background_command;
use tony_core::{HostAdapters, LayoutNode, LayoutPreset, TelemetrySnapshot, ToolResolver};
#[cfg(target_os = "linux")]
use tony_daemon::adapters::LinuxHostAdapters;
#[cfg(windows)]
use tony_daemon::adapters::WindowsHostAdapters;
use tony_daemon::persistence::{WorkspaceConfigStore, default_workspaces_config_path};
use tony_pty::{PtyEvent, PtyRegistry};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::{mpsc, oneshot};

#[cfg(not(any(target_os = "linux", windows)))]
struct FallbackHostAdapters;

#[cfg(not(any(target_os = "linux", windows)))]
impl HostAdapters for FallbackHostAdapters {
    fn sample_telemetry(&self) -> TelemetrySnapshot {
        TelemetrySnapshot::default()
    }
    fn start_container(&self, _id_or_name: &str) -> Result<(), tony_core::AdapterError> {
        Err(tony_core::AdapterError::Unavailable(
            "container adapter not yet implemented on this OS".into(),
        ))
    }
    fn stop_container(&self, _id_or_name: &str) -> Result<(), tony_core::AdapterError> {
        Err(tony_core::AdapterError::Unavailable(
            "container adapter not yet implemented on this OS".into(),
        ))
    }
}

pub struct AppState {
    manager: Mutex<CockpitManager>,
    pty: PtyRegistry,
    adapters: Arc<dyn HostAdapters>,
}

#[derive(Debug, Clone, Serialize)]
struct PtyOutputPayload {
    pane_id: String,
    data_b64: String,
}

#[derive(Debug, Clone, Serialize)]
struct PtyExitPayload {
    pane_id: String,
    code: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenPaneResult {
    pub snapshot: BootstrapSnapshot,
    pub pane_id: String,
    pub created: bool,
}

#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapSnapshot, String> {
    let mgr = state.manager.lock().map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[derive(Debug, Clone, Serialize)]
pub struct EnsurePtyResult {
    pub started: bool,
    pub backlog_b64: String,
}

#[tauri::command]
fn ensure_pty_started(
    pane_id: String,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> Result<EnsurePtyResult, String> {
    if state.pty.is_running(&pane_id) {
        let _ = state.pty.resize(&pane_id, cols, rows);
        let backlog = state.pty.backlog(&pane_id);
        return Ok(EnsurePtyResult {
            started: false,
            backlog_b64: BASE64.encode(&backlog),
        });
    }

    let spawn_cfg = {
        let mgr = state.manager.lock().map_err(|e| e.to_string())?;
        let resolver = system_tool_resolver();
        mgr.build_spawn_config(&pane_id, cols, rows, &resolver)
    };

    let Some(cfg) = spawn_cfg else {
        return Ok(EnsurePtyResult {
            started: false,
            backlog_b64: String::new(),
        });
    };

    state.pty.spawn(cfg).map_err(|e| e.to_string())?;
    if let Ok(mut mgr) = state.manager.lock() {
        mgr.set_pane_running(&pane_id, true);
    }
    Ok(EnsurePtyResult {
        started: true,
        backlog_b64: String::new(),
    })
}

#[tauri::command]
fn pty_write(pane_id: String, data_b64: String, state: State<'_, AppState>) -> Result<(), String> {
    let bytes = BASE64.decode(data_b64).map_err(|e| e.to_string())?;
    state.pty.write(&pane_id, &bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn pty_resize(pane_id: String, cols: u16, rows: u16, state: State<'_, AppState>) -> Result<(), String> {
    state.pty.resize(&pane_id, cols, rows).map_err(|e| e.to_string())
}

#[tauri::command]
fn pty_has_active_child(pane_id: String, state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.pty.has_active_child(&pane_id))
}

#[tauri::command]
async fn pick_workspace_folder(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = oneshot::channel();
    let mut dialog = app.dialog().file().set_title("Choose Workspace Folder");
    if let Some(home) = dirs::home_dir() {
        let prog = home.join("Programming");
        dialog = dialog.set_directory(if prog.is_dir() { prog } else { home });
    }
    dialog.pick_folder(move |folder| {
        let resolved = folder.map(|fp| {
            fp.into_path()
                .map_or_else(|raw| raw.to_string(), |p| p.display().to_string())
        });
        let _ = tx.send(resolved);
    });
    rx.await.map_err(|e| e.to_string())
}

#[tauri::command]
fn create_workspace(
    root_dir: String,
    name: Option<String>,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.create_workspace(&PathBuf::from(root_dir), name.as_deref())
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn switch_workspace(workspace_id: String, state: State<'_, AppState>) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.switch_workspace(&workspace_id).map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn rename_workspace(
    workspace_id: String,
    new_name: String,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.rename_workspace(&workspace_id, &new_name)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn remove_workspace(
    app: AppHandle,
    workspace_id: String,
    state: State<'_, AppState>,
    browser_store: State<'_, Mutex<BrowserStore>>,
) -> Result<BootstrapSnapshot, String> {
    let pane_ids = {
        let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
        mgr.remove_workspace(&workspace_id).map_err(|e| e.to_string())?
    };
    for pid in &pane_ids {
        state.pty.close(pid);
    }
    browser::close_for_panes(&app, pane_ids.clone());
    if let Ok(mut store) = browser_store.lock() {
        let _ = store.prune_workspace(&workspace_id, &pane_ids);
    }
    let mgr = state.manager.lock().map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn set_workspace_layout(
    workspace_id: String,
    layout: LayoutPreset,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.set_layout(&workspace_id, layout).map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn set_workspace_layout_tree(
    workspace_id: String,
    layout: LayoutPreset,
    layout_tree: Option<LayoutNode>,
    pane_order: Option<Vec<String>>,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.set_layout_tree(&workspace_id, layout, layout_tree, pane_order)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn open_pane(
    workspace_id: String,
    kind: PaneKind,
    force_new: bool,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<OpenPaneResult, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    let (pane, created) = mgr
        .open_or_focus_pane(&workspace_id, kind, force_new, title)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(OpenPaneResult {
        snapshot: mgr.snapshot(&resolver),
        pane_id: pane.id,
        created,
    })
}

#[tauri::command]
fn focus_pane(
    workspace_id: String,
    pane_id: String,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.focus_pane(&workspace_id, &pane_id)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn close_pane(
    app: AppHandle,
    workspace_id: String,
    pane_id: String,
    state: State<'_, AppState>,
    browser_store: State<'_, Mutex<BrowserStore>>,
) -> Result<BootstrapSnapshot, String> {
    state.pty.close(&pane_id);
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.close_pane(&workspace_id, &pane_id)
        .map_err(|e| e.to_string())?;
    browser::close_for_panes(&app, vec![pane_id.clone()]);
    if let Ok(mut store) = browser_store.lock() {
        let _ = store.prune_pane(&pane_id);
    }
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn update_pane_url(
    workspace_id: String,
    pane_id: String,
    url: String,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.update_pane_url(&workspace_id, &pane_id, url)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

#[tauri::command]
fn swap_panes(
    workspace_id: String,
    source_pane_id: String,
    target_pane_id: String,
    state: State<'_, AppState>,
) -> Result<BootstrapSnapshot, String> {
    let mut mgr = state.manager.lock().map_err(|e| e.to_string())?;
    mgr.swap_panes(&workspace_id, &source_pane_id, &target_pane_id)
        .map_err(|e| e.to_string())?;
    let resolver = system_tool_resolver();
    Ok(mgr.snapshot(&resolver))
}

/// Console-subsystem integrations that must not be spawned with `CREATE_NO_WINDOW`.
fn integration_needs_visible_console(tool_id: &str) -> bool {
    matches!(tool_id, "nvim" | "micro" | "kb")
}

#[tauri::command]
fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let url = validate_external_url(&url)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_telemetry(state: State<'_, AppState>) -> Result<TelemetrySnapshot, String> {
    Ok(state.adapters.sample_telemetry())
}

#[tauri::command]
fn start_container(id_or_name: String, state: State<'_, AppState>) -> Result<TelemetrySnapshot, String> {
    state
        .adapters
        .start_container(&id_or_name)
        .map_err(|e| e.to_string())?;
    Ok(state.adapters.sample_telemetry())
}

#[tauri::command]
fn stop_container(id_or_name: String, state: State<'_, AppState>) -> Result<TelemetrySnapshot, String> {
    state
        .adapters
        .stop_container(&id_or_name)
        .map_err(|e| e.to_string())?;
    Ok(state.adapters.sample_telemetry())
}

#[tauri::command]
fn list_dir_entries(path: String) -> Result<Vec<DirEntryItem>, String> {
    list_directory(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| e.to_string())
}

#[tauri::command]
fn launch_integration(tool_id: String, cwd: Option<String>) -> Result<(), String> {
    let resolver = system_tool_resolver();
    let cands: &[&str] = match tool_id.as_str() {
        "code" => &["code"],
        "kb" => &["kb"],
        "nvim" => &["nvim"],
        "micro" => &["micro"],
        "emulator" => &["emulator"],
        "godot" => &["godot", "godot-mono"],
        other => return Err(format!("unknown integration: {other}")),
    };
    let bin = resolver
        .resolve_binary(cands)
        .ok_or_else(|| format!("binary not found for {tool_id}"))?;

    // Console tools need a visible console on Windows; hiding them would leave them running with no UI.
    let mut cmd = if integration_needs_visible_console(&tool_id) {
        std::process::Command::new(bin)
    } else {
        background_command(bin)
    };
    if let Some(dir) = cwd {
        if tool_id == "code" {
            cmd.arg(&dir);
        }
        cmd.current_dir(dir);
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn spawn_background_loops(
    app: AppHandle,
    mut pty_rx: mpsc::UnboundedReceiver<PtyEvent>,
    adapters: Arc<dyn HostAdapters>,
) {
    let pty_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(ev) = pty_rx.recv().await {
            match ev {
                PtyEvent::Output { pane_id, data } => {
                    let payload = PtyOutputPayload {
                        pane_id,
                        data_b64: BASE64.encode(&data),
                    };
                    let _ = pty_app.emit("pty-output", payload);
                }
                PtyEvent::Exited { pane_id, code } => {
                    if let Some(state) = pty_app.try_state::<AppState>()
                        && let Ok(mut mgr) = state.manager.lock()
                    {
                        mgr.set_pane_running(&pane_id, false);
                    }
                    let _ = pty_app.emit("pty-exit", PtyExitPayload { pane_id, code });
                }
            }
        }
    });

    let tel_app = app;
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        loop {
            ticker.tick().await;
            let snap = tokio::task::spawn_blocking({
                let adapters = Arc::clone(&adapters);
                move || adapters.sample_telemetry()
            })
            .await;
            if let Ok(telemetry) = snap {
                let _ = tel_app.emit("telemetry-update", telemetry);
            }
        }
    });
}

fn migrate_legacy_config(target: &std::path::Path) {
    if target.exists() {
        return;
    }
    let Some(config_dir) = target.parent().and_then(|p| p.parent()) else {
        return;
    };
    let legacy = config_dir.join("kitty-pro-max").join("workspaces.toml");
    if legacy.is_file()
        && let Some(parent) = target.parent()
    {
        let _ = std::fs::create_dir_all(parent);
        let _ = std::fs::copy(&legacy, target);
    }
}

pub fn run() {
    let config_path = default_workspaces_config_path(None);
    migrate_legacy_config(&config_path);
    let store = WorkspaceConfigStore::new(config_path);
    let manager = CockpitManager::load(store).expect("loading workspaces.toml");
    let browser_store = BrowserStore::load(default_browser_state_path(None));
    let (pty_tx, pty_rx) = mpsc::unbounded_channel();
    let pty = PtyRegistry::new(pty_tx);
    #[cfg(target_os = "linux")]
    let adapters: Arc<dyn HostAdapters> = Arc::new(LinuxHostAdapters::new());
    #[cfg(windows)]
    let adapters: Arc<dyn HostAdapters> = Arc::new(WindowsHostAdapters::new());
    #[cfg(not(any(target_os = "linux", windows)))]
    let adapters: Arc<dyn HostAdapters> = Arc::new(FallbackHostAdapters);
    let bg_adapters = Arc::clone(&adapters);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            manager: Mutex::new(manager),
            pty,
            adapters,
        })
        .manage(Mutex::new(browser_store))
        .setup(move |app| {
            spawn_background_loops(app.handle().clone(), pty_rx, bg_adapters);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            ensure_pty_started,
            pty_write,
            pty_resize,
            pty_has_active_child,
            pick_workspace_folder,
            create_workspace,
            switch_workspace,
            rename_workspace,
            remove_workspace,
            set_workspace_layout,
            set_workspace_layout_tree,
            open_pane,
            focus_pane,
            close_pane,
            update_pane_url,
            swap_panes,
            browser::browser_show,
            browser::browser_set_bounds,
            browser::browser_hide,
            browser::browser_hide_pane,
            browser::browser_navigate,
            browser::browser_reload,
            browser::browser_stop,
            browser::browser_go_back,
            browser::browser_go_forward,
            browser::browser_set_zoom,
            browser::browser_toggle_devtools,
            browser::browser_find,
            browser::browser_clear_find,
            browser::browser_probe_local,
            browser::browser_close_tab,
            browser_store::browser_get_state,
            browser_store::browser_save_pane_state,
            browser_store::browser_record_history,
            browser_store::browser_update_history_meta,
            browser_store::browser_delete_history_entry,
            browser_store::browser_clear_workspace_history,
            open_external_url,
            get_telemetry,
            start_container,
            stop_container,
            list_dir_entries,
            read_text_file,
            write_text_file,
            launch_integration,
        ])
        .run(tauri::generate_context!())
        .expect("error running Tony The Cat desktop cockpit");
}

#[cfg(test)]
mod tests {
    use super::integration_needs_visible_console;

    #[test]
    fn only_console_integrations_need_a_visible_console() {
        for id in ["nvim", "micro", "kb"] {
            assert!(integration_needs_visible_console(id), "{id}");
        }
        for id in ["code", "emulator", "godot"] {
            assert!(!integration_needs_visible_console(id), "{id}");
        }
    }
}
