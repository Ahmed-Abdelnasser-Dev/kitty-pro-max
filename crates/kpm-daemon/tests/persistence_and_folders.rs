use std::fs;
use std::path::PathBuf;

use kpm_core::{LayoutPreset, Pane, PaneRole, Workspace};
use kpm_daemon::folders::{derive_workspace_name, discover_folder_suggestions, expand_tilde};
use kpm_daemon::persistence::{
    WorkspaceConfigStore, default_workspaces_config_path,
};
use tempfile::TempDir;

#[test]
fn workspaces_toml_round_trips_workspaces_panes_and_active_id() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("kitty-pro-max").join("workspaces.toml");
    let store = WorkspaceConfigStore::new(&config_path);

    // Missing config returns empty config cleanly.
    let initial = store.load().expect("load missing config");
    assert!(initial.workspaces.is_empty());
    assert_eq!(initial.active_workspace_id, None);

    let workspaces = vec![
        Workspace {
            id: "ws-1".into(),
            name: "kitty-pro-max".into(),
            root_dir: PathBuf::from("/home/user/Programming/kitty-pro-max"),
            kitty_tab_id: Some(42),
            layout: LayoutPreset::Split70_30,
            panes: vec![
                Pane {
                    id: "pane-1".into(),
                    title: "Shell".into(),
                    role: PaneRole::Shell,
                    kitty_window_id: Some(100),
                    cwd: Some(PathBuf::from("/home/user/Programming/kitty-pro-max")),
                },
                Pane {
                    id: "pane-2".into(),
                    title: "Claude".into(),
                    role: PaneRole::Claude,
                    kitty_window_id: Some(101),
                    cwd: Some(PathBuf::from("/home/user/Programming/kitty-pro-max")),
                },
            ],
        },
        Workspace {
            id: "ws-2".into(),
            name: "Fake MC Studio".into(),
            root_dir: PathBuf::from("/home/user/Projects/Fake MC Studio"),
            kitty_tab_id: Some(43),
            layout: LayoutPreset::Focus,
            panes: vec![Pane {
                id: "pane-3".into(),
                title: "Shell".into(),
                role: PaneRole::Shell,
                kitty_window_id: Some(102),
                cwd: Some(PathBuf::from("/home/user/Projects/Fake MC Studio")),
            }],
        },
    ];

    store
        .save(&workspaces, Some("ws-2"))
        .expect("save workspaces.toml");
    assert!(config_path.exists());

    // Runtime Kitty tab/window IDs should not pollute persisted TOML.
    let raw_toml = fs::read_to_string(&config_path).expect("read raw toml");
    assert!(!raw_toml.contains("kitty_tab_id"));
    assert!(!raw_toml.contains("kitty_window_id"));

    let loaded = store.load().expect("reload workspaces.toml");
    assert_eq!(loaded.active_workspace_id.as_deref(), Some("ws-2"));
    assert_eq!(loaded.workspaces.len(), 2);
    assert_eq!(loaded.workspaces[0].name, "kitty-pro-max");
    assert_eq!(loaded.workspaces[0].layout, LayoutPreset::Split70_30);
    assert_eq!(loaded.workspaces[0].kitty_tab_id, None);
    assert_eq!(loaded.workspaces[0].panes.len(), 2);
    assert_eq!(loaded.workspaces[0].panes[1].role, PaneRole::Claude);
    assert_eq!(loaded.workspaces[0].panes[1].kitty_window_id, None);
    assert_eq!(loaded.workspaces[1].name, "Fake MC Studio");
    assert_eq!(loaded.workspaces[1].layout, LayoutPreset::Focus);
}

#[test]
fn discovers_folder_suggestions_from_seed_roots_and_derives_basenames() {
    let temp = TempDir::new().expect("tempdir");
    let prog = temp.path().join("Programming");
    let proj = temp.path().join("Projects");
    let missing = temp.path().join("DoesNotExist");

    fs::create_dir_all(prog.join("side projects")).expect("create side projects");
    fs::create_dir_all(prog.join("portfolio")).expect("create portfolio");
    fs::create_dir_all(prog.join(".hidden")).expect("create hidden dir");
    fs::write(prog.join("README.md"), "not a directory").expect("create regular file");
    fs::create_dir_all(proj.join("Fake MC Studio")).expect("create Fake MC Studio");

    let suggestions = discover_folder_suggestions(&[prog.clone(), proj.clone(), missing]);
    let names: Vec<&str> = suggestions.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Fake MC Studio", "portfolio", "side projects"]);
    assert_eq!(suggestions[0].source_root, "Projects");
    assert_eq!(suggestions[1].source_root, "Programming");
    assert_eq!(suggestions[2].path, prog.join("side projects"));

    assert_eq!(
        derive_workspace_name(&prog.join("side projects"), None),
        "side projects"
    );
    assert_eq!(
        derive_workspace_name(&prog.join("side projects/"), Some("   ")),
        "side projects"
    );
    assert_eq!(
        derive_workspace_name(&prog.join("portfolio"), Some("  Client Site  ")),
        "Client Site"
    );

    let home = temp.path().join("home");
    assert_eq!(
        expand_tilde(PathBuf::from("~/Programming/web").as_path(), Some(&home)),
        home.join("Programming/web")
    );
    assert_eq!(
        expand_tilde(PathBuf::from("/tmp/exact").as_path(), Some(&home)),
        PathBuf::from("/tmp/exact")
    );

    let xdg_default = default_workspaces_config_path(Some(&temp.path().join("xdg_cfg")));
    assert_eq!(
        xdg_default,
        temp.path()
            .join("xdg_cfg")
            .join("kitty-pro-max")
            .join("workspaces.toml")
    );
}
