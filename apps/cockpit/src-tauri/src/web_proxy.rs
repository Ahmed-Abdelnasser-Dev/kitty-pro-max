use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tony_core::process::background_command;

const PROXY_PREFIX: &str = "/__p/";

#[derive(Clone)]
pub struct WebProxyServer {
    origin: String,
    last_upstream_origin: Arc<Mutex<Option<String>>>,
}

impl WebProxyServer {
    pub async fn start() -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let server = Self {
            origin: format!("http://127.0.0.1:{port}"),
            last_upstream_origin: Arc::new(Mutex::new(None)),
        };
        let loop_server = server.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let srv = loop_server.clone();
                tokio::spawn(async move {
                    let _ = srv.handle_connection(stream).await;
                });
            }
        });
        Ok(server)
    }

    #[must_use]
    pub fn origin(&self) -> &str {
        &self.origin
    }

    #[must_use]
    pub fn encode_target_url(proxy_origin: &str, target_url: &str) -> Option<String> {
        let parsed = tauri::Url::parse(target_url).ok()?;
        let scheme = parsed.scheme();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let host = parsed.host_str()?;
        let base_origin = match parsed.port() {
            Some(p) => format!("{scheme}://{host}:{p}"),
            None => format!("{scheme}://{host}"),
        };
        let encoded_origin = URL_SAFE_NO_PAD.encode(base_origin.as_bytes());
        let path = if parsed.path().is_empty() {
            "/"
        } else {
            parsed.path()
        };
        let mut out = format!("{proxy_origin}{PROXY_PREFIX}{encoded_origin}{path}");
        if let Some(q) = parsed.query() {
            out.push('?');
            out.push_str(q);
        }
        if let Some(frag) = parsed.fragment() {
            out.push('#');
            out.push_str(frag);
        }
        Some(out)
    }

    async fn handle_connection(&self, mut stream: TcpStream) -> anyhow::Result<()> {
        let Some(req) = read_http_request(&mut stream).await? else {
            return Ok(());
        };

        let Some((upstream_origin, upstream_url)) = self.resolve_upstream(&req) else {
            let body = render_error_html(
                "Invalid proxy request",
                "Expected an http:// or https:// target URL.",
            );
            write_http_response(&mut stream, 400, "Bad Request", &[], body.as_bytes()).await?;
            return Ok(());
        };

        if let Ok(mut guard) = self.last_upstream_origin.lock() {
            *guard = Some(upstream_origin.clone());
        }

        match fetch_upstream(&req, &upstream_origin, &upstream_url).await {
            Ok(resp) => {
                let is_html = resp.headers.iter().any(|(k, v)| {
                    k.eq_ignore_ascii_case("content-type")
                        && v.to_ascii_lowercase().contains("text/html")
                });

                let mut out_headers = Vec::new();
                for (name, value) in &resp.headers {
                    let lower = name.to_ascii_lowercase();
                    if matches!(
                        lower.as_str(),
                        "x-frame-options"
                            | "content-security-policy"
                            | "content-security-policy-report-only"
                            | "cross-origin-embedder-policy"
                            | "cross-origin-opener-policy"
                            | "cross-origin-resource-policy"
                            | "content-encoding"
                            | "content-length"
                            | "transfer-encoding"
                            | "connection"
                    ) {
                        continue;
                    }
                    if lower == "location" {
                        if let Some(rewritten) =
                            rewrite_location(&self.origin, &upstream_url, value)
                        {
                            out_headers.push((name.clone(), rewritten));
                        }
                        continue;
                    }
                    if lower == "set-cookie" {
                        out_headers.push((name.clone(), sanitize_set_cookie(value)));
                        continue;
                    }
                    out_headers.push((name.clone(), value.clone()));
                }

                let body = if is_html {
                    inject_proxy_bridge(&resp.body, &self.origin, &upstream_url)
                } else {
                    resp.body
                };

                write_http_response(
                    &mut stream,
                    resp.status_code,
                    &resp.reason,
                    &out_headers,
                    &body,
                )
                .await?;
            }
            Err(err) => {
                let html = render_error_html(&format!("Could not load {upstream_url}"), &err);
                write_http_response(&mut stream, 502, "Bad Gateway", &[], html.as_bytes()).await?;
            }
        }

        Ok(())
    }

    fn resolve_upstream(&self, req: &HttpRequest) -> Option<(String, String)> {
        if let Some(rest) = req.target.strip_prefix(PROXY_PREFIX) {
            let (b64, path_and_query) = match rest.find(['/', '?']) {
                Some(idx) => (&rest[..idx], &rest[idx..]),
                None => (rest, "/"),
            };
            let decoded = URL_SAFE_NO_PAD.decode(b64).ok()?;
            let origin = String::from_utf8(decoded).ok()?;
            if !origin.starts_with("http://") && !origin.starts_with("https://") {
                return None;
            }
            let normalized_path = if path_and_query.starts_with('?') {
                format!("/{path_and_query}")
            } else if path_and_query.is_empty() {
                "/".to_string()
            } else {
                path_and_query.to_string()
            };
            return Some((origin.clone(), format!("{origin}{normalized_path}")));
        }

        let origin = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
            .and_then(|(_, v)| extract_origin_from_referer(v))
            .or_else(|| {
                self.last_upstream_origin
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
            })?;

        let path = if req.target.starts_with('/') {
            req.target.as_str()
        } else {
            "/"
        };
        Some((origin.clone(), format!("{origin}{path}")))
    }
}

struct HttpRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct UpstreamResponse {
    status_code: u16,
    reason: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn extract_origin_from_referer(referer: &str) -> Option<String> {
    let parsed = tauri::Url::parse(referer).ok()?;
    let rest = parsed.path().strip_prefix(PROXY_PREFIX)?;
    let b64 = rest.split('/').next()?;
    let decoded = URL_SAFE_NO_PAD.decode(b64).ok()?;
    let origin = String::from_utf8(decoded).ok()?;
    if origin.starts_with("http://") || origin.starts_with("https://") {
        Some(origin)
    } else {
        None
    }
}

fn rewrite_location(proxy_origin: &str, upstream_url: &str, location: &str) -> Option<String> {
    let base = tauri::Url::parse(upstream_url).ok()?;
    let resolved = base.join(location.trim()).ok()?;
    WebProxyServer::encode_target_url(proxy_origin, resolved.as_str())
}

fn sanitize_set_cookie(raw: &str) -> String {
    raw.split(';')
        .map(str::trim)
        .filter(|part| {
            let lower = part.to_ascii_lowercase();
            lower != "secure" && !lower.starts_with("domain=")
        })
        .map(|part| {
            if part.eq_ignore_ascii_case("samesite=none") {
                "SameSite=Lax"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn inject_proxy_bridge(body: &[u8], proxy_origin: &str, upstream_url: &str) -> Vec<u8> {
    let html = String::from_utf8_lossy(body);
    let url_json = serde_json::to_string(upstream_url).unwrap_or_else(|_| "\"\"".into());
    let proxy_json = serde_json::to_string(proxy_origin).unwrap_or_else(|_| "\"\"".into());
    let script = format!(
        r#"<script>(function(){{
  var upstreamUrl = {url_json};
  var proxyOrigin = {proxy_json};
  function b64u(str) {{
    return btoa(unescape(encodeURIComponent(str))).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');
  }}
  function toProxy(target) {{
    try {{
      var u = new URL(target, upstreamUrl);
      if (u.protocol !== 'http:' && u.protocol !== 'https:') return target;
      return proxyOrigin + '/__p/' + b64u(u.origin) + u.pathname + u.search + u.hash;
    }} catch (_) {{ return target; }}
  }}
  function report() {{
    try {{ window.parent.postMessage({{ type: 'tony-webpage-nav', url: upstreamUrl, title: document.title || '' }}, '*'); }} catch (_) {{}}
  }}
  window.addEventListener('DOMContentLoaded', report);
  window.addEventListener('load', report);
  document.addEventListener('click', function(e) {{
    var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a) return;
    var href = a.getAttribute('href');
    if (!href || href.startsWith('#') || href.startsWith('javascript:')) return;
    e.preventDefault();
    window.location.assign(toProxy(href));
  }}, true);
}})();</script>"#
    );

    let lower = html.to_ascii_lowercase();
    if let Some(idx) = lower.find("<head")
        && let Some(gt) = lower[idx..].find('>')
    {
        let insert_at = idx + gt + 1;
        let mut out = String::with_capacity(html.len() + script.len());
        out.push_str(&html[..insert_at]);
        out.push_str(&script);
        out.push_str(&html[insert_at..]);
        return out.into_bytes();
    }
    let mut out = String::with_capacity(html.len() + script.len());
    out.push_str(&script);
    out.push_str(&html);
    out.into_bytes()
}

fn render_error_html(title: &str, detail: &str) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<!doctype html>
<html>
<head><meta charset="utf-8"><title>{}</title>
<style>
  body {{ margin:0; font-family: system-ui, sans-serif; background:#18181b; color:#e4e4e7; display:flex; align-items:center; justify-content:center; min-height:100vh; padding:24px; }}
  .card {{ max-width:520px; background:#111113; border:1px solid rgba(255,255,255,0.12); border-radius:10px; padding:20px 22px; }}
  h1 {{ margin:0 0 8px; font-size:15px; color:#fafafa; }}
  p {{ margin:0; font-size:13px; color:#a1a1aa; line-height:1.5; word-break:break-word; }}
</style>
</head>
<body><div class="card"><h1>{}</h1><p>{}</p></div></body>
</html>"#,
        esc(title),
        esc(title),
        esc(detail)
    )
}

async fn read_http_request(stream: &mut TcpStream) -> anyhow::Result<Option<HttpRequest>> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            anyhow::bail!("request headers too large");
        }
    };

    let header_text = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<usize>().unwrap_or(0);
            }
            headers.push((key, val));
        }
    }

    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_length);

    Ok(Some(HttpRequest {
        method,
        target,
        headers,
        body,
    }))
}

async fn fetch_upstream(
    req: &HttpRequest,
    upstream_origin: &str,
    upstream_url: &str,
) -> Result<UpstreamResponse, String> {
    let mut cmd = Command::from(background_command("curl"));
    cmd.args([
        "-sS",
        "-i",
        "--http1.1",
        "--compressed",
        "--noproxy",
        "localhost,127.0.0.1,::1,[::1]",
        "--max-time",
        "20",
        "-X",
        &req.method,
        "-A",
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15",
    ]);

    for (k, v) in &req.headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "accept" | "accept-language" | "content-type" | "cookie"
        ) {
            cmd.arg("-H").arg(format!("{k}: {v}"));
        }
    }
    cmd.arg("-H").arg(format!("Origin: {upstream_origin}"));
    cmd.arg("-H").arg(format!("Referer: {upstream_origin}/"));

    if !req.body.is_empty() {
        cmd.args(["--data-binary", "@-"]);
        cmd.stdin(std::process::Stdio::piped());
    } else {
        cmd.stdin(std::process::Stdio::null());
    }
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.arg(upstream_url);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start curl: {e}"))?;
    if !req.body.is_empty()
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin
            .write_all(&req.body)
            .await
            .map_err(|e| format!("writing request body: {e}"))?;
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("waiting for curl: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("curl exited with {}", output.status)
        } else {
            stderr
        });
    }

    parse_raw_http_response(&output.stdout)
}

fn parse_raw_http_response(raw: &[u8]) -> Result<UpstreamResponse, String> {
    let mut offset = 0usize;
    loop {
        let slice = &raw[offset..];
        let header_end = find_subsequence(slice, b"\r\n\r\n")
            .ok_or_else(|| "invalid upstream HTTP response".to_string())?;
        let header_block = String::from_utf8_lossy(&slice[..header_end]);
        let mut lines = header_block.split("\r\n");
        let status_line = lines.next().unwrap_or("HTTP/1.1 200 OK");
        let mut status_parts = status_line.splitn(3, ' ');
        let _proto = status_parts.next();
        let status_code = status_parts
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(200);
        let reason = status_parts.next().unwrap_or("OK").to_string();

        offset += header_end + 4;
        if (100..200).contains(&status_code) {
            continue;
        }

        let mut headers = Vec::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        return Ok(UpstreamResponse {
            status_code,
            reason,
            headers,
            body: raw[offset..].to_vec(),
        });
    }
}

async fn write_http_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> anyhow::Result<()> {
    let mut head = format!("HTTP/1.1 {status_code} {reason}\r\n");
    let has_ct = headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
    if !has_ct {
        head.push_str("Content-Type: text/html; charset=utf-8\r\n");
    }
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    head.push_str("Connection: close\r\n\r\n");

    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn proxy_strips_frame_blocking_headers_and_rewrites_redirects() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_port = upstream.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let req = read_http_request(&mut sock).await.unwrap().unwrap();
                    if req.target == "/redir" {
                        let resp = concat!(
                            "HTTP/1.1 302 Found\r\n",
                            "Location: /page\r\n",
                            "Content-Length: 0\r\n",
                            "Connection: close\r\n\r\n"
                        );
                        sock.write_all(resp.as_bytes()).await.unwrap();
                    } else {
                        let body = "<html><head><title>Hi</title></head><body>OK</body></html>";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: frame-ancestors 'none'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        sock.write_all(resp.as_bytes()).await.unwrap();
                    }
                });
            }
        });

        let proxy = WebProxyServer::start().await.unwrap();
        let target = format!("http://127.0.0.1:{upstream_port}/page");
        let proxied_url = WebProxyServer::encode_target_url(proxy.origin(), &target).unwrap();
        let parsed = tauri::Url::parse(&proxied_url).unwrap();

        let mut client = TcpStream::connect(format!("127.0.0.1:{}", parsed.port().unwrap()))
            .await
            .unwrap();
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            parsed.path()
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        client.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw);
        assert!(text.starts_with("HTTP/1.1 200 OK"), "got: {text}");
        assert!(!text.to_ascii_lowercase().contains("x-frame-options"));
        assert!(!text.to_ascii_lowercase().contains("frame-ancestors"));
        assert!(text.contains("tony-webpage-nav"));

        // Redirect test
        let redir_target = format!("http://127.0.0.1:{upstream_port}/redir");
        let redir_url = WebProxyServer::encode_target_url(proxy.origin(), &redir_target).unwrap();
        let redir_parsed = tauri::Url::parse(&redir_url).unwrap();
        let mut client2 = TcpStream::connect(format!("127.0.0.1:{}", redir_parsed.port().unwrap()))
            .await
            .unwrap();
        let req2 = format!(
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            redir_parsed.path()
        );
        client2.write_all(req2.as_bytes()).await.unwrap();
        let mut raw2 = Vec::new();
        client2.read_to_end(&mut raw2).await.unwrap();
        let text2 = String::from_utf8_lossy(&raw2);
        assert!(text2.starts_with("HTTP/1.1 302 Found"), "got: {text2}");
        assert!(text2.contains("/__p/"), "expected rewritten Location in: {text2}");
    }
}
