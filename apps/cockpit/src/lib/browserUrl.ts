export type BrowserInputResult =
  | { ok: true; kind: "url" | "search"; displayInput: string; url: string }
  | { ok: false; error: string };

export type BrowserUrlTrust = "newtab" | "local" | "https" | "http";

const EXPLICIT_SCHEME_RE = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//;
const BLOCKED_OPAQUE_SCHEME_RE =
  /^(?:javascript|data|vbscript|file|about|blob|mailto|tel|sms|chrome|edge|view-source):/i;
const LOCAL_HOST_RE =
  /^(?:\[::1\]|(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?\.)*localhost|127\.\d{1,3}\.\d{1,3}\.\d{1,3}|0\.0\.0\.0)(?::\d+)?$/i;
const HOST_PORT_RE = /^(?:\[[^\]]+\]|[a-zA-Z0-9.-]+):\d+$/;
const IPV4_RE = /^\d{1,3}(?:\.\d{1,3}){3}$/;
const DOMAIN_RE =
  /^(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?\.)+(?:[a-zA-Z]{2,}|xn--[a-zA-Z0-9-]+)$/;

function tryParseUrl(candidate: string): URL | null {
  try {
    const parsed = new URL(candidate);
    if (!parsed.hostname) return null;
    return parsed;
  } catch {
    return null;
  }
}

function buildSearchResult(query: string): BrowserInputResult {
  const params = new URLSearchParams({ q: query });
  return {
    ok: true,
    kind: "search",
    displayInput: query,
    url: `https://duckduckgo.com/?${params.toString()}`,
  };
}

function isValidIpv4(host: string): boolean {
  if (!IPV4_RE.test(host)) return false;
  return host.split(".").every((octet) => Number(octet) <= 255);
}

/**
 * Normalizes address bar input into either a validated `http(s)` URL, a
 * DuckDuckGo search URL, or an inline validation error for unsafe schemes.
 */
export function parseBrowserInput(raw: string): BrowserInputResult {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { ok: false, error: "Enter a URL or search query." };
  }

  if (EXPLICIT_SCHEME_RE.test(trimmed)) {
    if (!/^https?:\/\//i.test(trimmed)) {
      return { ok: false, error: "Only http:// or https:// URLs are supported." };
    }
    const parsed = tryParseUrl(trimmed);
    if (!parsed) {
      return { ok: false, error: "Enter a valid http:// or https:// URL." };
    }
    const normalized = trimmed.replace(/^https?:/i, (s) => s.toLowerCase());
    return {
      ok: true,
      kind: "url",
      displayInput: normalized,
      url: normalized,
    };
  }

  if (BLOCKED_OPAQUE_SCHEME_RE.test(trimmed)) {
    return { ok: false, error: "Only http:// or https:// URLs are supported." };
  }

  if (/\s/.test(trimmed)) {
    return buildSearchResult(trimmed);
  }

  const hostPart = trimmed.split(/[/?#]/, 1)[0] ?? "";
  if (LOCAL_HOST_RE.test(hostPart) || HOST_PORT_RE.test(hostPart) || isValidIpv4(hostPart)) {
    const candidate = `http://${trimmed}`;
    if (tryParseUrl(candidate)) {
      return {
        ok: true,
        kind: "url",
        displayInput: candidate,
        url: candidate,
      };
    }
  }

  if (DOMAIN_RE.test(hostPart)) {
    const candidate = `https://${trimmed}`;
    if (tryParseUrl(candidate)) {
      return {
        ok: true,
        kind: "url",
        displayInput: candidate,
        url: candidate,
      };
    }
  }

  return buildSearchResult(trimmed);
}

/**
 * Returns `true` only for `http(s)` URLs pointing at loopback hosts
 * (`localhost`, `*.localhost`, `127.0.0.0/8`, or `[::1]`) supported by
 * `browser_probe_local`.
 */
export function isLocalDevUrl(url: string | null): boolean {
  if (!url) return false;
  const parsed = tryParseUrl(url.trim());
  if (!parsed) return false;
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return false;

  const host = parsed.hostname.toLowerCase().replace(/\.$/, "");
  if (host === "localhost" || (host.endsWith(".localhost") && host.length > ".localhost".length)) {
    return true;
  }
  if (host === "[::1]" || host === "::1") return true;
  return /^127\.\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(host);
}

/**
 * Returns `true` when `url` is a generated DuckDuckGo search URL.
 */
export function isSearchUrl(url: string | null): boolean {
  if (!url) return false;
  const parsed = tryParseUrl(url.trim());
  if (!parsed) return false;
  const host = parsed.hostname.toLowerCase();
  return (
    (host === "duckduckgo.com" || host === "www.duckduckgo.com") &&
    parsed.searchParams.has("q")
  );
}

/**
 * Classifies a tab URL for the address bar's trust/environment indicator.
 */
export function classifyUrlTrust(url: string | null): BrowserUrlTrust {
  if (!url || !url.trim()) return "newtab";
  if (isLocalDevUrl(url)) return "local";
  const parsed = tryParseUrl(url.trim());
  if (parsed?.protocol === "https:") return "https";
  return "http";
}
