use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{
    AddDownloadRequest, ExtensionInterceptPayload, ExtensionPairRequestEvent, RpcBridgeStatus,
};
use anyhow::Result;
use axum::extract::{Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    HOST, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::{Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;
use url::Url;

pub type InterceptNotifyFn = Arc<dyn Fn(ExtensionInterceptPayload) + Send + Sync + 'static>;
pub type PairNotifyFn = Arc<dyn Fn(ExtensionPairRequestEvent) + Send + Sync + 'static>;
pub type ShowWindowNotifyFn = Arc<dyn Fn() + Send + Sync + 'static>;
pub type AsyncPauseAllFn =
    Arc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync + 'static>;

const PAIR_REQUEST_TTL_MS: i64 = 60_000;
const MAX_PENDING_PAIR_REQUESTS: usize = 8;

#[derive(Debug, Clone)]
struct PendingPairRequest {
    request_id: String,
    client_nonce: String,
    extension_origin: String,
    expires_at_ms: i64,
    approved: bool,
    rejected: bool,
}

#[derive(Clone)]
pub struct RpcState {
    pub manager: Arc<DownloadManager>,
    pub media: Arc<MediaEngine>,
    pub on_intercept: InterceptNotifyFn,
    pub on_pair_request: Arc<Mutex<Option<PairNotifyFn>>>,
    pub on_show_window: Arc<Mutex<Option<ShowWindowNotifyFn>>>,
    pub on_pause_all_queues: Arc<Mutex<Option<AsyncPauseAllFn>>>,
    pair_requests: Arc<Mutex<Vec<PendingPairRequest>>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestBody {
    pub client_nonce: String,
    #[serde(default)]
    pub browser_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairClaimBody {
    pub request_id: String,
    pub client_nonce: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchLinksBody {
    pub items: Vec<ExtensionInterceptPayload>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickControlBody {
    pub action: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResponse {
    pub ok: bool,
    pub authenticated: bool,
    pub version: &'static str,
    pub auto_capture_min_size_bytes: u64,
    pub enabled: bool,
}

struct RunningRpcHandle {
    bound_port: Option<u16>,
    configured_port: u16,
    last_error: Option<String>,
    shutdown_tx: Option<watch::Sender<bool>>,
}

/// Manages the lifecycle of the localhost RPC bridge server, supporting live port rebinding
/// and real-time status reporting for the UI.
pub struct RpcServerController {
    runtime: Mutex<RunningRpcHandle>,
    state: RpcState,
}

impl RpcServerController {
    pub fn new(
        manager: Arc<DownloadManager>,
        media: Arc<MediaEngine>,
        on_intercept: InterceptNotifyFn,
    ) -> Arc<Self> {
        let configured_port = manager.get_settings().rpc_port;
        Arc::new(Self {
            runtime: Mutex::new(RunningRpcHandle {
                bound_port: None,
                configured_port,
                last_error: None,
                shutdown_tx: None,
            }),
            state: RpcState {
                manager,
                media,
                on_intercept,
                on_pair_request: Arc::new(Mutex::new(None)),
                on_show_window: Arc::new(Mutex::new(None)),
                on_pause_all_queues: Arc::new(Mutex::new(None)),
                pair_requests: Arc::new(Mutex::new(Vec::new())),
            },
        })
    }

    pub fn set_pause_all_queues_listener<F, Fut>(&self, cb: F)
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        *self.state.on_pause_all_queues.lock() = Some(Arc::new(move || Box::pin(cb())));
    }

    pub fn set_pair_request_listener<F>(&self, cb: F)
    where
        F: Fn(ExtensionPairRequestEvent) + Send + Sync + 'static,
    {
        *self.state.on_pair_request.lock() = Some(Arc::new(cb));
    }

    pub fn set_show_window_listener<F>(&self, cb: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        *self.state.on_show_window.lock() = Some(Arc::new(cb));
    }

    /// Approves a pending extension pairing request and returns its extension origin
    /// so the Desktop host can automatically whitelist it in the Native Messaging manifest.
    pub fn approve_pairing(&self, request_id: &str) -> Option<String> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut list = self.state.pair_requests.lock();
        list.retain(|r| r.expires_at_ms > now);
        if let Some(req) = list.iter_mut().find(|r| r.request_id == request_id && !r.rejected) {
            req.approved = true;
            return Some(req.extension_origin.clone());
        }
        None
    }

    /// Rejects a pending extension pairing request.
    pub fn reject_pairing(&self, request_id: &str) {
        let mut list = self.state.pair_requests.lock();
        if let Some(req) = list.iter_mut().find(|r| r.request_id == request_id) {
            req.rejected = true;
            req.approved = false;
        }
    }

    pub fn status(&self) -> RpcBridgeStatus {
        let rt = self.runtime.lock();
        RpcBridgeStatus {
            running: rt.bound_port.is_some(),
            bound_port: rt.bound_port,
            configured_port: rt.configured_port,
            error: rt.last_error.clone(),
        }
    }

    /// Starts or gracefully rebinds the localhost RPC server onto `127.0.0.1:<port>` (plus best-effort `[::1]:<port>`).
    /// CRITICAL FIX (H-12): Binds the new port BEFORE shutting down the previous listener so a failed rebind
    /// (e.g. port already in use) NEVER leaves the running extension bridge dead!
    pub async fn start_or_rebind(&self, port: u16) -> Result<SocketAddr> {
        if port < 1024 && port != 0 {
            let msg = format!("Invalid RPC port {port}: must be in 1024..=65535");
            let mut rt = self.runtime.lock();
            rt.last_error = Some(msg.clone());
            anyhow::bail!(msg);
        }

        // If already bound to the exact requested port, keep running
        {
            let rt = self.runtime.lock();
            if port != 0 && rt.bound_port == Some(port) {
                return Ok(SocketAddr::from(([127, 0, 0, 1], port)));
            }
        }

        // 1. Bind NEW listener first (without killing the previous working server if bind fails!)
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(err) => {
                let msg = format!("Could not bind 127.0.0.1:{port}: {err}");
                let mut rt = self.runtime.lock();
                rt.last_error = Some(msg.clone());
                anyhow::bail!(msg);
            }
        };

        let local_addr = listener.local_addr()?;
        let bound_port = local_addr.port();

        // Best-effort IPv6 loopback dual-stack listener so `http://localhost:<port>` works even when OS resolves ::1 first
        let ipv6_listener = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, bound_port)))
            .await
            .ok();

        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        // 2. Swap handle atomically and gracefully shut down the OLD listener
        let prev_tx = {
            let mut rt = self.runtime.lock();
            rt.bound_port = Some(bound_port);
            rt.configured_port = if port == 0 { bound_port } else { port };
            rt.last_error = None;
            rt.shutdown_tx.replace(shutdown_tx)
        };
        if let Some(tx) = prev_tx {
            let _ = tx.send(true);
        }

        let router_v4 = build_rpc_router(self.state.clone());
        let mut rx_v4 = shutdown_rx.clone();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router_v4)
                .with_graceful_shutdown(async move {
                    while !*rx_v4.borrow() {
                        if rx_v4.changed().await.is_err() {
                            std::future::pending::<()>().await;
                        }
                    }
                })
                .await;
        });

        if let Some(v6_listener) = ipv6_listener {
            let router_v6 = build_rpc_router(self.state.clone());
            let mut rx_v6 = shutdown_rx;
            tokio::spawn(async move {
                let _ = axum::serve(v6_listener, router_v6)
                    .with_graceful_shutdown(async move {
                        while !*rx_v6.borrow() {
                            if rx_v6.changed().await.is_err() {
                                std::future::pending::<()>().await;
                            }
                        }
                    })
                    .await;
            });
        }

        Ok(local_addr)
    }

    /// Gracefully stops the running RPC HTTP listener(s), if any.
    pub async fn stop(&self) {
        let prev_tx = {
            let mut rt = self.runtime.lock();
            rt.bound_port = None;
            rt.shutdown_tx.take()
        };
        if let Some(tx) = prev_tx {
            let _ = tx.send(true);
        }
    }
}

/// Constant-time string equality (fails closed on empty expected value).
fn constant_time_eq(provided: &str, expected: &str) -> bool {
    let a = provided.as_bytes();
    let b = expected.as_bytes();
    if b.is_empty() || a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Constant-time token comparison. Fail-closed: an empty expected token ALWAYS rejects.
fn verify_token(headers: &HeaderMap, expected: &str) -> bool {
    let expected = expected.trim();
    if expected.is_empty() {
        return false;
    }
    let Some(provided) = headers
        .get("x-min-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    else {
        return false;
    };

    constant_time_eq(provided, expected)
}

fn is_allowed_host(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Strip optional :port (handling IPv6 [::1]:port)
    let bare = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        trimmed.split(':').next().unwrap_or("")
    };
    bare.eq_ignore_ascii_case("127.0.0.1")
        || bare.eq_ignore_ascii_case("localhost")
        || bare == "::1"
}

fn is_allowed_extension_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let rest = if let Some(r) = trimmed.strip_prefix("chrome-extension://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("moz-extension://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("extension://") {
        r
    } else {
        return false;
    };
    // Extension ID must be non-empty and contain only safe hostname chars (no path/query)
    !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_valid_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return false;
    }
    matches!(
        Url::parse(trimmed).map(|u| u.scheme().to_string()),
        Ok(ref s) if s == "http" || s == "https"
    )
}

/// Enforces Host (anti-DNS-rebinding), strict extension-only Origin/CORS, and Sec-Fetch-Site.
async fn security_guard_middleware(req: Request, next: Next) -> Response {
    let headers = req.headers();

    // 1. Validate Host header (blocks DNS rebinding attacks pointing attacker.com -> 127.0.0.1)
    if let Some(host_val) = headers.get(HOST).and_then(|v| v.to_str().ok()) {
        if !is_allowed_host(host_val) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "ok": false, "error": "Forbidden Host header" })),
            )
                .into_response();
        }
    }

    // 2. Validate Origin header (blocks all normal web origins: http://, https://, null, file://)
    let allowed_origin = match headers.get(ORIGIN) {
        Some(origin_hv) => {
            let origin_str = origin_hv.to_str().unwrap_or("");
            if !is_allowed_extension_origin(origin_str) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({ "ok": false, "error": "Forbidden cross-origin request" })),
                )
                    .into_response();
            }
            Some(origin_hv.clone())
        }
        None => {
            // If a browser sends Sec-Fetch-Site: cross-site / same-site without Origin, block it
            if let Some(sfs) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
                if sfs.eq_ignore_ascii_case("cross-site") || sfs.eq_ignore_ascii_case("same-site") {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "ok": false, "error": "Forbidden cross-site fetch" })),
                    )
                        .into_response();
                }
            }
            None
        }
    };

    // 3. Handle CORS preflight exclusively for validated extension origins
    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        if let Some(orig) = allowed_origin {
            let h = resp.headers_mut();
            h.insert(ACCESS_CONTROL_ALLOW_ORIGIN, orig);
            h.insert(
                ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, OPTIONS"),
            );
            h.insert(
                ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Content-Type, X-Min-Token"),
            );
            h.insert(VARY, HeaderValue::from_static("Origin"));
        }
        return resp;
    }

    let mut resp = next.run(req).await;
    if let Some(orig) = allowed_origin {
        let h = resp.headers_mut();
        h.insert(ACCESS_CONTROL_ALLOW_ORIGIN, orig);
        h.insert(VARY, HeaderValue::from_static("Origin"));
    }
    resp
}

pub fn build_rpc_router(state: RpcState) -> Router {
    Router::new()
        .route("/api/v1/ping", get(ping_handler))
        .route("/api/v1/status", get(status_handler))
        .route("/api/v1/intercept", post(intercept_handler))
        .route("/api/v1/batch", post(batch_handler))
        .route("/api/v1/control", post(control_handler))
        .route("/api/v1/pair/request", post(pair_request_handler))
        .route("/api/v1/pair/claim", post(pair_claim_handler))
        .layer(middleware::from_fn(security_guard_middleware))
        .with_state(state)
}

pub async fn spawn_rpc_bridge_server(
    port: u16,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    on_intercept: InterceptNotifyFn,
) -> Result<SocketAddr> {
    let controller = RpcServerController::new(manager, media, on_intercept);
    let addr = controller.start_or_rebind(port).await?;
    // Detach shutdown sender so standalone server (used in tests) keeps serving
    let _ = controller.runtime.lock().shutdown_tx.take();
    Ok(addr)
}

async fn ping_handler(headers: HeaderMap, State(st): State<RpcState>) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "ok": false,
                "authenticated": false,
                "version": env!("CARGO_PKG_VERSION"),
                "enabled": false,
                "error": "Invalid X-Min-Token"
            })),
        );
    }

    (
        StatusCode::OK,
        Json(json!(PingResponse {
            ok: true,
            authenticated: true,
            version: env!("CARGO_PKG_VERSION"),
            auto_capture_min_size_bytes: settings.auto_capture_min_size_bytes,
            enabled: true,
        })),
    )
}

async fn status_handler(headers: HeaderMap, State(st): State<RpcState>) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Invalid X-Min-Token" })),
        );
    }

    let tasks = st.manager.list_downloads();
    let mut total_speed_bps = 0u64;
    let mut active_count = 0usize;
    let light_tasks: Vec<serde_json::Value> = tasks
        .into_iter()
        .take(50)
        .map(|t| {
            if matches!(
                t.status,
                crate::models::TaskStatus::Downloading
                    | crate::models::TaskStatus::Probing
                    | crate::models::TaskStatus::MergingMedia
                    | crate::models::TaskStatus::VerifyingChecksum
            ) {
                active_count += 1;
                total_speed_bps = total_speed_bps.saturating_add(t.speed_bps);
            }
            json!({
                "id": t.id,
                "url": t.url,
                "fileName": t.file_name,
                "saveDir": t.save_dir,
                "totalBytes": t.total_bytes,
                "downloadedBytes": t.downloaded_bytes,
                "speedBps": t.speed_bps,
                "etaSeconds": t.eta_seconds,
                "status": t.status,
                "isMediaStream": t.is_media_stream,
                "errorMessage": t.error_message,
            })
        })
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "totalSpeedBps": total_speed_bps,
            "activeCount": active_count,
            "tasks": light_tasks,
        })),
    )
}

async fn intercept_handler(
    headers: HeaderMap,
    State(st): State<RpcState>,
    Json(payload): Json<ExtensionInterceptPayload>,
) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Invalid X-Min-Token" })),
        );
    }

    if !is_valid_http_url(&payload.url) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "URL must use http:// or https:// scheme" })),
        );
    }

    (st.on_intercept)(payload);
    (StatusCode::OK, Json(json!({ "ok": true })))
}

async fn batch_handler(
    headers: HeaderMap,
    State(st): State<RpcState>,
    Json(body): Json<BatchLinksBody>,
) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Invalid X-Min-Token" })),
        );
    }

    let mut added_count = 0usize;
    let mut skipped_count = 0usize;

    for item in body.items.into_iter().take(200) {
        if !is_valid_http_url(&item.url) {
            skipped_count += 1;
            continue;
        }
        let req = AddDownloadRequest {
            url: item.url.trim().to_string(),
            file_name: item.file_name,
            // Always enqueue as Paused so RPC batch never starts unconfirmed downloads silently
            // and never blocks the HTTP response waiting for 45s remote media probes!
            start_immediately: Some(false),
            referer: item.referer,
            user_agent: item.user_agent,
            cookies: item.cookies,
            is_media_stream: item.is_media_stream,
            sniffed_subtitles: item.sniffed_subtitles,
            ..Default::default()
        };
        match st.manager.add_download(req).await {
            Ok(_) => added_count += 1,
            Err(_) => skipped_count += 1,
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "addedCount": added_count,
            "skippedCount": skipped_count
        })),
    )
}

async fn control_handler(
    headers: HeaderMap,
    State(st): State<RpcState>,
    Json(body): Json<QuickControlBody>,
) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Invalid X-Min-Token" })),
        );
    }

    let res: Result<()> = match (body.action.as_str(), body.task_id.as_deref()) {
        ("show_window", _) => {
            if let Some(cb) = st.on_show_window.lock().clone() {
                cb();
            }
            Ok(())
        }
        ("pause_all", _) => {
            let pause_cb = st.on_pause_all_queues.lock().clone();
            if let Some(cb) = pause_cb {
                cb().await;
            }
            st.media.cancel_all_media_tasks(CancelReason::Pause).await;
            st.manager.pause_all().await
        }
        ("resume_all", _) => {
            let http_res = st.manager.resume_all().await;
            st.media
                .resume_all_paused_media(Arc::clone(&st.manager))
                .await;
            http_res
        }
        ("pause", Some(id)) if !id.trim().is_empty() => {
            if st
                .manager
                .get_task(id)
                .map(|t| t.is_media_stream)
                .unwrap_or(false)
            {
                st.media
                    .cancel_media_task_and_wait(id, CancelReason::Pause)
                    .await;
                Ok(())
            } else {
                st.manager.pause_download(id).await.map(|_| ())
            }
        }
        ("resume", Some(id)) if !id.trim().is_empty() => {
            if st
                .manager
                .get_task(id)
                .map(|t| t.is_media_stream)
                .unwrap_or(false)
            {
                st.media
                    .resume_existing_media_task(Arc::clone(&st.manager), id)
                    .await
                    .map(|_| ())
            } else {
                st.manager.resume_download(id).await.map(|_| ())
            }
        }
        ("cancel", Some(id)) if !id.trim().is_empty() => {
            st.media
                .cancel_media_task_and_wait(id, CancelReason::Delete)
                .await;
            st.manager.delete_download(id, false).await
        }
        ("open_folder", Some(id)) if !id.trim().is_empty() => {
            if let Some(task) = st.manager.get_task(id) {
                let dir = Path::new(&task.save_dir);
                let file = dir.join(&task.file_name);
                crate::win_native::reveal_in_explorer(&file, dir)
            } else {
                Err(anyhow::anyhow!("Task not found: {id}"))
            }
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": format!("Unsupported control action: {}", body.action) })),
            );
        }
    };

    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string() })),
        ),
    }
}

fn extract_validated_extension_origin(headers: &HeaderMap) -> Option<String> {
    let origin = headers.get(ORIGIN)?.to_str().ok()?.trim();
    if !is_allowed_extension_origin(origin) {
        return None;
    }
    Some(origin.to_string())
}

fn extract_extension_id(origin: &str) -> Option<String> {
    let rest = origin
        .strip_prefix("chrome-extension://")
        .or_else(|| origin.strip_prefix("moz-extension://"))
        .or_else(|| origin.strip_prefix("extension://"))?
        .trim_end_matches('/');
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Initiates a Desktop-confirmed 1-click pairing session strictly for browser extension origins.
async fn pair_request_handler(
    headers: HeaderMap,
    State(st): State<RpcState>,
    Json(body): Json<PairRequestBody>,
) -> impl IntoResponse {
    let Some(ext_origin) = extract_validated_extension_origin(&headers) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "ok": false,
                "error": "Pairing requires a valid browser extension Origin header"
            })),
        );
    };

    let nonce = body.client_nonce.trim();
    if nonce.len() < 16 || nonce.len() > 128 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid clientNonce length" })),
        );
    }

    let now = chrono::Utc::now().timestamp_millis();
    let expires_at_ms = now + PAIR_REQUEST_TTL_MS;
    let request_id = uuid::Uuid::new_v4().to_string();
    let extension_id = extract_extension_id(&ext_origin);
    let browser_name = body
        .browser_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(48).collect::<String>())
        .unwrap_or_else(|| {
            if ext_origin.starts_with("moz-extension://") {
                "Firefox".to_string()
            } else {
                "Chrome / Edge".to_string()
            }
        });

    let event = ExtensionPairRequestEvent {
        request_id: request_id.clone(),
        extension_origin: ext_origin.clone(),
        extension_id: extension_id.clone(),
        browser_name: browser_name.clone(),
        expires_at_ms,
    };

    {
        let mut list = st.pair_requests.lock();
        list.retain(|r| r.expires_at_ms > now && !r.rejected);
        // Replace any older pending request from the same extension origin
        list.retain(|r| r.extension_origin != ext_origin);
        if list.len() >= MAX_PENDING_PAIR_REQUESTS {
            list.remove(0);
        }
        list.push(PendingPairRequest {
            request_id: request_id.clone(),
            client_nonce: nonce.to_string(),
            extension_origin: ext_origin,
            expires_at_ms,
            approved: false,
            rejected: false,
        });
    }

    if let Some(cb) = st.on_pair_request.lock().clone() {
        cb(event);
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "requestId": request_id,
            "expiresAtMs": expires_at_ms,
        })),
    )
}

/// Polls/claims an approved pairing request once. Verifies matching extension origin & clientNonce,
/// then immediately burns the request so the token can only be claimed once.
async fn pair_claim_handler(
    headers: HeaderMap,
    State(st): State<RpcState>,
    Json(body): Json<PairClaimBody>,
) -> impl IntoResponse {
    let Some(ext_origin) = extract_validated_extension_origin(&headers) else {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "status": "forbidden" })),
        );
    };

    let now = chrono::Utc::now().timestamp_millis();
    let claim_result: Result<bool, &'static str> = {
        let mut list = st.pair_requests.lock();
        list.retain(|r| r.expires_at_ms > now);
        if let Some(pos) = list.iter().position(|r| r.request_id == body.request_id) {
            let entry = &list[pos];
            if entry.extension_origin != ext_origin
                || !constant_time_eq(body.client_nonce.trim(), &entry.client_nonce)
            {
                Err("mismatch")
            } else if entry.rejected {
                list.remove(pos);
                Err("rejected")
            } else if entry.approved {
                // Consume immediately (one-time-use)
                list.remove(pos);
                Ok(true)
            } else {
                Ok(false)
            }
        } else {
            Err("expired")
        }
    };

    match claim_result {
        Ok(true) => {
            let settings = st.manager.get_settings();
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "status": "approved",
                    "port": settings.rpc_port,
                    "token": settings.rpc_token,
                    "version": env!("CARGO_PKG_VERSION"),
                    "autoCaptureMinSizeBytes": settings.auto_capture_min_size_bytes,
                })),
            )
        }
        Ok(false) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "status": "pending",
            })),
        ),
        Err(reason) => (
            StatusCode::OK,
            Json(json!({
                "ok": false,
                "status": reason,
            })),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Database;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn test_rpc_bridge_security_auth_origin_host_and_intercept() {
        let db = Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let token = manager.get_settings().rpc_token;
        assert!(token.len() >= 32, "RPC token must be randomly generated");
        assert_ne!(token, crate::models::LEGACY_STATIC_RPC_TOKEN);

        let hit_count = Arc::new(AtomicUsize::new(0));
        let hc = Arc::clone(&hit_count);

        let addr = spawn_rpc_bridge_server(
            0,
            Arc::clone(&manager),
            Arc::clone(&media),
            Arc::new(move |_payload| {
                hc.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .await
        .unwrap();

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // 1. Ping WITHOUT token must fail closed with 401
        let unauth_ping = client.get(format!("{base}/api/v1/ping")).send().await.unwrap();
        assert_eq!(unauth_ping.status(), StatusCode::UNAUTHORIZED);

        // 2. Ping WITH valid token succeeds
        let auth_ping = client
            .get(format!("{base}/api/v1/ping"))
            .header("X-Min-Token", &token)
            .send()
            .await
            .unwrap();
        assert_eq!(auth_ping.status(), StatusCode::OK);

        // 3. Cross-origin webpage request MUST be blocked with 403 even with valid token
        let evil_origin = client
            .get(format!("{base}/api/v1/status"))
            .header("X-Min-Token", &token)
            .header("Origin", "https://evil.example.com")
            .send()
            .await
            .unwrap();
        assert_eq!(evil_origin.status(), StatusCode::FORBIDDEN);

        // 4. DNS rebinding Host header MUST be blocked with 403
        let rebind_host = client
            .get(format!("{base}/api/v1/status"))
            .header("X-Min-Token", &token)
            .header("Host", "rebind.evil.com:46890")
            .send()
            .await
            .unwrap();
        assert_eq!(rebind_host.status(), StatusCode::FORBIDDEN);

        // 5. Extension origin is allowed and gets matching CORS header
        let ext_origin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
        let ext_resp = client
            .get(format!("{base}/api/v1/status"))
            .header("X-Min-Token", &token)
            .header("Origin", ext_origin)
            .send()
            .await
            .unwrap();
        assert_eq!(ext_resp.status(), StatusCode::OK);
        assert_eq!(
            ext_resp
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some(ext_origin)
        );

        // 6. Intercept rejects non-http/dash-prefixed URLs (prevents yt-dlp arg injection)
        let bad_url_resp = client
            .post(format!("{base}/api/v1/intercept"))
            .header("X-Min-Token", &token)
            .json(&json!({ "url": "--config-locations=evil.conf", "isMediaStream": true }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_url_resp.status(), StatusCode::BAD_REQUEST);
        assert_eq!(hit_count.load(Ordering::SeqCst), 0);

        // 7. Intercept with valid https URL succeeds
        let ok_resp = client
            .post(format!("{base}/api/v1/intercept"))
            .header("X-Min-Token", &token)
            .json(&json!({
                "url": "https://cdn.example.com/archive.zip",
                "fileName": "archive.zip"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(ok_resp.status(), StatusCode::OK);
        assert_eq!(hit_count.load(Ordering::SeqCst), 1);

        // 8. Control with invalid action returns 400 Bad Request
        let bad_ctrl = client
            .post(format!("{base}/api/v1/control"))
            .header("X-Min-Token", &token)
            .json(&json!({ "action": "bogus_action" }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_ctrl.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn test_rpc_one_click_pairing_requires_extension_origin_and_desktop_approval() {
        let db = Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let expected_token = manager.get_settings().rpc_token;

        let controller = RpcServerController::new(
            Arc::clone(&manager),
            Arc::clone(&media),
            Arc::new(|_| {}),
        );
        let addr = controller.start_or_rebind(0).await.unwrap();
        let client = reqwest::Client::new();
        let base = format!("http://{addr}");
        let ext_origin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
        let nonce = "client-nonce-1234567890abcdef";

        // 1. Pairing without extension Origin header must be forbidden
        let no_orig = client
            .post(format!("{base}/api/v1/pair/request"))
            .json(&json!({ "clientNonce": nonce }))
            .send()
            .await
            .unwrap();
        assert_eq!(no_orig.status(), StatusCode::FORBIDDEN);

        // 2. Pairing from valid extension origin creates pending request
        let req_resp: serde_json::Value = client
            .post(format!("{base}/api/v1/pair/request"))
            .header("Origin", ext_origin)
            .json(&json!({ "clientNonce": nonce, "browserName": "Chrome" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(req_resp["ok"], true);
        let req_id = req_resp["requestId"].as_str().unwrap().to_string();

        // 3. Before Desktop approval, claim returns pending (NO token leaked)
        let pending: serde_json::Value = client
            .post(format!("{base}/api/v1/pair/claim"))
            .header("Origin", ext_origin)
            .json(&json!({ "requestId": req_id, "clientNonce": nonce }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(pending["status"], "pending");
        assert!(pending.get("token").is_none());

        // 4. Wrong nonce or wrong extension origin cannot claim even after approval
        assert_eq!(
            controller.approve_pairing(&req_id),
            Some(ext_origin.to_string())
        );
        let wrong_nonce: serde_json::Value = client
            .post(format!("{base}/api/v1/pair/claim"))
            .header("Origin", ext_origin)
            .json(&json!({ "requestId": req_id, "clientNonce": "wrong-nonce-1234567890" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(wrong_nonce["ok"], false);
        assert_eq!(wrong_nonce["status"], "mismatch");

        // 5. Valid claim returns token once and burns the pairing session
        let approved: serde_json::Value = client
            .post(format!("{base}/api/v1/pair/claim"))
            .header("Origin", ext_origin)
            .json(&json!({ "requestId": req_id, "clientNonce": nonce }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(approved["ok"], true);
        assert_eq!(approved["status"], "approved");
        assert_eq!(approved["token"], expected_token);

        // 6. Replay claim fails because session was burned
        let replay: serde_json::Value = client
            .post(format!("{base}/api/v1/pair/claim"))
            .header("Origin", ext_origin)
            .json(&json!({ "requestId": req_id, "clientNonce": nonce }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(replay["ok"], false);
        assert_eq!(replay["status"], "expired");

        controller.stop().await;
    }
}
