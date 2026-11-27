pub mod domain;
pub mod fake_kitty;
pub mod kitty_cli;
pub mod kitty_port;

pub use domain::{
    CockpitOsWindow, DockEdge, DockSize, ForegroundProcess, KittyError, LaunchDockRequest,
    LaunchPaneRequest, LaunchWorkspaceRequest, LayoutPreset, Pane, PaneRole, PaneSnapshot,
    SplitLocation, Workspace, WorkspaceSnapshot,
};
pub use fake_kitty::FakeKittyPort;
pub use kitty_cli::{CommandOutput, KittyCliPort, ProcessRunner, SystemProcessRunner};
pub use kitty_port::KittyPort;
