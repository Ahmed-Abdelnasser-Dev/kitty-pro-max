import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WebpageView } from "./BrowserPane";
import {
  api,
  type BrowserFindResultPayload,
  type BrowserLoadErrorPayload,
  type BrowserNavPayload,
  type BrowserNewTabPayload,
  type BrowserStateSnapshot,
  type BrowserTabMetaPayload,
} from "../types";

vi.mock("../types", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../types")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      browserGetState: vi.fn(),
      browserSavePaneState: vi.fn().mockResolvedValue(undefined),
      browserRecordHistory: vi.fn().mockResolvedValue([]),
      browserUpdateHistoryMeta: vi.fn().mockResolvedValue([]),
      browserDeleteHistoryEntry: vi.fn().mockResolvedValue([]),
      browserClearWorkspaceHistory: vi.fn().mockResolvedValue(undefined),
      browserShow: vi.fn().mockResolvedValue(undefined),
      browserSetBounds: vi.fn().mockResolvedValue(undefined),
      browserHide: vi.fn().mockResolvedValue(undefined),
      browserHidePane: vi.fn().mockResolvedValue(undefined),
      browserNavigate: vi.fn().mockResolvedValue(undefined),
      browserReload: vi.fn().mockResolvedValue(undefined),
      browserStop: vi.fn().mockResolvedValue(undefined),
      browserGoBack: vi.fn().mockResolvedValue(undefined),
      browserGoForward: vi.fn().mockResolvedValue(undefined),
      browserSetZoom: vi.fn().mockResolvedValue(undefined),
      browserToggleDevtools: vi.fn().mockResolvedValue(true),
      browserFind: vi.fn().mockResolvedValue(undefined),
      browserClearFind: vi.fn().mockResolvedValue(undefined),
      browserProbeLocal: vi.fn().mockResolvedValue(false),
      browserCloseTab: vi.fn().mockResolvedValue(undefined),
      onBrowserNavigated: vi.fn().mockResolvedValue(() => {}),
      onBrowserTabMeta: vi.fn().mockResolvedValue(() => {}),
      onBrowserLoadError: vi.fn().mockResolvedValue(() => {}),
      onBrowserNewTabRequested: vi.fn().mockResolvedValue(() => {}),
      onBrowserFindResult: vi.fn().mockResolvedValue(() => {}),
      openExternalUrl: vi.fn().mockResolvedValue(undefined),
    },
  };
});

describe("BrowserPane", () => {
  const rect = {
    x: 40,
    y: 80,
    left: 40,
    top: 80,
    width: 600,
    height: 400,
    right: 640,
    bottom: 480,
  };

  let navHandler: ((p: BrowserNavPayload) => void) | undefined;
  let metaHandler: ((p: BrowserTabMetaPayload) => void) | undefined;
  let errHandler: ((p: BrowserLoadErrorPayload) => void) | undefined;
  let newTabHandler: ((p: BrowserNewTabPayload) => void) | undefined;
  let findHandler: ((p: BrowserFindResultPayload) => void) | undefined;

  const emptySnapshot: BrowserStateSnapshot = {
    panes: {},
    history_by_workspace: {},
  };

  beforeEach(() => {
    navHandler = undefined;
    metaHandler = undefined;
    errHandler = undefined;
    newTabHandler = undefined;
    findHandler = undefined;

    vi.mocked(api.browserGetState).mockResolvedValue(emptySnapshot);
    vi.mocked(api.onBrowserNavigated).mockImplementation(async (fn) => {
      navHandler = fn;
      return () => {};
    });
    vi.mocked(api.onBrowserTabMeta).mockImplementation(async (fn) => {
      metaHandler = fn;
      return () => {};
    });
    vi.mocked(api.onBrowserLoadError).mockImplementation(async (fn) => {
      errHandler = fn;
      return () => {};
    });
    vi.mocked(api.onBrowserNewTabRequested).mockImplementation(async (fn) => {
      newTabHandler = fn;
      return () => {};
    });
    vi.mocked(api.onBrowserFindResult).mockImplementation(async (fn) => {
      findHandler = fn;
      return () => {};
    });

    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      ...rect,
      toJSON: () => rect,
    } as DOMRect);
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.mocked(HTMLElement.prototype.getBoundingClientRect).mockRestore();
    vi.clearAllMocks();
    cleanup();
  });

  it("supports collapsible tabs, creating a new tab, switching tabs, and last-tab reset to Quick-Jump New Tab", async () => {
    const user = userEvent.setup();
    vi.mocked(api.browserGetState).mockResolvedValueOnce({
      panes: {},
      history_by_workspace: {
        "ws-1": [
          {
            id: "h-1",
            kind: "search",
            query_or_url: "react hooks",
            resolved_url: "https://duckduckgo.com/?q=react+hooks",
            title: "react hooks",
            favicon_url: null,
            last_visited_ms: 200,
            visit_count: 1,
          },
          {
            id: "h-2",
            kind: "url",
            query_or_url: "https://vitejs.dev",
            resolved_url: "https://vitejs.dev",
            title: "Vite",
            favicon_url: "https://vitejs.dev/logo.svg",
            last_visited_ms: 100,
            visit_count: 2,
          },
        ],
      },
    });

    const { container } = render(
      <WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />
    );

    await waitFor(() =>
      expect(api.browserShow).toHaveBeenCalledWith(
        "pane-1",
        expect.any(String),
        "http://localhost:5173",
        { x: 40, y: 80, width: 600, height: 400 }
      )
    );
    const firstTabId = vi.mocked(api.browserShow).mock.calls[0][1];

    const strip = container.querySelector(".browser-tab-strip");
    expect(strip).toHaveAttribute("data-open", "true");
    expect(screen.getAllByRole("tab")).toHaveLength(1);

    // Open second tab via "+"
    await user.click(screen.getByRole("button", { name: "New tab" }));
    expect(screen.getAllByRole("tab")).toHaveLength(2);
    expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "localhost:5173" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "localhost:3000" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "localhost:8080" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "localhost:1420" })).toBeInTheDocument();
    expect(screen.getByText("react hooks")).toBeInTheDocument();
    expect(screen.getByText("Vite")).toBeInTheDocument();
    await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-1", firstTabId));

    // Collapse tab strip
    await user.click(screen.getByRole("button", { name: "Collapse tabs" }));
    expect(strip).toHaveAttribute("data-open", "false");
    const showTabsBtn = screen.getByRole("button", { name: "Show tabs" });
    expect(showTabsBtn).toHaveTextContent("2 tabs");

    // Re-expand tab strip
    await user.click(showTabsBtn);
    expect(strip).toHaveAttribute("data-open", "true");

    // Switch back to first tab
    const tabs = screen.getAllByRole("tab");
    await user.click(tabs[0]);
    await waitFor(() =>
      expect(api.browserShow).toHaveBeenLastCalledWith(
        "pane-1",
        firstTabId,
        "http://localhost:5173",
        expect.any(Object)
      )
    );

    // Close second tab
    const closeButtons = screen.getAllByRole("button", { name: /^Close tab /i });
    expect(closeButtons).toHaveLength(2);
    await user.click(closeButtons[1]);
    expect(api.browserCloseTab).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("tab")).toHaveLength(1);

    // Close the last remaining tab -> resets to Quick-Jump New Tab and hides native webview
    vi.mocked(api.browserHide).mockClear();
    await user.click(screen.getByRole("button", { name: /^Close tab /i }));
    expect(api.browserCloseTab).toHaveBeenCalledWith("pane-1", firstTabId);
    await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-1", firstTabId));
    expect(screen.getAllByRole("tab")).toHaveLength(1);
    expect(screen.getByRole("tab")).toHaveTextContent("New Tab");
    expect(screen.getByText("Quick Jump")).toBeInTheDocument();
  });

  it("opens and activates a new tab when browser-new-tab-requested fires for this pane", async () => {
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(newTabHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const firstTabId = vi.mocked(api.browserShow).mock.calls[0][1];

    // Event for another pane is ignored
    act(() => {
      newTabHandler!({
        pane_id: "other-pane",
        source_tab_id: "tab-x",
        url: "https://ignored.example",
      });
    });
    expect(screen.getAllByRole("tab")).toHaveLength(1);

    act(() => {
      newTabHandler!({
        pane_id: "pane-1",
        source_tab_id: firstTabId,
        url: "https://tauri.app/docs",
      });
    });

    await waitFor(() => expect(screen.getAllByRole("tab")).toHaveLength(2));
    await waitFor(() =>
      expect(api.browserShow).toHaveBeenLastCalledWith(
        "pane-1",
        expect.not.stringMatching(new RegExp(`^${firstTabId}$`)),
        "https://tauri.app/docs",
        expect.any(Object)
      )
    );
    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue("https://tauri.app/docs");
  });

  it("morphs Reload/Stop and drives Back/Forward disabled states from navigation events", async () => {
    const user = userEvent.setup();
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(navHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    const backBtn = screen.getByRole("button", { name: "Back" });
    const forwardBtn = screen.getByRole("button", { name: "Forward" });
    expect(backBtn).toBeDisabled();
    expect(forwardBtn).toBeDisabled();

    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173/dashboard",
        loading: true,
        can_go_back: false,
        can_go_forward: false,
        progress: 0.45,
      });
    });

    const stopBtn = screen.getByRole("button", { name: "Stop loading" });
    await user.click(stopBtn);
    expect(api.browserStop).toHaveBeenCalledWith("pane-1", tabId);
    expect(backBtn).toBeDisabled();

    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173/dashboard",
        loading: false,
        can_go_back: true,
        can_go_forward: false,
        progress: 1,
      });
    });

    expect(screen.getByRole("button", { name: "Reload page" })).toBeInTheDocument();
    expect(backBtn).toBeEnabled();
    expect(forwardBtn).toBeDisabled();
    await user.click(backBtn);
    expect(api.browserGoBack).toHaveBeenCalledWith("pane-1", tabId);
  });

  it("copies active URL with feedback and clamps Zoom controls", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="https://example.com" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    await user.click(screen.getByRole("button", { name: "Copy URL" }));
    expect(writeText).toHaveBeenCalledWith("https://example.com");
    expect(screen.getByText("Copied")).toBeInTheDocument();

    const zoomIn = screen.getByRole("button", { name: "Zoom in" });
    const zoomOut = screen.getByRole("button", { name: "Zoom out" });
    const zoomReset = screen.getByRole("button", { name: "Reset zoom" });

    await user.click(zoomIn);
    expect(api.browserSetZoom).toHaveBeenLastCalledWith("pane-1", tabId, 1.1);
    expect(zoomReset).toHaveTextContent("110%");

    await user.click(zoomReset);
    expect(api.browserSetZoom).toHaveBeenLastCalledWith("pane-1", tabId, 1);
    expect(zoomReset).toHaveTextContent("100%");

    // Step down to min clamp (0.5)
    for (let i = 0; i < 7; i += 1) {
      await user.click(zoomOut);
    }
    expect(api.browserSetZoom).toHaveBeenLastCalledWith("pane-1", tabId, 0.5);
    expect(zoomReset).toHaveTextContent("50%");
  });

  it("opens Find-in-Page strip, displays match count, and closes on Escape", async () => {
    const user = userEvent.setup();
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="https://example.com" />);
    await waitFor(() => expect(findHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    await user.click(screen.getByRole("button", { name: "Toggle find in page" }));
    const findInput = screen.getByRole("textbox", { name: "Find in page" });
    await user.type(findInput, "hello");
    expect(api.browserFind).toHaveBeenLastCalledWith("pane-1", tabId, "hello", true, false);

    act(() => {
      findHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        active_match: 2,
        total_matches: 5,
      });
    });
    expect(screen.getByText("2 / 5")).toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(api.browserClearFind).toHaveBeenCalledWith("pane-1", tabId);
    expect(screen.queryByRole("textbox", { name: "Find in page" })).not.toBeInTheDocument();
  });

  it("hides webview on load error, shows BrowserErrorCard, and polls localhost auto-retry", async () => {
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(errHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    vi.mocked(api.browserHide).mockClear();
    act(() => {
      errHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173",
        category: "connection_refused",
        code: "ERR_CONNECTION_REFUSED",
        message: "Connection refused",
      });
    });

    await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-1", tabId));
    expect(screen.getByText(/Dev server isn't responding at localhost:5173/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();

    vi.useFakeTimers({ shouldAdvanceTime: true });
    const autoRetryBtn = screen.getByRole("switch", { name: /Auto-retry/i });
    fireEvent.click(autoRetryBtn);
    expect(autoRetryBtn).toHaveAttribute("aria-checked", "true");

    await act(async () => {
      await vi.advanceTimersByTimeAsync(2100);
    });
    expect(api.browserProbeLocal).toHaveBeenCalledWith("http://localhost:5173");

    // When server comes back online, auto-retry clears error and navigates to error.url
    vi.mocked(api.browserProbeLocal).mockResolvedValueOnce(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2100);
    });
    await waitFor(() =>
      expect(screen.queryByText(/Dev server isn't responding/i)).not.toBeInTheDocument()
    );
    expect(api.browserNavigate).toHaveBeenCalledWith("pane-1", tabId, "http://localhost:5173");
    expect(api.browserReload).not.toHaveBeenCalled();
  });

  it("ignores empty payload.url in browser-navigated and preserves existing tab URL and input value", async () => {
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="https://example.com/start" />);
    await waitFor(() => expect(navHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "",
        loading: true,
        can_go_back: false,
        can_go_forward: false,
        progress: 0.2,
      });
    });

    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue(
      "https://example.com/start"
    );
    expect(screen.getByRole("tab")).toHaveTextContent("example.com");
    expect(screen.getByRole("button", { name: "Stop loading" })).toBeInTheDocument();
  });

  it("invokes api.browserNavigate with error.url (not browserReload) when clicking Retry on BrowserErrorCard", async () => {
    const user = userEvent.setup();
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(errHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    act(() => {
      errHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173/app",
        category: "connection_refused",
        code: "ERR_CONNECTION_REFUSED",
        message: "Connection refused",
      });
    });

    const retryBtn = await screen.findByRole("button", { name: "Retry" });
    await user.click(retryBtn);

    expect(api.browserNavigate).toHaveBeenCalledWith(
      "pane-1",
      tabId,
      "http://localhost:5173/app"
    );
    expect(api.browserReload).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Retry" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue(
      "http://localhost:5173/app"
    );
    await waitFor(() =>
      expect(api.browserShow).toHaveBeenLastCalledWith(
        "pane-1",
        tabId,
        "http://localhost:5173/app",
        expect.any(Object)
      )
    );
  });

  it("queues closeTab browserCloseTab behind an in-flight browserShow promise", async () => {
    const user = userEvent.setup();
    let resolveShow!: () => void;
    vi.mocked(api.browserShow).mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          resolveShow = resolve;
        })
    );

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    // Close the tab while browserShow is still pending
    await user.click(screen.getByRole("button", { name: /^Close tab /i }));

    expect(api.browserCloseTab).not.toHaveBeenCalled();
    expect(api.browserHide).not.toHaveBeenCalled();

    await act(async () => {
      resolveShow();
    });

    await waitFor(() => expect(api.browserCloseTab).toHaveBeenCalledWith("pane-1", tabId));
    expect(api.browserHide).toHaveBeenCalledWith("pane-1", tabId);
  });

  it("defers browserShow until hydration completes so persisted savedPane does not spawn phantom tab-1", async () => {
    let resolveState!: (snapshot: BrowserStateSnapshot) => void;
    vi.mocked(api.browserGetState).mockReturnValueOnce(
      new Promise<BrowserStateSnapshot>((resolve) => {
        resolveState = resolve;
      })
    );

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);

    // Before hydration settles, browserShow must not spawn phantom "tab-1"
    expect(api.browserShow).not.toHaveBeenCalled();

    await act(async () => {
      resolveState({
        panes: {
          "pane-1": {
            tabs_visible: true,
            active_tab_id: "tab-persisted",
            tabs: [
              {
                id: "tab-persisted",
                url: "https://tauri.app",
                title: "Tauri",
                favicon_url: null,
              },
            ],
          },
        },
        history_by_workspace: {},
      });
    });

    await waitFor(() =>
      expect(api.browserShow).toHaveBeenCalledWith(
        "pane-1",
        "tab-persisted",
        "https://tauri.app",
        { x: 40, y: 80, width: 600, height: 400 }
      )
    );
    expect(api.browserShow).not.toHaveBeenCalledWith(
      "pane-1",
      "tab-1",
      expect.anything(),
      expect.anything()
    );
    expect(api.browserHide).not.toHaveBeenCalledWith("pane-1", "tab-1");
    expect(screen.getByRole("tab")).toHaveTextContent("Tauri");
    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue("https://tauri.app");
  });

  it("guards active tab state against stale events for background tabs", async () => {
    const onTabMetaChange = vi.fn();
    render(
      <WebpageView
        workspaceId="ws-1"
        paneId="pane-1"
        initialUrl="http://localhost:5173"
        onTabMetaChange={onTabMetaChange}
      />
    );
    await waitFor(() => expect(newTabHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tab1Id = vi.mocked(api.browserShow).mock.calls[0][1];

    // Create tab 2 via new-tab event (switches active to tab 2)
    act(() => {
      newTabHandler!({
        pane_id: "pane-1",
        source_tab_id: tab1Id,
        url: "https://example.com",
      });
    });
    await waitFor(() => expect(screen.getAllByRole("tab")).toHaveLength(2));
    const tabs = screen.getAllByRole("tab");
    const tab2Id = vi.mocked(api.browserShow).mock.calls.at(-1)![1];

    // Switch back to tab 1 so tab 2 is now in background
    fireEvent.click(tabs[0]);
    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue("http://localhost:5173");

    // Stale events arrive for background tab 2
    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tab2Id,
        url: "https://example.com/redirected",
        loading: false,
        can_go_back: true,
        can_go_forward: false,
        progress: 1,
      });
      metaHandler!({
        pane_id: "pane-1",
        tab_id: tab2Id,
        title: "Background Title",
        favicon_url: "https://example.com/favicon.ico",
      });
      errHandler!({
        pane_id: "pane-1",
        tab_id: tab2Id,
        url: "https://example.com/redirected",
        category: "offline",
        code: "ERR_INTERNET_DISCONNECTED",
        message: "Offline",
      });
      findHandler!({
        pane_id: "pane-1",
        tab_id: tab2Id,
        active_match: 1,
        total_matches: 9,
      });
    });

    // Background tab pill updated, but active tab URL, meta, and error surface are untouched
    expect(screen.getAllByRole("tab")[1]).toHaveTextContent("Background Title");
    expect(screen.getByRole("textbox", { name: "Page URL" })).toHaveValue("http://localhost:5173");
    expect(screen.queryByText(/No internet connection/i)).not.toBeInTheDocument();
    expect(onTabMetaChange).not.toHaveBeenCalledWith(
      expect.objectContaining({ title: "Background Title" })
    );
  });

  it("opens workspace-scoped history menu on address bar focus/typing with favicons and fallback icons", async () => {
    const user = userEvent.setup();
    vi.mocked(api.browserGetState).mockResolvedValueOnce({
      panes: {},
      history_by_workspace: {
        "ws-1": [
          {
            id: "h-search",
            kind: "search",
            query_or_url: "tauri webview bounds",
            resolved_url: "https://duckduckgo.com/?q=tauri+webview+bounds",
            title: "tauri webview bounds",
            favicon_url: null,
            last_visited_ms: 300,
            visit_count: 1,
          },
          {
            id: "h-url",
            kind: "url",
            query_or_url: "https://vitejs.dev",
            resolved_url: "https://vitejs.dev",
            title: "Vite Docs",
            favicon_url: "https://vitejs.dev/logo.svg",
            last_visited_ms: 200,
            visit_count: 2,
          },
        ],
        "ws-2": [
          {
            id: "h-other-ws",
            kind: "url",
            query_or_url: "https://secret-other-workspace.example",
            resolved_url: "https://secret-other-workspace.example",
            title: "Other Workspace Secret",
            favicon_url: null,
            last_visited_ms: 400,
            visit_count: 1,
          },
        ],
      },
    });

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));

    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.click(urlInput);

    const menu = await screen.findByRole("menu", { name: /history/i });
    expect(menu).toBeInTheDocument();

    // Only ws-1 entries are shown; ws-2 entries must never appear
    expect(menu).toHaveTextContent("tauri webview bounds");
    expect(menu).toHaveTextContent("Vite Docs");
    expect(menu).not.toHaveTextContent("Other Workspace Secret");

    // Favicon <img> renders for Vite Docs and falls back cleanly on error
    const faviconImg = menu.querySelector('img[src="https://vitejs.dev/logo.svg"]');
    expect(faviconImg).not.toBeNull();
    fireEvent.error(faviconImg!);
    expect(menu.querySelector('img[src="https://vitejs.dev/logo.svg"]')).toBeNull();

    // Typing filters the active workspace's entries
    await user.clear(urlInput);
    await user.type(urlInput, "tauri");
    expect(menu).toHaveTextContent("tauri webview bounds");
    expect(menu).not.toHaveTextContent("Vite Docs");

    // Escape closes the menu
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu", { name: /history/i })).not.toBeInTheDocument();
  });

  it("hides native webview while history menu is open, supports ArrowDown+Enter, delete entry, and Clear history", async () => {
    const user = userEvent.setup();
    const initialHistory = [
      {
        id: "h-1",
        kind: "search" as const,
        query_or_url: "react hooks",
        resolved_url: "https://duckduckgo.com/?q=react+hooks",
        title: "react hooks",
        favicon_url: null,
        last_visited_ms: 300,
        visit_count: 1,
      },
      {
        id: "h-2",
        kind: "url" as const,
        query_or_url: "https://tauri.app",
        resolved_url: "https://tauri.app",
        title: "Tauri",
        favicon_url: "https://tauri.app/favicon.ico",
        last_visited_ms: 200,
        visit_count: 3,
      },
    ];
    vi.mocked(api.browserGetState).mockResolvedValueOnce({
      panes: {},
      history_by_workspace: { "ws-1": initialHistory },
    });
    vi.mocked(api.browserDeleteHistoryEntry).mockResolvedValueOnce([initialHistory[1]]);
    vi.mocked(api.browserRecordHistory).mockResolvedValueOnce([initialHistory[1]]);

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    vi.mocked(api.browserHide).mockClear();
    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.click(urlInput);

    expect(await screen.findByRole("menu", { name: /history/i })).toBeInTheDocument();
    await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-1", tabId));

    // Delete first entry via × button
    await user.click(screen.getByRole("button", { name: /Delete history entry react hooks/i }));
    expect(api.browserDeleteHistoryEntry).toHaveBeenCalledWith("ws-1", "h-1");
    await waitFor(() =>
      expect(screen.getByRole("menu", { name: /history/i })).not.toHaveTextContent("react hooks")
    );
    expect(screen.getByRole("menu", { name: /history/i })).toHaveTextContent("Tauri");

    // ArrowDown highlights remaining entry and Enter navigates + closes menu
    urlInput.focus();
    await user.keyboard("{ArrowDown}{Enter}");
    expect(screen.queryByRole("menu", { name: /history/i })).not.toBeInTheDocument();
    expect(api.browserNavigate).toHaveBeenCalledWith("pane-1", tabId, "https://tauri.app");

    // Re-open via history chevron button and clear workspace history
    await user.click(screen.getByRole("button", { name: /Workspace history/i }));
    expect(await screen.findByRole("menu", { name: /history/i })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Clear history" }));
    expect(api.browserClearWorkspaceHistory).toHaveBeenCalledWith("ws-1");
    await waitFor(() =>
      expect(screen.getByRole("menu", { name: /history/i })).not.toHaveTextContent("Tauri")
    );
  });

  it("keeps BrowserErrorCard visible and does not re-show webview when trailing browser-navigated (loading: false) arrives after load error", async () => {
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(errHandler).toBeDefined());
    await waitFor(() => expect(navHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    vi.mocked(api.browserShow).mockClear();
    vi.mocked(api.browserHide).mockClear();

    act(() => {
      errHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173",
        category: "connection_refused",
        code: "ERR_CONNECTION_REFUSED",
        message: "Connection refused",
      });
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "http://localhost:5173/",
        loading: false,
        can_go_back: false,
        can_go_forward: false,
        progress: 1,
      });
    });

    await waitFor(() => expect(api.browserHide).toHaveBeenCalledWith("pane-1", tabId));
    expect(screen.getByText(/Dev server isn't responding at localhost:5173/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(api.browserShow).not.toHaveBeenCalled();
    expect(api.browserRecordHistory).not.toHaveBeenCalled();
  });

  it("updates history metadata on browser-tab-meta, records in-page link visits, and preserves stored title on history selection", async () => {
    const user = userEvent.setup();
    vi.mocked(api.browserGetState).mockResolvedValueOnce({
      panes: {},
      history_by_workspace: {
        "ws-1": [
          {
            id: "h-vite",
            kind: "url",
            query_or_url: "https://vitejs.dev",
            resolved_url: "https://vitejs.dev/",
            title: "vitejs.dev",
            favicon_url: null,
            last_visited_ms: 200,
            visit_count: 1,
          },
        ],
      },
    });

    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="https://vitejs.dev/" />);
    await waitFor(() => expect(navHandler).toBeDefined());
    await waitFor(() => expect(metaHandler).toBeDefined());
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));
    const tabId = vi.mocked(api.browserShow).mock.calls[0][1];

    // Live title & favicon arrive -> updates browser history meta and menu display
    act(() => {
      metaHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        title: "Vite Docs",
        favicon_url: "https://vitejs.dev/logo.svg",
      });
    });

    expect(api.browserUpdateHistoryMeta).toHaveBeenCalledWith(
      "ws-1",
      "https://vitejs.dev/",
      "Vite Docs",
      "https://vitejs.dev/logo.svg"
    );

    // In-page link navigation commits a new URL -> records URL visit
    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "https://vitejs.dev/guide/",
        loading: true,
        can_go_back: true,
        can_go_forward: false,
        progress: 0.25,
      });
    });
    act(() => {
      metaHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        title: "Getting Started | Vite",
        favicon_url: "https://vitejs.dev/logo.svg",
      });
    });
    act(() => {
      navHandler!({
        pane_id: "pane-1",
        tab_id: tabId,
        url: "https://vitejs.dev/guide/",
        loading: false,
        can_go_back: true,
        can_go_forward: false,
        progress: 1,
      });
    });

    expect(api.browserRecordHistory).toHaveBeenCalledWith(
      "ws-1",
      "url",
      "https://vitejs.dev/guide/",
      "https://vitejs.dev/guide/",
      "Getting Started | Vite",
      "https://vitejs.dev/logo.svg"
    );

    // Open history menu: "Vite Docs" and its favicon are visible; clicking it does not clobber "Vite Docs"
    vi.mocked(api.browserRecordHistory).mockClear();
    await user.click(screen.getByRole("button", { name: /Workspace history/i }));
    const menu = await screen.findByRole("menu", { name: /history/i });
    expect(menu).toHaveTextContent("Vite Docs");
    expect(menu.querySelector('img[src="https://vitejs.dev/logo.svg"]')).not.toBeNull();

    await user.click(screen.getByRole("menuitem", { name: /Vite Docs/i }));
    expect(api.browserRecordHistory).toHaveBeenCalledWith(
      "ws-1",
      "url",
      "https://vitejs.dev",
      "https://vitejs.dev/",
      "Vite Docs",
      "https://vitejs.dev/logo.svg"
    );
    expect(screen.getByRole("tab")).toHaveTextContent("Vite Docs");
  });

  it("closes BrowserHistoryMenu when Tabbing past all controls inside addressBoxRef", async () => {
    const user = userEvent.setup();
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));

    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.click(urlInput);
    expect(await screen.findByRole("menu", { name: /history/i })).toBeInTheDocument();

    // First Tab moves to "Workspace history" button inside addressBoxRef -> stays open
    await user.tab();
    expect(screen.getByRole("button", { name: /Workspace history/i })).toHaveFocus();
    expect(screen.getByRole("menu", { name: /history/i })).toBeInTheDocument();

    // Second Tab moves to "Copy URL" button inside addressBoxRef -> stays open
    await user.tab();
    expect(screen.getByRole("button", { name: "Copy URL" })).toHaveFocus();
    expect(screen.getByRole("menu", { name: /history/i })).toBeInTheDocument();

    // Third Tab leaves addressBoxRef (moves to Zoom out) -> menu closes
    await user.tab();
    expect(screen.getByRole("button", { name: "Zoom out" })).toHaveFocus();
    expect(screen.queryByRole("menu", { name: /history/i })).not.toBeInTheDocument();
  });

  it("hides native browser and displays Adjusting layout placeholder when data-layout-interacting is active", async () => {
    const wrapper = document.createElement("div");
    wrapper.setAttribute("data-layout-interacting", "true");
    document.body.appendChild(wrapper);
    try {
      render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
      await waitFor(() => expect(screen.getByText("Adjusting layout...")).toBeInTheDocument());
      expect(api.browserShow).not.toHaveBeenCalled();
    } finally {
      wrapper.remove();
    }
  });

  it("clears the address bar when clicking Clear URL while editing", async () => {
    const user = userEvent.setup();
    render(<WebpageView workspaceId="ws-1" paneId="pane-1" initialUrl="http://localhost:5173" />);
    await waitFor(() => expect(api.browserShow).toHaveBeenCalledTimes(1));

    const urlInput = screen.getByRole("textbox", { name: "Page URL" });
    await user.click(urlInput);
    const clearBtn = await screen.findByRole("button", { name: "Clear URL" });
    await user.click(clearBtn);
    expect(urlInput).toHaveValue("");
  });
});
