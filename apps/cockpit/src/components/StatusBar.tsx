import type { DesktopWorkspace, TelemetrySnapshot } from "../types";

export interface StatusBarProps {
  workspace: DesktopWorkspace | null;
  telemetry: TelemetrySnapshot | null;
  onOpenSystem: () => void;
}

export function StatusBar({ workspace, telemetry, onOpenSystem }: StatusBarProps) {
  const ramUsedGiB = telemetry
    ? (telemetry.ram_used_bytes / (1024 * 1024 * 1024)).toFixed(1)
    : "0.0";

  const dockerActive = telemetry?.docker.status === "running";
  const dockerLabel = !telemetry
    ? "Docker: --"
    : telemetry.docker.status === "off"
    ? "Docker: off"
    : `Docker: ${telemetry.docker.running_count} active`;

  const hasWorkspace = workspace !== null;
  const workspaceText = workspace
    ? `${workspace.name}${workspace.git_branch ? ` · ${workspace.git_branch}` : ""}`
    : "No Workspace";

  return (
    <footer
      aria-label="Status bar"
      className="flex h-[28px] min-w-0 shrink-0 items-center justify-between gap-3 px-3 text-[11.5px]"
      style={{
        background: "var(--color-bg-shell)",
        borderTop: "1px solid var(--color-border-subtle)",
      }}
    >
      <div
        className="min-w-0 flex-1 truncate"
        title={workspace ? `${workspace.name} (${workspace.root_dir})` : "No Workspace"}
        style={{ color: "var(--color-text-muted)" }}
      >
        {workspaceText}
      </div>

      <div className="flex shrink-0 items-center gap-2">
        <button
          type="button"
          disabled={!hasWorkspace}
          onClick={onOpenSystem}
          aria-label="System telemetry"
          title={hasWorkspace ? "Open System & Containers (Ctrl+Alt+R)" : "Create a workspace first"}
          className="flex min-h-[24px] items-center gap-1.5 whitespace-nowrap rounded-[5px] px-2 tabular-nums transition-colors hover:bg-[var(--color-bg-hover)] disabled:cursor-not-allowed disabled:opacity-45"
          style={{ color: "var(--color-text-secondary)" }}
        >
          <span>
            System: {telemetry ? `${telemetry.cpu_percent?.toFixed(0) ?? "--"}% · ${ramUsedGiB} GB` : "--"}
          </span>
          {telemetry?.gpu.status === "available" && (
            <span className="hidden sm:inline" style={{ color: "var(--color-text-muted)" }}>
              · GPU {telemetry.gpu.util_percent?.toFixed(0) ?? "--"}%
            </span>
          )}
        </button>

        <button
          type="button"
          disabled={!hasWorkspace}
          onClick={onOpenSystem}
          aria-label="Docker status"
          title={hasWorkspace ? "Open System & Containers (Ctrl+Alt+R)" : "Create a workspace first"}
          className="flex min-h-[24px] items-center gap-1.5 whitespace-nowrap rounded-[5px] px-2 tabular-nums transition-colors hover:bg-[var(--color-bg-hover)] disabled:cursor-not-allowed disabled:opacity-45"
          style={{ color: "var(--color-text-secondary)" }}
        >
          <span
            aria-hidden="true"
            className="h-1.5 w-1.5 shrink-0 rounded-full"
            style={{
              background: !telemetry
                ? "var(--color-text-muted)"
                : dockerActive
                ? "var(--color-status-ok)"
                : "var(--color-text-muted)",
            }}
          />
          <span>{dockerLabel}</span>
        </button>
      </div>
    </footer>
  );
}
