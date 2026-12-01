use crate::engine::batch::expand_batch_pattern;
use crate::engine::checksum::{compute_file_checksum, infer_checksum_algorithm};
use crate::engine::limiter::SpeedLimiter;
use crate::engine::probe::{
    build_http_client, determine_filename, probe_url_with_client, probe_url_with_headers,
    resolve_category_and_save_dir, sanitize_filename, DEFAULT_USER_AGENT,
};
use crate::engine::segment_io::{part_file_path, resolve_unique_filename, PartFileWriter};
use crate::models::{
    AddDownloadRequest, AppSettings, BatchExpandRequest, BatchPreviewItem, ChecksumAlgorithm,
    ChecksumVerifyResult, ConnectionLogEntry, DownloadTaskSnapshot, ProbeUrlRequest,
    ProbeUrlResult, SegmentSnapshot, SegmentState, TaskStatus, TelemetryFrame,
};
use crate::storage::Database;
use anyhow::{anyhow, bail, Context, Result};
use dashmap::DashMap;
use futures_util::StreamExt;
use parking_lot::{Mutex, RwLock};
use reqwest::header::{
    HeaderName, HeaderValue, ACCEPT, ACCEPT_ENCODING, COOKIE, ETAG, RANGE, REFERER, USER_AGENT,
};
use reqwest::StatusCode;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use url::Url;

const MAX_CONNECTIONS_CAP: u16 = 32;
const MAX_SEGMENT_RETRIES: u32 = 5;
const MAX_TASK_LOGS: usize = 200;
const RECENT_TELEMETRY_LOGS: usize = 40;
const SUPERVISOR_TICK_MS: u64 = 250;
const PERSIST_INTERVAL_MS: u64 = 500;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Race-free cooperative cancellation token backed by `tokio::sync::watch`.
#[derive(Clone)]
struct CancelToken {
    tx: Arc<watch::Sender<bool>>,
    rx: watch::Receiver<bool>,
}

impl CancelToken {
    fn new() -> Self {
        let (tx, rx) = watch::channel(false);
        Self {
            tx: Arc::new(tx),
            rx,
        }
    }

    fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    fn is_cancelled(&self) -> bool {
        *self.rx.borrow()
    }

    async fn cancelled(&mut self) {
        if *self.rx.borrow() {
            return;
        }
        while self.rx.changed().await.is_ok() {
            if *self.rx.borrow() {
                return;
            }
        }
    }
}

fn state_to_u8(s: SegmentState) -> u8 {
    match s {
        SegmentState::Idle => 0,
        SegmentState::Connecting => 1,
        SegmentState::Downloading => 2,
        SegmentState::Completed => 3,
        SegmentState::Retrying => 4,
        SegmentState::Failed => 5,
    }
}

fn u8_to_state(v: u8) -> SegmentState {
    match v {
        0 => SegmentState::Idle,
        1 => SegmentState::Connecting,
        2 => SegmentState::Downloading,
        3 => SegmentState::Completed,
        4 => SegmentState::Retrying,
        _ => SegmentState::Failed,
    }
}

/// Lock-free atomic runtime representation of a single byte-range segment.
pub struct RuntimeSegment {
    pub index: u16,
    pub start_byte: u64,
    pub current_byte: Arc<AtomicU64>,
    pub end_byte: Arc<AtomicU64>,
    pub speed_bps: Arc<AtomicU64>,
    state: AtomicU8,
    pub was_split: AtomicBool,
    /// Synchronizes chunk boundary clamping/writes with mid-flight dynamic segment splitting.
    /// Held only for microseconds over synchronous memory/page-cache ops; never across `.await`.
    pub split_lock: Mutex<()>,
}

impl RuntimeSegment {
    fn new(
        index: u16,
        start_byte: u64,
        current_byte: u64,
        end_byte: u64,
        state: SegmentState,
        was_split: bool,
    ) -> Self {
        Self {
            index,
            start_byte,
            current_byte: Arc::new(AtomicU64::new(current_byte)),
            end_byte: Arc::new(AtomicU64::new(end_byte)),
            speed_bps: Arc::new(AtomicU64::new(0)),
            state: AtomicU8::new(state_to_u8(state)),
            was_split: AtomicBool::new(was_split),
            split_lock: Mutex::new(()),
        }
    }

    fn from_snapshot(snap: &SegmentSnapshot) -> Self {
        Self::new(
            snap.index,
            snap.start_byte,
            snap.current_byte,
            snap.end_byte,
            snap.state,
            snap.was_split,
        )
    }

    fn get_state(&self) -> SegmentState {
        u8_to_state(self.state.load(Ordering::Acquire))
    }

    fn set_state(&self, state: SegmentState) {
        self.state.store(state_to_u8(state), Ordering::Release);
    }

    fn to_snapshot(&self, bounded: bool) -> SegmentSnapshot {
        let cur = self.current_byte.load(Ordering::Acquire);
        let raw_end = self.end_byte.load(Ordering::Acquire);
        let safe_end = if !bounded && raw_end == u64::MAX {
            cur
        } else {
            raw_end
        };
        SegmentSnapshot {
            index: self.index,
            start_byte: self.start_byte,
            current_byte: cur,
            end_byte: safe_end,
            speed_bps: self.speed_bps.load(Ordering::Acquire),
            state: self.get_state(),
            was_split: self.was_split.load(Ordering::Acquire),
        }
    }
}

struct SupervisorControl {
    cancel_token: CancelToken,
    join_handle: JoinHandle<()>,
}

struct ManagedTask {
    meta: RwLock<DownloadTaskSnapshot>,
    segments: RwLock<Vec<Arc<RuntimeSegment>>>,
    logs: Mutex<VecDeque<ConnectionLogEntry>>,
    task_limiter: Arc<SpeedLimiter>,
    supervisor: tokio::sync::Mutex<Option<SupervisorControl>>,
    done_tx: watch::Sender<TaskStatus>,
    done_rx: watch::Receiver<TaskStatus>,
}

impl ManagedTask {
    fn from_snapshot(snapshot: DownloadTaskSnapshot) -> Self {
        let rt_segments = snapshot
            .segments
            .iter()
            .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
            .collect();
        let limiter = Arc::new(SpeedLimiter::new(snapshot.speed_limit_bps));
        let (done_tx, done_rx) = watch::channel(snapshot.status);

        Self {
            meta: RwLock::new(snapshot),
            segments: RwLock::new(rt_segments),
            logs: Mutex::new(VecDeque::with_capacity(64)),
            task_limiter: limiter,
            supervisor: tokio::sync::Mutex::new(None),
            done_tx,
            done_rx,
        }
    }

    fn append_log(&self, segment_index: u16, level: &str, message: impl Into<String>) {
        let mut logs = self.logs.lock();
        if logs.len() >= MAX_TASK_LOGS {
            logs.pop_front();
        }
        logs.push_back(ConnectionLogEntry {
            timestamp_ms: now_ms(),
            segment_index,
            level: level.to_string(),
            message: message.into(),
        });
    }

    fn snapshot(&self) -> DownloadTaskSnapshot {
        let mut snap = self.meta.read().clone();
        let segs = self.segments.read();
        if !segs.is_empty() {
            let bounded = snap.total_bytes.is_some();
            let mut seg_snaps = Vec::with_capacity(segs.len());
            let mut total_downloaded = 0u64;
            let mut total_speed = 0u64;
            let mut active_conns = 0u16;

            for seg in segs.iter() {
                let s = seg.to_snapshot(bounded);
                total_downloaded =
                    total_downloaded.saturating_add(s.current_byte.saturating_sub(s.start_byte));
                if matches!(
                    s.state,
                    SegmentState::Connecting | SegmentState::Downloading | SegmentState::Retrying
                ) {
                    active_conns = active_conns.saturating_add(1);
                    total_speed = total_speed.saturating_add(s.speed_bps);
                }
                seg_snaps.push(s);
            }

            if let Some(total) = snap.total_bytes {
                total_downloaded = total_downloaded.min(total);
            }

            snap.downloaded_bytes = total_downloaded;
            if snap.status == TaskStatus::Downloading {
                snap.speed_bps = total_speed;
                snap.active_connections = active_conns;
                snap.eta_seconds = match (snap.total_bytes, total_speed) {
                    (Some(total), spd) if spd > 0 && total > total_downloaded => {
                        Some((total - total_downloaded) / spd)
                    }
                    (Some(total), _) if total <= total_downloaded => Some(0),
                    _ => None,
                };
            } else {
                snap.speed_bps = 0;
                snap.active_connections = 0;
                snap.eta_seconds = if snap.status == TaskStatus::Completed {
                    Some(0)
                } else {
                    None
                };
            }
            snap.segments = seg_snaps;
        }
        snap
    }

    fn set_status(&self, status: TaskStatus, error_message: Option<String>) {
        {
            let mut meta = self.meta.write();
            meta.status = status;
            meta.error_message = error_message;
            if status == TaskStatus::Completed && meta.completed_at_ms.is_none() {
                meta.completed_at_ms = Some(now_ms());
            }
            if status != TaskStatus::Downloading {
                meta.speed_bps = 0;
                meta.active_connections = 0;
                meta.eta_seconds = if status == TaskStatus::Completed {
                    Some(0)
                } else {
                    None
                };
            }
        }
        let _ = self.done_tx.send(status);
    }
}

enum SegmentOutcome {
    Completed(u16),
    Cancelled,
    ServerIgnoredRange,
    EtagMismatch { expected: String, actual: String },
    Failed { index: u16, error: String },
}

/// Multi-Segment Download Engine with Dynamic Mid-Flight Segment Splitting (Work-Stealing),
/// Zero-Merge `.minpart` positioned I/O, Hierarchical Token-Bucket Speed Limiting, and SQLite WAL persistence.
pub struct DownloadManager {
    db: Database,
    client: reqwest::Client,
    settings: RwLock<AppSettings>,
    global_limiter: Arc<SpeedLimiter>,
    tasks: DashMap<String, Arc<ManagedTask>>,
    self_weak: Weak<Self>,
}

impl DownloadManager {
    /// Initializes `DownloadManager`, loading persisted settings and tasks from `Database`.
    /// Any task left in `Downloading` / `Probing` / `VerifyingChecksum` / `MergingMedia`
    /// from an unclean exit is automatically transitioned to `Paused` while preserving all segment progress.
    pub fn new(db: Database) -> Result<Arc<Self>> {
        let settings = db.load_settings()?;
        // Ensure default queues are seeded on startup
        let _ = db.list_queues()?;

        let effective_global_limit = if settings.speed_limiter_enabled {
            settings.global_speed_limit_bps.filter(|&v| v > 0)
        } else {
            None
        };
        let global_limiter = Arc::new(SpeedLimiter::new(effective_global_limit));
        let client = build_http_client()?;

        let persisted_tasks = db.load_all_tasks()?;
        let tasks_map = DashMap::with_capacity(persisted_tasks.len());

        for mut snap in persisted_tasks {
            let crashed_active = matches!(
                snap.status,
                TaskStatus::Downloading
                    | TaskStatus::Probing
                    | TaskStatus::VerifyingChecksum
                    | TaskStatus::MergingMedia
            );
            if crashed_active {
                snap.status = TaskStatus::Paused;
                snap.speed_bps = 0;
                snap.eta_seconds = None;
                snap.active_connections = 0;
                for seg in &mut snap.segments {
                    seg.speed_bps = 0;
                    if seg.state != SegmentState::Completed {
                        seg.state = SegmentState::Idle;
                    }
                }
                db.upsert_task(&snap, None, None)?;
            }
            let id = snap.id.clone();
            tasks_map.insert(id, Arc::new(ManagedTask::from_snapshot(snap)));
        }

        let manager = Arc::new_cyclic(|weak| Self {
            db,
            client,
            settings: RwLock::new(settings),
            global_limiter,
            tasks: tasks_map,
            self_weak: weak.clone(),
        });

        Ok(manager)
    }

    pub fn database(&self) -> &Database {
        &self.db
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.client
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings.read().clone()
    }

    pub fn update_settings(&self, settings: AppSettings) -> Result<AppSettings> {
        self.db.save_settings(&settings)?;
        let effective_limit = if settings.speed_limiter_enabled {
            settings.global_speed_limit_bps.filter(|&v| v > 0)
        } else {
            None
        };
        self.global_limiter.set_limit_bps(effective_limit);
        *self.settings.write() = settings.clone();
        Ok(settings)
    }

    pub async fn probe_url(&self, req: ProbeUrlRequest) -> Result<ProbeUrlResult> {
        let settings = self.get_settings();
        probe_url_with_client(&self.client, &req, &settings).await
    }

    pub fn expand_batch(&self, req: &BatchExpandRequest) -> Result<Vec<BatchPreviewItem>> {
        expand_batch_pattern(req)
    }

    pub fn list_downloads(&self) -> Vec<DownloadTaskSnapshot> {
        let mut out: Vec<DownloadTaskSnapshot> =
            self.tasks.iter().map(|entry| entry.value().snapshot()).collect();
        out.sort_by(|a, b| {
            b.created_at_ms
                .cmp(&a.created_at_ms)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    pub fn get_task(&self, task_id: &str) -> Option<DownloadTaskSnapshot> {
        self.tasks.get(task_id).map(|entry| entry.value().snapshot())
    }

    pub fn get_task_logs(&self, task_id: &str) -> Vec<ConnectionLogEntry> {
        self.tasks
            .get(task_id)
            .map(|entry| entry.value().logs.lock().iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn append_task_log(
        &self,
        task_id: &str,
        segment_index: u16,
        level: &str,
        message: impl Into<String>,
    ) {
        if let Some(entry) = self.tasks.get(task_id) {
            entry.value().append_log(segment_index, level, message);
        }
    }

    pub fn build_telemetry_frame(&self) -> TelemetryFrame {
        let tasks = self.list_downloads();
        let mut total_speed = 0u64;
        let mut active_count = 0usize;
        let mut recent_logs = HashMap::new();

        for t in &tasks {
            if matches!(
                t.status,
                TaskStatus::Downloading
                    | TaskStatus::Probing
                    | TaskStatus::MergingMedia
                    | TaskStatus::VerifyingChecksum
            ) {
                active_count += 1;
                total_speed = total_speed.saturating_add(t.speed_bps);
            }
            if let Some(entry) = self.tasks.get(&t.id) {
                let guard = entry.value().logs.lock();
                if !guard.is_empty() {
                    let skip = guard.len().saturating_sub(RECENT_TELEMETRY_LOGS);
                    recent_logs.insert(t.id.clone(), guard.iter().skip(skip).cloned().collect());
                }
            }
        }

        TelemetryFrame {
            timestamp_ms: now_ms(),
            total_download_speed_bps: total_speed,
            active_task_count: active_count,
            tasks,
            recent_logs,
        }
    }

    /// Inserts or updates a task managed externally (e.g., `yt-dlp` / `FFmpeg` media pipeline).
    pub fn upsert_external_task(&self, snapshot: DownloadTaskSnapshot) -> Result<()> {
        let task_id = snapshot.id.clone();
        let is_completed = snapshot.status == TaskStatus::Completed;

        if let Some(existing) = self.tasks.get(&task_id) {
            let status = snapshot.status;
            *existing.value().meta.write() = snapshot.clone();
            if !snapshot.segments.is_empty() {
                *existing.value().segments.write() = snapshot
                    .segments
                    .iter()
                    .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
                    .collect();
            }
            let _ = existing.value().done_tx.send(status);
        } else {
            self.tasks
                .insert(task_id.clone(), Arc::new(ManagedTask::from_snapshot(snapshot.clone())));
        }

        self.db.upsert_task(&snapshot, None, None)?;
        if is_completed {
            let _ = self.db.clear_sensitive_credentials(&task_id);
        }
        Ok(())
    }

    /// Dynamically updates per-task bandwidth limit at runtime.
    pub fn set_task_speed_limit(
        &self,
        task_id: &str,
        speed_limit_bps: Option<u64>,
    ) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let clean_limit = speed_limit_bps.filter(|&v| v > 0);
        task.task_limiter.set_limit_bps(clean_limit);
        {
            task.meta.write().speed_limit_bps = clean_limit;
        }
        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;
        Ok(snap)
    }

    pub async fn add_download(&self, req: AddDownloadRequest) -> Result<DownloadTaskSnapshot> {
        let trimmed_url = req.url.trim().to_string();
        if trimmed_url.is_empty() {
            bail!("Download URL must not be empty");
        }
        let parsed =
            Url::parse(&trimmed_url).with_context(|| format!("Invalid URL: {trimmed_url}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!("Unsupported URL scheme '{}'", parsed.scheme());
        }

        let settings = self.get_settings();
        let task_id = uuid::Uuid::new_v4().to_string();
        let created_at_ms = now_ms();
        let max_connections = req
            .max_connections
            .unwrap_or(settings.default_max_connections)
            .clamp(1, MAX_CONNECTIONS_CAP);
        let start_immediately = req.start_immediately.unwrap_or(true);
        let is_media_stream = req.is_media_stream.unwrap_or(false);
        let checksum_algo = req.checksum_algo.or_else(|| {
            req.expected_checksum
                .as_deref()
                .and_then(infer_checksum_algorithm)
        });
        let expected_checksum = req
            .expected_checksum
            .as_ref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        if start_immediately && !is_media_stream {
            let probe_req = ProbeUrlRequest {
                url: trimmed_url.clone(),
                referer: req.referer.clone(),
                user_agent: req.user_agent.clone(),
                cookies: req.cookies.clone(),
            };
            let probe = probe_url_with_headers(
                &self.client,
                &probe_req,
                req.custom_headers.as_ref(),
                &settings,
            )
            .await?;

            let desired_name = req
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(sanitize_filename)
                .unwrap_or(probe.suggested_file_name);

            let (auto_cat, auto_dir) = resolve_category_and_save_dir(&desired_name, &settings);
            let category = req.category.unwrap_or(auto_cat);
            let save_dir = req
                .save_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(auto_dir);

            std::fs::create_dir_all(&save_dir)
                .with_context(|| format!("Failed to create directory {save_dir}"))?;
            let file_name = resolve_unique_filename(Path::new(&save_dir), &desired_name, true);

            let initial_segments = build_initial_segments(
                probe.total_bytes,
                probe.resumable,
                max_connections,
                settings.min_split_size_bytes,
            );

            let snapshot = DownloadTaskSnapshot {
                id: task_id.clone(),
                url: trimmed_url,
                final_url: Some(probe.final_url),
                file_name,
                save_dir,
                category,
                total_bytes: probe.total_bytes,
                downloaded_bytes: 0,
                speed_bps: 0,
                eta_seconds: None,
                resumable: probe.resumable,
                status: TaskStatus::Downloading,
                queue_id: req.queue_id.clone(),
                active_connections: 0,
                max_connections,
                segments: initial_segments,
                speed_limit_bps: req.speed_limit_bps.filter(|&v| v > 0),
                checksum_algo,
                expected_checksum,
                computed_checksum: None,
                checksum_verified: None,
                is_media_stream: false,
                media_format_id: req.media_format_id.clone(),
                etag: probe.etag,
                last_modified: probe.last_modified,
                referer: req.referer.clone(),
                user_agent: req.user_agent.clone(),
                error_message: None,
                created_at_ms,
                completed_at_ms: None,
            };

            self.db.upsert_task(
                &snapshot,
                req.cookies.as_deref(),
                req.custom_headers.as_ref(),
            )?;
            if let Some(ref qid) = req.queue_id {
                self.attach_task_to_queue(qid, &task_id)?;
            }

            let managed = Arc::new(ManagedTask::from_snapshot(snapshot));
            managed.append_log(
                0,
                "info",
                format!(
                    "Bắt đầu tải xuống ({} kết nối tối đa, resumable={})",
                    max_connections, probe.resumable
                ),
            );
            self.tasks.insert(task_id.clone(), Arc::clone(&managed));

            self.spawn_supervisor_for_task(Arc::clone(&managed), false)
                .await?;
            Ok(managed.snapshot())
        } else {
            let desired_name = req
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(sanitize_filename)
                .unwrap_or_else(|| determine_filename(None, &trimmed_url, &trimmed_url, None));

            let (auto_cat, auto_dir) = resolve_category_and_save_dir(&desired_name, &settings);
            let category = req.category.unwrap_or(auto_cat);
            let save_dir = req
                .save_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(auto_dir);

            let _ = std::fs::create_dir_all(&save_dir);
            let file_name = resolve_unique_filename(Path::new(&save_dir), &desired_name, true);

            let status = if req.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };

            let snapshot = DownloadTaskSnapshot {
                id: task_id.clone(),
                url: trimmed_url,
                final_url: None,
                file_name,
                save_dir,
                category,
                total_bytes: None,
                downloaded_bytes: 0,
                speed_bps: 0,
                eta_seconds: None,
                resumable: false,
                status,
                queue_id: req.queue_id.clone(),
                active_connections: 0,
                max_connections,
                segments: Vec::new(),
                speed_limit_bps: req.speed_limit_bps.filter(|&v| v > 0),
                checksum_algo,
                expected_checksum,
                computed_checksum: None,
                checksum_verified: None,
                is_media_stream,
                media_format_id: req.media_format_id.clone(),
                etag: None,
                last_modified: None,
                referer: req.referer.clone(),
                user_agent: req.user_agent.clone(),
                error_message: None,
                created_at_ms,
                completed_at_ms: None,
            };

            self.db.upsert_task(
                &snapshot,
                req.cookies.as_deref(),
                req.custom_headers.as_ref(),
            )?;
            if let Some(ref qid) = req.queue_id {
                self.attach_task_to_queue(qid, &task_id)?;
            }

            let managed = Arc::new(ManagedTask::from_snapshot(snapshot.clone()));
            self.tasks.insert(task_id, managed);
            Ok(snapshot)
        }
    }

    pub async fn add_batch_downloads(
        &self,
        reqs: Vec<AddDownloadRequest>,
    ) -> Result<Vec<DownloadTaskSnapshot>> {
        let mut results = Vec::with_capacity(reqs.len());
        let mut stream = futures_util::stream::iter(reqs.into_iter().map(|r| self.add_download(r)))
            .buffered(8);
        while let Some(item) = stream.next().await {
            results.push(item?);
        }
        Ok(results)
    }

    pub async fn pause_download(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let maybe_ctrl = task.supervisor.lock().await.take();
        if let Some(ctrl) = maybe_ctrl {
            ctrl.cancel_token.cancel();
            let _ = ctrl.join_handle.await;
        }

        let current_status = task.meta.read().status;
        if current_status != TaskStatus::Completed {
            {
                let segs = task.segments.read();
                for seg in segs.iter() {
                    seg.speed_bps.store(0, Ordering::Release);
                    if seg.get_state() != SegmentState::Completed {
                        seg.set_state(SegmentState::Idle);
                    }
                }
            }
            task.set_status(TaskStatus::Paused, None);
            task.append_log(0, "info", "Đã tạm dừng tải xuống");
            let snap = task.snapshot();
            self.db.upsert_task(&snap, None, None)?;
            return Ok(snap);
        }

        Ok(task.snapshot())
    }

    pub async fn resume_download(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;

        // Check if already completed or actively running
        {
            let current_status = task.meta.read().status;
            if current_status == TaskStatus::Completed {
                return Ok(task.snapshot());
            }
            let sup_guard = task.supervisor.lock().await;
            if let Some(ref ctrl) = *sup_guard {
                if !ctrl.join_handle.is_finished() && current_status == TaskStatus::Downloading {
                    return Ok(task.snapshot());
                }
            }
        }

        let settings = self.get_settings();
        let (cookies, custom_headers) = self.db.load_task_credentials(task_id)?;

        // If task was added queued/paused without an initial probe, probe now
        let needs_initial_probe = task.segments.read().is_empty();
        let mut resume_existing_part = true;

        if needs_initial_probe {
            let (url, referer, user_agent, max_conn) = {
                let m = task.meta.read();
                (
                    m.url.clone(),
                    m.referer.clone(),
                    m.user_agent.clone(),
                    m.max_connections,
                )
            };
            task.set_status(TaskStatus::Probing, None);
            let probe = probe_url_with_headers(
                &self.client,
                &ProbeUrlRequest {
                    url,
                    referer,
                    user_agent,
                    cookies,
                },
                custom_headers.as_ref(),
                &settings,
            )
            .await?;

            let seg_snaps = build_initial_segments(
                probe.total_bytes,
                probe.resumable,
                max_conn,
                settings.min_split_size_bytes,
            );
            {
                let mut m = task.meta.write();
                m.final_url = Some(probe.final_url);
                m.total_bytes = probe.total_bytes;
                m.resumable = probe.resumable;
                m.etag = probe.etag;
                m.last_modified = probe.last_modified;
                m.segments = seg_snaps.clone();
            }
            {
                let mut segs = task.segments.write();
                *segs = seg_snaps
                    .iter()
                    .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
                    .collect();
            }
            resume_existing_part = false;
        } else {
            // Validate .minpart existence and resumability before resuming byte offsets
            let (save_dir, file_name, resumable, total_bytes, max_conn) = {
                let m = task.meta.read();
                (
                    m.save_dir.clone(),
                    m.file_name.clone(),
                    m.resumable,
                    m.total_bytes,
                    m.max_connections,
                )
            };
            let part_path = part_file_path(Path::new(&save_dir), &file_name);
            let has_progress = task
                .segments
                .read()
                .iter()
                .any(|s| s.current_byte.load(Ordering::Acquire) > s.start_byte);

            if !resumable || (has_progress && !part_path.exists()) {
                let fresh_snaps = build_initial_segments(
                    total_bytes,
                    resumable,
                    max_conn,
                    settings.min_split_size_bytes,
                );
                *task.segments.write() = fresh_snaps
                    .iter()
                    .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
                    .collect();
                resume_existing_part = false;
                if has_progress && !part_path.exists() {
                    task.append_log(
                        0,
                        "warn",
                        "Không tìm thấy tệp tạm .minpart, khởi động tải lại từ đầu",
                    );
                }
            }
        }

        let speed_limit = task.meta.read().speed_limit_bps;
        task.task_limiter.set_limit_bps(speed_limit);
        task.set_status(TaskStatus::Downloading, None);
        task.append_log(0, "info", "Tiếp tục tải xuống");

        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;

        self.spawn_supervisor_for_task(Arc::clone(&task), resume_existing_part)
            .await?;
        Ok(task.snapshot())
    }

    pub async fn pause_all(&self) -> Result<()> {
        let ids: Vec<String> = self
            .tasks
            .iter()
            .filter_map(|e| {
                let st = e.value().meta.read().status;
                if matches!(
                    st,
                    TaskStatus::Downloading | TaskStatus::Probing | TaskStatus::Queued
                ) {
                    Some(e.key().clone())
                } else {
                    None
                }
            })
            .collect();

        for id in ids {
            let _ = self.pause_download(&id).await;
        }
        Ok(())
    }

    pub async fn resume_all(&self) -> Result<()> {
        let ids: Vec<String> = self
            .tasks
            .iter()
            .filter_map(|e| {
                let m = e.value().meta.read();
                if !m.is_media_stream
                    && matches!(
                        m.status,
                        TaskStatus::Paused | TaskStatus::Failed | TaskStatus::Queued
                    )
                {
                    Some(e.key().clone())
                } else {
                    None
                }
            })
            .collect();

        for id in ids {
            let _ = self.resume_download(&id).await;
        }
        Ok(())
    }

    pub async fn delete_download(&self, task_id: &str, delete_file: bool) -> Result<()> {
        if let Some((_, task)) = self.tasks.remove(task_id) {
            let maybe_ctrl = task.supervisor.lock().await.take();
            if let Some(ctrl) = maybe_ctrl {
                ctrl.cancel_token.cancel();
                let _ = ctrl.join_handle.await;
            }

            let (save_dir, file_name) = {
                let m = task.meta.read();
                (m.save_dir.clone(), m.file_name.clone())
            };

            if delete_file {
                let dir_path = Path::new(&save_dir);
                let final_path = dir_path.join(&file_name);
                let part_path = part_file_path(dir_path, &file_name);
                let _ = tokio::fs::remove_file(final_path).await;
                let _ = tokio::fs::remove_file(part_path).await;
            }
        }

        self.db.delete_task(task_id)?;
        self.detach_task_from_queues(task_id)?;
        Ok(())
    }

    pub async fn refresh_download_url(
        &self,
        task_id: &str,
        new_url: String,
        cookies: Option<String>,
        referer: Option<String>,
    ) -> Result<DownloadTaskSnapshot> {
        let trimmed = new_url.trim().to_string();
        let parsed = Url::parse(&trimmed).with_context(|| format!("Invalid URL: {trimmed}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!("Unsupported URL scheme '{}'", parsed.scheme());
        }

        let task = self.get_managed_task(task_id)?;
        let was_downloading = task.meta.read().status == TaskStatus::Downloading;

        if was_downloading {
            let _ = self.pause_download(task_id).await?;
        }

        {
            let mut m = task.meta.write();
            m.url = trimmed.clone();
            m.final_url = Some(trimmed);
            if referer.is_some() {
                m.referer = referer;
            }
            if m.status == TaskStatus::Failed {
                m.status = TaskStatus::Paused;
            }
            m.error_message = None;
        }
        task.append_log(0, "info", "Đã làm mới liên kết tải xuống (Refresh URL)");

        let snap = task.snapshot();
        self.db.upsert_task(&snap, cookies.as_deref(), None)?;

        if was_downloading {
            return self.resume_download(task_id).await;
        }
        Ok(snap)
    }

    pub async fn verify_task_checksum(
        &self,
        task_id: &str,
        algo: ChecksumAlgorithm,
        expected: Option<String>,
    ) -> Result<ChecksumVerifyResult> {
        let task = self.get_managed_task(task_id)?;
        let (save_dir, file_name, existing_expected) = {
            let m = task.meta.read();
            (
                m.save_dir.clone(),
                m.file_name.clone(),
                m.expected_checksum.clone(),
            )
        };

        let file_path = Path::new(&save_dir).join(&file_name);
        if !file_path.exists() {
            bail!(
                "Completed file does not exist on disk yet: {}",
                file_path.display()
            );
        }

        let computed = compute_file_checksum(&file_path, algo).await?;
        let normalized_expected = expected
            .or(existing_expected)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let matched = normalized_expected
            .as_ref()
            .map(|exp| exp.eq_ignore_ascii_case(&computed));

        {
            let mut m = task.meta.write();
            m.checksum_algo = Some(algo);
            m.computed_checksum = Some(computed.clone());
            if normalized_expected.is_some() {
                m.expected_checksum = normalized_expected.clone();
            }
            m.checksum_verified = matched;
        }

        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;

        Ok(ChecksumVerifyResult {
            task_id: task_id.to_string(),
            algorithm: algo,
            computed_checksum: computed,
            expected_checksum: normalized_expected,
            matched,
        })
    }

    /// Waits until `task_id` transitions out of active downloading/probing/verifying states.
    pub async fn wait_for_completion(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let mut rx = task.done_rx.clone();
        loop {
            let st = *rx.borrow_and_update();
            if matches!(
                st,
                TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Paused
            ) {
                return Ok(task.snapshot());
            }
            if rx.changed().await.is_err() {
                return Ok(task.snapshot());
            }
        }
    }

    fn get_managed_task(&self, task_id: &str) -> Result<Arc<ManagedTask>> {
        self.tasks
            .get(task_id)
            .map(|e| Arc::clone(e.value()))
            .ok_or_else(|| anyhow!("Task not found: {task_id}"))
    }

    fn attach_task_to_queue(&self, queue_id: &str, task_id: &str) -> Result<()> {
        if let Some(mut queue) = self.db.get_queue(queue_id)? {
            if !queue.task_ids.iter().any(|id| id == task_id) {
                queue.task_ids.push(task_id.to_string());
                self.db.save_queue(&queue)?;
            }
        }
        Ok(())
    }

    fn detach_task_from_queues(&self, task_id: &str) -> Result<()> {
        for mut queue in self.db.list_queues()? {
            let before = queue.task_ids.len();
            queue.task_ids.retain(|id| id != task_id);
            if queue.task_ids.len() != before {
                self.db.save_queue(&queue)?;
            }
        }
        Ok(())
    }

    async fn spawn_supervisor_for_task(
        &self,
        task: Arc<ManagedTask>,
        resume_existing_part: bool,
    ) -> Result<()> {
        let manager = self
            .self_weak
            .upgrade()
            .context("DownloadManager has already been dropped")?;

        let mut sup_guard = task.supervisor.lock().await;
        if let Some(prev) = sup_guard.take() {
            prev.cancel_token.cancel();
            let _ = prev.join_handle.await;
        }

        let cancel_token = CancelToken::new();
        let token_for_task = cancel_token.clone();
        let task_clone = Arc::clone(&task);

        let join_handle = tokio::spawn(async move {
            run_task_supervisor(manager, task_clone, token_for_task, resume_existing_part).await;
        });

        *sup_guard = Some(SupervisorControl {
            cancel_token,
            join_handle,
        });
        Ok(())
    }
}

fn build_initial_segments(
    total_bytes: Option<u64>,
    resumable: bool,
    max_connections: u16,
    min_split_size_bytes: u64,
) -> Vec<SegmentSnapshot> {
    let clamped_conns = max_connections.clamp(1, MAX_CONNECTIONS_CAP) as u64;
    let min_split = min_split_size_bytes.max(1);

    match total_bytes {
        Some(0) => Vec::new(),
        Some(total) if resumable && total >= min_split && clamped_conns > 1 => {
            let max_by_size = (total / min_split).max(1);
            let count = clamped_conns.min(max_by_size).clamp(1, MAX_CONNECTIONS_CAP as u64);
            let base_len = total / count;
            let rem = total % count;

            let mut segments = Vec::with_capacity(count as usize);
            let mut offset = 0u64;
            for i in 0..count {
                let len = base_len + u64::from(i < rem);
                let start = offset;
                let end = offset + len - 1;
                offset += len;
                segments.push(SegmentSnapshot {
                    index: i as u16,
                    start_byte: start,
                    current_byte: start,
                    end_byte: end,
                    speed_bps: 0,
                    state: SegmentState::Idle,
                    was_split: false,
                });
            }
            segments
        }
        Some(total) => vec![SegmentSnapshot {
            index: 0,
            start_byte: 0,
            current_byte: 0,
            end_byte: total - 1,
            speed_bps: 0,
            state: SegmentState::Idle,
            was_split: false,
        }],
        None => vec![SegmentSnapshot {
            index: 0,
            start_byte: 0,
            current_byte: 0,
            end_byte: u64::MAX,
            speed_bps: 0,
            state: SegmentState::Idle,
            was_split: false,
        }],
    }
}

#[derive(Clone)]
struct WorkerRequestContext {
    client: reqwest::Client,
    url: String,
    resumable: bool,
    bounded: bool,
    etag: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
    custom_headers: Option<HashMap<String, String>>,
    writer: Arc<PartFileWriter>,
    global_limiter: Arc<SpeedLimiter>,
    task_limiter: Arc<SpeedLimiter>,
}

async fn run_task_supervisor(
    manager: Arc<DownloadManager>,
    task: Arc<ManagedTask>,
    mut cancel_token: CancelToken,
    resume_existing_part: bool,
) {
    let (
        task_id,
        url,
        save_dir,
        file_name,
        total_bytes,
        resumable,
        max_connections,
        etag,
        referer,
        user_agent,
    ) = {
        let m = task.meta.read();
        (
            m.id.clone(),
            m.final_url.clone().unwrap_or_else(|| m.url.clone()),
            m.save_dir.clone(),
            m.file_name.clone(),
            m.total_bytes,
            m.resumable,
            m.max_connections.clamp(1, MAX_CONNECTIONS_CAP),
            m.etag.clone(),
            m.referer.clone(),
            m.user_agent.clone(),
        )
    };

    let (cookies, custom_headers) = match manager.db.load_task_credentials(&task_id) {
        Ok(creds) => creds,
        Err(err) => {
            task.append_log(0, "error", format!("Lỗi đọc thông tin xác thực: {err:#}"));
            (None, None)
        }
    };

    let writer = match PartFileWriter::open(
        Path::new(&save_dir),
        &file_name,
        total_bytes,
        resume_existing_part,
    ) {
        Ok(w) => Arc::new(w),
        Err(err) => {
            let msg = format!("Không thể mở tệp tạm .minpart: {err:#}");
            task.append_log(0, "error", &msg);
            task.set_status(TaskStatus::Failed, Some(msg));
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            return;
        }
    };

    // Fast path for empty 0-byte files
    if total_bytes == Some(0) {
        finalize_completed_download(&manager, &task, &writer, Some(0)).await;
        return;
    }

    let req_ctx = WorkerRequestContext {
        client: manager.client.clone(),
        url,
        resumable,
        bounded: total_bytes.is_some(),
        etag,
        referer,
        user_agent,
        cookies,
        custom_headers,
        writer: Arc::clone(&writer),
        global_limiter: Arc::clone(&manager.global_limiter),
        task_limiter: Arc::clone(&task.task_limiter),
    };

    let mut join_set: JoinSet<SegmentOutcome> = JoinSet::new();

    // Schedule initial incomplete segments up to max_connections
    schedule_idle_or_split_workers(
        &manager,
        &task,
        &req_ctx,
        &cancel_token,
        max_connections,
        &mut join_set,
    );

    let mut speed_prev_bytes: HashMap<u16, u64> = {
        let segs = task.segments.read();
        segs.iter()
            .map(|s| (s.index, s.current_byte.load(Ordering::Acquire)))
            .collect()
    };
    let mut last_tick_instant = Instant::now();
    let mut last_persist_instant = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(SUPERVISOR_TICK_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut fatal_error: Option<String> = None;
    let mut fallback_single_stream = false;

    while !join_set.is_empty() {
        tokio::select! {
            biased;

            _ = cancel_token.cancelled() => {
                // Cooperative pause/delete: wait for workers to exit cleanly, flush & close .minpart
                while join_set.join_next().await.is_some() {}
                let _ = writer.flush_and_close();
                for seg in task.segments.read().iter() {
                    seg.speed_bps.store(0, Ordering::Release);
                    if seg.get_state() != SegmentState::Completed {
                        seg.set_state(SegmentState::Idle);
                    }
                }
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                return;
            }

            Some(join_res) = join_set.join_next() => {
                match join_res {
                    Ok(SegmentOutcome::Completed(seg_idx)) => {
                        task.append_log(seg_idx, "info", format!("Phân đoạn #{seg_idx} hoàn tất"));
                        // Immediately fill freed connection slot via idle segments or Dynamic Work-Stealing Split!
                        schedule_idle_or_split_workers(
                            &manager,
                            &task,
                            &req_ctx,
                            &cancel_token,
                            max_connections,
                            &mut join_set,
                        );
                    }
                    Ok(SegmentOutcome::Cancelled) => {}
                    Ok(SegmentOutcome::ServerIgnoredRange) => {
                        cancel_token.cancel();
                        while join_set.join_next().await.is_some() {}
                        fallback_single_stream = true;
                        break;
                    }
                    Ok(SegmentOutcome::EtagMismatch { expected, actual }) => {
                        cancel_token.cancel();
                        while join_set.join_next().await.is_some() {}
                        fatal_error = Some(format!(
                            "Tệp trên máy chủ đã thay đổi khi tiếp tục tải (ETag cũ {expected} != mới {actual})"
                        ));
                        break;
                    }
                    Ok(SegmentOutcome::Failed { index, error }) => {
                        task.append_log(index, "error", format!("Phân đoạn #{index} thất bại: {error}"));
                        cancel_token.cancel();
                        while join_set.join_next().await.is_some() {}
                        fatal_error = Some(error);
                        break;
                    }
                    Err(join_err) => {
                        cancel_token.cancel();
                        while join_set.join_next().await.is_some() {}
                        fatal_error = Some(format!("Segment worker task panicked: {join_err}"));
                        break;
                    }
                }
            }

            _ = ticker.tick() => {
                let now = Instant::now();
                let dt_secs = now.duration_since(last_tick_instant).as_secs_f64();
                last_tick_instant = now;

                if dt_secs > 0.02 {
                    let segs = task.segments.read();
                    for seg in segs.iter() {
                        let cur = seg.current_byte.load(Ordering::Acquire);
                        let prev = speed_prev_bytes.insert(seg.index, cur).unwrap_or(cur);
                        if matches!(seg.get_state(), SegmentState::Downloading | SegmentState::Connecting) {
                            let delta = cur.saturating_sub(prev);
                            let instant_bps = (delta as f64 / dt_secs) as u64;
                            let old_bps = seg.speed_bps.load(Ordering::Relaxed);
                            let smoothed = if old_bps == 0 {
                                instant_bps
                            } else {
                                ((instant_bps as f64 * 0.65) + (old_bps as f64 * 0.35)) as u64
                            };
                            seg.speed_bps.store(smoothed, Ordering::Release);
                        } else {
                            seg.speed_bps.store(0, Ordering::Release);
                        }
                    }
                }

                // Also check if spare connection slots can dynamically split a large active segment
                if (join_set.len() as u16) < max_connections {
                    schedule_idle_or_split_workers(
                        &manager,
                        &task,
                        &req_ctx,
                        &cancel_token,
                        max_connections,
                        &mut join_set,
                    );
                }

                if now.duration_since(last_persist_instant) >= Duration::from_millis(PERSIST_INTERVAL_MS) {
                    last_persist_instant = now;
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                }
            }
        }
    }

    // If a server claimed Accept-Ranges on HEAD but actually ignored Range and sent 200 OK,
    // transparently fall back to a single non-resumable stream from byte 0!
    if fallback_single_stream {
        let _ = writer.flush_and_close();
        task.append_log(
            0,
            "warn",
            "Máy chủ không phản hồi 206 Partial Content, tự động chuyển sang tải đơn luồng (200 OK)",
        );
        let single_seg = SegmentSnapshot {
            index: 0,
            start_byte: 0,
            current_byte: 0,
            end_byte: total_bytes.and_then(|t| t.checked_sub(1)).unwrap_or(u64::MAX),
            speed_bps: 0,
            state: SegmentState::Idle,
            was_split: false,
        };
        {
            let mut m = task.meta.write();
            m.resumable = false;
            m.segments = vec![single_seg.clone()];
        }
        *task.segments.write() = vec![Arc::new(RuntimeSegment::from_snapshot(&single_seg))];

        let fresh_token = CancelToken::new();
        {
            let mut sup_guard = task.supervisor.lock().await;
            if let Some(ref mut ctrl) = *sup_guard {
                ctrl.cancel_token = fresh_token.clone();
            }
        }

        let fallback_writer = match PartFileWriter::open(
            Path::new(&save_dir),
            &file_name,
            total_bytes,
            false,
        ) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                let msg = format!("Lỗi tạo lại tệp tạm đơn luồng: {e:#}");
                task.set_status(TaskStatus::Failed, Some(msg));
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                return;
            }
        };

        let mut single_ctx = req_ctx.clone();
        single_ctx.resumable = false;
        single_ctx.writer = Arc::clone(&fallback_writer);
        let seg0 = Arc::clone(&task.segments.read()[0]);
        match run_segment_worker(
            single_ctx,
            Arc::clone(&task),
            seg0,
            fresh_token.clone(),
        )
        .await
        {
            SegmentOutcome::Completed(_) => {
                let written = task.segments.read()[0].current_byte.load(Ordering::Acquire);
                finalize_completed_download(&manager, &task, &fallback_writer, Some(written)).await;
            }
            SegmentOutcome::Cancelled => {
                let _ = fallback_writer.flush_and_close();
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            SegmentOutcome::Failed { error, .. } => {
                let _ = fallback_writer.flush_and_close();
                task.set_status(TaskStatus::Failed, Some(error));
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            _ => {}
        }
        return;
    }

    if let Some(err_msg) = fatal_error {
        let _ = writer.flush_and_close();
        for seg in task.segments.read().iter() {
            seg.speed_bps.store(0, Ordering::Release);
            if seg.get_state() != SegmentState::Completed && seg.get_state() != SegmentState::Failed
            {
                seg.set_state(SegmentState::Idle);
            }
        }
        task.set_status(TaskStatus::Failed, Some(err_msg));
        let _ = manager.db.upsert_task(&task.snapshot(), None, None);
        return;
    }

    // Double-check all segments truly finished before finalizing
    let final_size = if let Some(total) = total_bytes {
        let sum_downloaded: u64 = task
            .segments
            .read()
            .iter()
            .map(|s| s.current_byte.load(Ordering::Acquire).saturating_sub(s.start_byte))
            .sum();
        if sum_downloaded != total {
            let _ = writer.flush_and_close();
            let msg = format!(
                "Incomplete byte count after workers exited: downloaded {sum_downloaded} / {total} bytes"
            );
            task.append_log(0, "error", &msg);
            task.set_status(TaskStatus::Failed, Some(msg));
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            return;
        }
        Some(total)
    } else {
        let written = task
            .segments
            .read()
            .first()
            .map(|s| s.current_byte.load(Ordering::Acquire))
            .unwrap_or(0);
        {
            let mut m = task.meta.write();
            m.total_bytes = Some(written);
        }
        if let Some(first) = task.segments.read().first() {
            first
                .end_byte
                .store(written.saturating_sub(1), Ordering::Release);
        }
        Some(written)
    };

    finalize_completed_download(&manager, &task, &writer, final_size).await;
}

fn schedule_idle_or_split_workers(
    manager: &DownloadManager,
    task: &Arc<ManagedTask>,
    req_ctx: &WorkerRequestContext,
    cancel_token: &CancelToken,
    max_connections: u16,
    join_set: &mut JoinSet<SegmentOutcome>,
) {
    if cancel_token.is_cancelled() {
        return;
    }

    let min_split_threshold = manager
        .get_settings()
        .min_split_size_bytes
        .max(524_288)
        .saturating_mul(2);

    while (join_set.len() as u16) < max_connections {
        // 1. First schedule any existing Idle incomplete segment
        let maybe_idle = {
            let segs = task.segments.read();
            segs.iter()
                .find(|s| {
                    if s.get_state() != SegmentState::Idle {
                        return false;
                    }
                    if req_ctx.bounded {
                        s.current_byte.load(Ordering::Acquire) <= s.end_byte.load(Ordering::Acquire)
                    } else {
                        true
                    }
                })
                .cloned()
        };

        if let Some(seg) = maybe_idle {
            seg.set_state(SegmentState::Connecting);
            let ctx = req_ctx.clone();
            let t = Arc::clone(task);
            let tok = cancel_token.clone();
            join_set.spawn(async move { run_segment_worker(ctx, t, seg, tok).await });
            continue;
        }

        // 2. Otherwise attempt Dynamic Mid-Flight Segment Split (Work-Stealing)
        if !req_ctx.resumable || !req_ctx.bounded {
            break;
        }

        let maybe_new_seg = try_dynamic_split(task, min_split_threshold);
        match maybe_new_seg {
            Some(new_seg) => {
                let ctx = req_ctx.clone();
                let t = Arc::clone(task);
                let tok = cancel_token.clone();
                join_set.spawn(async move { run_segment_worker(ctx, t, new_seg, tok).await });
            }
            None => break,
        }
    }
}

/// Inspects active segments to find the one with the largest remaining byte span.
/// If `remaining >= min_split_threshold`, atomically shrinks its `end_byte` to `mid`
/// under `split_lock` (guaranteeing the victim worker never writes past `mid`) and
/// creates a new segment covering `[mid + 1 .. old_end]`.
fn try_dynamic_split(
    task: &Arc<ManagedTask>,
    min_split_threshold: u64,
) -> Option<Arc<RuntimeSegment>> {
    let mut segs = task.segments.write();
    if segs.len() >= 128 {
        return None;
    }

    let victim = segs
        .iter()
        .filter(|s| {
            matches!(
                s.get_state(),
                SegmentState::Downloading | SegmentState::Connecting
            )
        })
        .max_by_key(|s| {
            let cur = s.current_byte.load(Ordering::Acquire);
            let end = s.end_byte.load(Ordering::Acquire);
            end.saturating_sub(cur)
        })?
        .clone();

    let next_index = segs.len() as u16;

    let split_bounds = {
        let _guard = victim.split_lock.lock();
        if !matches!(
            victim.get_state(),
            SegmentState::Downloading | SegmentState::Connecting
        ) {
            return None;
        }

        let cur = victim.current_byte.load(Ordering::Acquire);
        let old_end = victim.end_byte.load(Ordering::Acquire);
        let remaining = old_end.saturating_sub(cur);
        if remaining < min_split_threshold {
            return None;
        }

        let mid = cur + remaining / 2;
        if mid <= cur || mid >= old_end {
            return None;
        }

        if victim
            .end_byte
            .compare_exchange(old_end, mid, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return None;
        }

        // Verify invariant after atomic update while split_lock is held
        debug_assert!(victim.current_byte.load(Ordering::Acquire) < mid);
        victim.was_split.store(true, Ordering::Release);
        Some((mid, old_end))
    };

    let (mid, old_end) = split_bounds?;
    let new_start = mid + 1;
    let new_seg = Arc::new(RuntimeSegment::new(
        next_index,
        new_start,
        new_start,
        old_end,
        SegmentState::Connecting,
        false,
    ));
    segs.push(Arc::clone(&new_seg));
    drop(segs);

    task.append_log(
        victim.index,
        "info",
        format!(
            "Dynamic split: chẻ phân đoạn #{} tại byte {} -> tạo phân đoạn #{} [{}..{}]",
            victim.index, mid, next_index, new_start, old_end
        ),
    );

    Some(new_seg)
}

async fn finalize_completed_download(
    manager: &DownloadManager,
    task: &Arc<ManagedTask>,
    writer: &Arc<PartFileWriter>,
    final_size: Option<u64>,
) {
    let writer_clone = Arc::clone(writer);
    let finalize_res =
        tokio::task::spawn_blocking(move || writer_clone.finalize(final_size)).await;

    let (resolved_name, final_path) = match finalize_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(err)) => {
            let msg = format!("Lỗi hoàn tất tệp tải xuống: {err:#}");
            task.append_log(0, "error", &msg);
            task.set_status(TaskStatus::Failed, Some(msg));
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            return;
        }
        Err(join_err) => {
            let msg = format!("Finalize worker panicked: {join_err}");
            task.set_status(TaskStatus::Failed, Some(msg));
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            return;
        }
    };

    let (task_id, checksum_algo, expected_checksum) = {
        let mut m = task.meta.write();
        m.file_name = resolved_name;
        (
            m.id.clone(),
            m.checksum_algo,
            m.expected_checksum.clone(),
        )
    };

    // Perform streaming checksum verification if requested
    if let Some(algo) = checksum_algo {
        task.set_status(TaskStatus::VerifyingChecksum, None);
        task.append_log(0, "info", format!("Đang xác minh mã băm {algo:?}..."));
        let _ = manager.db.upsert_task(&task.snapshot(), None, None);

        match compute_file_checksum(&final_path, algo).await {
            Ok(computed) => {
                let matched = expected_checksum
                    .as_ref()
                    .map(|exp| exp.eq_ignore_ascii_case(&computed));
                {
                    let mut m = task.meta.write();
                    m.computed_checksum = Some(computed.clone());
                    m.checksum_verified = matched;
                }
                if matched == Some(false) {
                    let msg = format!(
                        "Sai lệch mã băm {:?}: kỳ vọng {}, nhận được {}",
                        algo,
                        expected_checksum.unwrap_or_default(),
                        computed
                    );
                    task.append_log(0, "error", &msg);
                    task.set_status(TaskStatus::Failed, Some(msg));
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                    return;
                }
                task.append_log(0, "info", format!("Mã băm {algo:?} hợp lệ: {computed}"));
            }
            Err(err) => {
                let msg = format!("Không thể tính mã băm tệp: {err:#}");
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                return;
            }
        }
    }

    // Scrub sensitive session cookies upon completion
    let _ = manager.db.clear_sensitive_credentials(&task_id);

    task.set_status(TaskStatus::Completed, None);
    task.append_log(0, "info", "Hoàn tất tải xuống thành công (0ms zero-merge)");
    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
}

fn normalize_etag(raw: &str) -> &str {
    raw.trim().trim_start_matches("W/").trim_start_matches("w/")
}

async fn run_segment_worker(
    ctx: WorkerRequestContext,
    task: Arc<ManagedTask>,
    seg: Arc<RuntimeSegment>,
    mut cancel_token: CancelToken,
) -> SegmentOutcome {
    let mut attempt = 0u32;

    loop {
        if cancel_token.is_cancelled() {
            seg.speed_bps.store(0, Ordering::Release);
            return SegmentOutcome::Cancelled;
        }

        if ctx.bounded {
            let cur = seg.current_byte.load(Ordering::Acquire);
            let end = seg.end_byte.load(Ordering::Acquire);
            if cur > end {
                seg.set_state(SegmentState::Completed);
                seg.speed_bps.store(0, Ordering::Release);
                return SegmentOutcome::Completed(seg.index);
            }
        } else if attempt > 0 {
            // Non-resumable stream retries from byte 0
            seg.current_byte.store(0, Ordering::Release);
        }

        seg.set_state(if attempt == 0 {
            SegmentState::Connecting
        } else {
            SegmentState::Retrying
        });

        let req_start_cur = seg.current_byte.load(Ordering::Acquire);
        let req_end = seg.end_byte.load(Ordering::Acquire);

        let ua = ctx
            .user_agent
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_USER_AGENT);

        let mut builder = ctx
            .client
            .get(&ctx.url)
            .header(USER_AGENT, ua)
            .header(ACCEPT, "*/*")
            .header(ACCEPT_ENCODING, "identity");

        if let Some(ref referer) = ctx.referer.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            builder = builder.header(REFERER, *referer);
        }
        if let Some(ref cookies) = ctx.cookies.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            builder = builder.header(COOKIE, *cookies);
        }
        if let Some(ref extra) = ctx.custom_headers {
            for (k, v) in extra {
                if let (Ok(name), Ok(val)) = (
                    HeaderName::from_bytes(k.trim().as_bytes()),
                    HeaderValue::from_str(v),
                ) {
                    builder = builder.header(name, val);
                }
            }
        }

        if ctx.resumable && ctx.bounded {
            builder = builder.header(RANGE, format!("bytes={req_start_cur}-{req_end}"));
        }

        let send_res = tokio::select! {
            biased;
            _ = cancel_token.cancelled() => {
                seg.speed_bps.store(0, Ordering::Release);
                return SegmentOutcome::Cancelled;
            }
            res = builder.send() => res,
        };

        let mut resp = match send_res {
            Ok(r) => r,
            Err(net_err) => {
                attempt += 1;
                if attempt > MAX_SEGMENT_RETRIES {
                    seg.set_state(SegmentState::Failed);
                    seg.speed_bps.store(0, Ordering::Release);
                    return SegmentOutcome::Failed {
                        index: seg.index,
                        error: format!("Lỗi kết nối mạng sau {MAX_SEGMENT_RETRIES} lần thử: {net_err}"),
                    };
                }
                let backoff_ms = 250u64 * (1u64 << (attempt - 1));
                task.append_log(
                    seg.index,
                    "warn",
                    format!(
                        "Thử lại lần {attempt}/{MAX_SEGMENT_RETRIES} sau {backoff_ms}ms ({net_err})"
                    ),
                );
                seg.speed_bps.store(0, Ordering::Release);
                tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => return SegmentOutcome::Cancelled,
                    _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => continue,
                }
            }
        };

        let status = resp.status();
        if ctx.resumable && ctx.bounded {
            if status == StatusCode::OK {
                let seg_count = task.segments.read().len();
                if req_start_cur > 0 || seg_count > 1 {
                    return SegmentOutcome::ServerIgnoredRange;
                }
            } else if status != StatusCode::PARTIAL_CONTENT {
                let is_transient = matches!(
                    status,
                    StatusCode::REQUEST_TIMEOUT
                        | StatusCode::TOO_MANY_REQUESTS
                        | StatusCode::INTERNAL_SERVER_ERROR
                        | StatusCode::BAD_GATEWAY
                        | StatusCode::SERVICE_UNAVAILABLE
                        | StatusCode::GATEWAY_TIMEOUT
                );
                if is_transient && attempt < MAX_SEGMENT_RETRIES {
                    attempt += 1;
                    let backoff_ms = 250u64 * (1u64 << (attempt - 1));
                    task.append_log(
                        seg.index,
                        "warn",
                        format!("HTTP {status}, thử lại {attempt}/{MAX_SEGMENT_RETRIES}..."),
                    );
                    tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => return SegmentOutcome::Cancelled,
                        _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => continue,
                    }
                }
                seg.set_state(SegmentState::Failed);
                seg.speed_bps.store(0, Ordering::Release);
                let hint = if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                    " (Liên kết có thể đã hết hạn — hãy dùng Refresh URL)"
                } else {
                    ""
                };
                return SegmentOutcome::Failed {
                    index: seg.index,
                    error: format!("Máy chủ trả về lỗi HTTP {status}{hint}"),
                };
            }
        } else if !status.is_success() {
            let is_transient = matches!(
                status,
                StatusCode::REQUEST_TIMEOUT
                    | StatusCode::TOO_MANY_REQUESTS
                    | StatusCode::INTERNAL_SERVER_ERROR
                    | StatusCode::BAD_GATEWAY
                    | StatusCode::SERVICE_UNAVAILABLE
                    | StatusCode::GATEWAY_TIMEOUT
            );
            if is_transient && attempt < MAX_SEGMENT_RETRIES {
                attempt += 1;
                let backoff_ms = 250u64 * (1u64 << (attempt - 1));
                tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => return SegmentOutcome::Cancelled,
                    _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => continue,
                }
            }
            seg.set_state(SegmentState::Failed);
            seg.speed_bps.store(0, Ordering::Release);
            return SegmentOutcome::Failed {
                index: seg.index,
                error: format!("Máy chủ trả về lỗi HTTP {status}"),
            };
        }

        // Validate ETag consistency when resuming partial data
        if req_start_cur > seg.start_byte {
            if let Some(ref expected_etag) = ctx.etag {
                if let Some(actual_etag) = resp
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if normalize_etag(actual_etag) != normalize_etag(expected_etag) {
                        return SegmentOutcome::EtagMismatch {
                            expected: expected_etag.clone(),
                            actual: actual_etag.to_string(),
                        };
                    }
                }
            }
        }

        seg.set_state(SegmentState::Downloading);

        let stream_err: anyhow::Error = loop {
            if ctx.bounded {
                let cur = seg.current_byte.load(Ordering::Acquire);
                let end = seg.end_byte.load(Ordering::Acquire);
                if cur > end {
                    seg.set_state(SegmentState::Completed);
                    seg.speed_bps.store(0, Ordering::Release);
                    return SegmentOutcome::Completed(seg.index);
                }
            }

            let chunk_res = tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    seg.speed_bps.store(0, Ordering::Release);
                    return SegmentOutcome::Cancelled;
                }
                c = resp.chunk() => c,
            };

            match chunk_res {
                Ok(Some(chunk)) => {
                    if chunk.is_empty() {
                        continue;
                    }

                    // Hierarchical Global + Per-Task token-bucket rate limiter
                    tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            seg.speed_bps.store(0, Ordering::Release);
                            return SegmentOutcome::Cancelled;
                        }
                        _ = SpeedLimiter::acquire_hierarchical(
                            &ctx.global_limiter,
                            &ctx.task_limiter,
                            chunk.len(),
                        ) => {}
                    }

                    // Synchronize boundary clamp + positioned write with dynamic splitting
                    let write_outcome = {
                        let _guard = seg.split_lock.lock();
                        let cur = seg.current_byte.load(Ordering::Acquire);
                        let end = seg.end_byte.load(Ordering::Acquire);

                        if ctx.bounded && cur > end {
                            Ok(true)
                        } else {
                            let to_write = if ctx.bounded {
                                let rem = (end - cur) + 1;
                                (chunk.len() as u64).min(rem) as usize
                            } else {
                                chunk.len()
                            };

                            ctx.writer.write_at(cur, &chunk[..to_write]).map(|()| {
                                let new_cur = cur + to_write as u64;
                                seg.current_byte.store(new_cur, Ordering::Release);
                                ctx.bounded && new_cur > end
                            })
                        }
                    };

                    match write_outcome {
                        Ok(true) => {
                            drop(resp);
                            seg.set_state(SegmentState::Completed);
                            seg.speed_bps.store(0, Ordering::Release);
                            return SegmentOutcome::Completed(seg.index);
                        }
                        Ok(false) => {}
                        Err(io_err) => {
                            seg.set_state(SegmentState::Failed);
                            seg.speed_bps.store(0, Ordering::Release);
                            return SegmentOutcome::Failed {
                                index: seg.index,
                                error: format!("Lỗi ghi ổ đĩa: {io_err:#}"),
                            };
                        }
                    }
                }
                Ok(None) => {
                    if !ctx.bounded {
                        seg.set_state(SegmentState::Completed);
                        seg.speed_bps.store(0, Ordering::Release);
                        return SegmentOutcome::Completed(seg.index);
                    }
                    let cur = seg.current_byte.load(Ordering::Acquire);
                    let end = seg.end_byte.load(Ordering::Acquire);
                    if cur > end {
                        seg.set_state(SegmentState::Completed);
                        seg.speed_bps.store(0, Ordering::Release);
                        return SegmentOutcome::Completed(seg.index);
                    }
                    break anyhow!(
                        "Kết nối bị ngắt sớm tại byte {} (cần đạt {})",
                        cur,
                        end
                    );
                }
                Err(read_err) => {
                    break anyhow::Error::from(read_err);
                }
            }
        };

        // Transient stream drop -> retry from current_byte with exponential backoff
        attempt += 1;
        if attempt > MAX_SEGMENT_RETRIES {
            seg.set_state(SegmentState::Failed);
            seg.speed_bps.store(0, Ordering::Release);
            return SegmentOutcome::Failed {
                index: seg.index,
                error: format!(
                    "Luồng tải bị gián đoạn quá {MAX_SEGMENT_RETRIES} lần thử: {stream_err:#}"
                ),
            };
        }
        let backoff_ms = 250u64 * (1u64 << (attempt - 1));
        task.append_log(
            seg.index,
            "warn",
            format!("Mất kết nối giữa chừng ({stream_err}), thử lại {attempt}/{MAX_SEGMENT_RETRIES}..."),
        );
        seg.speed_bps.store(0, Ordering::Release);
        tokio::select! {
            biased;
            _ = cancel_token.cancelled() => return SegmentOutcome::Cancelled,
            _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
        }
    }
}
