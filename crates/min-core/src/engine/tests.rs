use crate::engine::checksum::compute_file_checksum;
use crate::engine::DownloadManager;
use crate::models::{
    AddDownloadRequest, BatchExpandRequest, ChecksumAlgorithm, DownloadCategory,
    DownloadTaskSnapshot, ProbeUrlRequest, SegmentSnapshot, SegmentState, TaskStatus,
};
use crate::storage::Database;
use axum::body::Body;
use axum::extract::State;
use axum::http::{ header, HeaderMap, HeaderValue, StatusCode };
use axum::response::{ IntoResponse, Response };
use axum::routing::get;
use axum::Router;
use sha2::Digest as _;
use std::path::Path;
use std::sync::atomic::{ AtomicUsize, Ordering };
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;
use tokio::net::TcpListener;

#[derive(Clone)]
struct MockServerState {
    payload_8mb: Arc<Vec<u8>>,
    payload_12mb: Arc<Vec<u8>>,
    payload_6mb: Arc<Vec<u8>>,
    payload_3mb: Arc<Vec<u8>>,
    flaky_drop_count: Arc<AtomicUsize>,
}

fn make_deterministic_payload(size: usize, seed: u64) -> Vec<u8> {
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut buf = vec![0u8; size];
    for chunk in buf.as_chunks_mut::<8>().0 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        chunk.copy_from_slice(&state.to_le_bytes());
    }
    let rem_start = (size / 8) * 8;
    for (i, b) in buf[rem_start..].iter_mut().enumerate() {
        *b = ((state >> ((i % 8) * 8)) & 0xFF) as u8;
    }
    buf
}

fn parse_byte_range(headers: &HeaderMap, total_len: usize) -> Option<(usize, usize)> {
    let raw = headers.get(header::RANGE)?.to_str().ok()?.trim();
    let spec = raw.strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    let start: usize = start_s.trim().parse().ok()?;
    if start >= total_len {
        return None;
    }
    let end: usize = if end_s.trim().is_empty() {
        total_len - 1
    } else {
        end_s
            .trim()
            .parse::<usize>()
            .ok()?
            .min(total_len - 1)
    };
    if start > end {
        return None;
    }
    Some((start, end))
}

async fn range_8mb_handler(
    method: axum::http::Method,
    headers: HeaderMap,
    State(st): State<MockServerState>,
) -> Response {
    let data = &st.payload_8mb;
    let total = data.len();

    if method == axum::http::Method::HEAD {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (header::ETAG, HeaderValue::from_static("\"etag-8mb-v1\"")),
                (
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static(
                        "attachment; filename*=UTF-8''ubuntu%2024.04%20test.iso",
                    ),
                ),
            ],
            Body::empty(),
        )
            .into_response();
    }

    if let Some((start, end)) = parse_byte_range(&headers, total) {
        let slice = data[start..=end].to_vec();
        let content_range = format!("bytes {start}-{end}/{total}");
        return (
            StatusCode::PARTIAL_CONTENT,
            [
                (
                    header::CONTENT_LENGTH,
                    HeaderValue::from_str(&slice.len().to_string()).unwrap(),
                ),
                (
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&content_range).unwrap(),
                ),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (header::ETAG, HeaderValue::from_static("\"etag-8mb-v1\"")),
                (
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static(
                        "attachment; filename*=UTF-8''ubuntu%2024.04%20test.iso",
                    ),
                ),
            ],
            Body::from(slice),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
            (header::ETAG, HeaderValue::from_static("\"etag-8mb-v1\"")),
        ],
        Body::from(data.as_ref().clone()),
    )
        .into_response()
}

/// Endpoint that rejects HEAD with 405 Method Not Allowed to test automatic GET Range: bytes=0-0 fallback.
async fn head_405_range_handler(
    method: axum::http::Method,
    headers: HeaderMap,
    State(st): State<MockServerState>,
) -> Response {
    if method == axum::http::Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    range_8mb_handler(method, headers, State(st)).await
}

/// Endpoint where Range starting at byte 0 streams slowly (64 KiB / 35ms),
/// while all other byte ranges stream immediately at memory speed -> triggers Dynamic Mid-Flight Split!
async fn throttled_seg0_12mb_handler(
    method: axum::http::Method,
    headers: HeaderMap,
    State(st): State<MockServerState>,
) -> Response {
    let data = Arc::clone(&st.payload_12mb);
    let total = data.len();

    if method == axum::http::Method::HEAD {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (header::ETAG, HeaderValue::from_static("\"etag-12mb-split\"")),
            ],
            Body::empty(),
        )
            .into_response();
    }

    let (start, end) = parse_byte_range(&headers, total).unwrap_or((0, total - 1));
    let len = end - start + 1;
    let content_range = format!("bytes {start}-{end}/{total}");

    // Throttle ONLY Segment #0 (requests starting at byte 0 with > 1 byte requested)
    if start == 0 && len > 1 {
        let stream = futures_util::stream::unfold(start, move |pos| {
            let data = Arc::clone(&data);
            async move {
                if pos > end {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(35)).await;
                let chunk_end = (pos + 65_536 - 1).min(end);
                let bytes = data[pos..=chunk_end].to_vec();
                Some((Ok::<Vec<u8>, std::io::Error>(bytes), chunk_end + 1))
            }
        });

        return (
            StatusCode::PARTIAL_CONTENT,
            [
                (header::CONTENT_LENGTH, HeaderValue::from_str(&len.to_string()).unwrap()),
                (
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&content_range).unwrap(),
                ),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (header::ETAG, HeaderValue::from_static("\"etag-12mb-split\"")),
            ],
            Body::from_stream(stream),
        )
            .into_response();
    }

    let slice = data[start..=end].to_vec();
    (
        StatusCode::PARTIAL_CONTENT,
        [
            (
                header::CONTENT_LENGTH,
                HeaderValue::from_str(&slice.len().to_string()).unwrap(),
            ),
            (
                header::CONTENT_RANGE,
                HeaderValue::from_str(&content_range).unwrap(),
            ),
            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
            (header::ETAG, HeaderValue::from_static("\"etag-12mb-split\"")),
        ],
        Body::from(slice),
    )
        .into_response()
}

/// Paced 6 MiB Range endpoint so Pause/Resume test can reliably pause mid-flight.
async fn paced_6mb_handler(
    method: axum::http::Method,
    headers: HeaderMap,
    State(st): State<MockServerState>,
) -> Response {
    let data = Arc::clone(&st.payload_6mb);
    let total = data.len();

    if method == axum::http::Method::HEAD {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                (header::ETAG, HeaderValue::from_static("\"etag-6mb-resume\"")),
            ],
            Body::empty(),
        )
            .into_response();
    }

    let (start, end) = parse_byte_range(&headers, total).unwrap_or((0, total - 1));
    let len = end - start + 1;
    let content_range = format!("bytes {start}-{end}/{total}");

    let stream = futures_util::stream::unfold(start, move |pos| {
        let data = Arc::clone(&data);
        async move {
            if pos > end {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            let chunk_end = (pos + 65_536 - 1).min(end);
            let bytes = data[pos..=chunk_end].to_vec();
            Some((Ok::<Vec<u8>, std::io::Error>(bytes), chunk_end + 1))
        }
    });

    (
        StatusCode::PARTIAL_CONTENT,
        [
            (header::CONTENT_LENGTH, HeaderValue::from_str(&len.to_string()).unwrap()),
            (
                header::CONTENT_RANGE,
                HeaderValue::from_str(&content_range).unwrap(),
            ),
            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
            (header::ETAG, HeaderValue::from_static("\"etag-6mb-resume\"")),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

/// Non-Range server that ignores Range headers and always responds with 200 OK.
async fn non_range_200_only_handler(
    method: axum::http::Method,
    State(st): State<MockServerState>,
) -> Response {
    let data = &st.payload_3mb;
    let total = data.len();

    if method == axum::http::Method::HEAD {
        return (
            StatusCode::OK,
            [(
                header::CONTENT_LENGTH,
                HeaderValue::from_str(&total.to_string()).unwrap(),
            )],
            Body::empty(),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [(
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&total.to_string()).unwrap(),
        )],
        Body::from(data.as_ref().clone()),
    )
        .into_response()
}

/// Flaky endpoint that aborts mid-stream on the first 2 segment requests to verify exponential backoff retry.
async fn flaky_range_handler(
    method: axum::http::Method,
    headers: HeaderMap,
    State(st): State<MockServerState>,
) -> Response {
    let data = Arc::clone(&st.payload_3mb);
    let total = data.len();

    if method == axum::http::Method::HEAD {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
            ],
            Body::empty(),
        )
            .into_response();
    }

    let (start, end) = parse_byte_range(&headers, total).unwrap_or((0, total - 1));
    let len = end - start + 1;
    let content_range = format!("bytes {start}-{end}/{total}");

    if len > 1 && st.flaky_drop_count.fetch_add(1, Ordering::SeqCst) < 2 {
        // Return half the requested bytes and close early (premature EOF) without Content-Length
        // so client detects byte shortfall and retries from exact remaining offset!
        let half_end = start + (len / 2);
        let partial = data[start..half_end].to_vec();
        let stream = futures_util::stream::once(async move {
            Ok::<Vec<u8>, std::io::Error>(partial)
        });
        return (
            StatusCode::PARTIAL_CONTENT,
            [
                (
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&content_range).unwrap(),
                ),
                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
            ],
            Body::from_stream(stream),
        )
            .into_response();
    }

    let slice = data[start..=end].to_vec();
    (
        StatusCode::PARTIAL_CONTENT,
        [
            (
                header::CONTENT_LENGTH,
                HeaderValue::from_str(&slice.len().to_string()).unwrap(),
            ),
            (
                header::CONTENT_RANGE,
                HeaderValue::from_str(&content_range).unwrap(),
            ),
            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
        ],
        Body::from(slice),
    )
        .into_response()
}

async fn spawn_mock_server() -> (String, MockServerState, tokio::task::JoinHandle<()>) {
    let state = MockServerState {
        payload_8mb: Arc::new(make_deterministic_payload(8 * 1_048_576, 101)),
        payload_12mb: Arc::new(make_deterministic_payload(12 * 1_048_576, 202)),
        payload_6mb: Arc::new(make_deterministic_payload(6 * 1_048_576, 303)),
        payload_3mb: Arc::new(make_deterministic_payload(3 * 1_048_576, 404)),
        flaky_drop_count: Arc::new(AtomicUsize::new(0)),
    };

    let app = Router::new()
        .route("/8mb.iso", get(range_8mb_handler).head(range_8mb_handler))
        .route(
            "/head405/8mb.iso",
            get(head_405_range_handler).head(head_405_range_handler),
        )
        .route(
            "/throttled-12mb.bin",
            get(throttled_seg0_12mb_handler).head(throttled_seg0_12mb_handler),
        )
        .route(
            "/paced-6mb.bin",
            get(paced_6mb_handler).head(paced_6mb_handler),
        )
        .route(
            "/no-range-3mb.bin",
            get(non_range_200_only_handler).head(non_range_200_only_handler),
        )
        .route(
            "/flaky-3mb.bin",
            get(flaky_range_handler).head(flaky_range_handler),
        )
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    (format!("http://{addr}"), state, handle)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_1_crash_recovery_and_sqlite_wal_state() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("crash_recovery.db");
    let db = Database::open(&db_path).unwrap();

    let crashed_task = DownloadTaskSnapshot {
        id: "crashed-task-01".to_string(),
        url: "https://example.com/big.iso".to_string(),
        final_url: Some("https://example.com/big.iso".to_string()),
        file_name: "big.iso".to_string(),
        save_dir: dir.path().to_string_lossy().to_string(),
        category: DownloadCategory::Programs,
        total_bytes: Some(4_000_000),
        downloaded_bytes: 2_500_000,
        speed_bps: 12_000_000,
        eta_seconds: Some(1),
        resumable: true,
        status: TaskStatus::Downloading,
        queue_id: Some("main-queue".to_string()),
        active_connections: 2,
        max_connections: 4,
        segments: vec![
            SegmentSnapshot {
                index: 0,
                start_byte: 0,
                current_byte: 2_000_000,
                end_byte: 1_999_999,
                speed_bps: 0,
                state: SegmentState::Completed,
                was_split: false,
            },
            SegmentSnapshot {
                index: 1,
                start_byte: 2_000_000,
                current_byte: 2_500_000,
                end_byte: 3_999_999,
                speed_bps: 12_000_000,
                state: SegmentState::Downloading,
                was_split: false,
            },
        ],
        speed_limit_bps: None,
        checksum_algo: None,
        expected_checksum: None,
        computed_checksum: None,
        checksum_verified: None,
        is_media_stream: false,
        media_format_id: None,
        audio_only: false,
        embed_subtitles: false,
        etag: Some("\"v1\"".to_string()),
        last_modified: None,
        referer: None,
        user_agent: None,
        error_message: None,
        created_at_ms: 1000,
        completed_at_ms: None,
        post_action: None,
        av_scan_status: None,
        extracted_dir: None,
        allow_insecure_tls: false,
    };

    db.upsert_task(&crashed_task, Some("auth=tok"), None)
        .unwrap();

    let manager = DownloadManager::new(db.clone()).unwrap();
    let recovered = manager.get_task("crashed-task-01").unwrap();

    assert_eq!(recovered.status, TaskStatus::Paused);
    assert_eq!(recovered.downloaded_bytes, 2_500_000);
    assert_eq!(recovered.speed_bps, 0);
    assert_eq!(recovered.segments.len(), 2);
    assert_eq!(recovered.segments[0].state, SegmentState::Completed);
    assert_eq!(recovered.segments[1].state, SegmentState::Idle);
    assert_eq!(recovered.segments[1].current_byte, 2_500_000);

    // Persisted SQLite snapshot is also updated to Paused
    let persisted = db.load_task("crashed-task-01").unwrap().unwrap();
    assert_eq!(persisted.status, TaskStatus::Paused);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_2_multi_segment_range_download_sha256_blake3_and_head_405_fallback() {
    let (base_url, mock_state, server_handle) = spawn_mock_server().await;
    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("engine.db")).unwrap();
    let manager = DownloadManager::new(db.clone()).unwrap();

    let expected_sha256 = hex::encode(sha2::Sha256::digest(mock_state.payload_8mb.as_slice()));
    let expected_blake3 = blake3::hash(mock_state.payload_8mb.as_slice())
        .to_hex()
        .to_string();

    // Verify HEAD 405 -> GET Range: bytes=0-0 fallback + RFC 5987 filename decoding
    let probe = manager
        .probe_url(ProbeUrlRequest {
            url: format!("{base_url}/head405/8mb.iso"),
            referer: Some("https://releases.ubuntu.com".to_string()),
            user_agent: None,
            cookies: Some("session=secret_cookie".to_string()),
        })
        .await
        .unwrap();
    assert!(probe.resumable);
    assert_eq!(probe.total_bytes, Some(8 * 1_048_576));
    assert_eq!(probe.suggested_file_name, "ubuntu 24.04 test.iso");
    assert_eq!(probe.category, DownloadCategory::Programs);

    // Download 8 MiB across 8 segments with SHA-256 verification
    let dl_dir = dir.path().join("downloads");
    let added = manager
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/head405/8mb.iso"),
            save_dir: Some(dl_dir.to_string_lossy().to_string()),
            max_connections: Some(8),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha256.clone()),
            cookies: Some("session=secret_cookie".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();

    let completed = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&added.id),
    )
    .await
    .expect("Download timed out")
    .unwrap();

    assert_eq!(
        completed.status,
        TaskStatus::Completed,
        "Task failed: {:?}",
        completed.error_message
    );
    assert_eq!(completed.downloaded_bytes, 8 * 1_048_576);
    assert_eq!(completed.checksum_verified, Some(true));
    assert_eq!(
        completed.computed_checksum.as_deref(),
        Some(expected_sha256.as_str())
    );

    // Verify .minpart was renamed cleanly with 0ms merge
    let final_path = dl_dir.join(&completed.file_name);
    let part_path = dl_dir.join(format!("{}.minpart", completed.file_name));
    assert!(final_path.exists());
    assert!(!part_path.exists());

    // Byte-for-byte equality + BLAKE3 verification
    let on_disk = tokio::fs::read(&final_path).await.unwrap();
    assert_eq!(on_disk.len(), mock_state.payload_8mb.len());
    assert_eq!(on_disk, *mock_state.payload_8mb);

    let blake3_verify = manager
        .verify_task_checksum(&completed.id, ChecksumAlgorithm::Blake3, Some(expected_blake3.clone()))
        .await
        .unwrap();
    assert_eq!(blake3_verify.matched, Some(true));
    assert_eq!(blake3_verify.computed_checksum, expected_blake3);

    // Verify sensitive cookies were scrubbed on completion
    let (cookies_after, _) = db.load_task_credentials(&completed.id).unwrap();
    assert!(cookies_after.is_none());

    server_handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_3_dynamic_mid_flight_segment_splitting() {
    let (base_url, mock_state, server_handle) = spawn_mock_server().await;
    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let expected_sha256 = hex::encode(sha2::Sha256::digest(mock_state.payload_12mb.as_slice()));
    let dl_dir = dir.path().join("split_out");

    // 12 MiB payload, max_connections = 4 -> 4 initial 3 MiB segments.
    // Segment #0 is throttled, Segments #1..#3 finish quickly and dynamically split Segment #0!
    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/throttled-12mb.bin"),
            file_name: Some("split_payload.bin".to_string()),
            save_dir: Some(dl_dir.to_string_lossy().to_string()),
            max_connections: Some(4),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha256.clone()),
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(task.segments.len(), 4);

    let completed = tokio::time::timeout(
        Duration::from_secs(20),
        manager.wait_for_completion(&task.id),
    )
    .await
    .expect("Dynamic split download timed out")
    .unwrap();

    assert_eq!(
        completed.status,
        TaskStatus::Completed,
        "Dynamic split task failed: {:?}",
        completed.error_message
    );
    assert!(
        completed.segments.len() > 4,
        "Expected dynamic splitting to create > 4 segments, got {}",
        completed.segments.len()
    );
    assert!(
        completed.segments[0].was_split,
        "Expected throttled segment #0 to be dynamically split"
    );
    assert_eq!(completed.checksum_verified, Some(true));

    let logs = manager.get_task_logs(&task.id);
    assert!(
        logs.iter().any(|l| l.message.contains("Dynamic split")),
        "Expected connection logs to record dynamic split event"
    );

    let final_path = dl_dir.join("split_payload.bin");
    let actual_sha256 = compute_file_checksum(&final_path, ChecksumAlgorithm::Sha256)
        .await
        .unwrap();
    assert_eq!(actual_sha256, expected_sha256);

    server_handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_4_pause_persist_reinstantiate_manager_and_resume_to_completion() {
    let (base_url, mock_state, server_handle) = spawn_mock_server().await;
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("persistent_resume.db");
    let dl_dir = dir.path().join("resume_dl");
    let expected_sha256 = hex::encode(sha2::Sha256::digest(mock_state.payload_6mb.as_slice()));

    let task_id = {
        let db1 = Database::open(&db_path).unwrap();
        let manager1 = DownloadManager::new(db1).unwrap();

        let added = manager1
            .add_download(AddDownloadRequest {
                url: format!("{base_url}/paced-6mb.bin"),
                file_name: Some("resumable_6mb.bin".to_string()),
                save_dir: Some(dl_dir.to_string_lossy().to_string()),
                max_connections: Some(4),
                checksum_algo: Some(ChecksumAlgorithm::Sha256),
                expected_checksum: Some(expected_sha256.clone()),
                ..Default::default()
            })
            .await
            .unwrap();

        // Wait until partial progress (~512 KiB+) is written before pausing
        let mut progressed = 0u64;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if let Some(snap) = manager1.get_task(&added.id) {
                progressed = snap.downloaded_bytes;
                if progressed >= 512 * 1024 {
                    break;
                }
            }
        }
        assert!(
            progressed > 0 && progressed < 6 * 1_048_576,
            "Expected mid-flight progress before pause, got {progressed}"
        );

        let paused = manager1.pause_download(&added.id).await.unwrap();
        assert_eq!(paused.status, TaskStatus::Paused);
        assert!(paused.downloaded_bytes >= progressed);
        assert!(
            crate::engine::segment_io::part_file_path_for_task(
                Path::new(&dl_dir),
                "resumable_6mb.bin",
                &added.id
            )
            .exists()
        );

        added.id
    };

    // Re-instantiate DownloadManager from SQLite on disk (simulating full app restart)
    let db2 = Database::open(&db_path).unwrap();
    let manager2 = DownloadManager::new(db2).unwrap();

    let restored = manager2.get_task(&task_id).unwrap();
    assert_eq!(restored.status, TaskStatus::Paused);
    assert!(restored.downloaded_bytes >= 512 * 1024);

    // Resume download and verify 100% SHA-256 completion
    let _ = manager2.resume_download(&task_id).await.unwrap();
    let completed = tokio::time::timeout(
        Duration::from_secs(20),
        manager2.wait_for_completion(&task_id),
    )
    .await
    .expect("Resumed download timed out")
    .unwrap();

    assert_eq!(
        completed.status,
        TaskStatus::Completed,
        "Resumed download failed: {:?}",
        completed.error_message
    );
    assert_eq!(completed.downloaded_bytes, 6 * 1_048_576);
    assert_eq!(completed.checksum_verified, Some(true));

    let final_path = dl_dir.join("resumable_6mb.bin");
    let disk_bytes = tokio::fs::read(&final_path).await.unwrap();
    assert_eq!(disk_bytes, *mock_state.payload_6mb);

    server_handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_5_non_range_200_fallback_and_flaky_retry_recovery() {
    let (base_url, mock_state, server_handle) = spawn_mock_server().await;
    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();
    let expected_sha256 = hex::encode(sha2::Sha256::digest(mock_state.payload_3mb.as_slice()));

    // 5a. Non-Range 200 OK only server
    let added_non_range = manager
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/no-range-3mb.bin"),
            file_name: Some("norange.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            max_connections: Some(8),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha256.clone()),
            ..Default::default()
        })
        .await
        .unwrap();

    assert!(!added_non_range.resumable);
    assert_eq!(added_non_range.segments.len(), 1);

    let done_non_range = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&added_non_range.id),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(done_non_range.status, TaskStatus::Completed);
    assert_eq!(done_non_range.checksum_verified, Some(true));

    // 5b. Flaky Range server dropping stream prematurely -> automatic retry from exact byte offset
    let added_flaky = manager
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/flaky-3mb.bin"),
            file_name: Some("flaky.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            max_connections: Some(3),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha256),
            ..Default::default()
        })
        .await
        .unwrap();

    let done_flaky = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&added_flaky.id),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        done_flaky.status,
        TaskStatus::Completed,
        "Flaky download failed: {:?}",
        done_flaky.error_message
    );
    assert_eq!(done_flaky.checksum_verified, Some(true));

    server_handle.abort();
}

#[tokio::test]
async fn test_6_batch_wildcard_expansion_through_manager() {
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let num_items = manager
        .expand_batch(&BatchExpandRequest {
            pattern: "https://files.example.org/dataset/chunk_[001-010].zip".to_string(),
            referer: None,
        })
        .unwrap();
    assert_eq!(num_items.len(), 10);
    assert_eq!(num_items[0].suggested_file_name, "chunk_001.zip");
    assert_eq!(num_items[9].suggested_file_name, "chunk_010.zip");

    let alpha_items = manager
        .expand_batch(&BatchExpandRequest {
            pattern: "https://files.example.org/volumes/vol_[a-d].7z".to_string(),
            referer: None,
        })
        .unwrap();
    assert_eq!(alpha_items.len(), 4);
    assert_eq!(alpha_items[0].suggested_file_name, "vol_a.7z");
    assert_eq!(alpha_items[3].suggested_file_name, "vol_d.7z");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_7_non_resumable_bounded_retry_no_corruption() {
    let payload = Arc::new(make_deterministic_payload(512 * 1024, 0xA11CE));
    let expected_sha = hex::encode(sha2::Sha256::digest(payload.as_slice()));
    let get_attempts = Arc::new(AtomicUsize::new(0));

    let p_clone = Arc::clone(&payload);
    let attempts_clone = Arc::clone(&get_attempts);
    let app = Router::new().route(
        "/flaky-bounded.bin",
        get(move || {
            let data = Arc::clone(&p_clone);
            let attempts = Arc::clone(&attempts_clone);
            async move {
                let n = attempts.fetch_add(1, Ordering::SeqCst);
                let total = data.len();
                if n == 0 {
                    // Drop stream prematurely after 128 KiB on a NON-RESUMABLE bounded response
                    let partial = data[..128 * 1024].to_vec();
                    let stream = futures_util::stream::iter(vec![
                        Ok::<Vec<u8>, std::io::Error>(partial),
                        Err(std::io::Error::new(
                            std::io::ErrorKind::ConnectionReset,
                            "simulated drop",
                        )),
                    ]);
                    return (
                        StatusCode::OK,
                        [(
                            header::CONTENT_LENGTH,
                            HeaderValue::from_str(&total.to_string()).unwrap(),
                        )],
                        Body::from_stream(stream),
                    )
                        .into_response();
                }
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::from(data.as_ref().clone()),
                )
                    .into_response()
            }
        })
        .head({
            let total = payload.len();
            move || async move {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::empty(),
                )
                    .into_response()
            }
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/flaky-bounded.bin"),
            file_name: Some("bounded_retry.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            max_connections: Some(4),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha),
            ..Default::default()
        })
        .await
        .unwrap();

    let done = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&task.id),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(done.status, TaskStatus::Completed, "err={:?}", done.error_message);
    assert_eq!(done.checksum_verified, Some(true));
    assert!(get_attempts.load(Ordering::SeqCst) >= 2);
    let disk_bytes = tokio::fs::read(dir.path().join("bounded_retry.bin")).await.unwrap();
    assert_eq!(disk_bytes, *payload);

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_8_resume_and_refresh_url_after_failed_segment() {
    let payload = Arc::new(make_deterministic_payload(256 * 1024, 0xBEEF));
    let expected_sha = hex::encode(sha2::Sha256::digest(payload.as_slice()));
    let p_clone = Arc::clone(&payload);

    let expired_total = payload.len();
    let app = Router::new()
        .route(
            "/expired.bin",
            get(|| async { StatusCode::FORBIDDEN.into_response() }).head(move || async move {
                // HEAD succeeds so initial probe & segments are created, then signed GET expires with 403
                (
                    StatusCode::OK,
                    [
                        (
                            header::CONTENT_LENGTH,
                            HeaderValue::from_str(&expired_total.to_string()).unwrap(),
                        ),
                        (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                    ],
                    Body::empty(),
                )
                    .into_response()
            }),
        )
        .route(
            "/fresh.bin",
            get(move |headers: HeaderMap| {
                let data = Arc::clone(&p_clone);
                async move {
                    let total = data.len();
                    if let Some((start, end)) = parse_byte_range(&headers, total) {
                        let slice = data[start..=end].to_vec();
                        let cr = format!("bytes {start}-{end}/{total}");
                        return (
                            StatusCode::PARTIAL_CONTENT,
                            [
                                (
                                    header::CONTENT_LENGTH,
                                    HeaderValue::from_str(&slice.len().to_string()).unwrap(),
                                ),
                                (
                                    header::CONTENT_RANGE,
                                    HeaderValue::from_str(&cr).unwrap(),
                                ),
                                (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                            ],
                            Body::from(slice),
                        )
                            .into_response();
                    }
                    (
                        StatusCode::OK,
                        [
                            (
                                header::CONTENT_LENGTH,
                                HeaderValue::from_str(&total.to_string()).unwrap(),
                            ),
                            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                        ],
                        Body::from(data.as_ref().clone()),
                    )
                        .into_response()
                }
            })
            .head({
                let total = payload.len();
                move || async move {
                    (
                        StatusCode::OK,
                        [
                            (
                                header::CONTENT_LENGTH,
                                HeaderValue::from_str(&total.to_string()).unwrap(),
                            ),
                            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                        ],
                        Body::empty(),
                    )
                        .into_response()
                }
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let added = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/expired.bin"),
            file_name: Some("refreshed.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha),
            ..Default::default()
        })
        .await
        .unwrap();

    let failed = tokio::time::timeout(
        Duration::from_secs(10),
        manager.wait_for_completion(&added.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(failed.status, TaskStatus::Failed);

    // Refresh expired URL -> must reset Failed segments and complete cleanly!
    manager
        .refresh_download_url(&added.id, format!("http://{addr}/fresh.bin"), None, None)
        .await
        .unwrap();

    let done = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&added.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(done.status, TaskStatus::Completed, "err={:?}", done.error_message);
    assert_eq!(done.checksum_verified, Some(true));

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_9_fallback_single_stream_cancellation_no_deadlock() {
    let payload = Arc::new(make_deterministic_payload(2 * 1024 * 1024, 0xFACE));
    let p_clone = Arc::clone(&payload);
    let total = payload.len();

    // Claims Accept-Ranges on HEAD, but returns 200 OK slow stream on GET (triggers single-stream fallback)
    let app = Router::new().route(
        "/lying-range.bin",
        get(move || {
            let data = Arc::clone(&p_clone);
            async move {
                let stream = futures_util::stream::unfold(0usize, move |pos| {
                    let data = Arc::clone(&data);
                    async move {
                        if pos >= data.len() {
                            return None;
                        }
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        let end = (pos + 16 * 1024).min(data.len());
                        Some((Ok::<Vec<u8>, std::io::Error>(data[pos..end].to_vec()), end))
                    }
                });
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::from_stream(stream),
                )
                    .into_response()
            }
        })
        .head(move || async move {
            (
                StatusCode::OK,
                [
                    (
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    ),
                    (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                ],
                Body::empty(),
            )
                .into_response()
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let added = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/lying-range.bin"),
            file_name: Some("fallback_cancel.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            max_connections: Some(4),
            ..Default::default()
        })
        .await
        .unwrap();

    // Wait for some bytes to arrive via the fallback stream
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(25)).await;
        if let Some(snap) = manager.get_task(&added.id) {
            if snap.downloaded_bytes >= 32 * 1024 {
                break;
            }
        }
    }

    // Must cancel without deadlocking or hanging!
    let paused = tokio::time::timeout(
        Duration::from_secs(5),
        manager.pause_download(&added.id),
    )
    .await
    .expect("pause_download deadlocked during single-stream fallback!")
    .unwrap();
    assert_eq!(paused.status, TaskStatus::Paused);

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_10_concurrent_batch_duplicate_filename_isolation() {
    let payload_a = Arc::new(make_deterministic_payload(512 * 1024, 0x1111));
    let payload_b = Arc::new(make_deterministic_payload(512 * 1024, 0x2222));
    let sha_a = hex::encode(sha2::Sha256::digest(payload_a.as_slice()));
    let sha_b = hex::encode(sha2::Sha256::digest(payload_b.as_slice()));

    let make_route = |data: Arc<Vec<u8>>| {
        let d_get = Arc::clone(&data);
        let total = data.len();
        get(move || {
            let d = Arc::clone(&d_get);
            async move {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::from(d.as_ref().clone()),
                )
                    .into_response()
            }
        })
        .head(move || async move {
            (
                StatusCode::OK,
                [(
                    header::CONTENT_LENGTH,
                    HeaderValue::from_str(&total.to_string()).unwrap(),
                )],
                Body::empty(),
            )
                .into_response()
        })
    };

    let app = Router::new()
        .route("/a", make_route(Arc::clone(&payload_a)))
        .route("/b", make_route(Arc::clone(&payload_b)));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    // Spawn both tasks concurrently with identical requested file_name
    let (res_a, res_b) = tokio::join!(
        manager.add_download(AddDownloadRequest {
            url: format!("http://{addr}/a"),
            file_name: Some("identical.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(sha_a),
            ..Default::default()
        }),
        manager.add_download(AddDownloadRequest {
            url: format!("http://{addr}/b"),
            file_name: Some("identical.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(sha_b),
            ..Default::default()
        })
    );

    let task_a = res_a.unwrap();
    let task_b = res_b.unwrap();
    assert_ne!(task_a.file_name, task_b.file_name);

    let (done_a, done_b) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(15), manager.wait_for_completion(&task_a.id)),
        tokio::time::timeout(Duration::from_secs(15), manager.wait_for_completion(&task_b.id))
    );

    let done_a = done_a.unwrap().unwrap();
    let done_b = done_b.unwrap().unwrap();
    assert_eq!(done_a.status, TaskStatus::Completed);
    assert_eq!(done_b.status, TaskStatus::Completed);
    assert_eq!(done_a.checksum_verified, Some(true));
    assert_eq!(done_b.checksum_verified, Some(true));
    assert_eq!(tokio::fs::read(dir.path().join(&done_a.file_name)).await.unwrap(), *payload_a);
    assert_eq!(tokio::fs::read(dir.path().join(&done_b.file_name)).await.unwrap(), *payload_b);

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_11_cross_origin_redirect_strips_cookies_and_auth() {
    let payload = Arc::new(make_deterministic_payload(128 * 1024, 0xCAFE));
    let leaked_headers = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));

    // Target Server B (different port => different origin!)
    let leaked_b = Arc::clone(&leaked_headers);
    let data_b = Arc::clone(&payload);
    let total = payload.len();
    let app_b = Router::new().route(
        "/secret-target.bin",
        get(move |headers: HeaderMap| {
            let leaked = Arc::clone(&leaked_b);
            let d = Arc::clone(&data_b);
            async move {
                if let Some(c) = headers.get(header::COOKIE) {
                    leaked.lock().push(format!("cookie:{c:?}"));
                }
                if let Some(a) = headers.get(header::AUTHORIZATION) {
                    leaked.lock().push(format!("auth:{a:?}"));
                }
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::from(d.as_ref().clone()),
                )
                    .into_response()
            }
        })
        .head({
            let leaked_h = Arc::clone(&leaked_headers);
            move |headers: HeaderMap| {
                let leaked = Arc::clone(&leaked_h);
                async move {
                    if let Some(c) = headers.get(header::COOKIE) {
                        leaked.lock().push(format!("head-cookie:{c:?}"));
                    }
                    if let Some(a) = headers.get(header::AUTHORIZATION) {
                        leaked.lock().push(format!("head-auth:{a:?}"));
                    }
                    (
                        StatusCode::OK,
                        [(
                            header::CONTENT_LENGTH,
                            HeaderValue::from_str(&total.to_string()).unwrap(),
                        )],
                        Body::empty(),
                    )
                        .into_response()
                }
            }
        }),
    );

    let listener_b = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr_b = listener_b.local_addr().unwrap();
    let server_b = tokio::spawn(async move {
        let _ = axum::serve(listener_b, app_b).await;
    });

    // Origin Server A redirects 302 -> Server B
    let redirect_target = format!("http://{addr_b}/secret-target.bin");
    let target_get = redirect_target.clone();
    let target_head = redirect_target.clone();
    let app_a = Router::new().route(
        "/start",
        get(move || {
            let loc = target_get.clone();
            async move {
                (
                    StatusCode::FOUND,
                    [(header::LOCATION, HeaderValue::from_str(&loc).unwrap())],
                    Body::empty(),
                )
                    .into_response()
            }
        })
        .head(move || {
            let loc = target_head.clone();
            async move {
                (
                    StatusCode::FOUND,
                    [(header::LOCATION, HeaderValue::from_str(&loc).unwrap())],
                    Body::empty(),
                )
                    .into_response()
            }
        }),
    );

    let listener_a = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr_a = listener_a.local_addr().unwrap();
    let server_a = tokio::spawn(async move {
        let _ = axum::serve(listener_a, app_a).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let mut custom = std::collections::HashMap::new();
    custom.insert("Authorization".to_string(), "Bearer TOP_SECRET".to_string());

    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr_a}/start"),
            file_name: Some("redirected.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            cookies: Some("session=SUPER_SECRET".to_string()),
            custom_headers: Some(custom),
            ..Default::default()
        })
        .await
        .unwrap();

    let done = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&task.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(done.status, TaskStatus::Completed, "err={:?}", done.error_message);
    assert!(
        leaked_headers.lock().is_empty(),
        "Credentials leaked across origin redirect: {:?}",
        *leaked_headers.lock()
    );

    server_a.abort();
    server_b.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_12_checksum_mismatch_quarantines_minpart_and_algo_switch() {
    let payload = Arc::new(make_deterministic_payload(128 * 1024, 0xD00D));
    let expected_sha = hex::encode(sha2::Sha256::digest(payload.as_slice()));
    let wrong_sha = "0".repeat(64);
    let data = Arc::clone(&payload);
    let total = payload.len();

    let app = Router::new().route(
        "/file.bin",
        get(move || {
            let d = Arc::clone(&data);
            async move {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_LENGTH,
                        HeaderValue::from_str(&total.to_string()).unwrap(),
                    )],
                    Body::from(d.as_ref().clone()),
                )
                    .into_response()
            }
        })
        .head(move || async move {
            (
                StatusCode::OK,
                [(
                    header::CONTENT_LENGTH,
                    HeaderValue::from_str(&total.to_string()).unwrap(),
                )],
                Body::empty(),
            )
                .into_response()
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    // 12a. Wrong expected checksum -> MUST quarantine in .minpart and NOT publish final file
    let bad_task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/file.bin"),
            file_name: Some("quarantined.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(wrong_sha),
            ..Default::default()
        })
        .await
        .unwrap();

    let bad_done = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&bad_task.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(bad_done.status, TaskStatus::Failed);
    assert_eq!(bad_done.checksum_verified, Some(false));
    assert!(!dir.path().join("quarantined.bin").exists());
    assert!(
        crate::engine::segment_io::part_file_path_for_task(
            dir.path(),
            "quarantined.bin",
            &bad_task.id
        )
        .exists()
    );

    // 12b. Good download with SHA-256, then verify with BLAKE3 without passing expected ->
    // MUST NOT falsely report mismatch against the old SHA-256 expected hash!
    let good_task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/file.bin"),
            file_name: Some("verified.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha),
            ..Default::default()
        })
        .await
        .unwrap();

    let good_done = tokio::time::timeout(
        Duration::from_secs(15),
        manager.wait_for_completion(&good_task.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(good_done.status, TaskStatus::Completed);
    assert_eq!(good_done.checksum_verified, Some(true));

    let b3_res = manager
        .verify_task_checksum(&good_task.id, ChecksumAlgorithm::Blake3, None)
        .await
        .unwrap();
    assert_eq!(b3_res.matched, None);
    assert_eq!(b3_res.computed_checksum, blake3::hash(&payload).to_hex().to_string());

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_13_non_resumable_bounded_infinite_retry_terminates_c03() {
    use std::sync::atomic::AtomicUsize;

    let hit_count = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hit_count);

    // Server advertises Content-Length: 1000000, Accept-Ranges: none,
    // sends 16 KiB and then abruptly drops the TCP stream on every request!
    let app = axum::Router::new().route(
        "/broken.bin",
        axum::routing::get(move || {
            let hc = Arc::clone(&hits_clone);
            async move {
                hc.fetch_add(1, Ordering::SeqCst);
                let stream = futures_util::stream::iter(vec![
                    Ok::<axum::body::Bytes, std::io::Error>(axum::body::Bytes::from(vec![0xABu8; 16_384])),
                    Err(std::io::Error::new(std::io::ErrorKind::ConnectionReset, "simulated drop")),
                ]);
                axum::http::Response::builder()
                    .status(StatusCode::OK)
                    .header("content-length", "1000000")
                    .header("accept-ranges", "none")
                    .body(axum::body::Body::from_stream(stream))
                    .unwrap()
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("c03.db")).unwrap();
    let manager = DownloadManager::new(db).unwrap();
    let mut settings = manager.get_settings();
    settings.max_retries = 2;
    settings.retry_base_delay_ms = 100;
    manager.update_settings(settings).unwrap();

    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/broken.bin"),
            file_name: Some("broken.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            ..Default::default()
        })
        .await
        .unwrap();

    let done = tokio::time::timeout(
        Duration::from_secs(10),
        manager.wait_for_completion(&task.id),
    )
    .await
    .expect("C-03 regression: non-resumable download MUST terminate instead of looping forever")
    .unwrap();

    assert_eq!(done.status, TaskStatus::Failed);
    // Probe (GET Range) + 1 initial attempt + 2 retries = 4 hits max (never infinite!)
    assert!(hit_count.load(Ordering::SeqCst) <= 6);
    srv.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_14_presigned_head_403_falls_back_to_get_range_c04() {
    let payload: Vec<u8> = (0..131_072usize).map(|i| (i % 251) as u8).collect();
    let data = Arc::new(payload.clone());

    // Simulates AWS S3 / Cloudflare R2 pre-signed GET URL: HEAD returns 403 Forbidden, GET Range succeeds!
    let app = axum::Router::new().route(
        "/presigned.bin",
        axum::routing::head(|| async { StatusCode::FORBIDDEN }).get(move |headers: axum::http::HeaderMap| {
            let d = Arc::clone(&data);
            async move {
                let total = d.len();
                if let Some(rng) = headers.get("range").and_then(|v| v.to_str().ok()) {
                    if let Some(rest) = rng.strip_prefix("bytes=") {
                        if let Some((s, e)) = rest.split_once('-') {
                            let start: usize = s.parse().unwrap_or(0);
                            let end: usize = e.parse().unwrap_or(total - 1).min(total - 1);
                            let slice = d[start..=end].to_vec();
                            return axum::http::Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header("content-range", format!("bytes {start}-{end}/{total}"))
                                .header("content-length", slice.len().to_string())
                                .header("accept-ranges", "bytes")
                                .body(axum::body::Body::from(slice))
                                .unwrap();
                        }
                    }
                }
                axum::http::Response::builder()
                    .status(StatusCode::OK)
                    .header("content-length", total.to_string())
                    .body(axum::body::Body::from((*d).clone()))
                    .unwrap()
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("c04.db")).unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let probe = manager
        .probe_url(ProbeUrlRequest {
            url: format!("http://{addr}/presigned.bin"),
            referer: None,
            user_agent: None,
            cookies: None,
        })
        .await
        .expect("C-04: HEAD 403 must fall back to GET Range: bytes=0-0 and succeed");
    assert_eq!(probe.total_bytes, Some(payload.len() as u64));
    assert!(probe.resumable);

    srv.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_15_refresh_url_cross_origin_scrubs_credentials_c05() {
    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("c05.db")).unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let mut headers = std::collections::HashMap::new();
    headers.insert("Authorization".to_string(), "Bearer super-secret-jwt".to_string());
    headers.insert("X-Safe".to_string(), "keep-me".to_string());

    let task = manager
        .add_download(AddDownloadRequest {
            url: "https://origin-a.example.com/private.bin".to_string(),
            file_name: Some("private.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            start_immediately: Some(false),
            cookies: Some("session=secret_cookie_a".to_string()),
            custom_headers: Some(headers),
            ..Default::default()
        })
        .await
        .unwrap();

    // Refresh to a DIFFERENT origin (different port/host) without providing new cookies
    let _ = manager
        .refresh_download_url(
            &task.id,
            "https://origin-b.example.net/mirror.bin".to_string(),
            None,
            None,
        )
        .await;
    let _ = manager.pause_download(&task.id).await;

    let (cookies_after, headers_after) = manager.database().load_task_credentials(&task.id).unwrap();
    assert!(
        cookies_after.is_none(),
        "C-05: cross-origin refresh MUST scrub old cookies!"
    );
    let h = headers_after.unwrap_or_default();
    assert!(
        !h.contains_key("Authorization"),
        "C-05: cross-origin refresh MUST scrub old Authorization header!"
    );
    assert_eq!(h.get("X-Safe").map(String::as_str), Some("keep-me"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_16_checksum_failure_retry_resets_segments_and_succeeds_h01() {
    let good_payload: Vec<u8> = (0..65_536usize).map(|i| ((i * 13) % 256) as u8).collect();
    let expected_sha = hex::encode(sha2::Sha256::digest(&good_payload));
    let serve_corrupt = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag_c = Arc::clone(&serve_corrupt);
    let data_c = Arc::new(good_payload.clone());

    let app = axum::Router::new().route(
        "/flaky_hash.bin",
        axum::routing::get(move || {
            let f = Arc::clone(&flag_c);
            let d = Arc::clone(&data_c);
            async move {
                let mut body = (*d).clone();
                if f.load(Ordering::Acquire) {
                    body[0] ^= 0xFF; // corrupt first byte on first download
                }
                axum::http::Response::builder()
                    .status(StatusCode::OK)
                    .header("content-length", body.len().to_string())
                    .header("accept-ranges", "bytes")
                    .body(axum::body::Body::from(body))
                    .unwrap()
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("h01.db")).unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/flaky_hash.bin"),
            file_name: Some("flaky.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha),
            ..Default::default()
        })
        .await
        .unwrap();

    let first_done = manager.wait_for_completion(&task.id).await.unwrap();
    assert_eq!(first_done.status, TaskStatus::Failed);
    assert_eq!(first_done.checksum_verified, Some(false));

    // Now fix the server payload and click Resume -> H-01 MUST reset all segments to 0 and pass checksum!
    serve_corrupt.store(false, Ordering::Release);
    manager.resume_download(&task.id).await.unwrap();

    let retry_done = tokio::time::timeout(
        Duration::from_secs(10),
        manager.wait_for_completion(&task.id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(retry_done.status, TaskStatus::Completed, "err={:?}", retry_done.error_message);
    assert_eq!(retry_done.checksum_verified, Some(true));
    assert_eq!(std::fs::read(dir.path().join(&retry_done.file_name)).unwrap(), good_payload);

    srv.abort();
}

#[test]
fn test_17_sliding_speed_meter_smooths_bursty_ticks_and_tracks_steady_rate() {
    use crate::engine::manager::SlidingSpeedMeter;
    use std::time::Instant;

    let t0 = Instant::now();
    let mut meter = SlidingSpeedMeter::new(Duration::from_millis(1500), 0, t0);

    // Simulate a 100 MB/s connection whose 200ms slices arrive in uneven bursts (0 MB, 40 MB, 0 MB, 40 MB...)
    let mut total: u64 = 0;
    let mut observed = Vec::new();
    for step in 1..=20u64 {
        if step % 2 == 0 {
            total += 40 * 1024 * 1024; // 40 MiB every 400ms == steady 100 MiB/s average
        }
        let now = t0 + Duration::from_millis(step * 200);
        observed.push(meter.record_and_compute(now, total));
    }

    // After warm-up (>1.5s), reported throughput MUST stay smoothly centered around ~100 MiB/s
    // without oscillating to 0 MiB/s or spiking to 200 MiB/s!
    let steady = &observed[10..];
    let target = 100.0 * 1024.0 * 1024.0;
    for &bps in steady {
        let ratio = bps as f64 / target;
        assert!(
            (0.80..=1.20).contains(&ratio),
            "Expected smooth speed within ±20% of 100 MiB/s, got {:.1} MiB/s",
            bps as f64 / (1024.0 * 1024.0)
        );
    }
}

#[test]
fn test_18_speed_aware_dynamic_split_and_dual_http_clients() {
    use crate::engine::manager::compute_effective_split_threshold;
    use crate::engine::probe::{
        build_http_client_from_settings, build_multi_socket_http_client_from_settings,
    };

    let base_2mb = 2 * 1024 * 1024;
    // Slow / stalled segment -> preserves base 2 MiB threshold so stragglers get rescued immediately
    assert_eq!(compute_effective_split_threshold(base_2mb, 0), base_2mb);
    assert_eq!(compute_effective_split_threshold(base_2mb, 500 * 1024), base_2mb);

    // Fast 10 MiB/s segment -> requires at least ~2s (20 MiB) left before cutting its warm TCP socket
    assert_eq!(
        compute_effective_split_threshold(base_2mb, 10 * 1024 * 1024),
        20 * 1024 * 1024
    );

    // Ultra-fast 100 MiB/s segment -> capped cleanly at 32 MiB
    assert_eq!(
        compute_effective_split_threshold(base_2mb, 100 * 1024 * 1024),
        32 * 1024 * 1024
    );

    // Both multi-socket HTTP/1.1 client and HTTP/2 adaptive-window fallback client build cleanly
    let settings = crate::models::AppSettings::default();
    assert!(build_http_client_from_settings(&settings, false).is_ok());
    assert!(build_multi_socket_http_client_from_settings(&settings, false).is_ok());
}

#[test]
fn test_19_external_hls_task_preserves_live_speed_and_active_connections_in_telemetry() {
    let db = Database::open_in_memory().unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let mut snap = DownloadTaskSnapshot {
        id: "hls-live-speed-1".to_string(),
        url: "https://tutienhoi.com/video/ep5.m3u8".to_string(),
        final_url: None,
        file_name: "ep5.mkv".to_string(),
        save_dir: "C:\\Downloads".to_string(),
        category: crate::models::DownloadCategory::Video,
        total_bytes: Some(8_000_000_000),
        downloaded_bytes: 5_000_000_000,
        speed_bps: 48_000_000,
        eta_seconds: Some(62),
        resumable: true,
        status: TaskStatus::Downloading,
        queue_id: None,
        active_connections: 16,
        max_connections: 16,
        segments: Vec::new(),
        speed_limit_bps: None,
        checksum_algo: None,
        expected_checksum: None,
        computed_checksum: None,
        checksum_verified: None,
        is_media_stream: true,
        media_format_id: None,
        audio_only: false,
        embed_subtitles: true,
        etag: None,
        last_modified: None,
        referer: None,
        user_agent: None,
        error_message: None,
        created_at_ms: 1_700_000_000_000,
        completed_at_ms: None,
        post_action: None,
        av_scan_status: None,
        extracted_dir: None,
        allow_insecure_tls: false,
    };

    manager.insert_external_task(snap.clone(), None, None).unwrap();
    snap.speed_bps = 52_428_800; // 50 MB/s
    snap.downloaded_bytes = 5_200_000_000;
    snap.active_connections = 12;
    assert!(manager.update_external_task(snap.clone(), false).unwrap());

    let frame = manager.build_telemetry_frame();
    assert_eq!(frame.active_task_count, 1);
    assert_eq!(frame.total_download_speed_bps, 52_428_800);
    assert_eq!(frame.tasks[0].speed_bps, 52_428_800);
    assert_eq!(frame.tasks[0].active_connections, 12);
    assert!(frame.tasks[0].segments.is_empty());

    // Even if an external task passes non-empty segments, speed_bps & active_connections MUST NEVER zero out
    snap.segments = vec![crate::models::SegmentSnapshot {
        index: 0,
        start_byte: 0,
        current_byte: 5_200_000_000,
        end_byte: 7_999_999_999,
        speed_bps: 52_428_800,
        state: crate::models::SegmentState::Downloading,
        was_split: false,
    }];
    assert!(manager.update_external_task(snap, false).unwrap());
    let frame2 = manager.build_telemetry_frame();
    assert_eq!(frame2.total_download_speed_bps, 52_428_800);
    assert_eq!(frame2.tasks[0].speed_bps, 52_428_800);
    assert_eq!(frame2.tasks[0].active_connections, 12);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_20_single_connection_rate_limited_server_auto_collapses_without_splitting() {
    let payload: Vec<u8> = (0..(4 * 1024 * 1024))
        .map(|i| ((i * 73 + 19) & 0xFF) as u8)
        .collect();
    let expected_sha = hex::encode(sha2::Sha256::digest(&payload));
    let payload_arc = Arc::new(payload);
    let active_conns = Arc::new(AtomicUsize::new(0));
    let primary_finished = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let p_clone = Arc::clone(&payload_arc);
    let act_clone = Arc::clone(&active_conns);
    let pf_clone = Arc::clone(&primary_finished);

    // Mock server advertises Accept-Ranges: bytes, streams byte 0 smoothly at ~1.6 MB/s,
    // and enforces a strict 1-connection-per-IP limit (rejecting concurrent `start > 0` requests with 503).
    let app = Router::new().route(
        "/single-conn-only.bin",
        axum::routing::any(move |method: axum::http::Method, headers: HeaderMap| {
            let data = Arc::clone(&p_clone);
            let active = Arc::clone(&act_clone);
            let pf = Arc::clone(&pf_clone);
            async move {
                let total = data.len();
                if method == axum::http::Method::HEAD {
                    return (
                        StatusCode::OK,
                        [
                            (header::CONTENT_LENGTH, HeaderValue::from_str(&total.to_string()).unwrap()),
                            (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                        ],
                        Body::empty(),
                    )
                        .into_response();
                }

                let (start, end) = parse_byte_range(&headers, total).unwrap_or((0, total - 1));
                // Reject concurrent secondary workers (and avoid loopback startup race where a
                // secondary socket reaches the handler 1ms before segment #0 establishes).
                if start > 0 && (!pf.load(Ordering::Acquire) || active.load(Ordering::Acquire) > 0) {
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        [(header::RETRY_AFTER, HeaderValue::from_static("1"))],
                        Body::from("1 connection per IP limit"),
                    )
                        .into_response();
                }

                if active
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        [(header::RETRY_AFTER, HeaderValue::from_static("1"))],
                        Body::from("1 connection per IP limit"),
                    )
                        .into_response();
                }

                struct ActiveDropGuard {
                    active: Arc<AtomicUsize>,
                    pf: Arc<std::sync::atomic::AtomicBool>,
                    is_primary: bool,
                }
                impl Drop for ActiveDropGuard {
                    fn drop(&mut self) {
                        if self.is_primary {
                            self.pf.store(true, Ordering::Release);
                        }
                        self.active.fetch_sub(1, Ordering::AcqRel);
                    }
                }

                let len = end - start + 1;
                let content_range = format!("bytes {start}-{end}/{total}");
                let drop_guard = Arc::new(ActiveDropGuard {
                    active: Arc::clone(&active),
                    pf: Arc::clone(&pf),
                    is_primary: start == 0,
                });

                let stream = futures_util::stream::unfold((start, drop_guard), move |(pos, guard)| {
                    let data = Arc::clone(&data);
                    async move {
                        if pos > end {
                            drop(guard);
                            return None;
                        }
                        tokio::time::sleep(Duration::from_millis(18)).await;
                        let chunk_end = (pos + 65_536 - 1).min(end);
                        let bytes = data[pos..=chunk_end].to_vec();
                        Some((Ok::<Vec<u8>, std::io::Error>(bytes), (chunk_end + 1, guard)))
                    }
                });

                (
                    StatusCode::PARTIAL_CONTENT,
                    [
                        (header::CONTENT_LENGTH, HeaderValue::from_str(&len.to_string()).unwrap()),
                        (header::CONTENT_RANGE, HeaderValue::from_str(&content_range).unwrap()),
                        (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
                    ],
                    Body::from_stream(stream),
                )
                    .into_response()
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("single_collapse.db")).unwrap();
    let manager = DownloadManager::new(db).unwrap();

    let task = manager
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/single-conn-only.bin"),
            file_name: Some("single_only.bin".to_string()),
            save_dir: Some(dir.path().to_string_lossy().to_string()),
            max_connections: Some(8),
            checksum_algo: Some(ChecksumAlgorithm::Sha256),
            expected_checksum: Some(expected_sha.clone()),
            ..Default::default()
        })
        .await
        .unwrap();

    let done = tokio::time::timeout(
        Duration::from_secs(20),
        manager.wait_for_completion(&task.id),
    )
    .await
    .expect("Single-stream auto-collapse download timed out")
    .unwrap();

    assert_eq!(done.status, TaskStatus::Completed, "err={:?}", done.error_message);
    assert_eq!(done.max_connections, 1, "Expected auto-collapse to max_connections=1");
    assert_eq!(done.segments.len(), 1, "Expected unified single segment without splitting");
    assert_eq!(done.checksum_verified, Some(true));
    assert_eq!(
        compute_file_checksum(&dir.path().join(&done.file_name), ChecksumAlgorithm::Sha256)
            .await
            .unwrap(),
        expected_sha
    );

    srv.abort();
}
