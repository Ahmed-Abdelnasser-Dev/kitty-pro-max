use std::collections::HashMap;
use std::fmt::Debug;
use std::fs;
use std::path::{Path, PathBuf};

/// Capability boundary for runtime discovery of host binaries and `$ENV` tool overrides.
pub trait ToolResolver: Send + Sync + Debug {
    /// Returns the first executable binary path matching `candidates` in priority order.
    fn resolve_binary(&self, candidates: &[&str]) -> Option<PathBuf>;

    /// Reads an environment command override (e.g. `EDITOR` or `BROWSER`), or falls back to `candidates`.
    fn resolve_env_command(&self, env_var: &str, candidates: &[&str]) -> Option<Vec<String>>;
}

/// Production `ToolResolver` inspecting `PATH`, `~/.local/bin`, and process environment variables.
#[derive(Debug, Clone)]
pub struct SystemToolResolver {
    explicit_paths: Option<Vec<PathBuf>>,
    explicit_env: Option<HashMap<String, String>>,
}

impl Default for SystemToolResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemToolResolver {
    /// Creates a `SystemToolResolver` backed by the live process `PATH` and environment.
    #[must_use]
    pub fn new() -> Self {
        Self {
            explicit_paths: None,
            explicit_env: None,
        }
    }

    /// Creates a deterministic `SystemToolResolver` with explicit search paths and env map (for tests).
    #[must_use]
    pub fn with_paths_and_env(paths: Vec<PathBuf>, env: HashMap<String, String>) -> Self {
        Self {
            explicit_paths: Some(paths),
            explicit_env: Some(env),
        }
    }

    fn search_paths(&self) -> Vec<PathBuf> {
        if let Some(paths) = &self.explicit_paths {
            return paths.clone();
        }
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        if let Some(home) = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
        {
            let mut extra = vec![
                home.join(".local").join("bin"),
                home.join(".npm-global").join("bin"),
                home.join(".bun").join("bin"),
                home.join(".cargo").join("bin"),
                home.join(".local").join("share").join("pnpm"),
            ];
            let nvm_dir = home.join(".nvm").join("versions").join("node");
            if let Ok(entries) = fs::read_dir(&nvm_dir) {
                let mut nvm_bins: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path().join("bin"))
                    .filter(|p| p.is_dir())
                    .collect();
                nvm_bins.sort();
                nvm_bins.reverse();
                extra.extend(nvm_bins);
            }
            for dir in extra {
                if !dirs.iter().any(|d| d == &dir) {
                    dirs.push(dir);
                }
            }
        }
        dirs
    }

    fn read_env(&self, key: &str) -> Option<String> {
        if let Some(map) = &self.explicit_env {
            return map.get(key).cloned();
        }
        std::env::var(key).ok()
    }
}

impl ToolResolver for SystemToolResolver {
    fn resolve_binary(&self, candidates: &[&str]) -> Option<PathBuf> {
        let dirs = self.search_paths();
        for candidate in candidates {
            let trimmed = candidate.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cand_path = Path::new(trimmed);
            if cand_path.components().count() > 1 || cand_path.is_absolute() {
                if is_executable_file(cand_path) {
                    return Some(cand_path.to_path_buf());
                }
                continue;
            }
            for dir in &dirs {
                let full = dir.join(trimmed);
                if is_executable_file(&full) {
                    return Some(full);
                }
            }
        }
        None
    }

    fn resolve_env_command(&self, env_var: &str, candidates: &[&str]) -> Option<Vec<String>> {
        resolve_env_with_resolver(self, self.read_env(env_var).as_deref(), candidates)
    }
}

/// Deterministic in-memory `ToolResolver` test double.
#[derive(Debug, Clone, Default)]
pub struct FakeToolResolver {
    binaries: HashMap<String, PathBuf>,
    env: HashMap<String, String>,
}

impl FakeToolResolver {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a mock executable path for `name`.
    #[must_use]
    pub fn with_binary(mut self, name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        self.binaries.insert(name.into(), path.into());
        self
    }

    /// Registers a mock environment variable override (e.g. `EDITOR`, `BROWSER`).
    #[must_use]
    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }
}

impl ToolResolver for FakeToolResolver {
    fn resolve_binary(&self, candidates: &[&str]) -> Option<PathBuf> {
        for candidate in candidates {
            if let Some(path) = self.binaries.get(*candidate) {
                return Some(path.clone());
            }
        }
        None
    }

    fn resolve_env_command(&self, env_var: &str, candidates: &[&str]) -> Option<Vec<String>> {
        resolve_env_with_resolver(self, self.env.get(env_var).map(String::as_str), candidates)
    }
}

fn resolve_env_with_resolver(
    resolver: &dyn ToolResolver,
    raw_env: Option<&str>,
    candidates: &[&str],
) -> Option<Vec<String>> {
    if let Some(raw) = raw_env {
        let mut parts: Vec<String> = raw.split_whitespace().map(ToString::to_string).collect();
        if let Some(first) = parts.first_mut() {
            if let Some(resolved) = resolver.resolve_binary(&[first.as_str()]) {
                *first = resolved.display().to_string();
            }
            return Some(parts);
        }
    }
    resolver
        .resolve_binary(candidates)
        .map(|p| vec![p.display().to_string()])
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
