import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TopBar, type TopBarProps } from "./TopBar";
import type { DesktopWorkspace } from "../types";

function makeWorkspace(overrides: Partial<DesktopWorkspace> = {}): DesktopWorkspace {
  return {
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
        needs_attention: false,
      },
    ],
    ...overrides,
  };
}

function renderTopBar(overrides: Partial<TopBarProps> = {}) {
  const ws1 = makeWorkspace();
  const ws2 = makeWorkspace({
    id: "ws-2",
    name: "api-service",
    root_dir: "/home/dev/api-service",
    git_branch: "develop",
    panes: [],
  });
  const props: TopBarProps = {
    sidebarOpen: true,
    workspaces: [ws1, ws2],
    activeWorkspace: ws1,
    availableShells: [{ id: "zsh", name: "Zsh", program: "/bin/zsh", args: [], is_default: true }],
    theme: "dark",
    onToggleSidebar: vi.fn(),
    onSwitchWorkspace: vi.fn(),
    onNewWorkspace: vi.fn(),
    onOpenPalette: vi.fn(),
    onOpenPane: vi.fn(),
    onApplyLayoutPreset: vi.fn(),
    onEqualizeLayout: vi.fn(),
    onToggleFocus: vi.fn(),
    onCycleLayout: vi.fn(),
    onToggleTheme: vi.fn(),
    ...overrides,
  };
  return { ...render(<TopBar {...props} />), props };
}

describe("TopBar", () => {
  it("exposes accessible names, human layout copy, and keyboard shortcut metadata", () => {
    renderTopBar();

    expect(screen.getByRole("button", { name: "Toggle sidebar" })).toHaveAttribute(
      "aria-expanded",
      "true"
    );
    const wsBtn = screen.getByRole("button", { name: /Switch workspace: tony-the-cat/i });
    expect(wsBtn).toHaveAttribute("aria-haspopup", "menu");
    expect(wsBtn).toHaveAttribute("aria-expanded", "false");
    expect(wsBtn).toHaveAttribute("title", "tony-the-cat (/home/dev/tony-the-cat)");

    const paletteBtn = screen.getByRole("button", { name: /Open command palette/i });
    expect(paletteBtn).toHaveAttribute("aria-keyshortcuts", "Control+K");

    expect(screen.getByRole("button", { name: /Claude/i })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /Gemini/i })).toHaveAttribute("aria-pressed", "false");

    const layoutBtn = screen.getByRole("button", { name: "Layout: 70/30 Split" });
    expect(layoutBtn).toHaveAttribute("title", "Layout: 70/30 Split (Ctrl+Alt+F)");

    expect(screen.getByRole("button", { name: "Switch to light theme" })).toBeInTheDocument();
  });

  it("keeps menus mutually exclusive, closes on outside click, and restores focus on Escape", async () => {
    const user = userEvent.setup();
    renderTopBar();

    const wsBtn = screen.getByRole("button", { name: /Switch workspace/i });
    const newBtn = screen.getByRole("button", { name: "New Pane" });

    await user.click(wsBtn);
    expect(screen.getByRole("menu", { name: "Workspaces" })).toBeInTheDocument();

    // Opening New Pane closes Workspaces menu automatically
    await user.click(newBtn);
    expect(screen.queryByRole("menu", { name: "Workspaces" })).not.toBeInTheDocument();
    expect(screen.getByRole("menu", { name: "New Pane" })).toBeInTheDocument();

    // Escape closes New Pane menu and returns focus to New Pane trigger
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu", { name: "New Pane" })).not.toBeInTheDocument();
    expect(newBtn).toHaveFocus();

    // Outside click closes an open menu
    await user.click(wsBtn);
    expect(screen.getByRole("menu", { name: "Workspaces" })).toBeInTheDocument();
    await user.click(document.body);
    expect(screen.queryByRole("menu", { name: "Workspaces" })).not.toBeInTheDocument();
  });

  it("supports arrow-key menu navigation and quick New Workspace from switcher", async () => {
    const user = userEvent.setup();
    const { props } = renderTopBar();

    await user.click(screen.getByRole("button", { name: /Switch workspace/i }));
    const items = screen.getAllByRole("menuitem");
    expect(items[0]).toHaveAttribute("aria-current", "true");

    items[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(items[1]).toHaveFocus();

    await user.click(screen.getByRole("menuitem", { name: "New Workspace" }));
    expect(props.onNewWorkspace).toHaveBeenCalledTimes(1);
  });

  it("disables workspace-scoped controls when no workspace is active", () => {
    renderTopBar({ workspaces: [], activeWorkspace: null });

    expect(screen.getByRole("button", { name: /Switch workspace: No Workspace/i })).toBeInTheDocument();
    for (const label of ["Claude", "Gemini", "Codex", "New Pane", "Layout: 70/30 Split"]) {
      const btn = screen.getByRole("button", { name: new RegExp(label, "i") });
      expect(btn).toBeDisabled();
      expect(btn).toHaveAttribute("title", "Create a workspace first");
    }
  });

  it("supports Shift+Click on agent buttons to spawn a new terminal", async () => {
    const user = userEvent.setup();
    const { props } = renderTopBar();

    await user.click(screen.getByRole("button", { name: /Gemini/i }));
    expect(props.onOpenPane).toHaveBeenLastCalledWith({ type: "agent", agent: "gemini" }, false);

    await user.keyboard("{Shift>}");
    await user.click(screen.getByRole("button", { name: /Gemini/i }));
    await user.keyboard("{/Shift}");
    expect(props.onOpenPane).toHaveBeenLastCalledWith({ type: "agent", agent: "gemini" }, true);
  });

  it("opens LayoutPicker menu mutually exclusively and closes on Escape or outside click", async () => {
    const user = userEvent.setup();
    renderTopBar();

    const wsBtn = screen.getByRole("button", { name: /Switch workspace/i });
    const newBtn = screen.getByRole("button", { name: "New Pane" });
    const layoutBtn = screen.getByRole("button", { name: "Layout: 70/30 Split" });

    expect(layoutBtn).toHaveAttribute("aria-haspopup", "menu");
    expect(layoutBtn).toHaveAttribute("aria-expanded", "false");

    // Opening Layout menu closes Workspaces menu
    await user.click(wsBtn);
    expect(screen.getByRole("menu", { name: "Workspaces" })).toBeInTheDocument();
    await user.click(layoutBtn);
    expect(screen.queryByRole("menu", { name: "Workspaces" })).not.toBeInTheDocument();
    expect(screen.getByRole("menu", { name: "Layout presets" })).toBeInTheDocument();
    expect(layoutBtn).toHaveAttribute("aria-expanded", "true");

    // Opening New Pane closes Layout menu, and opening Layout menu closes New Pane
    await user.click(newBtn);
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();
    expect(screen.getByRole("menu", { name: "New Pane" })).toBeInTheDocument();
    await user.click(layoutBtn);
    expect(screen.queryByRole("menu", { name: "New Pane" })).not.toBeInTheDocument();
    expect(screen.getByRole("menu", { name: "Layout presets" })).toBeInTheDocument();

    // Escape closes Layout menu and returns focus to trigger
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();
    expect(layoutBtn).toHaveFocus();

    // Outside click closes Layout menu
    await user.click(layoutBtn);
    expect(screen.getByRole("menu", { name: "Layout presets" })).toBeInTheDocument();
    await user.click(document.body);
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();
  });

  it("exposes all layout presets and actions with >= 24px targets and dispatches callbacks", async () => {
    const user = userEvent.setup();
    const { props } = renderTopBar();

    const layoutBtn = screen.getByRole("button", { name: "Layout: 70/30 Split" });
    expect(layoutBtn.className).toMatch(/min-h-\[(2[89]|3\d)px\]/);
    expect(layoutBtn.className).toMatch(/min-w-\[(2[89]|3\d)px\]/);

    await user.click(layoutBtn);
    const menu = screen.getByRole("menu", { name: "Layout presets" });

    const expectedLabels = [
      "Auto Balance",
      "1+2 Split",
      "2+1 (Wide Bottom)",
      "2x2 Grid",
      "Columns",
      "Rows",
      "70/30 Split",
      "50/50 Split",
      "Equalize Sizes",
      "Focus",
    ];

    const items = screen.getAllByRole("menuitem");
    expect(items).toHaveLength(expectedLabels.length);
    for (const label of expectedLabels) {
      const item = screen.getByRole("menuitem", { name: label });
      expect(menu).toContainElement(item);
      expect(item.className).toMatch(/min-h-\[(2[89]|3\d)px\]/);
    }

    // Keyboard navigation inside Layout presets menu
    items[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(items[1]).toHaveFocus();
    await user.keyboard("{End}");
    expect(items[items.length - 1]).toHaveFocus();
    await user.keyboard("{Home}");
    expect(items[0]).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(items[items.length - 1]).toHaveFocus();

    // Clicking 2+1 (Wide Bottom) applies "two_plus_one"
    await user.click(screen.getByRole("menuitem", { name: "2+1 (Wide Bottom)" }));
    expect(props.onApplyLayoutPreset).toHaveBeenCalledWith("two_plus_one");
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();

    // Clicking Equalize Sizes invokes onEqualizeLayout
    await user.click(layoutBtn);
    await user.click(screen.getByRole("menuitem", { name: "Equalize Sizes" }));
    expect(props.onEqualizeLayout).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();

    // Clicking Focus invokes onToggleFocus
    await user.click(layoutBtn);
    await user.click(screen.getByRole("menuitem", { name: "Focus" }));
    expect(props.onToggleFocus).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu", { name: "Layout presets" })).not.toBeInTheDocument();
  });
});
