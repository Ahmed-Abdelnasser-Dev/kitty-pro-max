//! Native browser webviews for Webpage Panes.
//!
//! Each active or visited tab `(pane_id, tab_id)` in a Webpage Pane owns a
//! lazy child webview (WebView2 on Windows, WebKitGTK on Linux) laid over the
//! pane's placeholder rectangle in the main window. Switching tabs hides
//! sibling tabs in the same pane and shows (or creates) the selected tab.
//!
//! Child webviews load remote content and get zero Tauri IPC access: the
//! `default` capability is scoped to the `main` webview only.

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Runtime, Url, Webview, WebviewUrl,
};

use crate::browser_store::sanitize_favicon_url;

/// Event emitted to the `main` webview when a browser tab navigates or updates history state.
pub const NAV_EVENT: &str = "browser-navigated";
/// Event emitted to the `main` webview when a browser tab title or favicon updates.
pub const TAB_META_EVENT: &str = "browser-tab-meta";
/// Event emitted to the `main` webview when a browser tab navigation fails.
pub const LOAD_ERROR_EVENT: &str = "browser-load-error";
/// Event emitted to the `main` webview when a page requests a new window (`target="_blank"` / `window.open`).
pub const NEW_TAB_EVENT: &str = "browser-new-tab-requested";
/// Event emitted to the `main` webview with Find-in-Page match counts.
pub const FIND_RESULT_EVENT: &str = "browser-find-result";

const LABEL_PREFIX: &str = "browser-";
const TAB_SEPARATOR: &str = "__";

/// Minimum zoom scale factor supported by browser tabs.
pub const MIN_ZOOM: f64 = 0.5;
/// Maximum zoom scale factor supported by browser tabs.
pub const MAX_ZOOM: f64 = 2.5;

/// Unprivileged initialization script injected into child browser webviews.
///
/// Communicates strictly over native WebView2 / WebKitGTK postMessage channels
/// without touching Tauri IPC.
const INITIALIZATION_SCRIPT: &str = r#"(() => {
  if (window.top !== window.self) return;
  let lastHref = null;
  const send = (href) => {
    if (!href || href === lastHref || href.length > 16384) return;
    if (!/^(https?:|data:image\/)/i.test(href)) return;
    lastHref = href;
    const payload = JSON.stringify({ type: "favicon", href });
    try {
      if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
        window.chrome.webview.postMessage(payload);
      } else if (
        window.webkit &&
        window.webkit.messageHandlers &&
        window.webkit.messageHandlers.tonyBrowser &&
        typeof window.webkit.messageHandlers.tonyBrowser.postMessage === "function"
      ) {
        window.webkit.messageHandlers.tonyBrowser.postMessage(payload);
      }
    } catch (_) {}
  };
  const readFavicon = () => {
    try {
      const icon = document.querySelector(
        'link[rel~="icon"], link[rel="shortcut icon"], link[rel="apple-touch-icon"]'
      );
      if (icon && icon.href) {
        send(icon.href);
        return;
      }
      if (location.protocol === "http:" || location.protocol === "https:") {
        send(location.origin + "/favicon.ico");
      }
    } catch (_) {}
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", readFavicon, { once: true });
  } else {
    readFavicon();
  }
  const observeHead = () => {
    const target = document.head || document.documentElement;
    if (!target || typeof MutationObserver !== "function") return;
    const observer = new MutationObserver(() => readFavicon());
    observer.observe(target, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["href", "rel"],
    });
  };
  if (document.head) {
    observeHead();
  } else {
    document.addEventListener("DOMContentLoaded", observeHead, { once: true });
  }
  window.addEventListener("load", readFavicon, { once: true });
})();"#;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    ConnectionRefused,
    Offline,
    Dns,
    Timeout,
    Tls,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserNavPayload {
    pub pane_id: String,
    pub tab_id: String,
    pub url: String,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub progress: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserTabMetaPayload {
    pub pane_id: String,
    pub tab_id: String,
    pub title: Option<String>,
    pub favicon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserLoadErrorPayload {
    pub pane_id: String,
    pub tab_id: String,
    pub url: String,
    pub category: ErrorCategory,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserNewTabPayload {
    pub pane_id: String,
    pub source_tab_id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserFindResultPayload {
    pub pane_id: String,
    pub tab_id: String,
    pub active_match: u32,
    pub total_matches: u32,
}

#[derive(Default)]
struct NavCaps {
    loading: AtomicBool,
    failed: AtomicBool,
    can_go_back: AtomicBool,
    can_go_forward: AtomicBool,
}

impl NavCaps {
    fn finish(&self, can_back: bool, can_fwd: bool) {
        self.can_go_back.store(can_back, Ordering::Relaxed);
        self.can_go_forward.store(can_fwd, Ordering::Relaxed);
        self.loading.store(false, Ordering::Relaxed);
    }
}

/// Serializes webview visibility/create/close transitions across async commands.
static SHOW_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WebMessage {
    Favicon { href: String },
    FindResult { active_match: u32, total_matches: u32 },
}

fn sanitize_label_part(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn pane_label_prefix(pane_id: &str) -> String {
    format!("{LABEL_PREFIX}{}{TAB_SEPARATOR}", sanitize_label_part(pane_id))
}

/// Webview label for a `(pane_id, tab_id)` pair. Labels only allow `a-zA-Z0-9-/:_`.
#[must_use]
pub fn label_for(pane_id: &str, tab_id: &str) -> String {
    format!(
        "{LABEL_PREFIX}{}{TAB_SEPARATOR}{}",
        sanitize_label_part(pane_id),
        sanitize_label_part(tab_id)
    )
}

/// Returns `true` if `label` belongs to `pane_id`.
#[must_use]
pub fn is_label_for_pane(label: &str, pane_id: &str) -> bool {
    label.starts_with(&pane_label_prefix(pane_id))
}

/// Clamps zoom scale factors to `[0.5, 2.5]`, falling back to `1.0` for non-finite inputs.
#[must_use]
pub fn clamp_zoom(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() {
        scale_factor.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

/// Only http(s) URLs may be loaded in a browser tab.
pub fn parse_browser_url(raw: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(format!("unsupported URL scheme `{other}`; use http:// or https://")),
    }
}

fn is_localhost_domain(domain: &str) -> bool {
    let lower = domain.trim_end_matches('.').to_ascii_lowercase();
    lower == "localhost" || (lower.ends_with(".localhost") && lower.len() > ".localhost".len())
}

fn parse_local_probe_target(raw: &str) -> Option<Vec<SocketAddr>> {
    let url = parse_browser_url(raw).ok()?;
    let port = url.port_or_known_default()?;
    match url.host()? {
        url::Host::Ipv4(ip) if ip.is_loopback() => Some(vec![SocketAddr::new(IpAddr::V4(ip), port)]),
        url::Host::Ipv6(ip) if ip.is_loopback() => Some(vec![SocketAddr::new(IpAddr::V6(ip), port)]),
        url::Host::Domain(domain) if is_localhost_domain(domain) => Some(vec![
            SocketAddr::from(([127, 0, 0, 1], port)),
            SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
        ]),
        _ => None,
    }
}

/// Returns `true` only for `http(s)` URLs targeting `localhost`, `*.localhost`, `127.0.0.1`/loopback IPv4, or `[::1]`.
#[must_use]
pub fn is_local_probe_url(raw: &str) -> bool {
    parse_local_probe_target(raw).is_some()
}

/// Maps a native error code or message into a UI [`ErrorCategory`].
#[must_use]
pub fn classify_error_code(raw: &str) -> ErrorCategory {
    let s = raw.trim().to_ascii_lowercase();
    if s.contains("connection_refused")
        || s.contains("econnrefused")
        || s.contains("connection refused")
        || s.contains("cannot_connect")
        || s.contains("connection_aborted")
        || s.contains("connection_reset")
        || s.contains("server_unreachable")
        || s.contains("could not connect")
        || s.contains("connection reset")
    {
        ErrorCategory::ConnectionRefused
    } else if s.contains("offline")
        || s.contains("disconnected")
        || s.contains("network is unreachable")
        || s.contains("network_unreachable")
        || s.contains("not connected")
    {
        ErrorCategory::Offline
    } else if s.contains("dns")
        || s.contains("name_not_resolved")
        || s.contains("host_name_not_resolved")
        || s.contains("name resolution")
        || s.contains("resolve")
        || s.contains("no address associated")
    {
        ErrorCategory::Dns
    } else if s.contains("timeout") || s.contains("timed_out") || s.contains("timed out") {
        ErrorCategory::Timeout
    } else if s.contains("tls")
        || s.contains("ssl")
        || s.contains("certificate")
        || s.contains("cert_")
    {
        ErrorCategory::Tls
    } else {
        ErrorCategory::Unknown
    }
}

fn sanitize_bounds(b: Bounds) -> Bounds {
    let clean = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
    Bounds {
        x: clean(b.x),
        y: clean(b.y),
        width: clean(b.width).max(1.0),
        height: clean(b.height).max(1.0),
    }
}

fn webview_for<R: Runtime>(app: &AppHandle<R>, pane_id: &str, tab_id: &str) -> Option<Webview<R>> {
    app.get_webview(&label_for(pane_id, tab_id))
}

fn handle_web_message<R: Runtime>(app: &AppHandle<R>, pane_id: &str, tab_id: &str, raw: &str) {
    let Ok(msg) = serde_json::from_str::<WebMessage>(raw) else {
        return;
    };
    match msg {
        WebMessage::Favicon { href } => {
            if let Some(clean) = sanitize_favicon_url(&href) {
                let _ = app.emit_to(
                    "main",
                    TAB_META_EVENT,
                    BrowserTabMetaPayload {
                        pane_id: pane_id.to_string(),
                        tab_id: tab_id.to_string(),
                        title: None,
                        favicon_url: Some(clean),
                    },
                );
            }
        }
        WebMessage::FindResult {
            active_match,
            total_matches,
        } => {
            let _ = app.emit_to(
                "main",
                FIND_RESULT_EVENT,
                BrowserFindResultPayload {
                    pane_id: pane_id.to_string(),
                    tab_id: tab_id.to_string(),
                    active_match,
                    total_matches,
                },
            );
        }
    }
}

fn place<R: Runtime>(webview: &Webview<R>, bounds: Bounds) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        webview
            .with_webview(move |pv| gtk_layer::place(&pv.inner(), bounds))
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        webview
            .set_position(LogicalPosition::new(bounds.x, bounds.y))
            .map_err(|e| e.to_string())?;
        webview
            .set_size(LogicalSize::new(bounds.width, bounds.height))
            .map_err(|e| e.to_string())
    }
}

fn create<R: Runtime>(
    app: &AppHandle<R>,
    pane_id: &str,
    tab_id: &str,
    url: Url,
    bounds: Bounds,
) -> Result<Webview<R>, String> {
    let window = app
        .get_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let label = label_for(pane_id, tab_id);
    let caps = Arc::new(NavCaps::default());

    let nav_pane = pane_id.to_string();
    let nav_tab = tab_id.to_string();
    let nav_caps = Arc::clone(&caps);

    let title_pane = pane_id.to_string();
    let title_tab = tab_id.to_string();

    let popup_app = app.clone();
    let popup_pane = pane_id.to_string();
    let popup_tab = tab_id.to_string();

    let builder = WebviewBuilder::new(&label, WebviewUrl::External(url))
        .initialization_script(INITIALIZATION_SCRIPT)
        .on_navigation(|url| matches!(url.scheme(), "http" | "https"))
        .on_document_title_changed(move |webview, title| {
            let clean = title.trim().to_string();
            let _ = webview.emit_to(
                "main",
                TAB_META_EVENT,
                BrowserTabMetaPayload {
                    pane_id: title_pane.clone(),
                    tab_id: title_tab.clone(),
                    title: (!clean.is_empty()).then_some(clean),
                    favicon_url: None,
                },
            );
        })
        .on_page_load(move |webview, payload| {
            let loading = payload.event() == PageLoadEvent::Started;
            nav_caps.loading.store(loading, Ordering::Relaxed);
            if loading {
                nav_caps.failed.store(false, Ordering::Relaxed);
            } else if nav_caps.failed.load(Ordering::Relaxed) {
                return;
            }
            let _ = webview.emit_to(
                "main",
                NAV_EVENT,
                BrowserNavPayload {
                    pane_id: nav_pane.clone(),
                    tab_id: nav_tab.clone(),
                    url: payload.url().to_string(),
                    loading,
                    can_go_back: nav_caps.can_go_back.load(Ordering::Relaxed),
                    can_go_forward: nav_caps.can_go_forward.load(Ordering::Relaxed),
                    progress: if loading { 0.15 } else { 1.0 },
                },
            );
        })
        // `target=_blank` links and `window.open` request a new tab in the same
        // Webpage Pane instead of opening stray native popup windows.
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https") {
                let _ = popup_app.emit_to(
                    "main",
                    NEW_TAB_EVENT,
                    BrowserNewTabPayload {
                        pane_id: popup_pane.clone(),
                        source_tab_id: popup_tab.clone(),
                        url: url.to_string(),
                    },
                );
            }
            NewWindowResponse::Deny
        });

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(bounds.x, bounds.y),
            LogicalSize::new(bounds.width, bounds.height),
        )
        .map_err(|e| e.to_string())?;

    // WebKitGTK children are packed into the window's vertical box by Tauri,
    // which stacks them instead of overlaying them. Move them onto an overlay
    // and attach native Linux signals.
    #[cfg(target_os = "linux")]
    {
        let linux_app = app.clone();
        let linux_pane = pane_id.to_string();
        let linux_tab = tab_id.to_string();
        let linux_caps = Arc::clone(&caps);
        webview
            .with_webview(move |pv| {
                let inner = pv.inner();
                gtk_layer::adopt(&inner, bounds);
                linux_hooks::attach(&inner, linux_app, linux_pane, linux_tab, linux_caps);
            })
            .map_err(|e| e.to_string())?;
    }

    #[cfg(windows)]
    {
        let win_app = app.clone();
        let win_pane = pane_id.to_string();
        let win_tab = tab_id.to_string();
        let win_caps = Arc::clone(&caps);
        webview
            .with_webview(move |pv| {
                win_hooks::attach(&pv.controller(), win_app, win_pane, win_tab, win_caps);
            })
            .map_err(|e| e.to_string())?;
    }

    Ok(webview)
}

/// Hide every sibling webview in `pane_id` (excluding `keep_label` when provided).
fn hide_pane_siblings<R: Runtime>(app: &AppHandle<R>, pane_id: &str, keep_label: Option<&str>) {
    for (label, sibling) in app.webviews() {
        if is_label_for_pane(&label, pane_id) && keep_label != Some(label.as_str()) {
            let _ = sibling.hide();
        }
    }
}

fn resolve_create_url(has_existing: bool, raw_url: &str) -> Result<Option<Url>, String> {
    if has_existing {
        Ok(None)
    } else {
        parse_browser_url(raw_url).map(Some)
    }
}

/// Hide sibling tabs of `pane_id`, create `(pane_id, tab_id)` at `url` if
/// missing, then place and show it. An existing tab webview keeps its page.
#[tauri::command]
pub async fn browser_show(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
    url: String,
    bounds: Bounds,
) -> Result<(), String> {
    let _guard = SHOW_LOCK.lock().await;
    let bounds = sanitize_bounds(bounds);
    let target_label = label_for(&pane_id, &tab_id);

    let existing = webview_for(&app, &pane_id, &tab_id);
    let create_url = resolve_create_url(existing.is_some(), &url)?;
    hide_pane_siblings(&app, &pane_id, Some(&target_label));

    let webview = match existing {
        Some(webview) => webview,
        None => create(
            &app,
            &pane_id,
            &tab_id,
            create_url.expect("validated when webview is missing"),
            bounds,
        )?,
    };
    place(&webview, bounds)?;
    webview.show().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn browser_set_bounds(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
    bounds: Bounds,
) -> Result<(), String> {
    match webview_for(&app, &pane_id, &tab_id) {
        Some(webview) => place(&webview, sanitize_bounds(bounds)),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_hide(app: AppHandle, pane_id: String, tab_id: String) -> Result<(), String> {
    let _guard = SHOW_LOCK.lock().await;
    match webview_for(&app, &pane_id, &tab_id) {
        Some(webview) => webview.hide().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_hide_pane(app: AppHandle, pane_id: String) -> Result<(), String> {
    let _guard = SHOW_LOCK.lock().await;
    hide_pane_siblings(&app, &pane_id, None);
    Ok(())
}

#[tauri::command]
pub async fn browser_navigate(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
    url: String,
) -> Result<(), String> {
    let url = parse_browser_url(&url)?;
    match webview_for(&app, &pane_id, &tab_id) {
        Some(webview) => webview.navigate(url).map_err(|e| e.to_string()),
        None => Err("browser tab is not open".into()),
    }
}

#[tauri::command]
pub async fn browser_reload(app: AppHandle, pane_id: String, tab_id: String) -> Result<(), String> {
    match webview_for(&app, &pane_id, &tab_id) {
        Some(webview) => webview.reload().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_stop(app: AppHandle, pane_id: String, tab_id: String) -> Result<(), String> {
    let Some(webview) = webview_for(&app, &pane_id, &tab_id) else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        webview
            .with_webview(|pv| unsafe {
                if let Ok(core) = pv.controller().CoreWebView2() {
                    let _ = core.Stop();
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        webview
            .with_webview(|pv| {
                use webkit2gtk::WebViewExt;
                pv.inner().stop_loading();
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        webview.eval("window.stop()").map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn browser_go_back(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
) -> Result<(), String> {
    let Some(webview) = webview_for(&app, &pane_id, &tab_id) else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        webview
            .with_webview(|pv| unsafe {
                if let Ok(core) = pv.controller().CoreWebView2() {
                    let _ = core.GoBack();
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        webview
            .with_webview(|pv| {
                use webkit2gtk::WebViewExt;
                pv.inner().go_back();
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        webview.eval("history.back()").map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn browser_go_forward(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
) -> Result<(), String> {
    let Some(webview) = webview_for(&app, &pane_id, &tab_id) else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        webview
            .with_webview(|pv| unsafe {
                if let Ok(core) = pv.controller().CoreWebView2() {
                    let _ = core.GoForward();
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        webview
            .with_webview(|pv| {
                use webkit2gtk::WebViewExt;
                pv.inner().go_forward();
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        webview.eval("history.forward()").map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn browser_set_zoom(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
    scale_factor: f64,
) -> Result<(), String> {
    let clamped = clamp_zoom(scale_factor);
    match webview_for(&app, &pane_id, &tab_id) {
        Some(webview) => webview.set_zoom(clamped).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_toggle_devtools(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
) -> Result<bool, String> {
    let Some(webview) = webview_for(&app, &pane_id, &tab_id) else {
        return Ok(false);
    };
    if webview.is_devtools_open() {
        webview.close_devtools();
        Ok(false)
    } else {
        webview.open_devtools();
        Ok(true)
    }
}

#[tauri::command]
pub async fn browser_find(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
    query: String,
    forward: bool,
    find_next: bool,
) -> Result<(), String> {
    let Some(webview) = webview_for(&app, &pane_id, &tab_id) else {
        return Ok(());
    };

    #[cfg(target_os = "linux")]
    {
        let q = query.clone();
        webview
            .with_webview(move |pv| {
                use webkit2gtk::{FindControllerExt, FindOptions, WebViewExt};
                if let Some(fc) = pv.inner().find_controller() {
                    if q.trim().is_empty() {
                        fc.search_finish();
                        return;
                    }
                    let mut options = FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND;
                    if !forward {
                        options |= FindOptions::BACKWARDS;
                    }
                    if find_next && fc.search_text().as_deref() == Some(q.as_str()) {
                        if forward {
                            fc.search_next();
                        } else {
                            fc.search_previous();
                        }
                    } else {
                        fc.search(&q, options.bits(), 999);
                        fc.count_matches(&q, options.bits(), 999);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        if query.trim().is_empty() {
            let _ = app.emit_to(
                "main",
                FIND_RESULT_EVENT,
                BrowserFindResultPayload {
                    pane_id,
                    tab_id,
                    active_match: 0,
                    total_matches: 0,
                },
            );
        }
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = find_next;
        let query_json = serde_json::to_string(&query).map_err(|e| e.to_string())?;
        let backward_js = if forward { "false" } else { "true" };
        let script = format!(
            r#"(() => {{
  const q = {query_json};
  if (!q) {{
    window.getSelection()?.removeAllRanges();
    window.chrome?.webview?.postMessage(JSON.stringify({{ type: "find_result", active_match: 0, total_matches: 0 }}));
    return;
  }}
  const found = window.find(q, false, {backward_js}, true, false, false, false);
  let total = 0;
  try {{
    const text = document.body?.innerText ?? "";
    if (text) {{
      const lower = text.toLowerCase();
      const needle = q.toLowerCase();
      let idx = 0;
      while ((idx = lower.indexOf(needle, idx)) !== -1) {{
        total++;
        idx += needle.length;
        if (total >= 999) break;
      }}
    }}
  }} catch (_) {{}}
  const finalTotal = found ? Math.max(1, total) : 0;
  const active = found ? 1 : 0;
  window.chrome?.webview?.postMessage(JSON.stringify({{
    type: "find_result",
    active_match: active,
    total_matches: finalTotal
  }}));
}})()"#
        );
        webview.eval(&script).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn browser_clear_find(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
) -> Result<(), String> {
    if let Some(webview) = webview_for(&app, &pane_id, &tab_id) {
        #[cfg(target_os = "linux")]
        {
            webview
                .with_webview(|pv| {
                    use webkit2gtk::{FindControllerExt, WebViewExt};
                    if let Some(fc) = pv.inner().find_controller() {
                        fc.search_finish();
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = webview.eval("window.getSelection()?.removeAllRanges();");
        }
    }

    let _ = app.emit_to(
        "main",
        FIND_RESULT_EVENT,
        BrowserFindResultPayload {
            pane_id,
            tab_id,
            active_match: 0,
            total_matches: 0,
        },
    );
    Ok(())
}

/// Lightweight local TCP probe (500ms timeout) restricted strictly to loopback hosts.
#[tauri::command]
pub async fn browser_probe_local(url: String) -> Result<bool, String> {
    let Some(addrs) = parse_local_probe_target(&url) else {
        return Err("only loopback URLs (localhost, *.localhost, 127.0.0.1, ::1) can be probed".into());
    };
    let res = tokio::time::timeout(
        Duration::from_millis(500),
        tokio::net::TcpStream::connect(&addrs[..]),
    )
    .await;
    Ok(matches!(res, Ok(Ok(_))))
}

#[tauri::command]
pub async fn browser_close_tab(
    app: AppHandle,
    pane_id: String,
    tab_id: String,
) -> Result<(), String> {
    let _guard = SHOW_LOCK.lock().await;
    if let Some(webview) = webview_for(&app, &pane_id, &tab_id) {
        webview.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Destroy every tab webview belonging to `pane_ids`. Called when a pane or Workspace is removed.
pub fn close_for_panes<R: Runtime>(app: &AppHandle<R>, pane_ids: Vec<String>) {
    let app = app.clone();
    // Off the command thread: sync commands run on the main thread.
    tauri::async_runtime::spawn(async move {
        let _guard = SHOW_LOCK.lock().await;
        for (label, webview) in app.webviews() {
            if pane_ids.iter().any(|pane_id| is_label_for_pane(&label, pane_id)) {
                let _ = webview.close();
            }
        }
    });
}

#[cfg(windows)]
mod win_hooks {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use tauri::{AppHandle, Emitter, Runtime};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED,
        ICoreWebView2,
        ICoreWebView2Controller,
    };
    use webview2_com::{
        HistoryChangedEventHandler, NavigationCompletedEventHandler,
        NavigationStartingEventHandler, WebMessageReceivedEventHandler, take_pwstr,
    };
    use windows_core::{BOOL, PWSTR};

    use super::{
        BrowserLoadErrorPayload, BrowserNavPayload, LOAD_ERROR_EVENT, NAV_EVENT, NavCaps,
        classify_error_code, handle_web_message,
    };

    unsafe fn query_nav_caps(core: &ICoreWebView2, caps: &NavCaps) -> (bool, bool) {
        let mut can_back = BOOL::default();
        let mut can_fwd = BOOL::default();
        let _ = unsafe { core.CanGoBack(&mut can_back) };
        let _ = unsafe { core.CanGoForward(&mut can_fwd) };
        let back = can_back.as_bool();
        let fwd = can_fwd.as_bool();
        caps.can_go_back.store(back, Ordering::Relaxed);
        caps.can_go_forward.store(fwd, Ordering::Relaxed);
        (back, fwd)
    }

    unsafe fn current_source(core: &ICoreWebView2) -> String {
        let mut pwstr = PWSTR::null();
        if unsafe { core.Source(&mut pwstr) }.is_ok() && !pwstr.is_null() {
            unsafe { take_pwstr(pwstr) }
        } else {
            String::new()
        }
    }

    fn describe_web_error(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> (&'static str, &'static str) {
        match status {
            COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
            | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => (
                "ERR_CONNECTION_REFUSED",
                "Could not establish a connection to the target server.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => (
                "ERR_CONNECTION_ABORTED",
                "The connection was aborted before the response finished.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => (
                "ERR_CONNECTION_RESET",
                "The connection was reset by the remote host.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => (
                "ERR_INTERNET_DISCONNECTED",
                "Network interface is offline or disconnected.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => (
                "ERR_NAME_NOT_RESOLVED",
                "The hostname could not be resolved via DNS.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => (
                "ERR_CONNECTION_TIMED_OUT",
                "The connection timed out while waiting for a response.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
            | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => (
                "ERR_CERT_AUTHORITY_INVALID",
                "TLS certificate validation failed for this origin.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => (
                "ERR_INVALID_HTTP_RESPONSE",
                "The server returned an invalid HTTP response.",
            ),
            COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => {
                ("ERR_TOO_MANY_REDIRECTS", "Navigation redirect failed.")
            }
            COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED
            | COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED => (
                "ERR_AUTH_REQUIRED",
                "Authentication credentials are required to load this page.",
            ),
            _ => ("ERR_FAILED", "The page failed to load."),
        }
    }

    pub fn attach<R: Runtime>(
        controller: &ICoreWebView2Controller,
        app: AppHandle<R>,
        pane_id: String,
        tab_id: String,
        caps: Arc<NavCaps>,
    ) {
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };

        let start_caps = Arc::clone(&caps);
        let start_handler = NavigationStartingEventHandler::create(Box::new(move |_sender, _args| {
            start_caps.failed.store(false, Ordering::Relaxed);
            Ok(())
        }));

        let nav_app = app.clone();
        let nav_pane = pane_id.clone();
        let nav_tab = tab_id.clone();
        let nav_caps = Arc::clone(&caps);
        let nav_handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let (Some(core), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let mut is_success = BOOL::default();
            unsafe {
                let _ = args.IsSuccess(&mut is_success);
            }
            let url = unsafe { current_source(&core) };

            let failed_status = if is_success.as_bool() {
                None
            } else {
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                unsafe {
                    let _ = args.WebErrorStatus(&mut status);
                }
                (status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED).then_some(status)
            };

            if let Some(status) = failed_status {
                let (code, message) = describe_web_error(status);
                nav_caps.failed.store(true, Ordering::Relaxed);
                nav_caps.loading.store(false, Ordering::Relaxed);
                let _ = nav_app.emit_to(
                    "main",
                    LOAD_ERROR_EVENT,
                    BrowserLoadErrorPayload {
                        pane_id: nav_pane.clone(),
                        tab_id: nav_tab.clone(),
                        url,
                        category: classify_error_code(code),
                        code: code.to_string(),
                        message: message.to_string(),
                    },
                );
            } else {
                nav_caps.failed.store(false, Ordering::Relaxed);
                let (can_go_back, can_go_forward) = unsafe { query_nav_caps(&core, &nav_caps) };
                nav_caps.finish(can_go_back, can_go_forward);
                let _ = nav_app.emit_to(
                    "main",
                    NAV_EVENT,
                    BrowserNavPayload {
                        pane_id: nav_pane.clone(),
                        tab_id: nav_tab.clone(),
                        url,
                        loading: false,
                        can_go_back,
                        can_go_forward,
                        progress: 1.0,
                    },
                );
            }
            Ok(())
        }));

        let hist_app = app.clone();
        let hist_pane = pane_id.clone();
        let hist_tab = tab_id.clone();
        let hist_caps = Arc::clone(&caps);
        let hist_handler = HistoryChangedEventHandler::create(Box::new(move |sender, _args| {
            let Some(core) = sender else {
                return Ok(());
            };
            let (can_go_back, can_go_forward) = unsafe { query_nav_caps(&core, &hist_caps) };
            if hist_caps.failed.load(Ordering::Relaxed) {
                return Ok(());
            }
            let loading = hist_caps.loading.load(Ordering::Relaxed);
            let url = unsafe { current_source(&core) };
            let _ = hist_app.emit_to(
                "main",
                NAV_EVENT,
                BrowserNavPayload {
                    pane_id: hist_pane.clone(),
                    tab_id: hist_tab.clone(),
                    url,
                    loading,
                    can_go_back,
                    can_go_forward,
                    progress: if loading { 0.5 } else { 1.0 },
                },
            );
            Ok(())
        }));

        let msg_app = app;
        let msg_pane = pane_id;
        let msg_tab = tab_id;
        let msg_handler = WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut raw = PWSTR::null();
            if unsafe { args.TryGetWebMessageAsString(&mut raw) }.is_ok() && !raw.is_null() {
                let text = unsafe { take_pwstr(raw) };
                handle_web_message(&msg_app, &msg_pane, &msg_tab, &text);
            }
            Ok(())
        }));

        let mut start_token: i64 = 0;
        let mut nav_token: i64 = 0;
        let mut hist_token: i64 = 0;
        let mut msg_token: i64 = 0;
        unsafe {
            let _ = core.add_NavigationStarting(&start_handler, &mut start_token);
            let _ = core.add_NavigationCompleted(&nav_handler, &mut nav_token);
            let _ = core.add_HistoryChanged(&hist_handler, &mut hist_token);
            let _ = core.add_WebMessageReceived(&msg_handler, &mut msg_token);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_hooks {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use tauri::{AppHandle, Emitter, Runtime};
    use webkit2gtk::{
        FindControllerExt, LoadEvent, UserContentManagerExt, WebView, WebViewExt,
    };

    use super::{
        BrowserFindResultPayload, BrowserLoadErrorPayload, BrowserNavPayload, ErrorCategory,
        FIND_RESULT_EVENT, LOAD_ERROR_EVENT, NAV_EVENT, NavCaps, classify_error_code,
        handle_web_message,
    };

    pub fn attach<R: Runtime>(
        inner: &WebView,
        app: AppHandle<R>,
        pane_id: String,
        tab_id: String,
        caps: Arc<NavCaps>,
    ) {
        let lc_app = app.clone();
        let lc_pane = pane_id.clone();
        let lc_tab = tab_id.clone();
        let lc_caps = Arc::clone(&caps);
        inner.connect_load_changed(move |wv, event| {
            let can_back = wv.can_go_back();
            let can_fwd = wv.can_go_forward();
            lc_caps.can_go_back.store(can_back, Ordering::Relaxed);
            lc_caps.can_go_forward.store(can_fwd, Ordering::Relaxed);
            let loading = !matches!(event, LoadEvent::Finished);
            lc_caps.loading.store(loading, Ordering::Relaxed);
            if matches!(event, LoadEvent::Started) {
                lc_caps.failed.store(false, Ordering::Relaxed);
            } else if matches!(event, LoadEvent::Finished)
                && lc_caps.failed.load(Ordering::Relaxed)
            {
                return;
            }
            let progress = if loading {
                wv.estimated_load_progress().clamp(0.05, 0.99)
            } else {
                1.0
            };
            let url = wv.uri().map(|u| u.to_string()).unwrap_or_default();
            let _ = lc_app.emit_to(
                "main",
                NAV_EVENT,
                BrowserNavPayload {
                    pane_id: lc_pane.clone(),
                    tab_id: lc_tab.clone(),
                    url,
                    loading,
                    can_go_back: can_back,
                    can_go_forward: can_fwd,
                    progress,
                },
            );
        });

        let prog_app = app.clone();
        let prog_pane = pane_id.clone();
        let prog_tab = tab_id.clone();
        let prog_caps = Arc::clone(&caps);
        inner.connect_estimated_load_progress_notify(move |wv| {
            if !prog_caps.loading.load(Ordering::Relaxed)
                || prog_caps.failed.load(Ordering::Relaxed)
            {
                return;
            }
            let can_back = wv.can_go_back();
            let can_fwd = wv.can_go_forward();
            prog_caps.can_go_back.store(can_back, Ordering::Relaxed);
            prog_caps.can_go_forward.store(can_fwd, Ordering::Relaxed);
            let progress = wv.estimated_load_progress().clamp(0.0, 1.0);
            let url = wv.uri().map(|u| u.to_string()).unwrap_or_default();
            let _ = prog_app.emit_to(
                "main",
                NAV_EVENT,
                BrowserNavPayload {
                    pane_id: prog_pane.clone(),
                    tab_id: prog_tab.clone(),
                    url,
                    loading: progress < 1.0,
                    can_go_back: can_back,
                    can_go_forward: can_fwd,
                    progress,
                },
            );
        });

        let lf_app = app.clone();
        let lf_pane = pane_id.clone();
        let lf_tab = tab_id.clone();
        let lf_caps = Arc::clone(&caps);
        inner.connect_load_failed(move |wv, _event, failing_uri, error| {
            if error.matches(webkit2gtk::NetworkError::Cancelled) {
                let can_back = wv.can_go_back();
                let can_fwd = wv.can_go_forward();
                lf_caps.finish(can_back, can_fwd);
                let url = wv
                    .uri()
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| failing_uri.to_string());
                let _ = lf_app.emit_to(
                    "main",
                    NAV_EVENT,
                    BrowserNavPayload {
                        pane_id: lf_pane.clone(),
                        tab_id: lf_tab.clone(),
                        url,
                        loading: false,
                        can_go_back: can_back,
                        can_go_forward: can_fwd,
                        progress: 1.0,
                    },
                );
                return true;
            }
            let message = error.message().to_string();
            let network_kind = error.kind::<webkit2gtk::NetworkError>();
            let code = match network_kind {
                Some(kind) => format!("{}:{kind:?}", error.domain().as_str()),
                None => error.domain().as_str().to_string(),
            };
            let category = match network_kind {
                Some(webkit2gtk::NetworkError::Transport) => {
                    let from_msg = classify_error_code(&message);
                    if from_msg == ErrorCategory::Unknown {
                        ErrorCategory::ConnectionRefused
                    } else {
                        from_msg
                    }
                }
                _ => classify_error_code(&format!("{code} {message}")),
            };
            lf_caps.failed.store(true, Ordering::Relaxed);
            lf_caps.loading.store(false, Ordering::Relaxed);
            let _ = lf_app.emit_to(
                "main",
                LOAD_ERROR_EVENT,
                BrowserLoadErrorPayload {
                    pane_id: lf_pane.clone(),
                    tab_id: lf_tab.clone(),
                    url: failing_uri.to_string(),
                    category,
                    code,
                    message,
                },
            );
            true
        });

        if let Some(ucm) = inner.user_content_manager() {
            let ucm_app = app.clone();
            let ucm_pane = pane_id.clone();
            let ucm_tab = tab_id.clone();
            ucm.connect_script_message_received(Some("tonyBrowser"), move |_ucm, result| {
                if let Some(js) = result.js_value() {
                    let text = js.to_string();
                    handle_web_message(&ucm_app, &ucm_pane, &ucm_tab, &text);
                }
            });
            let _ = ucm.register_script_message_handler("tonyBrowser");
        }

        if let Some(fc) = inner.find_controller() {
            let total_matches = Arc::new(AtomicU32::new(0));

            let fc_count_total = Arc::clone(&total_matches);
            let fc_count_app = app.clone();
            let fc_count_pane = pane_id.clone();
            let fc_count_tab = tab_id.clone();
            fc.connect_counted_matches(move |_fc, count| {
                fc_count_total.store(count, Ordering::Relaxed);
                let _ = fc_count_app.emit_to(
                    "main",
                    FIND_RESULT_EVENT,
                    BrowserFindResultPayload {
                        pane_id: fc_count_pane.clone(),
                        tab_id: fc_count_tab.clone(),
                        active_match: if count > 0 { 1 } else { 0 },
                        total_matches: count,
                    },
                );
            });

            let fc_found_total = Arc::clone(&total_matches);
            let fc_found_app = app.clone();
            let fc_found_pane = pane_id.clone();
            let fc_found_tab = tab_id.clone();
            fc.connect_found_text(move |_fc, match_count| {
                let total = fc_found_total.load(Ordering::Relaxed).max(match_count);
                let _ = fc_found_app.emit_to(
                    "main",
                    FIND_RESULT_EVENT,
                    BrowserFindResultPayload {
                        pane_id: fc_found_pane.clone(),
                        tab_id: fc_found_tab.clone(),
                        active_match: if total > 0 { 1 } else { 0 },
                        total_matches: total,
                    },
                );
            });

            let fc_fail_total = total_matches;
            let fc_fail_app = app;
            let fc_fail_pane = pane_id;
            let fc_fail_tab = tab_id;
            fc.connect_failed_to_find_text(move |_fc| {
                fc_fail_total.store(0, Ordering::Relaxed);
                let _ = fc_fail_app.emit_to(
                    "main",
                    FIND_RESULT_EVENT,
                    BrowserFindResultPayload {
                        pane_id: fc_fail_pane.clone(),
                        tab_id: fc_fail_tab.clone(),
                        active_match: 0,
                        total_matches: 0,
                    },
                );
            });
        }
    }
}

#[cfg(target_os = "linux")]
mod gtk_layer {
    use std::cell::RefCell;

    use gtk::prelude::*;
    use webkit2gtk::WebView;

    use super::Bounds;

    thread_local! {
        /// Overlay that holds the main webview as its main child and every
        /// browser webview as a positioned overlay child. Main thread only.
        static OVERLAY: RefCell<Option<gtk::Overlay>> = const { RefCell::new(None) };
    }

    fn overlay_for(child: &WebView) -> Option<gtk::Overlay> {
        OVERLAY.with(|slot| {
            if let Some(overlay) = slot.borrow().as_ref() {
                return Some(overlay.clone());
            }
            // First browser: the window's vbox holds [main webview, child].
            let vbox = child.parent()?.downcast::<gtk::Box>().ok()?;
            let child_widget = child.upcast_ref::<gtk::Widget>();
            let main = vbox.children().into_iter().find(|w| w != child_widget)?;
            let overlay = gtk::Overlay::new();
            vbox.remove(&main);
            overlay.add(&main);
            vbox.pack_start(&overlay, true, true, 0);
            overlay.show_all();
            *slot.borrow_mut() = Some(overlay.clone());
            Some(overlay)
        })
    }

    pub fn adopt(child: &WebView, bounds: Bounds) {
        let Some(overlay) = overlay_for(child) else {
            return;
        };
        if let Some(parent) = child.parent()
            && let Ok(container) = parent.downcast::<gtk::Container>()
        {
            container.remove(child);
        }
        child.set_halign(gtk::Align::Start);
        child.set_valign(gtk::Align::Start);
        overlay.add_overlay(child);
        place(child, bounds);
        child.show_all();
    }

    pub fn place(child: &WebView, bounds: Bounds) {
        child.set_margin_start(bounds.x.round() as i32);
        child.set_margin_top(bounds.y.round() as i32);
        child.set_size_request(bounds.width.round() as i32, bounds.height.round() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_label_format_and_pane_prefix_matching() {
        assert_eq!(label_for("pane-1", "tab-a"), "browser-pane-1__tab-a");
        assert_eq!(label_for("a b/c:d.e", "t 1"), "browser-a_b_c_d_e__t_1");
        assert!(is_label_for_pane("browser-pane-1__tab-a", "pane-1"));
        assert!(!is_label_for_pane("browser-pane-10__tab-a", "pane-1"));
    }

    #[test]
    fn zoom_factor_is_clamped() {
        assert_eq!(clamp_zoom(0.1), 0.5);
        assert_eq!(clamp_zoom(5.0), 2.5);
        assert_eq!(clamp_zoom(f64::NAN), 1.0);
        assert_eq!(clamp_zoom(f64::INFINITY), 1.0);
        assert_eq!(clamp_zoom(1.25), 1.25);
    }

    #[test]
    fn probe_local_accepts_only_loopback_hosts() {
        assert!(is_local_probe_url("http://localhost:5173"));
        assert!(is_local_probe_url("http://app.localhost:5173"));
        assert!(is_local_probe_url("https://api.localhost/health"));
        assert!(is_local_probe_url("http://127.0.0.1:3000"));
        assert!(is_local_probe_url("http://[::1]:8080"));
        assert!(!is_local_probe_url("http://notlocalhost:5173"));
        assert!(!is_local_probe_url("http://.localhost:5173"));
        assert!(!is_local_probe_url("https://example.com"));
        assert!(!is_local_probe_url("javascript:alert(1)"));
    }

    #[test]
    fn error_category_classification() {
        assert_eq!(
            classify_error_code("connection_refused"),
            ErrorCategory::ConnectionRefused
        );
        assert_eq!(
            classify_error_code("ERR_CONNECTION_REFUSED"),
            ErrorCategory::ConnectionRefused
        );
        assert_eq!(classify_error_code("offline"), ErrorCategory::Offline);
        assert_eq!(classify_error_code("dns"), ErrorCategory::Dns);
        assert_eq!(classify_error_code("timeout"), ErrorCategory::Timeout);
        assert_eq!(classify_error_code("tls"), ErrorCategory::Tls);
        assert_eq!(classify_error_code("unknown"), ErrorCategory::Unknown);
        assert_eq!(
            serde_json::to_string(&ErrorCategory::ConnectionRefused).unwrap(),
            "\"connection_refused\""
        );
    }

    #[test]
    fn only_http_and_https_urls_are_accepted() {
        assert_eq!(
            parse_browser_url(" http://localhost:5173 ").unwrap().as_str(),
            "http://localhost:5173/"
        );
        assert!(parse_browser_url("https://github.com").is_ok());
        assert!(parse_browser_url("javascript:alert(1)").is_err());
        assert!(parse_browser_url("file:///etc/passwd").is_err());
        assert!(parse_browser_url("not a url").is_err());
    }

    #[test]
    fn bounds_are_clamped_to_finite_non_negative_values() {
        let b = sanitize_bounds(Bounds {
            x: -5.0,
            y: f64::NAN,
            width: 0.0,
            height: 300.0,
        });
        assert_eq!(
            b,
            Bounds {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 300.0
            }
        );
    }

    #[test]
    fn show_url_validation_rejects_invalid_url_only_when_creating() {
        assert!(resolve_create_url(false, "javascript:alert(1)").is_err());
        assert_eq!(
            resolve_create_url(false, "http://localhost:5173")
                .unwrap()
                .unwrap()
                .as_str(),
            "http://localhost:5173/"
        );
        assert_eq!(resolve_create_url(true, "").unwrap(), None);
    }

    #[test]
    fn cancelled_navigation_clears_loading_state() {
        let caps = NavCaps::default();
        assert!(!caps.failed.load(Ordering::Relaxed));
        caps.loading.store(true, Ordering::Relaxed);
        caps.finish(true, false);
        assert!(!caps.loading.load(Ordering::Relaxed));
        assert!(!caps.failed.load(Ordering::Relaxed));
        assert!(caps.can_go_back.load(Ordering::Relaxed));
        assert!(!caps.can_go_forward.load(Ordering::Relaxed));
    }

    #[test]
    fn nav_caps_failed_flag_tracks_load_failure_until_next_start() {
        let caps = NavCaps::default();
        caps.loading.store(true, Ordering::Relaxed);
        caps.failed.store(true, Ordering::Relaxed);
        caps.loading.store(false, Ordering::Relaxed);
        assert!(caps.failed.load(Ordering::Relaxed));

        caps.failed.store(false, Ordering::Relaxed);
        caps.loading.store(true, Ordering::Relaxed);
        assert!(!caps.failed.load(Ordering::Relaxed));
    }
}
