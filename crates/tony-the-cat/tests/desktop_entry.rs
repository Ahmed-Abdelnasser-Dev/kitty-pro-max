use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use tony_the_cat::desktop::{install_desktop_entry, render_desktop_entry};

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
    assert!(content.contains("Terminal=false"));
    assert!(content.contains("StartupWMClass=tony-the-cat"));

    let repo_asset = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/tony-the-cat.desktop");
    let asset_content = fs::read_to_string(&repo_asset).expect("read repo desktop asset");
    assert_eq!(asset_content, render_desktop_entry("tony-the-cat"));
}
