use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;

/// Desktop entry filename installed under XDG applications directories.
pub const DESKTOP_ENTRY_FILENAME: &str = "tony-the-cat.desktop";

/// Icon filename installed under XDG icons directories.
pub const ICON_FILENAME: &str = "tony-the-cat.png";

/// Default XDG icon name used in packaged desktop assets.
pub const DEFAULT_ICON_NAME: &str = "tony-the-cat";

const BUNDLED_ICON_PNG: &[u8] = include_bytes!("../../../assets/tony-the-cat.png");

/// Renders the XDG `.desktop` entry for **Tony The Cat** using the default icon name.
#[must_use]
pub fn render_desktop_entry(exec_command: &str) -> String {
    render_desktop_entry_with_icon(exec_command, DEFAULT_ICON_NAME)
}

/// Renders the XDG `.desktop` entry for **Tony The Cat** with an explicit icon name or path.
#[must_use]
pub fn render_desktop_entry_with_icon(exec_command: &str, icon: &str) -> String {
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Version=1.0\n\
Name=Tony The Cat\n\
GenericName=Developer Cockpit\n\
Comment=Wave-inspired developer workspace cockpit on Kitty\n\
Exec={exec_command}\n\
Icon={icon}\n\
Terminal=false\n\
Categories=Development;Utility;TerminalEmulator;\n\
StartupNotify=true\n\
StartupWMClass=tony-the-cat\n\
Keywords=terminal;kitty;workspace;cockpit;tony;\n"
    )
}

fn default_data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from(".local/share"))
}

/// Resolves the user's XDG applications directory (`$XDG_DATA_HOME/applications`).
#[must_use]
pub fn default_applications_dir() -> PathBuf {
    default_data_home().join("applications")
}

/// Resolves the user's XDG icons directory (`$XDG_DATA_HOME/icons`).
#[must_use]
pub fn default_icons_dir() -> PathBuf {
    default_data_home().join("icons")
}

/// Writes the bundled `tony-the-cat.png` icon into `icons_dir` and returns the written path.
pub fn install_desktop_icon(icons_dir: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(icons_dir)
        .with_context(|| format!("creating icons dir {}", icons_dir.display()))?;
    let target = icons_dir.join(ICON_FILENAME);
    fs::write(&target, BUNDLED_ICON_PNG)
        .with_context(|| format!("writing desktop icon {}", target.display()))?;
    Ok(target)
}

/// Writes `tony-the-cat.desktop` into `applications_dir` using the default icon name.
pub fn install_desktop_entry(applications_dir: &Path, exec_command: &str) -> anyhow::Result<PathBuf> {
    install_desktop_entry_with_icon(applications_dir, exec_command, DEFAULT_ICON_NAME)
}

/// Writes `tony-the-cat.desktop` into `applications_dir` with a specific icon name or path.
pub fn install_desktop_entry_with_icon(
    applications_dir: &Path,
    exec_command: &str,
    icon: &str,
) -> anyhow::Result<PathBuf> {
    let trimmed_exec = exec_command.trim();
    if trimmed_exec.is_empty() {
        anyhow::bail!("desktop Exec command cannot be empty");
    }
    let trimmed_icon = icon.trim();
    if trimmed_icon.is_empty() {
        anyhow::bail!("desktop Icon cannot be empty");
    }
    fs::create_dir_all(applications_dir)
        .with_context(|| format!("creating applications dir {}", applications_dir.display()))?;
    let target = applications_dir.join(DESKTOP_ENTRY_FILENAME);
    fs::write(
        &target,
        render_desktop_entry_with_icon(trimmed_exec, trimmed_icon),
    )
    .with_context(|| format!("writing desktop entry {}", target.display()))?;
    Ok(target)
}
