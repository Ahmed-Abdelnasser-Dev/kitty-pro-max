import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { StatusBar } from "./StatusBar";
import type { DesktopWorkspace, TelemetrySnapshot } from "../types";

const sampleWorkspace: DesktopWorkspace = {
  id: "ws-1",
  name: "tony-the-cat",
  root_dir: "/tmp/kpm",
  git_branch: "main",
  layout: "split70_30",
  focused_pane_id: "p1",
  panes: [],
};

const sampleTelemetry: TelemetrySnapshot = {
  cpu_percent: 34,
  ram_used_bytes: 8 * 1024 * 1024 * 1024,
  ram_total_bytes: 32 * 1024 * 1024 * 1024,
  gpu: {
    status: "available",
    name: "RTX",
    util_percent: 45,
    vram_used_mb: 2048,
    vram_total_mb: 8192,
  },
  net_rx_bytes_per_sec: 0,
  net_tx_bytes_per_sec: 0,
  docker: {
    status: "running",
    running_count: 2,
    total_count: 3,
    containers: [],
  },
  top_processes: [],
};

describe("StatusBar", () => {
  it("disables telemetry actions when no workspace is active", () => {
    render(<StatusBar workspace={null} telemetry={null} onOpenSystem={vi.fn()} />);

    expect(screen.getByRole("contentinfo", { name: "Status bar" })).toBeInTheDocument();
    expect(screen.getByText("No Workspace")).toBeInTheDocument();

    const sysBtn = screen.getByRole("button", { name: /System telemetry/i });
    const dockerBtn = screen.getByRole("button", { name: /Docker status/i });
    expect(sysBtn).toBeDisabled();
    expect(dockerBtn).toBeDisabled();
    expect(sysBtn).toHaveAttribute("title", "Create a workspace first");
  });

  it("renders CPU, RAM, GPU, and Docker metrics with tabular numbers and opens System pane", async () => {
    const user = userEvent.setup();
    const onOpenSystem = vi.fn();
    render(
      <StatusBar
        workspace={sampleWorkspace}
        telemetry={sampleTelemetry}
        onOpenSystem={onOpenSystem}
      />
    );

    expect(screen.getByText(/tony-the-cat/)).toBeInTheDocument();
    expect(screen.getByText(/main/)).toBeInTheDocument();
    expect(screen.getByText(/34% · 8\.0 GB/)).toBeInTheDocument();
    expect(screen.getByText(/GPU 45%/)).toBeInTheDocument();
    expect(screen.getByText("Docker: 2 active")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Docker status/i }));
    expect(onOpenSystem).toHaveBeenCalledTimes(1);
  });

  it("renders a placeholder when CPU usage has no sample yet (first Windows sample)", () => {
    render(
      <StatusBar
        workspace={sampleWorkspace}
        telemetry={{ ...sampleTelemetry, cpu_percent: null }}
        onOpenSystem={vi.fn()}
      />
    );

    expect(screen.getByText(/--% · 8\.0 GB/)).toBeInTheDocument();
  });
});
