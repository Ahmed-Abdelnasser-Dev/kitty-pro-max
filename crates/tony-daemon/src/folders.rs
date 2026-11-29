use std::fs;
use std::path::{Path, PathBuf};

use tony_core::FolderSuggestion;

/// Default seed root directory names scanned under the user's home directory.
const DEFAULT_SEED_DIR_NAMES: &[&str] = &["Programming", "Projects"];

/// Resolves the default folder-suggestion seed roots (`~/Programming` and `~/Projects`).
#[must_use]
pub fn default_seed_roots(home_dir: Option<&Path>) -> Vec<PathBuf> {
    let resolved_home = home_dir.map(Path::to_path_buf).or_else(dirs::home_dir);
    let Some(home) = resolved_home else {
        return Vec::new();
    };
    DEFAULT_SEED_DIR_NAMES
        .iter()
        .map(|name| home.join(name))
        .collect()
}

/// Expands a leading `~` or `~/` path segment against `home_dir` (or `dirs::home_dir()`).
#[must_use]
pub fn expand_tilde(path: &Path, home_dir: Option<&Path>) -> PathBuf {
    let raw = path.to_string_lossy();
    let resolved_home = || home_dir.map(Path::to_path_buf).or_else(dirs::home_dir);

    if raw == "~"
        && let Some(home) = resolved_home()
    {
        return home;
    }
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = resolved_home()
    {
        return home.join(rest);
    }
    path.to_path_buf()
}

/// Derives a **Workspace** display name from an explicit input or the folder's basename.
#[must_use]
pub fn derive_workspace_name(root_dir: &Path, requested_name: Option<&str>) -> String {
    if let Some(trimmed) = requested_name.map(str::trim).filter(|s| !s.is_empty()) {
        return trimmed.to_string();
    }
    root_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace")
        .to_string()
}

/// Discovers immediate non-hidden subdirectories inside the provided seed roots.
#[must_use]
pub fn discover_folder_suggestions(seed_roots: &[PathBuf]) -> Vec<FolderSuggestion> {
    let mut suggestions = Vec::new();

    for root in seed_roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let source_root = root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("folders")
            .to_string();

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            suggestions.push(FolderSuggestion {
                name: name.to_string(),
                path,
                source_root: source_root.clone(),
            });
        }
    }

    suggestions.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    suggestions
}
