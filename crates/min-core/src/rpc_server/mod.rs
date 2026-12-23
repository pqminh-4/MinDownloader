use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{AddDownloadRequest, ExtensionInterceptPayload, RpcBridgeStatus};
use crate::scheduler::QueueScheduler;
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
pub type ShowWindowNotifyFn = Arc<dyn Fn() + Send + Sync + 'static>;
pub type BatchNotifyFn = Arc<dyn Fn(usize, usize) + Send + Sync + 'static>;

#[derive(Clone)]
pub struct RpcState {
    pub manager: Arc<DownloadManager>,
    pub media: Arc<MediaEngine>,
    pub scheduler: Option<Arc<QueueScheduler>>,
    pub on_intercept: InterceptNotifyFn,
    pub on_show_window: Option<ShowWindowNotifyFn>,
    pub on_batch: Option<BatchNotifyFn>,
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
        Self::new_with_hooks(manager, media, None, on_intercept, None, None)
    }

    pub fn new_with_hooks(
        manager: Arc<DownloadManager>,
        media: Arc<MediaEngine>,
        scheduler: Option<Arc<QueueScheduler>>,
        on_intercept: InterceptNotifyFn,
        on_show_window: Option<ShowWindowNotifyFn>,
        on_batch: Option<BatchNotifyFn>,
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
                scheduler,
                on_intercept,
                on_show_window,
                on_batch,
            },
        })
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
                            break;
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
                                break;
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

    let a = provided.as_bytes();
    let b = expected.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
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

    // 1. Validate Host header (blocks DNS rebinding & malformed non-UTF8 Host values)
    if let Some(host_hv) = headers.get(HOST) {
        let valid = host_hv
            .to_str()
            .ok()
            .map(is_allowed_host)
            .unwrap_or(false);
        if !valid {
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
        .layer(middleware::from_fn(security_guard_middleware))
        .with_state(state)
}

pub async fn spawn_rpc_bridge_server(
    port: u16,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    on_intercept: InterceptNotifyFn,
) -> Result<(SocketAddr, Arc<RpcServerController>)> {
    let controller = RpcServerController::new(manager, media, on_intercept);
    let addr = controller.start_or_rebind(port).await?;
    Ok((addr, controller))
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
    for t in &tasks {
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
    }
    let light_tasks: Vec<serde_json::Value> = tasks
        .into_iter()
        .take(50)
        .map(|t| {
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

    if added_count > 0 {
        if let Some(ref on_batch) = st.on_batch {
            on_batch(added_count, skipped_count);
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
            if let Some(ref cb) = st.on_show_window {
                cb();
            }
            Ok(())
        }
        ("pause_all", _) => {
            if let Some(ref sched) = st.scheduler {
                sched.stop_all_running_queues().await;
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
                let _ = st.manager.mark_task_paused(id);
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
            let save_dir = st.manager.get_task(id).map(|t| t.save_dir);
            st.media
                .cancel_media_task_and_wait(id, CancelReason::Delete)
                .await;
            if let Some(sd) = save_dir {
                let hls_tmp =
                    crate::media::hls_downloader::temp_hls_work_dir(Path::new(&sd), id);
                let _ = tokio::fs::remove_dir_all(hls_tmp).await;
            }
            st.manager.delete_download(id, false).await
        }
        ("open_folder", Some(id)) if !id.trim().is_empty() => {
            if let Some(task) = st.manager.get_task(id) {
                let dir = std::path::PathBuf::from(task.save_dir);
                let file = dir.join(task.file_name);
                tokio::task::spawn_blocking(move || {
                    crate::win_native::reveal_in_explorer(&file, &dir)
                })
                .await
                .map_err(|e| anyhow::anyhow!("reveal_in_explorer join error: {e}"))
                .and_then(|r| r)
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

        let (addr, _ctrl) = spawn_rpc_bridge_server(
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

        // 9. Batch endpoint returns accurate addedCount & skippedCount
        let batch_resp = client
            .post(format!("{base}/api/v1/batch"))
            .header("X-Min-Token", &token)
            .json(&json!({
                "items": [
                    { "url": "https://cdn.example.com/one.zip", "fileName": "one.zip" },
                    { "url": "javascript:alert(1)" }
                ]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(batch_resp.status(), StatusCode::OK);
        let batch_json: serde_json::Value = batch_resp.json().await.unwrap();
        assert_eq!(batch_json["addedCount"], 1);
        assert_eq!(batch_json["skippedCount"], 1);

        // 10. Control `show_window` action succeeds
        let show_ctrl = client
            .post(format!("{base}/api/v1/control"))
            .header("X-Min-Token", &token)
            .json(&json!({ "action": "show_window" }))
            .send()
            .await
            .unwrap();
        assert_eq!(show_ctrl.status(), StatusCode::OK);
    }
}
