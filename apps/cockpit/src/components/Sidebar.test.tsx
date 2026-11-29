import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Sidebar, type SidebarProps } from "./Sidebar";
import type { DesktopWorkspace } from "../types";

function makeWorkspaces(): DesktopWorkspace[] {
  return [
    {
      id: "ws-1",
      name: "tony-the-cat",
      root_dir: "/home/dev/tony-the-cat",
      git_branch: "main",
      layout: "split70_30",
      focused_pane_id: "pane-1",
      panes: [
        {
          id: "pane-1",
          title: "Main Shell",
          kind: { type: "terminal", shell_id: null },
          cwd: "/home/dev/tony-the-cat",
          running: true,
          needs_attention: false,
        },
        {
          id: "pane-2",
          title: "Claude",
          kind: { type: "agent", agent: "claude" },
          cwd: "/home/dev/tony-the-cat",
          running: true,
          needs_attention: true,
        },
      ],
    },
    {
      id: "ws-2",
      name: "very-long-workspace-repository-name-for-overflow-check",
      root_dir: "/home/dev/very-long-workspace-repository-name-for-overflow-check",
      git_branch: "feat/sidebar",
      layout: "split50_50",
      focused_pane_id: "pane-3",
      panes: [
        {
          id: "pane-3",
          title: "Main Shell",
          kind: { type: "terminal", shell_id: null },
          cwd: "/home/dev/other",
          running: false,
          needs_attention: false,
        },
      ],
    },
  ];
}

function renderSidebar(overrides: Partial<SidebarProps> = {}) {
  const props: SidebarProps = {
    open: true,
    loading: false,
    workspaces: makeWorkspaces(),
    activeWorkspaceId: "ws-1",
    pendingWorkspaceId: null,
    onNewWorkspace: vi.fn(),
    onSwitchWorkspace: vi.fn(),
    onRenameWorkspace: vi.fn().mockResolvedValue(undefined),
    onRequestRemoveWorkspace: vi.fn(),
    onFocusPane: vi.fn(),
    onClosePane: vi.fn(),
    onOpenApps: vi.fn(),
    onOpenSettings: vi.fn(),
    ...overrides,
  };
  return { ...render(<Sidebar {...props} />), props };
}

describe("Sidebar", () => {
  it("renders accessible workspace landmark, loading skeleton, and active ARIA states", () => {
    const { rerender, props } = renderSidebar({ loading: true, workspaces: [] });
    const aside = screen.getByRole("complementary", { name: "Workspace navigation" });
    expect(aside).toHaveAttribute("aria-busy", "true");

    rerender(<Sidebar {...props} loading={false} workspaces={makeWorkspaces()} />);
    expect(aside).toHaveAttribute("aria-busy", "false");
    expect(screen.getByRole("navigation", { name: "Workspaces" })).toBeInTheDocument();

    const activeWsBtn = screen.getByRole("button", { name: /^tony-the-cat/i });
    expect(activeWsBtn).toHaveAttribute("aria-current", "true");
    expect(activeWsBtn).toHaveAttribute("aria-expanded", "true");

    const longWsBtn = screen.getByRole("button", {
      name: /^very-long-workspace-repository-name-for-overflow-check/i,
    });
    expect(longWsBtn).toHaveAttribute(
      "title",
      "very-long-workspace-repository-name-for-overflow-check (/home/dev/very-long-workspace-repository-name-for-overflow-check)"
    );
  });

  it("exposes keyboard-reachable actions and pane running/attention indicators", async () => {
    const user = userEvent.setup();
    const { props } = renderSidebar();

    expect(screen.getByRole("button", { name: "New Workspace" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Rename tony-the-cat" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remove tony-the-cat" })).toBeEnabled();

    expect(screen.getByLabelText("Running")).toBeInTheDocument();
    expect(screen.getByLabelText("Needs attention")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Remove tony-the-cat" }));
    expect(props.onRequestRemoveWorkspace).toHaveBeenCalledWith(
      expect.objectContaining({ id: "ws-1" })
    );

    const claudeRow = screen.getByRole("button", { name: /^Claude/i }).closest("li");
    expect(claudeRow).not.toBeNull();
    await user.click(within(claudeRow!).getByRole("button", { name: "Close Claude" }));
    expect(props.onClosePane).toHaveBeenCalledWith(expect.objectContaining({ id: "pane-2" }));
  });

  it("allows removing the only remaining workspace and renders an actionable 0-workspace empty state", async () => {
    const user = userEvent.setup();
    const onRequestRemoveWorkspace = vi.fn();
    const onNewWorkspace = vi.fn();
    const { rerender, props } = renderSidebar({
      workspaces: [makeWorkspaces()[0]],
      onRequestRemoveWorkspace,
      onNewWorkspace,
    });

    const removeBtn = screen.getByRole("button", { name: "Remove tony-the-cat" });
    expect(removeBtn).toBeEnabled();
    await user.click(removeBtn);
    expect(onRequestRemoveWorkspace).toHaveBeenCalledWith(
      expect.objectContaining({ id: "ws-1" })
    );

    rerender(<Sidebar {...props} workspaces={[]} activeWorkspaceId={null} />);
    expect(screen.getByText("No workspaces open")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Create Workspace" }));
    expect(onNewWorkspace).toHaveBeenCalledTimes(1);
  });

  it("supports inline workspace rename via button or F2 with blank-name validation", async () => {
    const user = userEvent.setup();
    const onRenameWorkspace = vi.fn().mockResolvedValue(undefined);
    renderSidebar({ onRenameWorkspace });

    await user.click(screen.getByRole("button", { name: "Rename tony-the-cat" }));
    const input = screen.getByRole("textbox", { name: "Workspace name" });
    expect(input).toHaveValue("tony-the-cat");

    await user.clear(input);
    await user.type(input, "   {Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("Workspace name cannot be empty");
    expect(onRenameWorkspace).not.toHaveBeenCalled();

    await user.type(input, "cockpit-v2{Enter}");
    expect(onRenameWorkspace).toHaveBeenCalledWith("ws-1", "cockpit-v2");

    // F2 opens inline rename and Escape cancels without saving
    const wsBtn = screen.getByRole("button", { name: /^tony-the-cat/i });
    wsBtn.focus();
    await user.keyboard("{F2}");
    const f2Input = screen.getByRole("textbox", { name: "Workspace name" });
    await user.type(f2Input, "discarded{Escape}");
    expect(onRenameWorkspace).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("textbox", { name: "Workspace name" })).not.toBeInTheDocument();
  });

  it("filters workspaces when 5+ exist and supports clearing an empty search", async () => {
    const user = userEvent.setup();
    const many: DesktopWorkspace[] = Array.from({ length: 5 }, (_, i) => ({
      id: `ws-${i + 1}`,
      name: `project-${i + 1}`,
      root_dir: `/tmp/project-${i + 1}`,
      git_branch: "main",
      layout: "split70_30",
      focused_pane_id: `p-${i + 1}`,
      panes: [],
    }));
    renderSidebar({ workspaces: many });

    const filterInput = screen.getByRole("searchbox", { name: "Filter workspaces" });
    await user.type(filterInput, "zzz");
    expect(screen.getByText('No workspaces match "zzz"')).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Clear filter" }));
    expect(screen.getByRole("button", { name: /^project-1/i })).toBeInTheDocument();
  });
});
