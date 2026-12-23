use crate::clipboard::{classify_clipboard_url, spawn_clipboard_watcher};
use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{
    events, generate_rpc_token, AddDownloadRequest, AppSettings, BatchExpandRequest,
    BatchPreviewItem, BinaryToolStatus, CaptureSessionSnapshot, CaptureSource, ChecksumAlgorithm,
    ChecksumVerifyResult, ConnectionLogEntry, DownloadQueue, DownloadTaskSnapshot,
    ExtensionInterceptPayload, MediaProbeResult, ProbeUrlRequest, ProbeUrlResult,
    SniffedSubtitleHint, TaskStatus, UpdateInfo, UpdateProgressEvent,
    UpdateTaskPropertiesRequest,
};
use crate::rpc_server::RpcServerController;
use crate::scheduler::QueueScheduler;
use crate::storage::Database;
use crate::updater_native::{validate_release_url, NativeUpdater, DEFAULT_RELEASE_URL};
use crate::win_native;
use anyhow::{anyhow, Result};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const CAPTURE_MAX_ENTRIES: usize = 24;
const CAPTURE_TTL_MS: i64 = 5 * 60 * 1000;
const CAPTURE_DEDUP_WINDOW_MS: i64 = 3_000;

pub type HostEventCallback = Arc<dyn Fn(&str, String) + Send + Sync + 'static>;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInitConfig {
    pub db_path: Option<String>,
    pub app_version: Option<String>,
    pub enable_rpc: Option<bool>,
    pub enable_clipboard: Option<bool>,
    pub enable_telemetry: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedEventEnvelope {
    pub capture_id: String,
    pub source: CaptureSource,
    pub payload: ExtensionInterceptPayload,
    pub quick_start_task_id: Option<String>,
}

pub struct CoreRuntime {
    tokio_rt: parking_lot::Mutex<Option<tokio::runtime::Runtime>>,
    pub manager: Arc<DownloadManager>,
    pub media: Arc<MediaEngine>,
    pub scheduler: Arc<QueueScheduler>,
    pub rpc: Arc<RpcServerController>,
    pub updater: Arc<NativeUpdater>,
    captures: Arc<DashMap<String, CaptureSessionSnapshot>>,
    shutdown: Arc<AtomicBool>,
    clipboard_wake: Arc<(Mutex<bool>, Condvar)>,
    clipboard_thread: parking_lot::Mutex<Option<JoinHandle<()>>>,
    event_cb: HostEventCallback,
}

fn default_db_path() -> PathBuf {
    // Portable mode: if `portable.flag` sits beside the executable, keep DB & data local to the app folder
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if exe_dir.join("portable.flag").is_file() {
                let data_dir = exe_dir.join("data");
                let _ = std::fs::create_dir_all(&data_dir);
                return data_dir.join("min_downloader.db");
            }
        }
    }
    let dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("min_downloader.db")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl CoreRuntime {
    pub fn start(config: CoreInitConfig, event_cb: HostEventCallback) -> Result<Self> {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
            )
            .try_init();

        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()?;

        let db_path = config
            .db_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_db_path);

        let db = Database::open(&db_path)?;
        let manager = DownloadManager::new(db)?;
        let media = MediaEngine::new();
        let scheduler = QueueScheduler::new(Arc::clone(&manager), Arc::clone(&media));
        let captures: Arc<DashMap<String, CaptureSessionSnapshot>> = Arc::new(DashMap::new());
        let shutdown = Arc::new(AtomicBool::new(false));
        let clipboard_wake = Arc::new((Mutex::new(false), Condvar::new()));
        let updater = Arc::new(NativeUpdater::new(
            config
                .app_version
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
        ));

        // Wire scheduler callbacks -> host event callback
        let cb_power = Arc::clone(&event_cb);
        scheduler.set_power_countdown_listener(move |payload| {
            if let Ok(text) = serde_json::to_string(&payload) {
                (cb_power)(events::POWER_COUNTDOWN, text);
            }
        });
        let cb_qdone = Arc::clone(&event_cb);
        scheduler.set_queue_completed_listener(move |payload| {
            if let Ok(text) = serde_json::to_string(&payload) {
                (cb_qdone)(events::QUEUE_COMPLETED, text);
            }
        });

        let sched_bg = Arc::clone(&scheduler);
        let sched_stop = Arc::clone(&shutdown);
        tokio_rt.spawn(async move {
            sched_bg.spawn_background_loop_with_shutdown(sched_stop);
        });

        // Wire Extension RPC bridge
        let cap_rpc = Arc::clone(&captures);
        let cb_rpc = Arc::clone(&event_cb);
        let mgr_rpc = Arc::clone(&manager);
        let media_rpc = Arc::clone(&media);
        let handle_rpc = tokio_rt.handle().clone();
        let on_intercept = Arc::new(move |payload: ExtensionInterceptPayload| {
            let cap = Arc::clone(&cap_rpc);
            let cb = Arc::clone(&cb_rpc);
            let mgr = Arc::clone(&mgr_rpc);
            let med = Arc::clone(&media_rpc);
            handle_rpc.spawn(async move {
                Self::route_captured_payload(mgr, med, cap, cb, payload, CaptureSource::Extension)
                    .await;
            });
        });

        let cb_show = Arc::clone(&event_cb);
        let on_show_window = Arc::new(move || {
            (cb_show)(events::SHOW_WINDOW, "{}".to_string());
        });
        let cb_batch = Arc::clone(&event_cb);
        let on_batch = Arc::new(move |added: usize, skipped: usize| {
            let payload = json!({ "addedCount": added, "skippedCount": skipped }).to_string();
            (cb_batch)(events::INTERCEPT_BATCH, payload);
        });

        let rpc = RpcServerController::new_with_hooks(
            Arc::clone(&manager),
            Arc::clone(&media),
            Some(Arc::clone(&scheduler)),
            on_intercept,
            Some(on_show_window),
            Some(on_batch),
        );

        if config.enable_rpc.unwrap_or(true) {
            let rpc_port = manager.get_settings().rpc_port;
            let rpc_boot = Arc::clone(&rpc);
            tokio_rt.spawn(async move {
                if let Err(err) = rpc_boot.start_or_rebind(rpc_port).await {
                    tracing::warn!("Could not bind RPC bridge port {}: {}", rpc_port, err);
                }
            });
        }

        // Clipboard watcher
        let clipboard_handle = if config.enable_clipboard.unwrap_or(true) {
            let cap_clip = Arc::clone(&captures);
            let cb_clip = Arc::clone(&event_cb);
            let mgr_clip = Arc::clone(&manager);
            let media_clip = Arc::clone(&media);
            let rt_clip = tokio_rt.handle().clone();
            spawn_clipboard_watcher(
                Arc::clone(&manager),
                Arc::clone(&shutdown),
                Arc::clone(&clipboard_wake),
                Arc::new(move |payload| {
                    let cap = Arc::clone(&cap_clip);
                    let cb = Arc::clone(&cb_clip);
                    let mgr = Arc::clone(&mgr_clip);
                    let med = Arc::clone(&media_clip);
                    rt_clip.spawn(async move {
                        Self::route_captured_payload(
                            mgr,
                            med,
                            cap,
                            cb,
                            payload,
                            CaptureSource::Clipboard,
                        )
                        .await;
                    });
                }),
            )
        } else {
            None
        };

        // Real-time telemetry loop (140ms active / 650ms idle with dirty-fingerprint skip)
        if config.enable_telemetry.unwrap_or(true) {
            let mgr_tel = Arc::clone(&manager);
            let cb_tel = Arc::clone(&event_cb);
            let stop_tel = Arc::clone(&shutdown);
            tokio_rt.spawn(async move {
                let mut completed_seen: HashSet<String> = mgr_tel
                    .list_downloads()
                    .into_iter()
                    .filter(|t| t.status == TaskStatus::Completed)
                    .map(|t| t.id)
                    .collect();
                let mut last_idle_fingerprint: Option<u64> = None;
                let mut idle_skips: u8 = 0;

                while !stop_tel.load(Ordering::Acquire) {
                    let frame = mgr_tel.build_telemetry_frame();
                    let live_ids: HashSet<&str> =
                        frame.tasks.iter().map(|t| t.id.as_str()).collect();
                    completed_seen.retain(|id| live_ids.contains(id.as_str()));

                    for task in &frame.tasks {
                        if task.status == TaskStatus::Completed
                            && completed_seen.insert(task.id.clone())
                        {
                            let done_json = json!({
                                "taskId": task.id,
                                "fileName": task.file_name,
                            })
                            .to_string();
                            (cb_tel)(events::TASK_COMPLETED, done_json);
                        }
                    }

                    let active = frame.active_task_count > 0;
                    let should_emit = if active {
                        last_idle_fingerprint = None;
                        idle_skips = 0;
                        true
                    } else {
                        let fp = Self::telemetry_fingerprint(&frame);
                        if last_idle_fingerprint == Some(fp) && idle_skips < 5 {
                            idle_skips += 1;
                            false
                        } else {
                            last_idle_fingerprint = Some(fp);
                            idle_skips = 0;
                            true
                        }
                    };

                    if should_emit {
                        if let Ok(serialized) = serde_json::to_string(&frame) {
                            (cb_tel)(events::TELEMETRY, serialized);
                        }
                    }

                    tokio::time::sleep(Duration::from_millis(if active { 140 } else { 650 })).await;
                }
            });
        }

        Ok(Self {
            tokio_rt: parking_lot::Mutex::new(Some(tokio_rt)),
            manager,
            media,
            scheduler,
            rpc,
            updater,
            captures,
            shutdown,
            clipboard_wake,
            clipboard_thread: parking_lot::Mutex::new(clipboard_handle),
            event_cb,
        })
    }

    fn telemetry_fingerprint(frame: &crate::models::TelemetryFrame) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        frame.total_download_speed_bps.hash(&mut h);
        frame.active_task_count.hash(&mut h);
        frame.tasks.len().hash(&mut h);
        for t in &frame.tasks {
            t.id.hash(&mut h);
            t.downloaded_bytes.hash(&mut h);
            t.total_bytes.hash(&mut h);
            t.speed_bps.hash(&mut h);
            (t.status as u8).hash(&mut h);
            t.file_name.hash(&mut h);
            t.queue_id.hash(&mut h);
            t.checksum_verified.hash(&mut h);
            t.computed_checksum.hash(&mut h);
            t.av_scan_status.hash(&mut h);
            t.extracted_dir.hash(&mut h);
            t.speed_limit_bps.hash(&mut h);
            t.max_connections.hash(&mut h);
            t.error_message.hash(&mut h);
        }
        h.finish()
    }

    fn prune_captures(captures: &DashMap<String, CaptureSessionSnapshot>, now: i64) {
        let expired: Vec<String> = captures
            .iter()
            .filter(|e| now.saturating_sub(e.value().created_at_ms) > CAPTURE_TTL_MS)
            .map(|e| e.key().clone())
            .collect();
        for k in expired {
            captures.remove(&k);
        }
        if captures.len() >= CAPTURE_MAX_ENTRIES {
            let mut entries: Vec<(String, i64)> = captures
                .iter()
                .map(|e| (e.key().clone(), e.value().created_at_ms))
                .collect();
            entries.sort_by_key(|(_, ts)| *ts);
            let remove_count = entries.len().saturating_sub(CAPTURE_MAX_ENTRIES - 1);
            for (k, _) in entries.into_iter().take(remove_count) {
                captures.remove(&k);
            }
        }
    }

    async fn route_captured_payload(
        manager: Arc<DownloadManager>,
        _media: Arc<MediaEngine>,
        captures: Arc<DashMap<String, CaptureSessionSnapshot>>,
        event_cb: HostEventCallback,
        payload: ExtensionInterceptPayload,
        source: CaptureSource,
    ) {
        let settings = manager.get_settings();
        let is_media = payload.is_media_stream.unwrap_or(false);
        let now = now_ms();

        // Evict stale capture sessions (and sensitive cookies) before inserting
        Self::prune_captures(&captures, now);

        // Deduplicate identical URL captured within the short dedup window
        let dup_exists = captures.iter().any(|entry| {
            entry.value().payload.url == payload.url
                && now.saturating_sub(entry.value().created_at_ms) < CAPTURE_DEDUP_WINDOW_MS
        });
        if dup_exists {
            return;
        }

        // Quick-start mode for direct files when enabled
        let mut initial_error: Option<String> = None;
        if settings.skip_capture_dialog && !is_media {
            let req = AddDownloadRequest {
                url: payload.url.clone(),
                file_name: payload.file_name.clone(),
                max_connections: Some(settings.default_max_connections),
                start_immediately: Some(true),
                referer: payload.referer.clone(),
                user_agent: payload.user_agent.clone(),
                cookies: payload.cookies.clone(),
                is_media_stream: Some(false),
                ..Default::default()
            };
            match manager.add_download(req).await {
                Ok(task) => {
                    let env = CapturedEventEnvelope {
                        capture_id: String::new(),
                        source,
                        payload,
                        quick_start_task_id: Some(task.id),
                    };
                    if let Ok(text) = serde_json::to_string(&env) {
                        (event_cb)(events::INTERCEPT_DOWNLOAD, text);
                    }
                    return;
                }
                Err(err) => {
                    initial_error = Some(err.to_string());
                }
            }
        }

        let capture_id = Uuid::new_v4().to_string();
        let session = CaptureSessionSnapshot {
            capture_id: capture_id.clone(),
            source,
            payload: payload.clone(),
            created_at_ms: now,
            initial_error,
        };
        captures.insert(capture_id.clone(), session);

        let env = CapturedEventEnvelope {
            capture_id,
            source,
            payload,
            quick_start_task_id: None,
        };
        if let Ok(text) = serde_json::to_string(&env) {
            (event_cb)(events::INTERCEPT_DOWNLOAD, text);
        }
    }

    // =========================================================================
    // Typed Async Facade (100% FFI-free API for Pure Rust Iced consumers)
    // =========================================================================

    pub fn get_disk_free_bytes(&self, path: Option<&str>) -> Option<u64> {
        let dir = path
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| self.manager.get_settings().default_save_dir);
        crate::engine::probe::query_disk_free_bytes(Path::new(&dir))
    }

    pub async fn probe_url(&self, req: ProbeUrlRequest) -> Result<ProbeUrlResult> {
        self.manager.probe_url(req).await
    }

    pub async fn add_download_smart(&self, req: AddDownloadRequest) -> Result<DownloadTaskSnapshot> {
        let is_media = req.is_media_stream.unwrap_or_else(|| {
            classify_clipboard_url(req.url.trim(), &[])
                .map(|m| m.is_media_stream)
                .unwrap_or(false)
        });
        if is_media {
            let mut mreq = req;
            mreq.is_media_stream = Some(true);
            self.media
                .start_media_download(Arc::clone(&self.manager), mreq)
                .await
        } else {
            self.manager.add_download(req).await
        }
    }

    pub async fn add_batch_downloads(
        &self,
        reqs: Vec<AddDownloadRequest>,
    ) -> Result<Vec<DownloadTaskSnapshot>> {
        self.manager.add_batch_downloads(reqs).await
    }

    pub fn expand_batch_pattern(&self, req: &BatchExpandRequest) -> Result<Vec<BatchPreviewItem>> {
        self.manager.expand_batch(req)
    }

    pub async fn pause_task(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        if self
            .manager
            .get_task(task_id)
            .map(|t| t.is_media_stream)
            .unwrap_or(false)
        {
            self.media
                .cancel_media_task_and_wait(task_id, CancelReason::Pause)
                .await;
            return self.manager.mark_task_paused(task_id);
        }
        self.manager.pause_download(task_id).await
    }

    pub async fn resume_task(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        if let Some(existing) = self.manager.get_task(task_id) {
            if existing.is_media_stream {
                return self
                    .media
                    .resume_existing_media_task(Arc::clone(&self.manager), task_id)
                    .await;
            }
        }
        self.manager.resume_download(task_id).await
    }

    pub async fn pause_all(&self) -> Result<()> {
        self.scheduler.stop_all_running_queues().await;
        self.media.cancel_all_media_tasks(CancelReason::Pause).await;
        self.manager.pause_all().await
    }

    pub async fn resume_all(&self) -> Result<()> {
        let http_res = self.manager.resume_all().await;
        self.media
            .resume_all_paused_media(Arc::clone(&self.manager))
            .await;
        http_res
    }

    pub async fn delete_task(&self, task_id: &str, delete_file: bool) -> Result<()> {
        let maybe_save_dir = self.manager.get_task(task_id).map(|t| t.save_dir);
        self.media
            .cancel_media_task_and_wait(task_id, CancelReason::Delete)
            .await;
        if let Some(sd) = maybe_save_dir {
            let hls_tmp =
                crate::media::hls_downloader::temp_hls_work_dir(Path::new(&sd), task_id);
            let _ = tokio::fs::remove_dir_all(hls_tmp).await;
        }
        self.manager.delete_download(task_id, delete_file).await
    }

    pub async fn refresh_task_url(
        &self,
        task_id: &str,
        new_url: String,
        cookies: Option<String>,
        referer: Option<String>,
    ) -> Result<DownloadTaskSnapshot> {
        let is_media = self
            .manager
            .get_task(task_id)
            .map(|t| t.is_media_stream)
            .unwrap_or(false);
        if is_media {
            self.media
                .cancel_media_task_and_wait(task_id, CancelReason::Pause)
                .await;
        }
        let snap = self
            .manager
            .refresh_download_url(task_id, new_url, cookies, referer)
            .await?;
        if is_media {
            self.media
                .resume_existing_media_task(Arc::clone(&self.manager), task_id)
                .await
        } else {
            Ok(snap)
        }
    }

    pub async fn retry_failed_tasks(&self) -> Result<usize> {
        let mut count = self.manager.retry_failed_downloads().await?;
        let failed_media_ids: Vec<String> = self
            .manager
            .list_downloads()
            .into_iter()
            .filter(|t| t.is_media_stream && t.status == TaskStatus::Failed)
            .map(|t| t.id)
            .collect();
        for id in failed_media_ids {
            if self
                .media
                .resume_existing_media_task(Arc::clone(&self.manager), &id)
                .await
                .is_ok()
            {
                count += 1;
            }
        }
        Ok(count)
    }

    pub async fn clear_completed_tasks(&self) -> Result<usize> {
        self.manager.clear_completed_tasks().await
    }

    pub fn update_task_properties(
        &self,
        req: UpdateTaskPropertiesRequest,
    ) -> Result<DownloadTaskSnapshot> {
        self.manager.update_task_properties(req)
    }

    pub fn set_task_speed_limit(
        &self,
        task_id: &str,
        speed_limit_bps: Option<u64>,
    ) -> Result<DownloadTaskSnapshot> {
        self.manager.set_task_speed_limit(task_id, speed_limit_bps)
    }

    pub fn set_task_max_connections(
        &self,
        task_id: &str,
        max_connections: u16,
    ) -> Result<DownloadTaskSnapshot> {
        self.manager
            .set_task_max_connections(task_id, max_connections)
    }

    pub async fn verify_task_checksum(
        &self,
        task_id: &str,
        algo: ChecksumAlgorithm,
        expected: Option<String>,
    ) -> Result<ChecksumVerifyResult> {
        self.manager
            .verify_task_checksum(task_id, algo, expected)
            .await
    }

    pub fn get_task_logs(&self, task_id: &str) -> Vec<ConnectionLogEntry> {
        self.manager.get_task_logs(task_id)
    }

    pub async fn open_task_file(&self, task_id: &str) -> Result<()> {
        let task = self
            .manager
            .get_task(task_id)
            .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
        if task.status != TaskStatus::Completed {
            return Err(anyhow!("Tác vụ chưa tải hoàn tất nên không thể mở tệp."));
        }
        let file_path = PathBuf::from(&task.save_dir).join(&task.file_name);
        if !file_path.is_file() {
            return Err(anyhow!(
                "Tệp chưa tồn tại trên ổ đĩa: {}",
                file_path.display()
            ));
        }
        tokio::task::spawn_blocking(move || win_native::shell_open_path(&file_path))
            .await
            .map_err(|e| anyhow!("shell_open_path join error: {e}"))?
    }

    pub async fn open_task_folder(&self, task_id: &str) -> Result<()> {
        let task = self
            .manager
            .get_task(task_id)
            .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
        let dir_path = PathBuf::from(&task.save_dir);
        let file_path = dir_path.join(&task.file_name);
        tokio::task::spawn_blocking(move || win_native::reveal_in_explorer(&file_path, &dir_path))
            .await
            .map_err(|e| anyhow!("reveal_in_explorer join error: {e}"))?
    }

    pub async fn scan_task_with_defender(&self, task_id: &str) -> Result<(bool, String)> {
        let task = self
            .manager
            .get_task(task_id)
            .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
        let file_path = PathBuf::from(&task.save_dir).join(&task.file_name);
        if !file_path.is_file() {
            return Err(anyhow!("Tệp chưa tồn tại: {}", file_path.display()));
        }
        tokio::task::spawn_blocking(move || win_native::scan_file_with_defender(&file_path))
            .await
            .map_err(|e| anyhow!("scan_file_with_defender join error: {e}"))?
    }

    pub async fn extract_task_archive(&self, task_id: &str) -> Result<String> {
        let task = self
            .manager
            .get_task(task_id)
            .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
        let file_path = PathBuf::from(&task.save_dir).join(&task.file_name);
        if !file_path.is_file() {
            return Err(anyhow!("Tệp chưa tồn tại: {}", file_path.display()));
        }
        let dest_dir = tokio::task::spawn_blocking(move || {
            crate::engine::batch::extract_zip_archive(&file_path)
        })
        .await
        .map_err(|e| anyhow!("extract_zip_archive join error: {e}"))??;
        Ok(dest_dir.to_string_lossy().to_string())
    }

    pub async fn probe_media_url(
        &self,
        url: &str,
        cookies: Option<&str>,
        referer: Option<&str>,
        sniffed: Option<&[SniffedSubtitleHint]>,
    ) -> Result<MediaProbeResult> {
        let settings = self.manager.get_settings();
        self.media
            .probe_media_url(url, cookies, referer, sniffed, &settings)
            .await
    }

    pub async fn get_binary_tools_status(&self) -> BinaryToolStatus {
        let settings = self.manager.get_settings();
        self.media.get_binary_status(&settings).await
    }

    pub async fn install_ytdlp(&self) -> Result<BinaryToolStatus> {
        let settings = self.manager.get_settings();
        self.media.install_ytdlp(&settings).await
    }

    pub async fn update_ytdlp(&self) -> Result<BinaryToolStatus> {
        let settings = self.manager.get_settings();
        self.media.update_ytdlp(&settings).await
    }

    pub async fn install_ffmpeg(&self) -> Result<BinaryToolStatus> {
        let settings = self.manager.get_settings();
        self.media.install_ffmpeg(&settings).await
    }

    pub fn list_queues(&self) -> Result<Vec<DownloadQueue>> {
        self.manager.database().list_queues()
    }

    pub fn save_queue(&self, mut queue: DownloadQueue) -> Result<DownloadQueue> {
        queue.name = queue.name.trim().to_string();
        if queue.name.is_empty() {
            return Err(anyhow!("Tên hàng đợi không được để trống."));
        }
        queue.max_concurrent = queue.max_concurrent.clamp(1, 16);
        queue.speed_limit_bps = queue.speed_limit_bps.filter(|&v| v > 0);
        if queue.enabled_schedule && queue.active_days.is_empty() {
            return Err(anyhow!(
                "Vui lòng chọn ít nhất 1 ngày hoạt động khi bật lịch tự động."
            ));
        }
        let saved = self.manager.database().update_queue_metadata(&queue)?;
        self.manager
            .sync_queue_speed_limit(&saved.id, saved.speed_limit_bps);
        Ok(saved)
    }

    pub async fn delete_queue(&self, queue_id: &str) -> Result<()> {
        let _ = self.scheduler.stop_queue(queue_id).await;
        self.manager.clear_queue_from_tasks(queue_id);
        self.manager.database().delete_queue(queue_id)
    }

    pub async fn start_queue(&self, queue_id: &str) -> Result<()> {
        self.scheduler.start_queue(queue_id).await
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Result<()> {
        self.scheduler.stop_queue(queue_id).await
    }

    pub fn assign_task_to_queue(
        &self,
        task_id: &str,
        queue_id: Option<String>,
    ) -> Result<DownloadTaskSnapshot> {
        self.manager.assign_task_to_queue(task_id, queue_id)
    }

    pub fn reorder_queue_tasks(
        &self,
        queue_id: &str,
        task_ids: &[String],
    ) -> Result<Option<DownloadQueue>> {
        self.manager
            .database()
            .reorder_queue_tasks(queue_id, task_ids)
    }

    pub fn cancel_power_action(&self) {
        self.scheduler.cancel_power_action();
    }

    pub async fn import_links(
        &self,
        format: &str,
        content: &str,
        save_dir: Option<String>,
        queue_id: Option<String>,
        start_immediately: bool,
    ) -> Result<Vec<DownloadTaskSnapshot>> {
        let mut reqs = crate::engine::batch::parse_import_links(format, content)?;
        for r in &mut reqs {
            if r.save_dir.is_none() {
                r.save_dir = save_dir.clone();
            }
            if r.queue_id.is_none() {
                r.queue_id = queue_id.clone();
            }
            r.start_immediately = Some(start_immediately);
        }
        self.manager.add_batch_downloads(reqs).await
    }

    pub fn export_tasks(
        &self,
        format: &str,
        filter_ids: Option<&[String]>,
    ) -> Result<(String, usize)> {
        let mut tasks = self.manager.list_downloads();
        if let Some(ids) = filter_ids {
            if !ids.is_empty() {
                tasks.retain(|t| ids.iter().any(|id| id == &t.id));
            }
        }
        let content = crate::engine::batch::export_tasks_to_format(&tasks, format)?;
        Ok((content, tasks.len()))
    }

    pub fn backup_database(&self, dest_path: &Path) -> Result<()> {
        self.manager.database().backup_database(dest_path)
    }

    pub fn vacuum_database(&self) -> Result<()> {
        self.manager.database().vacuum_and_optimize()
    }

    pub fn cleanup_orphan_temp_files(&self) -> usize {
        self.manager.cleanup_orphan_temp_files()
    }

    pub fn test_notification(&self) {
        let st = self.manager.get_settings();
        if st.notifications_enabled {
            win_native::show_windows_toast(
                "Min Downloader",
                "Thông báo hệ thống đang hoạt động bình thường!",
            );
        }
        if st.completion_sound_enabled {
            win_native::play_completion_sound();
        }
    }

    pub fn regenerate_rpc_token(&self) -> Result<AppSettings> {
        let mut settings = self.manager.get_settings();
        settings.rpc_token = generate_rpc_token();
        let updated = self.manager.update_settings(settings)?;
        if let Ok(text) = serde_json::to_string(&updated) {
            (self.event_cb)(events::SETTINGS_CHANGED, text);
        }
        Ok(updated)
    }

    pub fn get_extension_install_dir(&self) -> Option<String> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let ext_dir = dir.join("browser-extension");
                if ext_dir.is_dir() {
                    return Some(ext_dir.to_string_lossy().to_string());
                }
            }
        }
        if let Some(local) = dirs::data_local_dir() {
            let fallback = local.join("Min Downloader").join("browser-extension");
            if fallback.is_dir() {
                return Some(fallback.to_string_lossy().to_string());
            }
        }
        None
    }

    pub async fn update_settings_full(&self, settings: AppSettings) -> Result<AppSettings> {
        let prev = self.manager.get_settings();
        let updated = self.manager.update_settings(settings)?;

        if updated.launch_at_startup != prev.launch_at_startup
            || (updated.launch_at_startup
                && updated.start_minimized_to_tray != prev.start_minimized_to_tray)
        {
            if let Err(err) = win_native::set_launch_at_startup(updated.launch_at_startup) {
                tracing::warn!("Could not update Windows startup registry key: {err}");
            }
        }

        if updated.rpc_port != prev.rpc_port {
            if let Err(bind_err) = self.rpc.start_or_rebind(updated.rpc_port).await {
                let mut rollback = updated.clone();
                rollback.rpc_port = prev.rpc_port;
                let _ = self.manager.update_settings(rollback);
                return Err(anyhow!(
                    "Không thể mở cổng RPC {}: {}",
                    updated.rpc_port,
                    bind_err
                ));
            }
        }

        if updated.ffmpeg_path != prev.ffmpeg_path || updated.ytdlp_path != prev.ytdlp_path {
            self.media.invalidate_binary_cache().await;
        }

        if let Ok(text) = serde_json::to_string(&updated) {
            (self.event_cb)(events::SETTINGS_CHANGED, text);
        }
        Ok(updated)
    }

    pub fn get_capture_session(&self, capture_id: &str) -> Option<CaptureSessionSnapshot> {
        self.captures.get(capture_id).map(|v| v.clone())
    }

    pub fn dismiss_capture_session(&self, capture_id: &str) {
        self.captures.remove(capture_id);
    }

    pub async fn capture_external_url(
        &self,
        url: &str,
        is_media_override: Option<bool>,
        source: CaptureSource,
    ) -> Result<()> {
        let clean = url.trim().to_string();
        let parsed = url::Url::parse(&clean).map_err(|_| anyhow!("URL không hợp lệ."))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(anyhow!("Chỉ hỗ trợ liên kết http:// hoặc https://."));
        }
        let is_media = is_media_override.unwrap_or_else(|| {
            classify_clipboard_url(&clean, &[])
                .map(|m| m.is_media_stream)
                .unwrap_or(false)
        });
        let payload = ExtensionInterceptPayload {
            url: clean.clone(),
            page_url: if is_media { Some(clean) } else { None },
            file_name: None,
            file_size: None,
            mime_type: None,
            referer: None,
            user_agent: None,
            cookies: None,
            tab_title: None,
            is_media_stream: Some(is_media),
            sniffed_subtitles: None,
        };
        Self::route_captured_payload(
            Arc::clone(&self.manager),
            Arc::clone(&self.media),
            Arc::clone(&self.captures),
            Arc::clone(&self.event_cb),
            payload,
            source,
        )
        .await;
        Ok(())
    }

    pub async fn check_for_update(&self, manual: bool) -> Result<UpdateInfo> {
        let info = self.updater.check_for_update(&self.manager, manual).await?;
        if info.available {
            if let Ok(text) = serde_json::to_string(&info) {
                (self.event_cb)(events::UPDATE_AVAILABLE, text);
            }
        }
        Ok(info)
    }

    pub async fn install_available_update(
        &self,
        on_progress: impl Fn(UpdateProgressEvent) + Send + Sync + 'static,
    ) -> Result<()> {
        let cb = Arc::clone(&self.event_cb);
        self.updater
            .install_available_update(
                Arc::clone(&self.manager),
                Arc::clone(&self.media),
                move |ev| {
                    if let Ok(text) = serde_json::to_string(&ev) {
                        (cb)(events::UPDATE_PROGRESS, text);
                    }
                    on_progress(ev);
                },
            )
            .await
    }

    pub fn skip_update_version(&self, version: &str) -> Result<AppSettings> {
        let mut settings = self.manager.get_settings();
        let clean = version.trim().trim_start_matches('v').to_string();
        settings.skipped_update_version = if clean.is_empty() { None } else { Some(clean) };
        let updated = self.manager.update_settings(settings)?;
        if let Ok(text) = serde_json::to_string(&updated) {
            (self.event_cb)(events::SETTINGS_CHANGED, text);
        }
        Ok(updated)
    }

    pub fn open_release_page(&self, url: Option<&str>) -> Result<()> {
        let target = url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_RELEASE_URL);
        let validated = validate_release_url(target)?;
        win_native::open_external_url(&validated)
    }

    /// Async-safe graceful shutdown (safe to await inside Iced/Tokio runtime without `block_on` panic).
    pub async fn shutdown_gracefully_async(&self) {
        self.stop_sync_resources();
        self.scheduler.stop_all_running_queues().await;
        self.media.cancel_all_media_tasks(CancelReason::Pause).await;
        let _ = self.manager.pause_all().await;
        self.rpc.stop().await;
        let db = self.manager.database().clone();
        let _ = tokio::task::spawn_blocking(move || db.checkpoint_wal()).await;
    }

    fn stop_sync_resources(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.scheduler.cancel_power_action();
        self.captures.clear();

        let (lock, cvar) = &*self.clipboard_wake;
        if let Ok(mut stopped) = lock.lock() {
            *stopped = true;
        }
        cvar.notify_all();
        if let Some(handle) = self.clipboard_thread.lock().take() {
            let _ = handle.join();
        }
    }

    pub fn dispatch_command(&self, cmd: &str, payload_json: &str) -> Result<Value> {
        let args: Value = if payload_json.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(payload_json)
                .map_err(|e| anyhow!("Invalid JSON payload for `{cmd}`: {e}"))?
        };

        let handle = self
            .tokio_rt
            .lock()
            .as_ref()
            .map(|rt| rt.handle().clone())
            .ok_or_else(|| anyhow!("CoreRuntime already shut down"))?;
        handle.block_on(self.dispatch_async(cmd, args))
    }

    async fn dispatch_async(&self, cmd: &str, args: Value) -> Result<Value> {
        match cmd {
            "list_downloads" => Ok(serde_json::to_value(self.manager.list_downloads())?),
            "get_telemetry_frame" => Ok(serde_json::to_value(self.manager.build_telemetry_frame())?),
            "get_settings" => Ok(serde_json::to_value(self.manager.get_settings())?),
            "list_queues" => Ok(serde_json::to_value(self.manager.database().list_queues()?)?),
            "get_rpc_bridge_status" => Ok(serde_json::to_value(self.rpc.status())?),
            "get_disk_free_bytes" => {
                let path_str = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| self.manager.get_settings().default_save_dir);
                let free = crate::engine::probe::query_disk_free_bytes(Path::new(&path_str));
                Ok(json!({ "path": path_str, "freeBytes": free }))
            }
            "probe_url" => {
                let req: ProbeUrlRequest = serde_json::from_value(
                    args.get("req").cloned().unwrap_or(args),
                )?;
                let res = self.manager.probe_url(req).await?;
                Ok(serde_json::to_value(res)?)
            }
            "add_download" => {
                let req: AddDownloadRequest = serde_json::from_value(
                    args.get("req").cloned().unwrap_or(args),
                )?;
                let task = if req.is_media_stream.unwrap_or(false) {
                    self.media
                        .start_media_download(Arc::clone(&self.manager), req)
                        .await?
                } else {
                    self.manager.add_download(req).await?
                };
                Ok(serde_json::to_value(task)?)
            }
            "add_batch_downloads" => {
                let reqs: Vec<AddDownloadRequest> = serde_json::from_value(
                    args.get("reqs").cloned().unwrap_or(args),
                )?;
                let tasks = self.manager.add_batch_downloads(reqs).await?;
                Ok(serde_json::to_value(tasks)?)
            }
            "expand_batch_pattern" => {
                let req: BatchExpandRequest = serde_json::from_value(
                    args.get("req").cloned().unwrap_or(args),
                )?;
                let items = self.manager.expand_batch(&req)?;
                Ok(serde_json::to_value(items)?)
            }
            "pause_download" => {
                let task_id = req_str(&args, "taskId")?;
                let snap = self.pause_task(&task_id).await?;
                Ok(serde_json::to_value(snap)?)
            }
            "resume_download" => {
                let task_id = req_str(&args, "taskId")?;
                if let Some(existing) = self.manager.get_task(&task_id) {
                    if existing.is_media_stream {
                        let snap = self
                            .media
                            .resume_existing_media_task(Arc::clone(&self.manager), &task_id)
                            .await?;
                        return Ok(serde_json::to_value(snap)?);
                    }
                }
                let snap = self.manager.resume_download(&task_id).await?;
                Ok(serde_json::to_value(snap)?)
            }
            "pause_all" => {
                self.scheduler.stop_all_running_queues().await;
                self.media.cancel_all_media_tasks(CancelReason::Pause).await;
                self.manager.pause_all().await?;
                Ok(Value::Null)
            }
            "resume_all" => {
                let http_res = self.manager.resume_all().await;
                self.media
                    .resume_all_paused_media(Arc::clone(&self.manager))
                    .await;
                http_res?;
                Ok(Value::Null)
            }
            "delete_download" => {
                let task_id = req_str(&args, "taskId")?;
                let delete_file = args
                    .get("deleteFile")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let maybe_save_dir = self.manager.get_task(&task_id).map(|t| t.save_dir);
                self.media
                    .cancel_media_task_and_wait(&task_id, CancelReason::Delete)
                    .await;
                if let Some(sd) = maybe_save_dir {
                    let hls_tmp =
                        crate::media::hls_downloader::temp_hls_work_dir(Path::new(&sd), &task_id);
                    let _ = tokio::fs::remove_dir_all(hls_tmp).await;
                }
                self.manager.delete_download(&task_id, delete_file).await?;
                Ok(Value::Null)
            }
            "refresh_download_url" => {
                let task_id = req_str(&args, "taskId")?;
                let new_url = req_str(&args, "newUrl")?;
                let cookies = opt_str(&args, "cookies");
                let referer = opt_str(&args, "referer");
                let is_media = self
                    .manager
                    .get_task(&task_id)
                    .map(|t| t.is_media_stream)
                    .unwrap_or(false);
                if is_media {
                    self.media
                        .cancel_media_task_and_wait(&task_id, CancelReason::Pause)
                        .await;
                }
                let snap = self
                    .manager
                    .refresh_download_url(&task_id, new_url, cookies, referer)
                    .await?;
                let final_snap = if is_media {
                    self.media
                        .resume_existing_media_task(Arc::clone(&self.manager), &task_id)
                        .await?
                } else {
                    snap
                };
                Ok(serde_json::to_value(final_snap)?)
            }
            "set_task_speed_limit" => {
                let task_id = req_str(&args, "taskId")?;
                let speed_limit_bps = args.get("speedLimitBps").and_then(|v| v.as_u64());
                let snap = self
                    .manager
                    .set_task_speed_limit(&task_id, speed_limit_bps)?;
                Ok(serde_json::to_value(snap)?)
            }
            "set_task_max_connections" => {
                let task_id = req_str(&args, "taskId")?;
                let raw_mc = args
                    .get("maxConnections")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| anyhow!("Missing `maxConnections`"))?;
                let max_connections = raw_mc.clamp(1, 32) as u16;
                let snap = self
                    .manager
                    .set_task_max_connections(&task_id, max_connections)?;
                Ok(serde_json::to_value(snap)?)
            }
            "update_task_properties" => {
                let req: UpdateTaskPropertiesRequest =
                    serde_json::from_value(args.get("req").cloned().unwrap_or(args))?;
                let snap = self.manager.update_task_properties(req)?;
                Ok(serde_json::to_value(snap)?)
            }
            "assign_task_to_queue" => {
                let task_id = req_str(&args, "taskId")?;
                let queue_id = opt_str(&args, "queueId");
                let snap = self.manager.assign_task_to_queue(&task_id, queue_id)?;
                Ok(serde_json::to_value(snap)?)
            }
            "reorder_queue_tasks" => {
                let queue_id = req_str(&args, "queueId")?;
                let task_ids: Vec<String> = serde_json::from_value(
                    args.get("taskIds")
                        .cloned()
                        .ok_or_else(|| anyhow!("Missing `taskIds`"))?,
                )?;
                let updated = self
                    .manager
                    .database()
                    .reorder_queue_tasks(&queue_id, &task_ids)?;
                Ok(serde_json::to_value(updated)?)
            }
            "clear_completed_tasks" => {
                let count = self.manager.clear_completed_tasks().await?;
                Ok(json!({ "removedCount": count }))
            }
            "retry_failed_tasks" => {
                let mut count = self.manager.retry_failed_downloads().await?;
                let failed_media_ids: Vec<String> = self
                    .manager
                    .list_downloads()
                    .into_iter()
                    .filter(|t| t.is_media_stream && t.status == TaskStatus::Failed)
                    .map(|t| t.id)
                    .collect();
                for id in failed_media_ids {
                    if self
                        .media
                        .resume_existing_media_task(Arc::clone(&self.manager), &id)
                        .await
                        .is_ok()
                    {
                        count += 1;
                    }
                }
                Ok(json!({ "retriedCount": count }))
            }
            "cleanup_orphan_temp_files" => {
                let removed = self.manager.cleanup_orphan_temp_files();
                Ok(json!({ "removedCount": removed }))
            }
            "install_ffmpeg" => {
                let settings = self.manager.get_settings();
                let status = self.media.install_ffmpeg(&settings).await?;
                Ok(serde_json::to_value(status)?)
            }
            "update_ytdlp" => {
                let settings = self.manager.get_settings();
                let status = self.media.update_ytdlp(&settings).await?;
                Ok(serde_json::to_value(status)?)
            }
            "regenerate_rpc_token" => {
                let mut settings = self.manager.get_settings();
                settings.rpc_token = generate_rpc_token();
                let updated = self.manager.update_settings(settings)?;
                if let Ok(text) = serde_json::to_string(&updated) {
                    (self.event_cb)(events::SETTINGS_CHANGED, text);
                }
                Ok(serde_json::to_value(updated)?)
            }
            "import_links" => {
                let format = opt_str(&args, "format").unwrap_or_else(|| "txt".to_string());
                let content = req_str(&args, "content")?;
                let save_dir = opt_str(&args, "saveDir").filter(|s| !s.trim().is_empty());
                let queue_id = opt_str(&args, "queueId").filter(|s| !s.trim().is_empty());
                let start_now = args
                    .get("startImmediately")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let mut reqs = crate::engine::batch::parse_import_links(&format, &content)?;
                for r in &mut reqs {
                    if r.save_dir.is_none() {
                        r.save_dir = save_dir.clone();
                    }
                    if r.queue_id.is_none() {
                        r.queue_id = queue_id.clone();
                    }
                    r.start_immediately = Some(start_now);
                }
                let tasks = self.manager.add_batch_downloads(reqs).await?;
                Ok(serde_json::to_value(tasks)?)
            }
            "export_tasks" => {
                let format = opt_str(&args, "format").unwrap_or_else(|| "txt".to_string());
                let filter_ids: Option<Vec<String>> = args
                    .get("taskIds")
                    .and_then(|v| serde_json::from_value(v.clone()).ok());
                let mut tasks = self.manager.list_downloads();
                if let Some(ids) = filter_ids {
                    if !ids.is_empty() {
                        tasks.retain(|t| ids.contains(&t.id));
                    }
                }
                let exported = crate::engine::batch::export_tasks_to_format(&tasks, &format)?;
                Ok(json!({ "format": format, "content": exported, "count": tasks.len() }))
            }
            "backup_database" => {
                let dest = req_str(&args, "destPath")?;
                self.manager.database().backup_database(Path::new(&dest))?;
                Ok(json!({ "ok": true, "path": dest }))
            }
            "vacuum_database" => {
                self.manager.database().vacuum_and_optimize()?;
                Ok(json!({ "ok": true }))
            }
            "scan_task_with_defender" => {
                let task_id = req_str(&args, "taskId")?;
                let task = self
                    .manager
                    .get_task(&task_id)
                    .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
                let file_path = Path::new(&task.save_dir).join(&task.file_name);
                if !file_path.is_file() {
                    return Err(anyhow!("Tệp chưa tồn tại: {}", file_path.display()));
                }
                let (clean, msg) = tokio::task::spawn_blocking(move || {
                    win_native::scan_file_with_defender(&file_path)
                })
                .await??;
                Ok(json!({ "clean": clean, "message": msg }))
            }
            "extract_task_archive" => {
                let task_id = req_str(&args, "taskId")?;
                let task = self
                    .manager
                    .get_task(&task_id)
                    .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
                let file_path = Path::new(&task.save_dir).join(&task.file_name);
                if !file_path.is_file() {
                    return Err(anyhow!("Tệp chưa tồn tại: {}", file_path.display()));
                }
                let dest_dir = tokio::task::spawn_blocking(move || {
                    crate::engine::batch::extract_zip_archive(&file_path)
                })
                .await??;
                Ok(json!({ "extractedDir": dest_dir.to_string_lossy().to_string() }))
            }
            "test_notification" => {
                let st = self.manager.get_settings();
                if st.notifications_enabled {
                    win_native::show_windows_toast(
                        "Min Downloader",
                        "Thông báo hệ thống đang hoạt động bình thường!",
                    );
                }
                if st.completion_sound_enabled {
                    win_native::play_completion_sound();
                }
                Ok(Value::Null)
            }
            "verify_task_checksum" => {
                let task_id = req_str(&args, "taskId")?;
                let algo: ChecksumAlgorithm = serde_json::from_value(
                    args.get("algo")
                        .cloned()
                        .ok_or_else(|| anyhow!("Missing `algo`"))?,
                )?;
                let expected = opt_str(&args, "expected");
                let res = self
                    .manager
                    .verify_task_checksum(&task_id, algo, expected)
                    .await?;
                Ok(serde_json::to_value(res)?)
            }
            "get_task_logs" => {
                let task_id = req_str(&args, "taskId")?;
                Ok(serde_json::to_value(self.manager.get_task_logs(&task_id))?)
            }
            "open_task_file" => {
                let task_id = req_str(&args, "taskId")?;
                let task = self
                    .manager
                    .get_task(&task_id)
                    .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
                if task.status != TaskStatus::Completed {
                    return Err(anyhow!("Tác vụ chưa tải hoàn tất nên không thể mở tệp."));
                }
                let file_path = Path::new(&task.save_dir).join(&task.file_name);
                if !file_path.is_file() {
                    return Err(anyhow!(
                        "Tệp chưa tồn tại trên ổ đĩa: {}",
                        file_path.display()
                    ));
                }
                win_native::shell_open_path(&file_path)?;
                Ok(Value::Null)
            }
            "open_task_folder" => {
                let task_id = req_str(&args, "taskId")?;
                let task = self
                    .manager
                    .get_task(&task_id)
                    .ok_or_else(|| anyhow!("Task not found: {task_id}"))?;
                let dir_path = Path::new(&task.save_dir);
                let file_path = dir_path.join(&task.file_name);
                win_native::reveal_in_explorer(&file_path, dir_path)?;
                Ok(Value::Null)
            }
            "probe_media_url" => {
                let url = req_str(&args, "url")?;
                let cookies = opt_str(&args, "cookies");
                let referer = opt_str(&args, "referer");
                let sniffed: Option<Vec<SniffedSubtitleHint>> = args
                    .get("sniffedSubtitles")
                    .and_then(|v| serde_json::from_value(v.clone()).ok());
                let settings = self.manager.get_settings();
                let res = self
                    .media
                    .probe_media_url(
                        &url,
                        cookies.as_deref(),
                        referer.as_deref(),
                        sniffed.as_deref(),
                        &settings,
                    )
                    .await?;
                Ok(serde_json::to_value(res)?)
            }
            "get_binary_tools_status" => {
                let settings = self.manager.get_settings();
                Ok(serde_json::to_value(
                    self.media.get_binary_status(&settings).await,
                )?)
            }
            "install_ytdlp" => {
                let settings = self.manager.get_settings();
                let status = self.media.install_ytdlp(&settings).await?;
                Ok(serde_json::to_value(status)?)
            }
            "save_queue" => {
                let mut queue: DownloadQueue = serde_json::from_value(
                    args.get("queue").cloned().unwrap_or(args),
                )?;
                queue.name = queue.name.trim().to_string();
                if queue.name.is_empty() {
                    return Err(anyhow!("Tên hàng đợi không được để trống."));
                }
                queue.max_concurrent = queue.max_concurrent.clamp(1, 16);
                queue.speed_limit_bps = queue.speed_limit_bps.filter(|&v| v > 0);
                if queue.enabled_schedule && queue.active_days.is_empty() {
                    return Err(anyhow!(
                        "Vui lòng chọn ít nhất 1 ngày hoạt động khi bật lịch tự động."
                    ));
                }
                let saved = self.manager.database().update_queue_metadata(&queue)?;
                self.manager
                    .sync_queue_speed_limit(&saved.id, saved.speed_limit_bps);
                Ok(serde_json::to_value(saved)?)
            }
            "delete_queue" => {
                let queue_id = req_str(&args, "queueId")?;
                let _ = self.scheduler.stop_queue(&queue_id).await;
                self.manager.clear_queue_from_tasks(&queue_id);
                self.manager.database().delete_queue(&queue_id)?;
                Ok(Value::Null)
            }
            "start_queue" => {
                let queue_id = req_str(&args, "queueId")?;
                self.scheduler.start_queue(&queue_id).await?;
                Ok(Value::Null)
            }
            "stop_queue" => {
                let queue_id = req_str(&args, "queueId")?;
                self.scheduler.stop_queue(&queue_id).await?;
                Ok(Value::Null)
            }
            "cancel_power_action" => {
                self.scheduler.cancel_power_action();
                Ok(Value::Null)
            }
            "update_settings" => {
                let settings: AppSettings = serde_json::from_value(
                    args.get("settings").cloned().unwrap_or(args),
                )?;
                let prev = self.manager.get_settings();
                let updated = self.manager.update_settings(settings)?;

                if updated.launch_at_startup != prev.launch_at_startup
                    || (updated.launch_at_startup
                        && updated.start_minimized_to_tray != prev.start_minimized_to_tray)
                {
                    let _ = win_native::set_launch_at_startup(updated.launch_at_startup);
                }

                if updated.rpc_port != prev.rpc_port {
                    if let Err(bind_err) = self.rpc.start_or_rebind(updated.rpc_port).await {
                        // Roll back rpc_port so SQLite stays consistent with the running RPC listener
                        let mut rollback = updated.clone();
                        rollback.rpc_port = prev.rpc_port;
                        let _ = self.manager.update_settings(rollback);
                        return Err(anyhow!(
                            "Không thể mở cổng RPC {}: {}",
                            updated.rpc_port,
                            bind_err
                        ));
                    }
                }

                if updated.ffmpeg_path != prev.ffmpeg_path || updated.ytdlp_path != prev.ytdlp_path
                {
                    self.media.invalidate_binary_cache().await;
                }

                if let Ok(text) = serde_json::to_string(&updated) {
                    (self.event_cb)(events::SETTINGS_CHANGED, text);
                }
                Ok(serde_json::to_value(updated)?)
            }
            "get_extension_install_dir" => {
                let mut found: Option<String> = None;
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(dir) = exe.parent() {
                        let ext_dir = dir.join("browser-extension");
                        if ext_dir.is_dir() {
                            found = Some(ext_dir.to_string_lossy().to_string());
                        }
                    }
                }
                if found.is_none() {
                    if let Some(local) = dirs::data_local_dir() {
                        let fallback = local.join("Min Downloader").join("browser-extension");
                        if fallback.is_dir() {
                            found = Some(fallback.to_string_lossy().to_string());
                        }
                    }
                }
                Ok(serde_json::to_value(found)?)
            }
            "get_capture_session" => {
                let capture_id = req_str(&args, "captureId")?;
                let session = self.captures.get(&capture_id).map(|v| v.clone());
                Ok(serde_json::to_value(session)?)
            }
            "dismiss_capture_session" => {
                let capture_id = req_str(&args, "captureId")?;
                self.captures.remove(&capture_id);
                Ok(Value::Null)
            }
            "capture_external_url" => {
                let clean = req_str(&args, "url")?.trim().to_string();
                let parsed = url::Url::parse(&clean).map_err(|_| anyhow!("URL không hợp lệ."))?;
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err(anyhow!("Chỉ hỗ trợ liên kết http:// hoặc https://."));
                }
                let is_media = args
                    .get("isMediaStream")
                    .and_then(|v| v.as_bool())
                    .unwrap_or_else(|| {
                        classify_clipboard_url(&clean, &[])
                            .map(|m| m.is_media_stream)
                            .unwrap_or(false)
                    });
                let source: CaptureSource = args
                    .get("source")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or(CaptureSource::Dropzone);

                let payload = ExtensionInterceptPayload {
                    url: clean.clone(),
                    page_url: if is_media { Some(clean) } else { None },
                    file_name: None,
                    file_size: None,
                    mime_type: None,
                    referer: None,
                    user_agent: None,
                    cookies: None,
                    tab_title: None,
                    is_media_stream: Some(is_media),
                    sniffed_subtitles: None,
                };
                Self::route_captured_payload(
                    Arc::clone(&self.manager),
                    Arc::clone(&self.media),
                    Arc::clone(&self.captures),
                    Arc::clone(&self.event_cb),
                    payload,
                    source,
                )
                .await;
                Ok(Value::Null)
            }
            "check_for_update" => {
                let manual = args.get("manual").and_then(|v| v.as_bool()).unwrap_or(true);
                let info = self.updater.check_for_update(&self.manager, manual).await?;
                if info.available {
                    if let Ok(text) = serde_json::to_string(&info) {
                        (self.event_cb)(events::UPDATE_AVAILABLE, text);
                    }
                }
                Ok(serde_json::to_value(info)?)
            }
            "install_available_update" => {
                let cb = Arc::clone(&self.event_cb);
                self.updater
                    .install_available_update(
                        Arc::clone(&self.manager),
                        Arc::clone(&self.media),
                        move |ev| {
                            if let Ok(text) = serde_json::to_string(&ev) {
                                (cb)(events::UPDATE_PROGRESS, text);
                            }
                        },
                    )
                    .await?;
                Ok(Value::Null)
            }
            "skip_update_version" => {
                let version = req_str(&args, "version")?;
                let mut settings = self.manager.get_settings();
                let clean = version.trim().trim_start_matches('v').to_string();
                settings.skipped_update_version = if clean.is_empty() { None } else { Some(clean) };
                let updated = self.manager.update_settings(settings)?;
                if let Ok(text) = serde_json::to_string(&updated) {
                    (self.event_cb)(events::SETTINGS_CHANGED, text);
                }
                Ok(serde_json::to_value(updated)?)
            }
            "open_release_page" => {
                let target = opt_str(&args, "url")
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_RELEASE_URL.to_string());
                let validated = validate_release_url(&target)?;
                win_native::open_external_url(&validated)?;
                Ok(Value::Null)
            }
            _ => Err(anyhow!("Unknown min-core command: `{cmd}`")),
        }
    }

    pub fn shutdown_gracefully(&self) {
        self.stop_sync_resources();
        if tokio::runtime::Handle::try_current().is_err() {
            let handle = self.tokio_rt.lock().as_ref().map(|rt| rt.handle().clone());
            if let Some(h) = handle {
                h.block_on(async {
                    self.scheduler.stop_all_running_queues().await;
                    self.media.cancel_all_media_tasks(CancelReason::Pause).await;
                    let _ = self.manager.pause_all().await;
                    self.rpc.stop().await;
                });
            }
        }
        self.manager.database().checkpoint_wal();
    }
}

impl Drop for CoreRuntime {
    fn drop(&mut self) {
        self.stop_sync_resources();
        if let Some(rt) = self.tokio_rt.get_mut().take() {
            if tokio::runtime::Handle::try_current().is_ok() {
                rt.shutdown_background();
            } else {
                rt.shutdown_timeout(Duration::from_secs(2));
            }
        }
    }
}

fn req_str(args: &Value, key: &str) -> Result<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| anyhow!("Missing required string argument `{key}`"))
}

fn opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_core_runtime_typed_facade_capture_media_pause_and_async_shutdown() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("runtime_test.db");
        let events_seen = Arc::new(AtomicUsize::new(0));
        let ev_c = Arc::clone(&events_seen);

        let rt = CoreRuntime::start(
            CoreInitConfig {
                db_path: Some(db_path.to_string_lossy().to_string()),
                app_version: Some("2.0.0".to_string()),
                enable_rpc: Some(false),
                enable_clipboard: Some(false),
                enable_telemetry: Some(false),
            },
            Arc::new(move |_, _| {
                ev_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();

        // 1. Capture external URL + dedup + dismiss
        rt.capture_external_url("https://cdn.example.com/file.zip", Some(false), CaptureSource::Dropzone)
            .await
            .unwrap();
        assert_eq!(rt.captures.len(), 1);
        // Immediate duplicate within 3s dedup window must be ignored
        rt.capture_external_url("https://cdn.example.com/file.zip", Some(false), CaptureSource::Dropzone)
            .await
            .unwrap();
        assert_eq!(rt.captures.len(), 1);
        let cap_id = rt.captures.iter().next().unwrap().key().clone();
        assert!(rt.get_capture_session(&cap_id).is_some());
        rt.dismiss_capture_session(&cap_id);
        assert!(rt.get_capture_session(&cap_id).is_none());

        // 2. Pausing a Queued media task MUST transition it to Paused
        let queued_media = DownloadTaskSnapshot {
            id: "m-queued-1".to_string(),
            url: "https://example.com/stream.m3u8".to_string(),
            final_url: None,
            file_name: "stream.mp4".to_string(),
            save_dir: dir.path().to_string_lossy().to_string(),
            category: crate::models::DownloadCategory::Video,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            eta_seconds: None,
            status: TaskStatus::Queued,
            resumable: false,
            max_connections: 1,
            active_connections: 0,
            queue_id: Some("main-queue".to_string()),
            speed_limit_bps: None,
            etag: None,
            last_modified: None,
            referer: None,
            user_agent: None,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: true,
            media_format_id: None,
            audio_only: false,
            embed_subtitles: false,
            error_message: None,
            created_at_ms: 1,
            completed_at_ms: None,
            segments: vec![],
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        };
        rt.manager.insert_external_task(queued_media, None, None).unwrap();
        let paused = rt.pause_task("m-queued-1").await.unwrap();
        assert_eq!(paused.status, TaskStatus::Paused);

        // 3. UI preferences persist roundtrip via `update_settings_full`
        let mut st = rt.manager.get_settings();
        st.ui_theme_mode = Some("ObsidianAurora".to_string());
        st.ui_backdrop_frost = Some(0.42);
        st.language = "en".to_string();
        let saved = rt.update_settings_full(st).await.unwrap();
        assert_eq!(saved.ui_theme_mode.as_deref(), Some("ObsidianAurora"));
        assert_eq!(saved.language, "en");

        // 4. Async-safe shutdown inside Tokio runtime MUST NOT panic!
        rt.shutdown_gracefully_async().await;
    }
}
