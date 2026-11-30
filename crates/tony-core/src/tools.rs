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
        let mut dirs: Vec<PathBuf> = match &self.explicit_paths {
            Some(paths) => paths.clone(),
            None => std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
        };
        for dir in self.extra_dirs() {
            if !dirs.iter().any(|d| d == &dir) {
                dirs.push(dir);
            }
        }
        dirs
    }

    /// Home directory: `HOME` when non-empty, otherwise `USERPROFILE`.
    fn home_dir(&self) -> Option<PathBuf> {
        ["HOME", "USERPROFILE"]
            .into_iter()
            .filter_map(|key| self.read_env(key))
            .find(|v| !v.is_empty())
            .map(PathBuf::from)
    }

    #[cfg(unix)]
    fn extra_dirs(&self) -> Vec<PathBuf> {
        let Some(home) = self.home_dir() else {
            return Vec::new();
        };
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
        extra
    }

    #[cfg(windows)]
    fn extra_dirs(&self) -> Vec<PathBuf> {
        let nonempty = |key: &str| self.read_env(key).filter(|v| !v.is_empty());
        let mut extra = Vec::new();
        if let Some(appdata) = nonempty("APPDATA") {
            extra.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = nonempty("LOCALAPPDATA") {
            extra.push(PathBuf::from(local).join("pnpm"));
        }
        if let Some(home) = self.home_dir() {
            extra.push(home.join(".bun").join("bin"));
            extra.push(home.join(".cargo").join("bin"));
        }
        extra
    }

    /// `PATHEXT` extensions (with leading dot, lowercased: NTFS lookup is case-insensitive), in order; default `.COM;.EXE;.BAT;.CMD`.
    #[cfg(windows)]
    fn path_exts(&self) -> Vec<String> {
        let raw = self
            .read_env("PATHEXT")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_string());
        raw.split(';')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(str::to_ascii_lowercase)
            .collect()
    }

    /// File names to try for `base` inside one search dir, in priority order.
    #[cfg(windows)]
    fn file_variants(&self, base: &Path) -> Vec<PathBuf> {
        if base.extension().is_some() {
            return vec![base.to_path_buf()];
        }
        // Never try the bare name: npm leaves an extensionless POSIX shell shim next to the `.cmd`.
        self.path_exts()
            .into_iter()
            .map(|ext| {
                let mut name = base.as_os_str().to_os_string();
                name.push(ext);
                PathBuf::from(name)
            })
            .collect()
    }

    #[cfg(not(windows))]
    fn file_variants(&self, base: &Path) -> Vec<PathBuf> {
        vec![base.to_path_buf()]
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
                if let Some(found) = self
                    .file_variants(cand_path)
                    .into_iter()
                    .find(|p| is_executable_file(p))
                {
                    return Some(found);
                }
                continue;
            }
            for dir in &dirs {
                if let Some(found) = self
                    .file_variants(&dir.join(trimmed))
                    .into_iter()
                    .find(|p| is_executable_file(p))
                {
                    return Some(found);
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
    #[cfg(windows)]
    {
        true
    }
}
