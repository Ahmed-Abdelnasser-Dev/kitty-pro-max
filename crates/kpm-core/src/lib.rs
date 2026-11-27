pub mod adapters;
pub mod domain;
pub mod fake_kitty;
pub mod ipc;
pub mod kitty_cli;
pub mod kitty_port;
pub mod telemetry;

pub use adapters::{
    AdapterError, CompositeHostAdapters, ContainerAction, ContainerProvider, FakeHostAdapters,
    HostAdapters, TelemetryProvider,
};
pub use domain::{
    CockpitOsWindow, DockEdge, DockSize, ForegroundProcess, KittyError, LaunchDockRequest,
    LaunchPaneRequest, LaunchWorkspaceRequest, LayoutPreset, Pane, PaneRole, PaneSnapshot,
    SplitLocation, Workspace, WorkspaceSnapshot,
};
pub use fake_kitty::FakeKittyPort;
pub use ipc::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, PaneState,
    WorkspaceState,
};
pub use kitty_cli::{CommandOutput, KittyCliPort, ProcessRunner, SystemProcessRunner};
pub use kitty_port::KittyPort;
pub use telemetry::{
    ContainerSummary, DockerTelemetry, GpuTelemetry, HostMetrics, ProcessMetrics,
    TelemetrySnapshot,
};
