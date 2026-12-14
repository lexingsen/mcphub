//! mcphub-server：本地回环 HTTP 服务（鉴权、CSRF、SSE、命令分发、内嵌前端）。

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use hmac::{Hmac, Mac};
use mcphub_app::AppService;
use mcphub_core::{ApiError, ErrorCode};
use rust_embed::RustEmbed;
use serde_json::{json, Value};
use sha2::Sha256;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{once, StreamExt};

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE: &str = "mcphub_session";

#[derive(Clone)]
pub struct AuthConfig {
    /// 随机访问令牌（每次启动重新生成）。
    pub token: String,
    /// 会话 Cookie 的期望值（HMAC）。
    pub session_value: String,
    /// 开发模式额外允许的 Origin（如 Vite dev server）。
    pub dev_origins: Vec<String>,
}

impl AuthConfig {
    pub fn new(token: String, dev_origins: Vec<String>) -> Self {
        let mut mac = HmacSha256::new_from_slice(token.as_bytes()).expect("hmac key");
        mac.update(b"mcphub-session-v1");
        let session_value = hex::encode(mac.finalize().into_bytes());
        Self { token, session_value, dev_origins }
    }
}

pub struct ServerState {
    pub svc: Arc<AppService>,
    pub auth: AuthConfig,
    pub port: u16,
    pub shutdown: Arc<Notify>,
}

#[derive(RustEmbed)]
#[folder = "../../src/dist"]
struct Assets;

fn ct_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn parse_cookies(req: &Request) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(h) = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in h.split(';') {
            let part = part.trim();
            if let Some((k, v)) = part.split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

fn cookie_valid(req: &Request, st: &ServerState) -> bool {
    parse_cookies(req)
        .iter()
        .any(|(k, v)| k == SESSION_COOKIE && ct_eq(v, &st.auth.session_value))
}

fn bearer_valid(req: &Request, st: &ServerState) -> bool {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|t| ct_eq(t.trim(), &st.auth.token))
        .unwrap_or(false)
}

fn host_allowed(host_header: Option<&str>, uri: &Uri) -> bool {
    let host_raw = match host_header {
        Some(h) if !h.trim().is_empty() => h.trim().to_string(),
        _ => match uri.authority() {
            Some(a) => a.as_str().to_string(),
            None => return false,
        },
    };
    let host = if let Some(rest) = host_raw.strip_prefix('[') {
        match rest.split_once(']') {
            Some((h, _)) => h.to_string(),
            None => return false,
        }
    } else {
        host_raw.split(':').next().unwrap_or("").to_string()
    };
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn origin_allowed(origin: &str, st: &ServerState) -> bool {
    let o = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    let port = st.port;
    let same = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        format!("http://[::1]:{port}"),
    ];
    if same.iter().any(|x| x == &o) {
        return true;
    }
    st.auth.dev_origins.iter().any(|d| d.trim().trim_end_matches('/').to_ascii_lowercase() == o)
}

fn error_envelope(err: &ApiError) -> Response {
    (StatusCode::OK, Json(json!({ "ok": false, "error": err }))).into_response()
}

fn plain_error(status: StatusCode, code: ErrorCode, message: &str) -> Response {
    let err = ApiError::new(code, message);
    (status, Json(json!({ "ok": false, "error": err }))).into_response()
}

fn apply_security_headers(resp: &mut Response) {
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        ),
    );
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin"));
    h.insert(HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}

async fn guard(State(st): State<Arc<ServerState>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();

    // 1) Host 校验（防 DNS rebinding）
    let host_header = req.headers().get(header::HOST).and_then(|v| v.to_str().ok());
    if !host_allowed(host_header, req.uri()) {
        let mut resp = plain_error(StatusCode::FORBIDDEN, ErrorCode::Forbidden, "Host 头不被允许（仅支持本机回环地址）");
        apply_security_headers(&mut resp);
        return resp;
    }

    let is_api = path.starts_with("/api/");
    let is_command = path.starts_with("/api/v1/commands/");
    let is_events = path == "/api/v1/events";
    let is_public = path == "/api/v1/healthz" || path == "/api/v1/app_info" || path == "/auth";

    if (is_command || is_events) && !is_public {
        let bearer = bearer_valid(&req, &st);
        let cookie = cookie_valid(&req, &st);
        if !bearer && !cookie {
            let mut resp = plain_error(StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized, "未登录：请通过启动时打印的带令牌链接访问");
            apply_security_headers(&mut resp);
            return resp;
        }
        // 变更类请求的 CSRF 校验（Cookie 会话）
        if method == Method::POST && !bearer {
            let csrf_ok = req
                .headers()
                .get("x-mcphub-csrf")
                .and_then(|v| v.to_str().ok())
                .map(|v| v == "1")
                .unwrap_or(false);
            let ct_ok = req
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.to_ascii_lowercase().starts_with("application/json"))
                .unwrap_or(false);
            let origin_ok = match req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
                Some(o) => origin_allowed(o, &st),
                None => true,
            };
            // 额外的跨站信号
            let site_ok = match req.headers().get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
                Some(s) => s == "same-origin" || s == "same-site" || s == "none",
                None => true,
            };
            if !(csrf_ok && ct_ok && origin_ok && site_ok) {
                let mut resp = plain_error(StatusCode::FORBIDDEN, ErrorCode::Forbidden, "CSRF 校验失败：缺少 X-MCPhub-CSRF 头、Content-Type 非 JSON 或来源不被允许");
                apply_security_headers(&mut resp);
                return resp;
            }
        }
    }

    let mut resp = next.run(req).await;
    if is_api {
        apply_security_headers(&mut resp);
    }
    resp
}

async fn healthz(State(st): State<Arc<ServerState>>) -> Json<Value> {
    Json(json!({ "ok": true, "name": "MCPhub", "version": st.svc.version }))
}

async fn app_info(State(st): State<Arc<ServerState>>, req: Request) -> Json<Value> {
    let authenticated = bearer_valid(&req, &st) || cookie_valid(&req, &st);
    Json(json!({
        "name": "MCPhub",
        "version": st.svc.version,
        "os": st.svc.host.os,
        "arch": st.svc.host.arch,
        "authRequired": true,
        "authenticated": authenticated,
    }))
}

async fn auth_handler(State(st): State<Arc<ServerState>>, uri: Uri) -> Response {
    let token = uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "token")
        .map(|(_, v)| percent_decode(v))
        .unwrap_or_default();
    if token.is_empty() || !ct_eq(&token, &st.auth.token) {
        let html = "<!doctype html><meta charset=\"utf-8\"><title>MCPhub</title><body style=\"font-family:system-ui;padding:40px\"><h2>访问令牌无效或已过期</h2><p>请使用 mcphub 启动时终端打印的完整链接重新访问（令牌每次启动都会重新生成）。</p></body>";
        return (StatusCode::UNAUTHORIZED, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    }
    let cookie = format!("{SESSION_COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000", st.auth.session_value);
    let mut resp = (StatusCode::FOUND, [(header::LOCATION, "/")]).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn command_handler(State(st): State<Arc<ServerState>>, Path(name): Path<String>, body: bytes::Bytes) -> Response {
    let parsed: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice::<Value>(&body) {
            Ok(v) => v,
            Err(e) => {
                return error_envelope(&ApiError::new(ErrorCode::InvalidInput, format!("请求体不是合法 JSON：{e}")));
            }
        }
    };
    let args = match parsed.as_object() {
        Some(obj) if obj.contains_key("args") => obj.get("args").cloned().unwrap_or(json!({})),
        _ => parsed,
    };
    if name == "server_shutdown" {
        let st2 = st.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            st2.shutdown.notify_waiters();
        });
        return Json(json!({ "ok": true, "result": { "shuttingDown": true } })).into_response();
    }
    match mcphub_app::dispatch(&st.svc, &name, args).await {
        Ok(result) => Json(json!({ "ok": true, "result": result })).into_response(),
        Err(error) => error_envelope(&error),
    }
}

async fn sse_handler(State(st): State<Arc<ServerState>>) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = st.svc.events.subscribe();
    let live = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(v) => Some(Ok::<Event, Infallible>(Event::default().event("change").data(v.to_string()))),
        Err(_) => None,
    });
    let hello = once(Ok::<Event, Infallible>(Event::default().event("hello").data("{}")));
    Sse::new(hello.chain(live)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
}

// ---------- 静态资源 ----------

fn asset_response(path: &str) -> Option<Response> {
    if path.split('/').any(|seg| seg == ".." || seg.contains('\\')) {
        return None;
    }
    let file = Assets::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let body = Body::from(file.data.into_owned());
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime.as_ref())
        .header(header::CACHE_CONTROL, cache)
        .body(body)
        .ok()?;
    if mime.as_ref().starts_with("text/html") {
        resp.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
            ),
        );
        resp.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        resp.headers_mut().insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        resp.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    Some(resp)
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(resp) = asset_response(path) {
        return resp;
    }
    // SPA 回退：无扩展名的路径交给前端路由
    if !path.contains('.') {
        if let Some(resp) = asset_response("index.html") {
            return resp;
        }
    }
    let html = "<!doctype html><meta charset=\"utf-8\"><title>MCPhub</title><body style=\"font-family:system-ui;padding:40px\"><h2>前端资源尚未构建</h2><p>请在 src/ 目录执行 <code>npm install &amp;&amp; npm run build</code> 后重新编译 mcphub。</p></body>";
    (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

pub fn build_router(st: Arc<ServerState>) -> Router {
    let api = Router::new()
        .route("/api/v1/healthz", get(healthz))
        .route("/api/v1/app_info", post(app_info).get(app_info))
        .route("/auth", get(auth_handler))
        .route("/api/v1/events", get(sse_handler))
        .route("/api/v1/commands/{name}", post(command_handler))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024));
    api.fallback(static_handler)
        .layer(middleware::from_fn_with_state(st.clone(), guard))
        .with_state(st)
}

/// 启动 HTTP 服务，直到 `shutdown` 被触发。
pub async fn serve(st: Arc<ServerState>, listener: TcpListener) -> anyhow::Result<()> {
    let app = build_router(st.clone());
    let shutdown = st.shutdown.clone();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.notified().await;
        })
        .await?;
    Ok(())
}

/// 生成可供测试/CLI 使用的辅助：检查 Origin 是否允许（供 CLI 打印链接）。
pub fn loopback_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

#[allow(dead_code)]
fn _ensure_base64_linked() -> String {
    base64::engine::general_purpose::STANDARD.encode(b"")
}
