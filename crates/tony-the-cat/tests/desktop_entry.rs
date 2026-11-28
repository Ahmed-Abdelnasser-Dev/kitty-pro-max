use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use tony_the_cat::desktop::{
    ICON_FILENAME, install_desktop_entry, install_desktop_entry_with_icon, install_desktop_icon,
    render_desktop_entry, render_desktop_entry_with_icon,
};

#[test]
fn desktop_entry_renders_tony_the_cat_identity_and_installs_cleanly() {
    let temp = TempDir::new().expect("tempdir");
    let apps_dir = temp.path().join("applications");

    let installed_path = install_desktop_entry(&apps_dir, "/usr/local/bin/tony-the-cat")
        .expect("install desktop entry");

    assert_eq!(installed_path, apps_dir.join("tony-the-cat.desktop"));
    let content = fs::read_to_string(&installed_path).expect("read installed desktop file");
    assert!(content.contains("[Desktop Entry]"));
    assert!(content.contains("Type=Application"));
    assert!(content.contains("Name=Tony The Cat"));
    assert!(content.contains("Exec=/usr/local/bin/tony-the-cat"));
    assert!(content.contains("Icon=tony-the-cat"));
    assert!(content.contains("Terminal=false"));
    assert!(content.contains("StartupWMClass=tony-the-cat"));

    let repo_asset = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/tony-the-cat.desktop");
    let asset_content = fs::read_to_string(&repo_asset).expect("read repo desktop asset");
    assert_eq!(asset_content, render_desktop_entry("tony-the-cat"));
}

#[test]
fn desktop_icon_installs_png_and_binds_icon_field() {
    let temp = TempDir::new().expect("tempdir");
    let icons_dir = temp.path().join("icons");
    let apps_dir = temp.path().join("applications");

    let icon_path = install_desktop_icon(&icons_dir).expect("install desktop icon");
    assert_eq!(icon_path, icons_dir.join(ICON_FILENAME));
    let bytes = fs::read(&icon_path).expect("read installed icon");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let desktop_path = install_desktop_entry_with_icon(
        &apps_dir,
        "/home/user/.local/bin/tony-the-cat",
        &icon_path.display().to_string(),
    )
    .expect("install desktop entry with custom icon");
    let content = fs::read_to_string(&desktop_path).expect("read desktop file");
    assert_eq!(
        content,
        render_desktop_entry_with_icon(
            "/home/user/.local/bin/tony-the-cat",
            &icon_path.display().to_string()
        )
    );
    assert!(content.contains(&format!("Icon={}", icon_path.display())));
}
