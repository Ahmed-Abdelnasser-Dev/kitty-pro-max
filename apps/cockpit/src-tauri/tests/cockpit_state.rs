#[cfg(test)]
mod tests {
    use std::fs;
    use tempfile::tempdir;

    use tony_core::FakeToolResolver;
    use tony_daemon::persistence::WorkspaceConfigStore;
    use tony_the_cat_desktop::cockpit::{AgentKind, CockpitManager, PaneKind, list_directory};

    #[test]
    fn seeds_workspace_and_persists_roundtrip() {
        let dir = tempdir().unwrap();
        let cfg = dir.path().join("workspaces.toml");
        let store = WorkspaceConfigStore::new(&cfg);

        let mut mgr = CockpitManager::load(store.clone()).unwrap();
        assert_eq!(mgr.workspaces().len(), 1);
        let ws_id = mgr.active_workspace_id().unwrap().to_string();

        let (claude_pane, created) = mgr
            .open_or_focus_pane(&ws_id, PaneKind::Agent { agent: AgentKind::Claude }, false, None)
            .unwrap();
        assert!(created);
        assert_eq!(claude_pane.title, "Claude");

        // Second call focuses existing Claude pane instead of duplicating
        let (again, created_again) = mgr
            .open_or_focus_pane(&ws_id, PaneKind::Agent { agent: AgentKind::Claude }, false, None)
            .unwrap();
        assert!(!created_again);
        assert_eq!(again.id, claude_pane.id);

        // Reload from disk preserves workspace + panes
        let reloaded = CockpitManager::load(store).unwrap();
        assert_eq!(reloaded.workspaces()[0].panes.len(), 2);
    }

    #[test]
    fn resolves_agent_cli_directly_into_pty_config() {
        let dir = tempdir().unwrap();
        let cfg = dir.path().join("workspaces.toml");
        let mut mgr = CockpitManager::load(WorkspaceConfigStore::new(&cfg)).unwrap();
        let ws_id = mgr.active_workspace_id().unwrap().to_string();

        let (pane, _) = mgr
            .open_or_focus_pane(&ws_id, PaneKind::Agent { agent: AgentKind::Gemini }, false, None)
            .unwrap();

        let resolver = FakeToolResolver::new()
            .with_binary("agy", "/usr/local/bin/agy")
            .with_binary("zsh", "/usr/bin/zsh");

        let spawn = mgr.build_spawn_config(&pane.id, 100, 30, &resolver).unwrap();
        assert_eq!(spawn.program, "/usr/local/bin/agy");
        assert!(spawn.args.is_empty());
    }

    #[test]
    fn lists_directory_with_dirs_first_and_skips_target() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::create_dir(dir.path().join("target")).unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();

        let items = list_directory(dir.path()).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].is_dir && items[0].name == "src");
        assert!(!items[1].is_dir && items[1].name == "Cargo.toml");
    }

    #[test]
    fn allows_removing_last_workspace_and_persists_empty_state() {
        let dir = tempdir().unwrap();
        let cfg = dir.path().join("workspaces.toml");
        let store = WorkspaceConfigStore::new(&cfg);

        let mut mgr = CockpitManager::load(store.clone()).unwrap();
        let ws_id = mgr.active_workspace_id().unwrap().to_string();
        mgr.remove_workspace(&ws_id).unwrap();

        assert!(mgr.workspaces().is_empty());
        assert_eq!(mgr.active_workspace_id(), None);

        let reloaded = CockpitManager::load(store).unwrap();
        assert!(reloaded.workspaces().is_empty());
        assert_eq!(reloaded.active_workspace_id(), None);
    }

    #[test]
    fn swaps_panes_in_workspace_and_persists_order() {
        let dir = tempdir().unwrap();
        let cfg = dir.path().join("workspaces.toml");
        let store = WorkspaceConfigStore::new(&cfg);

        let mut mgr = CockpitManager::load(store.clone()).unwrap();
        let ws_id = mgr.active_workspace_id().unwrap().to_string();
        let first_id = mgr.workspaces()[0].panes[0].id.clone();

        let (second, _) = mgr
            .open_or_focus_pane(&ws_id, PaneKind::Files, false, None)
            .unwrap();
        let (third, _) = mgr
            .open_or_focus_pane(&ws_id, PaneKind::System, false, None)
            .unwrap();

        mgr.swap_panes(&ws_id, &first_id, &third.id).unwrap();
        let ids: Vec<String> = mgr.workspaces()[0].panes.iter().map(|p| p.id.clone()).collect();
        assert_eq!(ids, vec![third.id.clone(), second.id.clone(), first_id.clone()]);

        let reloaded = CockpitManager::load(store).unwrap();
        let reloaded_ids: Vec<String> = reloaded.workspaces()[0]
            .panes
            .iter()
            .map(|p| p.id.clone())
            .collect();
        assert_eq!(reloaded_ids, vec![third.id, second.id, first_id]);
    }
}
