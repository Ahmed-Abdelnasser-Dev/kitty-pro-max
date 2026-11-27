use crate::domain::{
    CockpitOsWindow, KittyError, LaunchDockRequest, LaunchPaneRequest, LaunchWorkspaceRequest,
    LayoutPreset,
};

/// Capability boundary for all Kitty remote-control queries and mutations.
pub trait KittyPort: Send + Sync {
    /// Lists all OS windows, **Workspaces** (Kitty tabs), and **Panes** (Kitty windows).
    fn ls(&self) -> Result<Vec<CockpitOsWindow>, KittyError>;

    /// Launches a new **Workspace** tab and returns the created primary **Pane** window id.
    fn launch_workspace(&self, req: &LaunchWorkspaceRequest) -> Result<u64, KittyError>;

    /// Launches a new **Pane** window inside an existing **Workspace** tab and returns its window id.
    fn launch_pane(&self, req: &LaunchPaneRequest) -> Result<u64, KittyError>;

    /// Launches an `os-window-dock` chrome **Pane** and returns its window id.
    fn launch_dock(&self, req: &LaunchDockRequest) -> Result<u64, KittyError>;

    /// Focuses the **Workspace** tab with `tab_id`.
    fn focus_workspace(&self, tab_id: u64) -> Result<(), KittyError>;

    /// Focuses the **Pane** window with `window_id`.
    fn focus_pane(&self, window_id: u64) -> Result<(), KittyError>;

    /// Closes the **Pane** window with `window_id`.
    fn close_pane(&self, window_id: u64) -> Result<(), KittyError>;

    /// Closes the **Workspace** tab with `tab_id`.
    fn close_workspace(&self, tab_id: u64) -> Result<(), KittyError>;

    /// Renames the **Workspace** tab with `tab_id`.
    fn rename_workspace(&self, tab_id: u64, title: &str) -> Result<(), KittyError>;

    /// Renames the **Pane** window with `window_id`.
    fn rename_pane(&self, window_id: u64, title: &str) -> Result<(), KittyError>;

    /// Adjusts `splits` bias percentage (`10..=90`) on the immediate split pair of `window_id`.
    fn set_split_bias(&self, window_id: u64, bias_percent: u8) -> Result<(), KittyError>;

    /// Toggles `stack` magnification on the tab containing `window_id`.
    fn toggle_stack(&self, window_id: u64) -> Result<(), KittyError>;

    /// Applies a `LayoutPreset` (`70/30`, `50/50`, `Focus`) to a **Workspace** tab and its main **Pane**.
    fn set_layout_preset(
        &self,
        tab_id: u64,
        main_window_id: u64,
        preset: LayoutPreset,
    ) -> Result<(), KittyError>;

    /// Moves `window_id` to the primary ("main") slot of its **Workspace** layout.
    fn swap_main(&self, window_id: u64) -> Result<(), KittyError>;
}
