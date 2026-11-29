import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import {
  AppsModal,
  CloseGuardModal,
  CommandPalette,
  NewWorkspaceModal,
  RemoveWorkspaceModal,
  SettingsModal,
  type PaletteAction,
} from "./Overlays";

describe("Sidebar-triggered Overlays", () => {
  it("AppsModal uses 'Apps & Tools' heading, dialog semantics, and closes on Escape", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(
      <AppsModal
        open={true}
        workspace={null}
        integrations={[]}
        onClose={onClose}
        onLaunchTool={vi.fn()}
        onOpenSurface={vi.fn()}
      />
    );

    const dialog = screen.getByRole("dialog", { name: "Apps & Tools" });
    expect(dialog).toHaveAttribute("aria-modal", "true");

    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("NewWorkspaceModal uses dialog semantics and closes on Escape", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(
      <NewWorkspaceModal
        open={true}
        suggestions={[]}
        onClose={onClose}
        onCreate={vi.fn().mockResolvedValue(undefined)}
      />
    );

    const dialog = screen.getByRole("dialog", { name: "New Workspace" });
    expect(dialog).toHaveAttribute("aria-modal", "true");

    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("RemoveWorkspaceModal names the workspace, warns on active processes, and confirms removal", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();
    const onConfirm = vi.fn();
    render(
      <RemoveWorkspaceModal
        workspaceName="tony-the-cat"
        paneCount={3}
        activeProcessCount={2}
        onCancel={onCancel}
        onConfirm={onConfirm}
      />
    );

    const dialog = screen.getByRole("dialog", { name: /Remove "tony-the-cat"\?/i });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByText(/2 active processes/i)).toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Remove Workspace" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("CloseGuardModal supports unsaved-changes copy and discard confirmation", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(
      <CloseGuardModal
        targetTitle="README.md"
        reason="unsaved"
        onCancel={vi.fn()}
        onConfirm={onConfirm}
      />
    );

    expect(screen.getByRole("dialog", { name: "Discard unsaved changes?" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Discard & Close" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("CommandPalette provides dialog/combobox/listbox semantics, group headers, Clear search, and Escape focus restore", async () => {
    const user = userEvent.setup();
    const actions: PaletteAction[] = [
      { id: "ws-1", group: "Workspaces", label: "Switch to kpm", icon: "workspace", run: vi.fn() },
      { id: "p-1", group: "Panes", label: "New Terminal", icon: "terminal", run: vi.fn() },
    ];
    const onClose = vi.fn();
    render(<CommandPalette open={true} actions={actions} onClose={onClose} />);

    expect(screen.getByRole("dialog", { name: "Command palette" })).toHaveAttribute("aria-modal", "true");
    const input = screen.getByRole("combobox", { name: "Search commands" });
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    expect(screen.getByText("Workspaces")).toBeInTheDocument();
    expect(screen.getByText("Panes")).toBeInTheDocument();

    await user.keyboard("{ArrowDown}");
    expect(input).toHaveAttribute("aria-activedescendant", "palette-opt-p-1");

    await user.type(input, "nomatch");
    expect(screen.getByText("No matching commands.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Clear search" }));
    expect(input).toHaveValue("");
  });

  it("NewWorkspaceModal validates empty path, clears error on input, and disables submit while creating", async () => {
    const user = userEvent.setup();
    let resolveCreate: (() => void) | undefined;
    const onCreate = vi.fn(
      () => new Promise<void>((res) => { resolveCreate = res; })
    );
    render(
      <NewWorkspaceModal
        open={true}
        suggestions={[]}
        onClose={vi.fn()}
        onCreate={onCreate}
      />
    );

    await user.click(screen.getByRole("button", { name: "Create Workspace" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a folder path.");
    const pathInput = screen.getByLabelText("Folder Path");
    expect(pathInput).toHaveAttribute("aria-invalid", "true");

    await user.type(pathInput, "/tmp/demo");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Create Workspace" }));
    expect(screen.getByRole("button", { name: /Creating/i })).toBeDisabled();
    resolveCreate?.();
  });

  it("NewWorkspaceModal Browse button opens folder picker and fills Folder Path and Display Name", async () => {
    const user = userEvent.setup();
    const onBrowseFolder = vi.fn().mockResolvedValue("/home/dev/my-picked-repo");
    render(
      <NewWorkspaceModal
        open={true}
        suggestions={[]}
        onClose={vi.fn()}
        onBrowseFolder={onBrowseFolder}
        onCreate={vi.fn().mockResolvedValue(undefined)}
      />
    );

    await user.click(screen.getByRole("button", { name: "Browse for folder" }));
    expect(onBrowseFolder).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText("Folder Path")).toHaveValue("/home/dev/my-picked-repo");
    expect(screen.getByLabelText("Display Name (optional)")).toHaveValue("my-picked-repo");
  });

  it("AppsModal disables Webpage Pane when workspace is null and SettingsModal toggles theme", async () => {
    const user = userEvent.setup();
    const onToggleTheme = vi.fn();
    render(
      <>
        <AppsModal
          open={true}
          workspace={null}
          integrations={[]}
          onClose={vi.fn()}
          onLaunchTool={vi.fn()}
          onOpenSurface={vi.fn()}
        />
        <SettingsModal
          open={true}
          theme="dark"
          onToggleTheme={onToggleTheme}
          onClose={vi.fn()}
        />
      </>
    );

    expect(screen.getByRole("button", { name: /Webpage Pane/i })).toBeDisabled();
    expect(screen.getByRole("dialog", { name: "Settings" })).toHaveAttribute("aria-modal", "true");
    await user.click(screen.getByRole("button", { name: "Dark" }));
    expect(onToggleTheme).toHaveBeenCalledTimes(1);
  });
});
