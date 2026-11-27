use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;

/// Desktop entry filename installed under XDG applications directories.
pub const DESKTOP_ENTRY_FILENAME: &str = "tony-the-cat.desktop";

/// Renders the XDG `.desktop` entry for **Tony The Cat**.
#[must_use]
pub fn render_desktop_entry(exec_command: &str) -> String {
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Version=1.0\n\
Name=Tony The Cat\n\
GenericName=Developer Cockpit\n\
Comment=Wave-inspired developer workspace cockpit on Kitty\n\
Exec={exec_command}\n\
Icon=kitty\n\
Terminal=false\n\
Categories=Development;Utility;TerminalEmulator;\n\
StartupNotify=true\n\
StartupWMClass=tony-the-cat\n\
Keywords=terminal;kitty;workspace;cockpit;tony;\n"
    )
}

/// Resolves the user's XDG applications directory (`$XDG_DATA_HOME/applications`).
#[must_use]
pub fn default_applications_dir() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    data_home.join("applications")
}

/// Writes `tony-the-cat.desktop` into `applications_dir` and returns the written path.
pub fn install_desktop_entry(applications_dir: &Path, exec_command: &str) -> anyhow::Result<PathBuf> {
    let trimmed = exec_command.trim();
    if trimmed.is_empty() {
        anyhow::bail!("desktop Exec command cannot be empty");
    }
    fs::create_dir_all(applications_dir)
        .with_context(|| format!("creating applications dir {}", applications_dir.display()))?;
    let target = applications_dir.join(DESKTOP_ENTRY_FILENAME);
    fs::write(&target, render_desktop_entry(trimmed))
        .with_context(|| format!("writing desktop entry {}", target.display()))?;
    Ok(target)
}
