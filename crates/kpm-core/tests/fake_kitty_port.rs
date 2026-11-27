use std::path::PathBuf;

use kpm_core::{
    DockEdge, DockSize, FakeKittyPort, KittyPort, LaunchDockRequest, LaunchPaneRequest,
    LaunchWorkspaceRequest, LayoutPreset, SplitLocation,
};

#[test]
fn fake_kitty_port_manages_workspaces_panes_docks_and_layouts() {
    let kitty = FakeKittyPort::with_initial_workspace("default", "/tmp");

    let initial = kitty.ls().expect("ls succeeds");
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].workspaces.len(), 1);
    let initial_tab_id = initial[0].workspaces[0].id;

    let pane_id_1 = kitty
        .launch_workspace(&LaunchWorkspaceRequest {
            title: "api-server".into(),
            cwd: Some(PathBuf::from("/tmp/api-server")),
            pane_title: Some("Shell".into()),
            command: vec!["zsh".into()],
            env: vec![],
            keep_focus: false,
        })
        .expect("launch workspace");

    let snapshot = kitty.ls().expect("ls after launch");
    assert_eq!(snapshot[0].workspaces.len(), 2);
    let ws = snapshot[0]
        .workspaces
        .iter()
        .find(|w| w.title == "api-server")
        .expect("api-server workspace exists");
    assert!(ws.is_active);
    assert_eq!(ws.panes.len(), 1);
    assert_eq!(ws.panes[0].id, pane_id_1);

    let pane_id_2 = kitty
        .launch_pane(&LaunchPaneRequest {
            tab_id: ws.id,
            title: Some("Claude".into()),
            cwd: Some(PathBuf::from("/tmp/api-server")),
            location: SplitLocation::VSplit,
            bias_percent: Some(30),
            command: vec!["claude".into()],
            env: vec![],
            keep_focus: false,
        })
        .expect("launch pane");

    let dock_id = kitty
        .launch_dock(&LaunchDockRequest {
            edge: DockEdge::Left,
            size: DockSize::Cells(26),
            skip_focus: true,
            title: Some("rail".into()),
            cwd: None,
            command: vec!["kpm-ui".into()],
            env: vec![],
        })
        .expect("launch dock");
    assert!(dock_id > pane_id_2);

    kitty.rename_workspace(ws.id, "backend").expect("rename workspace");
    kitty.rename_pane(pane_id_2, "Claude #1").expect("rename pane");
    kitty.focus_pane(pane_id_1).expect("focus pane 1");
    kitty.swap_main(pane_id_2).expect("swap main");
    kitty
        .set_layout_preset(ws.id, pane_id_2, LayoutPreset::Split70_30)
        .expect("apply 70/30 layout");
    kitty.toggle_stack(pane_id_2).expect("toggle stack");

    let after = kitty.ls().expect("ls after layout ops");
    let updated_ws = after[0]
        .workspaces
        .iter()
        .find(|w| w.id == ws.id)
        .expect("renamed workspace present");
    assert_eq!(updated_ws.title, "backend");
    assert_eq!(updated_ws.layout, "stack");
    assert_eq!(updated_ws.panes[0].id, pane_id_2);
    assert_eq!(updated_ws.panes[0].title, "Claude #1");
    assert!(updated_ws.panes[0].is_focused);

    kitty.close_pane(pane_id_1).expect("close pane 1");
    kitty.focus_workspace(initial_tab_id).expect("focus initial workspace");
    kitty.close_workspace(ws.id).expect("close backend workspace");

    let final_state = kitty.ls().expect("ls final");
    assert_eq!(final_state[0].workspaces.len(), 1);
    assert_eq!(final_state[0].workspaces[0].id, initial_tab_id);
}
