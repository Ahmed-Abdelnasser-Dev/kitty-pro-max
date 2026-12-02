//! Native browser webviews for Webpage Panes.
//!
//! Each Webpage Pane owns one real child webview (WebView2 on Windows,
//! WebKitGTK on Linux) laid over the pane's placeholder rectangle in the main
//! window. The React pane reports its rectangle; this module creates, moves,
//! shows, hides, navigates and closes the matching webview.
//!
//! Child webviews load remote content and get no IPC access: the `default`
//! capability is scoped to the `main` webview only.

use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Runtime, Url, Webview, WebviewUrl,
};

/// Event emitted to the `main` webview when a browser webview navigates.
pub const NAV_EVENT: &str = "browser-navigated";
const LABEL_PREFIX: &str = "browser-";

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserNavPayload {
    pub pane_id: String,
    pub url: String,
    pub loading: bool,
}

/// Webview label for a pane. Labels only allow `a-zA-Z0-9-/:_`.
#[must_use]
pub fn label_for(pane_id: &str) -> String {
    let safe: String = pane_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{LABEL_PREFIX}{safe}")
}

/// Only http(s) URLs may be loaded in a browser pane.
pub fn parse_browser_url(raw: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(format!("unsupported URL scheme `{other}`; use http:// or https://")),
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

fn webview_for<R: Runtime>(app: &AppHandle<R>, pane_id: &str) -> Option<Webview<R>> {
    app.get_webview(&label_for(pane_id))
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
    url: Url,
    bounds: Bounds,
) -> Result<Webview<R>, String> {
    let window = app
        .get_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let label = label_for(pane_id);

    let nav_pane = pane_id.to_string();
    let popup_app = app.clone();
    let popup_label = label.clone();
    let builder = WebviewBuilder::new(&label, WebviewUrl::External(url))
        .on_page_load(move |webview, payload| {
            let _ = webview.emit_to(
                "main",
                NAV_EVENT,
                BrowserNavPayload {
                    pane_id: nav_pane.clone(),
                    url: payload.url().to_string(),
                    loading: payload.event() == PageLoadEvent::Started,
                },
            );
        })
        // `target=_blank` links and `window.open` stay inside the pane instead of
        // spawning stray native popup windows.
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https")
                && let Some(webview) = popup_app.get_webview(&popup_label)
            {
                let _ = webview.navigate(url);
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
    // which stacks them instead of overlaying them. Move them onto an overlay.
    #[cfg(target_os = "linux")]
    webview
        .with_webview(move |pv| gtk_layer::adopt(&pv.inner(), bounds))
        .map_err(|e| e.to_string())?;

    Ok(webview)
}

/// Create the pane's webview at `url` if it does not exist yet, then move it
/// to `bounds` and show it. An existing webview keeps its current page.
#[tauri::command]
pub async fn browser_show(
    app: AppHandle,
    pane_id: String,
    url: String,
    bounds: Bounds,
) -> Result<(), String> {
    let bounds = sanitize_bounds(bounds);
    let webview = match webview_for(&app, &pane_id) {
        Some(webview) => webview,
        None => create(&app, &pane_id, parse_browser_url(&url)?, bounds)?,
    };
    place(&webview, bounds)?;
    webview.show().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn browser_set_bounds(
    app: AppHandle,
    pane_id: String,
    bounds: Bounds,
) -> Result<(), String> {
    match webview_for(&app, &pane_id) {
        Some(webview) => place(&webview, sanitize_bounds(bounds)),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_hide(app: AppHandle, pane_id: String) -> Result<(), String> {
    match webview_for(&app, &pane_id) {
        Some(webview) => webview.hide().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_navigate(app: AppHandle, pane_id: String, url: String) -> Result<(), String> {
    let url = parse_browser_url(&url)?;
    match webview_for(&app, &pane_id) {
        Some(webview) => webview.navigate(url).map_err(|e| e.to_string()),
        None => Err("browser pane is not open".into()),
    }
}

#[tauri::command]
pub async fn browser_reload(app: AppHandle, pane_id: String) -> Result<(), String> {
    match webview_for(&app, &pane_id) {
        Some(webview) => webview.reload().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_go_back(app: AppHandle, pane_id: String) -> Result<(), String> {
    match webview_for(&app, &pane_id) {
        Some(webview) => webview.eval("history.back()").map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn browser_go_forward(app: AppHandle, pane_id: String) -> Result<(), String> {
    match webview_for(&app, &pane_id) {
        Some(webview) => webview.eval("history.forward()").map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// Destroy the pane's webview, if any. Called when a pane or Workspace is removed.
pub fn close_for_panes<R: Runtime>(app: &AppHandle<R>, pane_ids: Vec<String>) {
    let app = app.clone();
    // Off the command thread: sync commands run on the main thread.
    tauri::async_runtime::spawn(async move {
        for pane_id in pane_ids {
            if let Some(webview) = webview_for(&app, &pane_id) {
                let _ = webview.close();
            }
        }
    });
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
    fn label_is_prefixed_and_only_uses_allowed_characters() {
        assert_eq!(label_for("pane-1"), "browser-pane-1");
        assert_eq!(label_for("a b/c:d.e"), "browser-a_b_c_d_e");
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
}
