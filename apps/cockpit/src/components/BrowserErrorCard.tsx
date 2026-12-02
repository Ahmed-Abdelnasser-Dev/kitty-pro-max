import {
  AlertTriangle,
  Clock,
  ExternalLink,
  Globe,
  Pencil,
  RefreshCw,
  ServerCrash,
  ShieldAlert,
  WifiOff,
} from "lucide-react";
import { isLocalDevUrl } from "../lib/browserUrl";
import type { BrowserErrorCategory } from "../types";

export interface BrowserErrorInfo {
  url: string;
  category: BrowserErrorCategory;
  code: string;
  message: string;
}

export interface BrowserErrorCardProps {
  error: BrowserErrorInfo;
  autoRetry: boolean;
  retrying?: boolean;
  onToggleAutoRetry: () => void;
  onRetry: () => void;
  onFocusUrl: () => void;
  onOpenExternal: () => void;
}

function extractHost(rawUrl: string): string {
  try {
    return new URL(rawUrl).host || rawUrl;
  } catch {
    return rawUrl;
  }
}

function describeError(category: BrowserErrorCategory, url: string): {
  title: string;
  detail: string;
  icon: typeof ServerCrash;
  accentColor: string;
} {
  const host = extractHost(url);
  switch (category) {
    case "connection_refused":
      return {
        title: `Dev server isn't responding at ${host}`,
        detail: "Start your local server or check that the port is listening, then retry.",
        icon: ServerCrash,
        accentColor: "var(--color-status-warn)",
      };
    case "offline":
      return {
        title: "No internet connection",
        detail: "Check your network connection and try loading the page again.",
        icon: WifiOff,
        accentColor: "var(--color-status-danger)",
      };
    case "dns":
      return {
        title: `Couldn't find ${host}`,
        detail: "Verify the hostname spelling or check your DNS configuration.",
        icon: Globe,
        accentColor: "var(--color-status-danger)",
      };
    case "timeout":
      return {
        title: `Timed out connecting to ${host}`,
        detail: "The server took too long to respond. Try reloading or opening externally.",
        icon: Clock,
        accentColor: "var(--color-status-warn)",
      };
    case "tls":
      return {
        title: `Secure connection failed for ${host}`,
        detail: "The TLS certificate could not be verified for this origin.",
        icon: ShieldAlert,
        accentColor: "var(--color-status-danger)",
      };
    default:
      return {
        title: `Couldn't load ${host}`,
        detail: "An unexpected network error interrupted loading this page.",
        icon: AlertTriangle,
        accentColor: "var(--color-status-danger)",
      };
  }
}

/**
 * Tony-styled recovery screen rendered when a native webview fails to load,
 * replacing raw browser error pages with actionable controls.
 */
export function BrowserErrorCard({
  error,
  autoRetry,
  retrying = false,
  onToggleAutoRetry,
  onRetry,
  onFocusUrl,
  onOpenExternal,
}: BrowserErrorCardProps) {
  const descriptor = describeError(error.category, error.url);
  const Icon = descriptor.icon;
  const localDev = isLocalDevUrl(error.url);

  return (
    <div
      role="alert"
      className="pane-enter flex h-full w-full items-center justify-center overflow-y-auto p-6"
      style={{ background: "var(--color-bg-canvas)" }}
    >
      <div
        className="w-full max-w-[440px] rounded-[12px] p-5 shadow-sm"
        style={{
          background: "var(--color-bg-surface)",
          border: "1px solid var(--color-border-subtle)",
        }}
      >
        <div className="flex items-start gap-3">
          <div
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px]"
            style={{
              background: "var(--color-bg-shell)",
              border: "1px solid var(--color-border-subtle)",
              color: descriptor.accentColor,
            }}
          >
            <Icon size={18} aria-hidden="true" />
          </div>
          <div className="min-w-0 flex-1">
            <h3
              className="text-[14px] font-semibold leading-snug"
              style={{ color: "var(--color-text-primary)" }}
            >
              {descriptor.title}
            </h3>
            <p
              className="mt-1 text-[12px] leading-relaxed"
              style={{ color: "var(--color-text-secondary)" }}
            >
              {descriptor.detail}
            </p>
            {(error.code || error.message) && (
              <div
                className="font-mono-code mt-2.5 truncate rounded-[6px] px-2.5 py-1.5 text-[11px]"
                title={`${error.code}${error.message ? ` · ${error.message}` : ""}`}
                style={{
                  background: "var(--color-bg-canvas)",
                  border: "1px solid var(--color-border-subtle)",
                  color: "var(--color-text-muted)",
                }}
              >
                {error.code || "ERR_LOAD_FAILED"}
                {error.message ? ` · ${error.message}` : ""}
              </div>
            )}
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={onRetry}
            disabled={retrying}
            className="inline-flex min-h-[30px] items-center gap-1.5 rounded-[7px] px-3 py-1.5 text-[12px] font-medium transition-opacity hover:opacity-90 active:scale-[0.97] disabled:opacity-60"
            style={{
              background: "var(--color-bg-primary)",
              color: "var(--color-text-on-primary)",
            }}
          >
            <RefreshCw
              size={13}
              aria-hidden="true"
              className={retrying ? "animate-spin" : ""}
            />
            <span>Retry</span>
          </button>

          <button
            type="button"
            onClick={onFocusUrl}
            className="inline-flex min-h-[30px] items-center gap-1.5 rounded-[7px] px-2.5 py-1.5 text-[12px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97]"
            style={{
              background: "var(--color-bg-shell)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-primary)",
            }}
          >
            <Pencil size={12} aria-hidden="true" />
            <span>Edit URL</span>
          </button>

          <button
            type="button"
            onClick={onOpenExternal}
            className="inline-flex min-h-[30px] items-center gap-1.5 rounded-[7px] px-2.5 py-1.5 text-[12px] font-medium transition-colors hover:bg-[var(--color-bg-hover)] active:scale-[0.97]"
            style={{
              background: "var(--color-bg-shell)",
              border: "1px solid var(--color-border-subtle)",
              color: "var(--color-text-secondary)",
            }}
          >
            <ExternalLink size={12} aria-hidden="true" />
            <span>Open external</span>
          </button>
        </div>

        {localDev && (
          <div
            className="mt-3.5 flex items-center justify-between gap-3 pt-3"
            style={{ borderTop: "1px solid var(--color-border-subtle)" }}
          >
            <div className="min-w-0">
              <div
                className="text-[12px] font-medium"
                style={{ color: "var(--color-text-primary)" }}
              >
                Auto-retry every 2s
              </div>
              <div className="text-[11px]" style={{ color: "var(--color-text-muted)" }}>
                Polls local port until your dev server responds
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={autoRetry}
              aria-label="Auto-retry every 2s"
              onClick={onToggleAutoRetry}
              className="relative inline-flex h-[20px] w-[36px] shrink-0 items-center rounded-full transition-colors"
              style={{
                background: autoRetry ? "var(--color-accent)" : "var(--color-bg-hover)",
                border: "1px solid var(--color-border-strong)",
              }}
            >
              <span
                className="inline-block h-[14px] w-[14px] rounded-full transition-transform"
                style={{
                  background: "#ffffff",
                  transform: autoRetry ? "translateX(18px)" : "translateX(2px)",
                }}
              />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
