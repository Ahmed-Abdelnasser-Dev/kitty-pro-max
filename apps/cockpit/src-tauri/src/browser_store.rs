//! Persistent storage for Webpage Pane tabs and per-Workspace search/link history.
//!
//! Stored separately from `workspaces.toml` in `~/.config/tony-the-cat/browser-state.json`
//! so `tony-core` and `tony-daemon` schemas stay untouched.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;
use url::Url;

/// Maximum number of history entries retained per Workspace.
pub const MAX_WORKSPACE_HISTORY: usize = 200;

/// Maximum byte length allowed for `data:image/...` favicon URLs.
pub const MAX_DATA_FAVICON_BYTES: usize = 16_384;

static NEXT_HISTORY_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserTabState {
    pub id: String,
    pub url: Option<String>,
    pub title: String,
    pub favicon_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserPaneState {
    pub tabs_visible: bool,
    pub active_tab_id: String,
    pub tabs: Vec<BrowserTabState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    Search,
    Url,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub kind: HistoryKind,
    pub query_or_url: String,
    pub resolved_url: String,
    pub title: String,
    pub favicon_url: Option<String>,
    pub last_visited_ms: u64,
    pub visit_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserStateSnapshot {
    pub panes: HashMap<String, BrowserPaneState>,
    pub history_by_workspace: HashMap<String, Vec<HistoryEntry>>,
}

/// Resolves the default `browser-state.json` path under XDG config
/// (`~/.config/tony-the-cat/browser-state.json`).
#[must_use]
pub fn default_browser_state_path(xdg_config_override: Option<&Path>) -> PathBuf {
    let base = xdg_config_override
        .map(Path::to_path_buf)
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from(".config"));

    base.join("tony-the-cat").join("browser-state.json")
}

const MAX_HTTP_FAVICON_BYTES: usize = 2048;

fn is_http_url(raw: &str) -> bool {
    Url::parse(raw.trim())
        .map(|u| matches!(u.scheme(), "http" | "https"))
        .unwrap_or(false)
}

/// Validates a favicon URL, allowing only `http://`, `https://`, and bounded `data:image/` URLs.
#[must_use]
pub fn sanitize_favicon_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "http" | "https" => {
            let normalized = parsed.as_str();
            if normalized.len() > MAX_HTTP_FAVICON_BYTES {
                return None;
            }
            Some(normalized.to_string())
        }
        "data" => {
            if trimmed.len() > MAX_DATA_FAVICON_BYTES {
                return None;
            }
            let (meta, _) = parsed.path().split_once(',')?;
            if !meta.to_ascii_lowercase().starts_with("image/") {
                return None;
            }
            let normalized = parsed.as_str();
            if normalized.len() > MAX_DATA_FAVICON_BYTES {
                return None;
            }
            Some(normalized.to_string())
        }
        _ => None,
    }
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn next_history_id(now_ms: u64) -> String {
    let seq = NEXT_HISTORY_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("hist-{now_ms}-{seq}")
}

fn normalized_history_key(kind: HistoryKind, query_or_url: &str, resolved_url: &str) -> String {
    match kind {
        HistoryKind::Search => query_or_url
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
        HistoryKind::Url => Url::parse(resolved_url.trim())
            .map(|u| u.as_str().to_string())
            .unwrap_or_else(|_| resolved_url.trim().to_lowercase()),
    }
}

/// File-backed store for `browser-state.json`.
#[derive(Debug, Clone)]
pub struct BrowserStore {
    path: PathBuf,
    state: BrowserStateSnapshot,
}

impl BrowserStore {
    /// Loads `browser-state.json` from `path`, falling back to empty state on missing or corrupt files.
    #[must_use]
    pub fn load(path: PathBuf) -> Self {
        let mut state = match std::fs::read_to_string(&path) {
            Ok(raw) if !raw.trim().is_empty() => {
                serde_json::from_str::<BrowserStateSnapshot>(&raw).unwrap_or_default()
            }
            _ => BrowserStateSnapshot::default(),
        };

        for pane in state.panes.values_mut() {
            for tab in &mut pane.tabs {
                tab.favicon_url = tab.favicon_url.as_deref().and_then(sanitize_favicon_url);
            }
        }
        for entries in state.history_by_workspace.values_mut() {
            for entry in entries {
                entry.favicon_url = entry.favicon_url.as_deref().and_then(sanitize_favicon_url);
            }
        }

        Self { path, state }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn snapshot(&self) -> BrowserStateSnapshot {
        self.state.clone()
    }

    fn persist(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("creating browser state dir {}: {e}", parent.display()))?;
        }

        let encoded = serde_json::to_string_pretty(&self.state)
            .map_err(|e| format!("serializing browser state: {e}"))?;
        let tmp_path = self.path.with_extension("json.tmp");
        std::fs::write(&tmp_path, encoded)
            .map_err(|e| format!("writing temp browser state {}: {e}", tmp_path.display()))?;
        std::fs::rename(&tmp_path, &self.path).map_err(|e| {
            format!(
                "renaming {} to {}: {e}",
                tmp_path.display(),
                self.path.display()
            )
        })?;
        Ok(())
    }

    pub fn save_pane_state(
        &mut self,
        pane_id: String,
        mut pane_state: BrowserPaneState,
    ) -> Result<BrowserStateSnapshot, String> {
        if pane_id.trim().is_empty() {
            return Err("pane_id cannot be empty".into());
        }
        for tab in &mut pane_state.tabs {
            tab.url = tab.url.take().filter(|u| is_http_url(u));
            tab.favicon_url = tab.favicon_url.as_deref().and_then(sanitize_favicon_url);
        }
        self.state.panes.insert(pane_id, pane_state);
        self.persist()?;
        Ok(self.snapshot())
    }

    pub fn record_history(
        &mut self,
        workspace_id: String,
        kind: HistoryKind,
        query_or_url: String,
        resolved_url: String,
        title: String,
        favicon_url: Option<String>,
    ) -> Result<Vec<HistoryEntry>, String> {
        self.record_history_at(
            workspace_id,
            kind,
            query_or_url,
            resolved_url,
            title,
            favicon_url,
            current_epoch_ms(),
        )
    }

    pub fn record_history_at(
        &mut self,
        workspace_id: String,
        kind: HistoryKind,
        query_or_url: String,
        resolved_url: String,
        title: String,
        favicon_url: Option<String>,
        now_ms: u64,
    ) -> Result<Vec<HistoryEntry>, String> {
        let clean_workspace = workspace_id.trim().to_string();
        let clean_query = query_or_url.trim().to_string();
        let clean_resolved = resolved_url.trim().to_string();
        let clean_title = title.trim().to_string();

        if clean_workspace.is_empty() {
            return Err("workspace_id cannot be empty".into());
        }
        if clean_query.is_empty() || clean_resolved.is_empty() {
            return Err("history query_or_url and resolved_url cannot be empty".into());
        }
        if !is_http_url(&clean_resolved) {
            return Err("resolved_url must use http:// or https://".into());
        }

        let clean_favicon = favicon_url.as_deref().and_then(sanitize_favicon_url);
        let key = normalized_history_key(kind, &clean_query, &clean_resolved);

        let entries = self
            .state
            .history_by_workspace
            .entry(clean_workspace)
            .or_default();

        if let Some(idx) = entries.iter().position(|e| {
            e.kind == kind && normalized_history_key(e.kind, &e.query_or_url, &e.resolved_url) == key
        }) {
            let mut existing = entries.remove(idx);
            existing.query_or_url = clean_query;
            existing.resolved_url = clean_resolved;
            if !clean_title.is_empty() {
                existing.title = clean_title;
            }
            if clean_favicon.is_some() {
                existing.favicon_url = clean_favicon;
            }
            existing.last_visited_ms = now_ms;
            existing.visit_count = existing.visit_count.saturating_add(1);
            entries.insert(0, existing);
        } else {
            entries.insert(
                0,
                HistoryEntry {
                    id: next_history_id(now_ms),
                    kind,
                    query_or_url: clean_query,
                    resolved_url: clean_resolved,
                    title: clean_title,
                    favicon_url: clean_favicon,
                    last_visited_ms: now_ms,
                    visit_count: 1,
                },
            );
        }

        entries.sort_by(|a, b| b.last_visited_ms.cmp(&a.last_visited_ms));
        entries.truncate(MAX_WORKSPACE_HISTORY);

        let updated = entries.clone();
        self.persist()?;
        Ok(updated)
    }

    pub fn update_history_meta(
        &mut self,
        workspace_id: &str,
        resolved_url: &str,
        title: Option<String>,
        favicon_url: Option<String>,
    ) -> Result<Vec<HistoryEntry>, String> {
        let clean_workspace = workspace_id.trim();
        let clean_url = resolved_url.trim();
        if clean_workspace.is_empty() || clean_url.is_empty() {
            return Ok(self
                .state
                .history_by_workspace
                .get(clean_workspace)
                .cloned()
                .unwrap_or_default());
        }

        let Some(entries) = self.state.history_by_workspace.get_mut(clean_workspace) else {
            return Ok(Vec::new());
        };

        let target_key = normalized_history_key(HistoryKind::Url, "", clean_url);
        let clean_title = title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string);
        let clean_favicon = favicon_url.as_deref().and_then(sanitize_favicon_url);

        if clean_title.is_none() && clean_favicon.is_none() {
            return Ok(entries.clone());
        }

        let mut changed = false;
        for entry in entries.iter_mut() {
            if normalized_history_key(HistoryKind::Url, "", &entry.resolved_url) != target_key {
                continue;
            }
            if let Some(ref t) = clean_title
                && entry.title != *t
            {
                entry.title = t.clone();
                changed = true;
            }
            if let Some(ref fav) = clean_favicon
                && entry.favicon_url.as_ref() != Some(fav)
            {
                entry.favicon_url = Some(fav.clone());
                changed = true;
            }
        }

        let updated = entries.clone();
        if changed {
            self.persist()?;
        }
        Ok(updated)
    }

    pub fn delete_history_entry(
        &mut self,
        workspace_id: &str,
        entry_id: &str,
    ) -> Result<Vec<HistoryEntry>, String> {
        let Some(entries) = self.state.history_by_workspace.get_mut(workspace_id) else {
            return Ok(Vec::new());
        };
        let before = entries.len();
        entries.retain(|e| e.id != entry_id);
        let updated = entries.clone();
        if entries.len() != before {
            if entries.is_empty() {
                self.state.history_by_workspace.remove(workspace_id);
            }
            self.persist()?;
        }
        Ok(updated)
    }

    pub fn clear_workspace_history(&mut self, workspace_id: &str) -> Result<(), String> {
        if self.state.history_by_workspace.remove(workspace_id).is_some() {
            self.persist()?;
        }
        Ok(())
    }

    pub fn prune_pane(&mut self, pane_id: &str) -> Result<(), String> {
        if self.state.panes.remove(pane_id).is_some() {
            self.persist()?;
        }
        Ok(())
    }

    pub fn prune_workspace(
        &mut self,
        workspace_id: &str,
        pane_ids: &[String],
    ) -> Result<(), String> {
        let mut changed = self
            .state
            .history_by_workspace
            .remove(workspace_id)
            .is_some();
        for pane_id in pane_ids {
            if self.state.panes.remove(pane_id).is_some() {
                changed = true;
            }
        }
        if changed {
            self.persist()?;
        }
        Ok(())
    }
}

#[tauri::command]
pub fn browser_get_state(store: State<'_, Mutex<BrowserStore>>) -> Result<BrowserStateSnapshot, String> {
    let guard = store.lock().map_err(|e| e.to_string())?;
    Ok(guard.snapshot())
}

#[tauri::command]
pub fn browser_save_pane_state(
    pane_id: String,
    pane_state: BrowserPaneState,
    store: State<'_, Mutex<BrowserStore>>,
) -> Result<(), String> {
    let mut guard = store.lock().map_err(|e| e.to_string())?;
    guard.save_pane_state(pane_id, pane_state)?;
    Ok(())
}

#[tauri::command]
pub fn browser_record_history(
    workspace_id: String,
    kind: HistoryKind,
    query_or_url: String,
    resolved_url: String,
    title: String,
    favicon_url: Option<String>,
    store: State<'_, Mutex<BrowserStore>>,
) -> Result<Vec<HistoryEntry>, String> {
    let mut guard = store.lock().map_err(|e| e.to_string())?;
    guard.record_history(
        workspace_id,
        kind,
        query_or_url,
        resolved_url,
        title,
        favicon_url,
    )
}

#[tauri::command]
pub fn browser_delete_history_entry(
    workspace_id: String,
    entry_id: String,
    store: State<'_, Mutex<BrowserStore>>,
) -> Result<Vec<HistoryEntry>, String> {
    let mut guard = store.lock().map_err(|e| e.to_string())?;
    guard.delete_history_entry(&workspace_id, &entry_id)
}

#[tauri::command]
pub fn browser_clear_workspace_history(
    workspace_id: String,
    store: State<'_, Mutex<BrowserStore>>,
) -> Result<(), String> {
    let mut guard = store.lock().map_err(|e| e.to_string())?;
    guard.clear_workspace_history(&workspace_id)
}

#[tauri::command]
pub fn browser_update_history_meta(
    workspace_id: String,
    resolved_url: String,
    title: Option<String>,
    favicon_url: Option<String>,
    store: State<'_, Mutex<BrowserStore>>,
) -> Result<Vec<HistoryEntry>, String> {
    let mut guard = store.lock().map_err(|e| e.to_string())?;
    guard.update_history_meta(&workspace_id, &resolved_url, title, favicon_url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn corrupt_json_falls_back_to_empty_state() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        std::fs::write(&path, "{not valid json!!!").expect("write corrupt json");

        let store = BrowserStore::load(path);
        assert_eq!(store.snapshot(), BrowserStateSnapshot::default());
    }

    #[test]
    fn sanitize_favicon_allows_http_https_and_bounded_data_image_only() {
        assert_eq!(sanitize_favicon_url("javascript:alert(1)"), None);
        assert_eq!(sanitize_favicon_url("file:///a"), None);
        assert_eq!(
            sanitize_favicon_url("data:text/html,<script>alert(1)</script>"),
            None
        );

        let oversized = format!("data:image/png;base64,{}", "A".repeat(MAX_DATA_FAVICON_BYTES));
        assert!(oversized.len() > MAX_DATA_FAVICON_BYTES);
        assert_eq!(sanitize_favicon_url(&oversized), None);

        assert_eq!(
            sanitize_favicon_url("https://site/icon.png"),
            Some("https://site/icon.png".to_string())
        );
        assert_eq!(
            sanitize_favicon_url("http://localhost:5173/favicon.ico"),
            Some("http://localhost:5173/favicon.ico".to_string())
        );

        let svg = "data:image/svg+xml,<svg></svg>";
        assert!(sanitize_favicon_url(svg).is_some());
    }

    #[test]
    fn record_history_is_isolated_per_workspace_and_deduplicates_with_cap() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        let mut store = BrowserStore::load(path.clone());

        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Search,
                "tauri multiwebview".into(),
                "https://duckduckgo.com/?q=tauri+multiwebview".into(),
                "Search".into(),
                None,
                1000,
            )
            .expect("record search");

        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Url,
                "https://example.com".into(),
                "https://example.com/".into(),
                "Initial".into(),
                None,
                1100,
            )
            .expect("record url 1");

        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Url,
                "https://example.com".into(),
                "https://example.com".into(),
                "Example Domain".into(),
                Some("https://example.com/favicon.ico".into()),
                1200,
            )
            .expect("record url repeat");

        store
            .record_history_at(
                "ws-2".into(),
                HistoryKind::Search,
                "rust traits".into(),
                "https://duckduckgo.com/?q=rust+traits".into(),
                "Rust Traits".into(),
                None,
                1300,
            )
            .expect("record ws-2");

        let snap = store.snapshot();
        let ws1 = &snap.history_by_workspace["ws-1"];
        let ws2 = &snap.history_by_workspace["ws-2"];
        assert_eq!(ws1.len(), 2);
        assert_eq!(ws2.len(), 1);
        assert_eq!(ws2[0].query_or_url, "rust traits");

        let example = ws1
            .iter()
            .find(|e| e.kind == HistoryKind::Url)
            .expect("url entry");
        assert_eq!(example.visit_count, 2);
        assert_eq!(example.title, "Example Domain");
        assert_eq!(
            example.favicon_url.as_deref(),
            Some("https://example.com/favicon.ico")
        );
        assert_eq!(example.last_visited_ms, 1200);

        for i in 0..250u64 {
            store
                .record_history_at(
                    "ws-1".into(),
                    HistoryKind::Url,
                    format!("https://site-{i}.test"),
                    format!("https://site-{i}.test/"),
                    format!("Site {i}"),
                    None,
                    2000 + i,
                )
                .expect("record cap entry");
        }

        let reloaded = BrowserStore::load(path);
        let ws1_reloaded = &reloaded.snapshot().history_by_workspace["ws-1"];
        assert_eq!(ws1_reloaded.len(), MAX_WORKSPACE_HISTORY);
        assert_eq!(ws1_reloaded[0].resolved_url, "https://site-249.test/");
    }

    #[test]
    fn prune_removes_closed_panes_and_deleted_workspaces() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        let mut store = BrowserStore::load(path.clone());

        store
            .save_pane_state(
                "p1".into(),
                BrowserPaneState {
                    tabs_visible: true,
                    active_tab_id: "t1".into(),
                    tabs: vec![BrowserTabState {
                        id: "t1".into(),
                        url: Some("http://localhost:5173".into()),
                        title: "Vite".into(),
                        favicon_url: None,
                    }],
                },
            )
            .expect("save p1");
        store
            .save_pane_state(
                "p2".into(),
                BrowserPaneState {
                    tabs_visible: false,
                    active_tab_id: "t2".into(),
                    tabs: vec![BrowserTabState {
                        id: "t2".into(),
                        url: None,
                        title: "New Tab".into(),
                        favicon_url: None,
                    }],
                },
            )
            .expect("save p2");
        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Search,
                "alpha".into(),
                "https://duckduckgo.com/?q=alpha".into(),
                "alpha".into(),
                None,
                1000,
            )
            .expect("record ws-1");
        store
            .record_history_at(
                "ws-2".into(),
                HistoryKind::Search,
                "beta".into(),
                "https://duckduckgo.com/?q=beta".into(),
                "beta".into(),
                None,
                1001,
            )
            .expect("record ws-2");

        store.prune_pane("p1").expect("prune p1");
        let after_pane = BrowserStore::load(path.clone());
        assert!(!after_pane.snapshot().panes.contains_key("p1"));
        assert!(after_pane.snapshot().panes.contains_key("p2"));

        store
            .prune_workspace("ws-1", &["p2".into()])
            .expect("prune ws-1");
        let after_ws = BrowserStore::load(path);
        assert!(!after_ws.snapshot().history_by_workspace.contains_key("ws-1"));
        assert!(after_ws.snapshot().history_by_workspace.contains_key("ws-2"));
        assert!(!after_ws.snapshot().panes.contains_key("p2"));
    }

    #[test]
    fn history_kind_serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&HistoryKind::Search).expect("serialize search"),
            "\"search\""
        );
        assert_eq!(
            serde_json::to_string(&HistoryKind::Url).expect("serialize url"),
            "\"url\""
        );
    }

    #[test]
    fn default_browser_state_path_uses_override_dir() {
        let resolved = default_browser_state_path(Some(Path::new("/tmp/xdg-test")));
        assert_eq!(
            resolved,
            PathBuf::from("/tmp/xdg-test")
                .join("tony-the-cat")
                .join("browser-state.json")
        );
    }

    #[test]
    fn delete_and_clear_workspace_history_persists_per_workspace() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        let mut store = BrowserStore::load(path.clone());

        let entries = store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Search,
                "first".into(),
                "https://duckduckgo.com/?q=first".into(),
                "first".into(),
                None,
                1000,
            )
            .expect("record first");
        let first_id = entries[0].id.clone();

        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Search,
                "second".into(),
                "https://duckduckgo.com/?q=second".into(),
                "second".into(),
                None,
                1001,
            )
            .expect("record second");
        store
            .record_history_at(
                "ws-2".into(),
                HistoryKind::Search,
                "keep-me".into(),
                "https://duckduckgo.com/?q=keep-me".into(),
                "keep-me".into(),
                None,
                1002,
            )
            .expect("record ws-2");

        let remaining = store
            .delete_history_entry("ws-1", &first_id)
            .expect("delete entry");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].query_or_url, "second");

        store
            .clear_workspace_history("ws-1")
            .expect("clear ws-1");

        let reloaded = BrowserStore::load(path);
        assert!(!reloaded.snapshot().history_by_workspace.contains_key("ws-1"));
        assert_eq!(reloaded.snapshot().history_by_workspace["ws-2"].len(), 1);
    }

    #[test]
    fn save_pane_state_sanitizes_tab_favicons() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        let mut store = BrowserStore::load(path.clone());

        store
            .save_pane_state(
                "p1".into(),
                BrowserPaneState {
                    tabs_visible: true,
                    active_tab_id: "t1".into(),
                    tabs: vec![BrowserTabState {
                        id: "t1".into(),
                        url: Some("https://example.com".into()),
                        title: "Example".into(),
                        favicon_url: Some("javascript:alert(1)".into()),
                    }],
                },
            )
            .expect("save pane state");

        let reloaded = BrowserStore::load(path);
        assert_eq!(reloaded.snapshot().panes["p1"].tabs[0].favicon_url, None);
    }

    #[test]
    fn update_history_meta_updates_title_and_favicon_without_touching_visits_or_timestamp() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("browser-state.json");
        let mut store = BrowserStore::load(path.clone());

        store
            .record_history_at(
                "ws-1".into(),
                HistoryKind::Url,
                "https://vitejs.dev".into(),
                "https://vitejs.dev".into(),
                "vitejs.dev".into(),
                None,
                5_000,
            )
            .expect("record ws-1 url");
        store
            .record_history_at(
                "ws-2".into(),
                HistoryKind::Url,
                "https://vitejs.dev".into(),
                "https://vitejs.dev/".into(),
                "Keep WS2".into(),
                None,
                6_000,
            )
            .expect("record ws-2 url");

        let updated = store
            .update_history_meta(
                "ws-1",
                "https://vitejs.dev/",
                Some("  Vite Docs  ".into()),
                Some("https://vitejs.dev/logo.svg".into()),
            )
            .expect("update meta");

        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].title, "Vite Docs");
        assert_eq!(
            updated[0].favicon_url.as_deref(),
            Some("https://vitejs.dev/logo.svg")
        );
        assert_eq!(updated[0].visit_count, 1);
        assert_eq!(updated[0].last_visited_ms, 5_000);

        // Blank title and unsafe favicon must be ignored.
        let after_noop = store
            .update_history_meta(
                "ws-1",
                "https://vitejs.dev/",
                Some("   ".into()),
                Some("javascript:alert(1)".into()),
            )
            .expect("noop update");
        assert_eq!(after_noop[0].title, "Vite Docs");
        assert_eq!(
            after_noop[0].favicon_url.as_deref(),
            Some("https://vitejs.dev/logo.svg")
        );

        let reloaded = BrowserStore::load(path);
        let ws1 = &reloaded.snapshot().history_by_workspace["ws-1"];
        assert_eq!(ws1[0].title, "Vite Docs");
        assert_eq!(ws1[0].visit_count, 1);
        assert_eq!(ws1[0].last_visited_ms, 5_000);

        let ws2 = &reloaded.snapshot().history_by_workspace["ws-2"];
        assert_eq!(ws2[0].title, "Keep WS2");
        assert_eq!(ws2[0].favicon_url, None);
    }
}
