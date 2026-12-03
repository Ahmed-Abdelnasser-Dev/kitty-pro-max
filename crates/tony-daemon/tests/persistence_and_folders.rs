use std::fs;
use std::path::PathBuf;

use tony_core::{LayoutNode, LayoutPreset, Pane, PaneRole, SplitAxis, Workspace};
use tony_daemon::folders::{derive_workspace_name, discover_folder_suggestions, expand_tilde};
use tony_daemon::persistence::{
    WorkspaceConfigStore, default_workspaces_config_path,
};
use tempfile::TempDir;

#[test]
fn workspaces_toml_round_trips_workspaces_panes_and_active_id() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("tony-the-cat").join("workspaces.toml");
    let store = WorkspaceConfigStore::new(&config_path);

    // Missing config returns empty config cleanly.
    let initial = store.load().expect("load missing config");
    assert!(initial.workspaces.is_empty());
    assert_eq!(initial.active_workspace_id, None);

    let workspaces = vec![
        Workspace {
            id: "ws-1".into(),
            name: "tony-the-cat".into(),
            root_dir: PathBuf::from("/home/user/Programming/tony-the-cat"),
            kitty_tab_id: Some(42),
            layout: LayoutPreset::Split70_30,
            layout_tree: None,
            panes: vec![
                Pane {
                    id: "pane-1".into(),
                    title: "Shell".into(),
                    role: PaneRole::Shell,
                    kitty_window_id: Some(100),
                    cwd: Some(PathBuf::from("/home/user/Programming/tony-the-cat")),
                },
                Pane {
                    id: "pane-2".into(),
                    title: "Claude".into(),
                    role: PaneRole::Claude,
                    kitty_window_id: Some(101),
                    cwd: Some(PathBuf::from("/home/user/Programming/tony-the-cat")),
                },
            ],
        },
        Workspace {
            id: "ws-2".into(),
            name: "Fake MC Studio".into(),
            root_dir: PathBuf::from("/home/user/Projects/Fake MC Studio"),
            kitty_tab_id: Some(43),
            layout: LayoutPreset::Focus,
            layout_tree: None,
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
    assert_eq!(loaded.workspaces[0].name, "tony-the-cat");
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
            .join("tony-the-cat")
            .join("workspaces.toml")
    );
}

#[test]
fn legacy_workspaces_toml_loads_none_and_nested_layout_tree_round_trips() {
    let temp = TempDir::new().expect("tempdir");
    let config_path = temp.path().join("workspaces.toml");
    let store = WorkspaceConfigStore::new(&config_path);

    let legacy_toml = r#"
active_workspace_id = "ws-1"

[[workspaces]]
id = "ws-1"
name = "legacy"
root_dir = "/tmp/legacy"
layout = "split70_30"

[[workspaces.panes]]
id = "pane-1"
title = "Shell"
role = "shell"
"#;
    fs::write(&config_path, legacy_toml).expect("write legacy toml");
    let loaded_legacy = store.load().expect("load legacy toml");
    assert_eq!(loaded_legacy.workspaces.len(), 1);
    assert_eq!(loaded_legacy.workspaces[0].layout_tree, None);

    let tree = LayoutNode::Split {
        axis: SplitAxis::Col,
        ratio_bp: 620,
        first: Box::new(LayoutNode::Leaf {
            pane_id: "pane-1".into(),
        }),
        second: Box::new(LayoutNode::Split {
            axis: SplitAxis::Row,
            ratio_bp: 340,
            first: Box::new(LayoutNode::Leaf {
                pane_id: "pane-2".into(),
            }),
            second: Box::new(LayoutNode::Leaf {
                pane_id: "pane-3".into(),
            }),
        }),
    };
    let workspaces = vec![Workspace {
        id: "ws-1".into(),
        name: "nested".into(),
        root_dir: PathBuf::from("/tmp/nested"),
        kitty_tab_id: None,
        layout: LayoutPreset::Split50_50,
        layout_tree: Some(tree.clone()),
        panes: vec![
            Pane {
                id: "pane-1".into(),
                title: "Shell".into(),
                role: PaneRole::Shell,
                kitty_window_id: None,
                cwd: None,
            },
            Pane {
                id: "pane-2".into(),
                title: "Files".into(),
                role: PaneRole::Custom("files".into()),
                kitty_window_id: None,
                cwd: None,
            },
            Pane {
                id: "pane-3".into(),
                title: "System".into(),
                role: PaneRole::Resources,
                kitty_window_id: None,
                cwd: None,
            },
        ],
    }];

    store
        .save(&workspaces, Some("ws-1"))
        .expect("save nested layout_tree");
    let reloaded = store.load().expect("reload nested layout_tree");
    assert_eq!(reloaded.workspaces[0].layout_tree, Some(tree));
}
