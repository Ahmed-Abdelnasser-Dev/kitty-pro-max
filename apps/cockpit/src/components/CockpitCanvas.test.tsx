import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CockpitCanvas, type CockpitCanvasProps } from "./CockpitCanvas";
import type { DesktopPane, DesktopWorkspace } from "../types";

vi.mock("../types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listDirEntries: vi.fn().mockResolvedValue([]),
      readTextFile: vi.fn().mockResolvedValue("hello"),
    },
  };
});

function makePane(id: string, title: string, kind: DesktopPane["kind"]): DesktopPane {
  return {
    id,
    title,
    kind,
    cwd: "/tmp/ws",
    running: false,
    needs_attention: false,
  };
}

function makeWorkspace(panes: DesktopPane[]): DesktopWorkspace {
  return {
    id: "ws-1",
    name: "tony-the-cat",
    root_dir: "/tmp/ws",
    git_branch: "main",
    layout: "split70_30",
    focused_pane_id: panes[0]?.id ?? null,
    panes,
  };
}

function renderCanvas(overrides: Partial<CockpitCanvasProps> = {}) {
  const panes = [
    makePane("p1", "File Explorer", { type: "files" }),
    makePane("p2", "System & Containers", { type: "system" }),
  ];
  const props: CockpitCanvasProps = {
    workspace: makeWorkspace(panes),
    visiblePanes: panes,
    splitRatio: 70,
    onSplitRatioChange: vi.fn(),
    theme: "dark",
    telemetry: null,
    onTelemetryUpdate: vi.fn(),
    errorBanner: null,
    onDismissError: vi.fn(),
    onNewWorkspace: vi.fn(),
    onOpenDefaultTerminal: vi.fn(),
    onFocusPane: vi.fn(),
    onToggleFocus: vi.fn(),
    onClosePane: vi.fn(),
    onOpenFile: vi.fn(),
    onDirtyChange: vi.fn(),
    ...overrides,
  };
  return { ...render(<CockpitCanvas {...props} />), props };
}

describe("CockpitCanvas", () => {
  it("renders actionable empty states when workspace is null or has zero panes", async () => {
    const user = userEvent.setup();
    const onNewWorkspace = vi.fn();
    const onOpenDefaultTerminal = vi.fn();

    const { rerender, props } = renderCanvas({
      workspace: null,
      visiblePanes: [],
      onNewWorkspace,
      onOpenDefaultTerminal,
    });
    expect(screen.getByText("No workspaces open.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Create Workspace" }));
    expect(onNewWorkspace).toHaveBeenCalledTimes(1);

    rerender(
      <CockpitCanvas
        {...props}
        workspace={makeWorkspace([])}
        visiblePanes={[]}
        onOpenDefaultTerminal={onOpenDefaultTerminal}
      />
    );
    expect(screen.getByText("No panes open in tony-the-cat.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open Terminal" }));
    expect(onOpenDefaultTerminal).toHaveBeenCalledTimes(1);
  });

  it("renders accessible error alert with dismiss control", async () => {
    const user = userEvent.setup();
    const onDismissError = vi.fn();
    renderCanvas({ errorBanner: "Failed to save", onDismissError });

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Failed to save");
    await user.click(screen.getByRole("button", { name: "Dismiss error" }));
    expect(onDismissError).toHaveBeenCalledTimes(1);
  });

  it("renders pane region labels, accessible close buttons, and keyboard-resizable split divider", async () => {
    const user = userEvent.setup();
    const onSplitRatioChange = vi.fn();
    const onClosePane = vi.fn();
    renderCanvas({ splitRatio: 70, onSplitRatioChange, onClosePane });

    expect(screen.getByRole("region", { name: "File Explorer" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "System & Containers" })).toBeInTheDocument();

    const divider = screen.getByRole("separator", { name: "Resize panes" });
    expect(divider).toHaveAttribute("aria-valuenow", "70");
    divider.focus();
    await user.keyboard("{ArrowLeft}");
    expect(onSplitRatioChange).toHaveBeenCalledWith(65);
    await user.keyboard("{ArrowRight}");
    expect(onSplitRatioChange).toHaveBeenCalledWith(75);

    await user.click(screen.getByRole("button", { name: "Close File Explorer" }));
    expect(onClosePane).toHaveBeenCalledWith(expect.objectContaining({ id: "p1" }));
  });
});
