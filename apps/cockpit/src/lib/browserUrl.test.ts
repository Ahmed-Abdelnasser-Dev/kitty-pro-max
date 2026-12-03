import { describe, expect, it } from "vitest";
import { classifyUrlTrust, isLocalDevUrl, parseBrowserInput } from "./browserUrl";

describe("parseBrowserInput", () => {
  it("normalizes local hosts and host:port patterns to http://", () => {
    expect(parseBrowserInput("localhost:5173")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://localhost:5173",
      url: "http://localhost:5173",
    });
    expect(parseBrowserInput("app.localhost")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://app.localhost",
      url: "http://app.localhost",
    });

    expect(parseBrowserInput("127.0.0.1:3000")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://127.0.0.1:3000",
      url: "http://127.0.0.1:3000",
    });

    expect(parseBrowserInput("[::1]:8080")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://[::1]:8080",
      url: "http://[::1]:8080",
    });

    expect(parseBrowserInput("localhost")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://localhost",
      url: "http://localhost",
    });
  });

  it("normalizes domain-like inputs without scheme to https://", () => {
    expect(parseBrowserInput("github.com")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "https://github.com",
      url: "https://github.com",
    });

    expect(parseBrowserInput("docs.rs/tauri")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "https://docs.rs/tauri",
      url: "https://docs.rs/tauri",
    });
  });

  it("preserves explicit http:// and https:// URLs", () => {
    expect(parseBrowserInput("  https://tauri.app/v2/  ")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "https://tauri.app/v2/",
      url: "https://tauri.app/v2/",
    });

    expect(parseBrowserInput("http://localhost:5173/dashboard")).toEqual({
      ok: true,
      kind: "url",
      displayInput: "http://localhost:5173/dashboard",
      url: "http://localhost:5173/dashboard",
    });
  });

  it("turns multi-word queries and plain words without TLD/port into DuckDuckGo searches", () => {
    expect(parseBrowserInput("  tauri multiwebview bounds  ")).toEqual({
      ok: true,
      kind: "search",
      displayInput: "tauri multiwebview bounds",
      url: "https://duckduckgo.com/?q=tauri+multiwebview+bounds",
    });

    expect(parseBrowserInput("useEffect")).toEqual({
      ok: true,
      kind: "search",
      displayInput: "useEffect",
      url: "https://duckduckgo.com/?q=useEffect",
    });
  });

  it("rejects empty inputs and unsafe or non-http(s) schemes", () => {
    expect(parseBrowserInput("   ")).toEqual({
      ok: false,
      error: expect.any(String),
    });

    expect(parseBrowserInput("javascript:alert(1)")).toEqual({
      ok: false,
      error: expect.stringMatching(/http:\/\/ or https:\/\//i),
    });

    expect(parseBrowserInput("file:///etc/passwd")).toEqual({
      ok: false,
      error: expect.stringMatching(/http:\/\/ or https:\/\//i),
    });

    expect(parseBrowserInput("data:text/html,<script>alert(1)</script>")).toEqual({
      ok: false,
      error: expect.stringMatching(/http:\/\/ or https:\/\//i),
    });
  });
});

describe("isLocalDevUrl", () => {
  it("detects loopback URLs across localhost, *.localhost, 127.0.0.1, and [::1]", () => {
    expect(isLocalDevUrl("http://localhost:5173")).toBe(true);
    expect(isLocalDevUrl("http://app.localhost:5173")).toBe(true);
    expect(isLocalDevUrl("https://api.localhost/health")).toBe(true);
    expect(isLocalDevUrl("https://localhost:8443/app")).toBe(true);
    expect(isLocalDevUrl("http://127.0.0.1:3000")).toBe(true);
    expect(isLocalDevUrl("http://[::1]:8080")).toBe(true);
  });

  it("returns false for null, invalid, and non-loopback URLs", () => {
    expect(isLocalDevUrl(null)).toBe(false);
    expect(isLocalDevUrl("")).toBe(false);
    expect(isLocalDevUrl("http://notlocalhost:5173")).toBe(false);
    expect(isLocalDevUrl("http://.localhost:5173")).toBe(false);
    expect(isLocalDevUrl("https://github.com")).toBe(false);
    expect(isLocalDevUrl("http://example.com:8080")).toBe(false);
  });
});

describe("classifyUrlTrust", () => {
  it("classifies null/empty, local, https, and remote http URLs", () => {
    expect(classifyUrlTrust(null)).toBe("newtab");
    expect(classifyUrlTrust("")).toBe("newtab");
    expect(classifyUrlTrust("http://localhost:5173")).toBe("local");
    expect(classifyUrlTrust("https://127.0.0.1:3000")).toBe("local");
    expect(classifyUrlTrust("http://[::1]:8080")).toBe("local");
    expect(classifyUrlTrust("https://github.com")).toBe("https");
    expect(classifyUrlTrust("http://example.com")).toBe("http");
  });
});
