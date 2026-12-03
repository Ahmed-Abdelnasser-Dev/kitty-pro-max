pub mod adapters;
pub mod domain;
pub mod fake_kitty;
pub mod ipc;
pub mod kitty_cli;
pub mod kitty_port;
pub mod process;
pub mod telemetry;
pub mod tools;

pub use adapters::{
    AdapterError, CompositeHostAdapters, ContainerAction, ContainerProvider, FakeHostAdapters,
    HostAdapters, TelemetryProvider,
};
pub use domain::{
    CockpitOsWindow, DockEdge, DockSize, ForegroundProcess, KittyError, LaunchDockRequest,
    LaunchPaneRequest, LaunchWorkspaceRequest, LayoutNode, LayoutPreset, Pane, PaneRole,
    PaneSnapshot, SplitAxis, SplitLocation, Workspace, WorkspaceSnapshot,
};
pub use fake_kitty::FakeKittyPort;
pub use ipc::{
    CockpitSnapshot, ConfirmTarget, DaemonCommand, DaemonResponse, FolderSuggestion, PaneState,
    PaneTarget, WorkspaceState,
};
pub use kitty_cli::{CommandOutput, KittyCliPort, ProcessRunner, SystemProcessRunner};
pub use kitty_port::KittyPort;
pub use telemetry::{
    ContainerState, ContainerSummary, DockerTelemetry, GpuTelemetry, HostMetrics, ProcessMetrics,
    TelemetrySnapshot,
};
pub use tools::{FakeToolResolver, SystemToolResolver, ToolResolver};
