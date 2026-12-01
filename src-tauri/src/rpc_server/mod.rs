use crate::engine::DownloadManager;
use crate::models::{AddDownloadRequest, ExtensionInterceptPayload};
use anyhow::Result;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;

pub type InterceptNotifyFn = Arc<dyn Fn(ExtensionInterceptPayload) + Send + Sync + 'static>;

#[derive(Clone)]
pub struct RpcState {
    pub manager: Arc<DownloadManager>,
    pub on_intercept: InterceptNotifyFn,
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
    pub version: &'static str,
    pub auto_capture_min_size_bytes: u64,
    pub enabled: bool,
}

fn verify_token(headers: &HeaderMap, expected: &str) -> bool {
    let expected = expected.trim();
    if expected.is_empty() {
        return true;
    }
    headers
        .get("x-min-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim() == expected)
        .unwrap_or(false)
}

pub fn build_rpc_router(state: RpcState) -> Router {
    Router::new()
        .route("/api/v1/ping", get(ping_handler))
        .route("/api/v1/status", get(status_handler))
        .route("/api/v1/intercept", post(intercept_handler))
        .route("/api/v1/batch", post(batch_handler))
        .route("/api/v1/control", post(control_handler))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

pub async fn spawn_rpc_bridge_server(
    port: u16,
    manager: Arc<DownloadManager>,
    on_intercept: InterceptNotifyFn,
) -> Result<SocketAddr> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;
    let router = build_rpc_router(RpcState {
        manager,
        on_intercept,
    });

    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    Ok(local_addr)
}

async fn ping_handler(State(st): State<RpcState>) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    Json(PingResponse {
        ok: true,
        version: "1.0.0",
        auto_capture_min_size_bytes: settings.auto_capture_min_size_bytes,
        enabled: true,
    })
}

async fn status_handler(headers: HeaderMap, State(st): State<RpcState>) -> impl IntoResponse {
    let settings = st.manager.get_settings();
    if !verify_token(&headers, &settings.rpc_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Invalid X-Min-Token" })),
        );
    }

    let frame = st.manager.build_telemetry_frame();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "totalSpeedBps": frame.total_download_speed_bps,
            "activeCount": frame.active_task_count,
            "tasks": frame.tasks,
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

    if payload.url.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Empty URL" })),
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

    let reqs: Vec<AddDownloadRequest> = body
        .items
        .into_iter()
        .filter(|x| x.url.starts_with("http://") || x.url.starts_with("https://"))
        .take(200)
        .map(|item| AddDownloadRequest {
            url: item.url,
            file_name: item.file_name,
            start_immediately: Some(false),
            referer: item.referer,
            user_agent: item.user_agent,
            cookies: item.cookies,
            is_media_stream: item.is_media_stream,
            ..Default::default()
        })
        .collect();

    let added_count = match st.manager.add_batch_downloads(reqs).await {
        Ok(list) => list.len(),
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            );
        }
    };

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "addedCount": added_count })),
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

    let res = match (body.action.as_str(), body.task_id.as_deref()) {
        ("pause_all", _) => st.manager.pause_all().await,
        ("resume_all", _) => st.manager.resume_all().await,
        ("pause", Some(id)) => st.manager.pause_download(id).await.map(|_| ()),
        ("resume", Some(id)) => st.manager.resume_download(id).await.map(|_| ()),
        _ => Ok(()),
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
    async fn test_rpc_bridge_ping_auth_and_intercept() {
        let db = Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let token = manager.get_settings().rpc_token;
        let hit_count = Arc::new(AtomicUsize::new(0));
        let hc = Arc::clone(&hit_count);

        let addr = spawn_rpc_bridge_server(
            0,
            Arc::clone(&manager),
            Arc::new(move |_payload| {
                hc.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .await
        .unwrap();

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // 1. Public ping
        let ping_resp = client
            .get(format!("{base}/api/v1/ping"))
            .send()
            .await
            .unwrap();
        assert_eq!(ping_resp.status(), reqwest::StatusCode::OK);

        // 2. Unauthorized intercept rejected
        let bad = client
            .post(format!("{base}/api/v1/intercept"))
            .header("x-min-token", "wrong-token")
            .json(&json!({ "url": "https://example.com/test.iso" }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad.status(), reqwest::StatusCode::UNAUTHORIZED);
        assert_eq!(hit_count.load(Ordering::SeqCst), 0);

        // 3. Valid token intercept accepted
        let good = client
            .post(format!("{base}/api/v1/intercept"))
            .header("x-min-token", &token)
            .json(&json!({
                "url": "https://releases.ubuntu.com/26.04/ubuntu.iso",
                "cookies": "sid=123"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(good.status(), reqwest::StatusCode::OK);
        assert_eq!(hit_count.load(Ordering::SeqCst), 1);
    }
}
