use crate::engine::batch::expand_batch_pattern;
use crate::engine::checksum::{
    compute_file_checksum, compute_file_checksum_cancellable, parse_expected_checksum,
};
use crate::engine::limiter::SpeedLimiter;
use crate::engine::probe::{
    build_http_client, build_request_headers, determine_filename, is_same_origin,
    parse_content_range, probe_url_with_client, probe_url_with_headers,
    resolve_category_and_save_dir, sanitize_filename_for_dir,
};
use crate::engine::segment_io::{
    find_existing_part_path, part_file_path, part_file_path_for_task, resolve_unique_filename_with,
    PartFileWriter,
};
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
use reqwest::header::{ETAG, LAST_MODIFIED, RANGE};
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
    /// Serializes pause/resume/refresh lifecycle calls per task to eliminate TOCTOU races.
    lifecycle_lock: tokio::sync::Mutex<()>,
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
            lifecycle_lock: tokio::sync::Mutex::new(()),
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

    /// Resets any non-completed segments (including `Failed`) back to `Idle` before resuming.
    fn reset_incomplete_segments_to_idle(&self, bounded: bool) {
        let segs = self.segments.read();
        for seg in segs.iter() {
            seg.speed_bps.store(0, Ordering::Release);
            let done = bounded
                && seg.current_byte.load(Ordering::Acquire) > seg.end_byte.load(Ordering::Acquire);
            if done {
                seg.set_state(SegmentState::Completed);
            } else {
                seg.set_state(SegmentState::Idle);
            }
        }
    }
}

enum SegmentOutcome {
    Completed(u16),
    Cancelled,
    ServerIgnoredRange,
    FileChanged { reason: String },
    Failed { index: u16, error: String },
}

/// Multi-Segment Download Engine with Dynamic Mid-Flight Segment Splitting (Work-Stealing),
/// Zero-Merge `.minpart` positioned I/O, Hierarchical Token-Bucket Speed Limiting, and SQLite WAL persistence.
pub struct DownloadManager {
    db: Database,
    client: reqwest::Client,
    settings: RwLock<AppSettings>,
    global_limiter: Arc<SpeedLimiter>,
    queue_limiters: DashMap<String, Arc<SpeedLimiter>>,
    filename_lock: Mutex<()>,
    tasks: DashMap<String, Arc<ManagedTask>>,
    self_weak: Weak<Self>,
}

impl DownloadManager {
    /// Initializes `DownloadManager`, loading persisted settings, queues, and tasks from `Database`.
    /// Any task left in `Downloading` / `Probing` / `VerifyingChecksum` / `MergingMedia`
    /// from an unclean exit is automatically transitioned to `Paused` while preserving all segment progress.
    pub fn new(db: Database) -> Result<Arc<Self>> {
        let settings = db.load_settings()?;
        let queues = db.list_queues()?;

        let effective_global_limit = if settings.speed_limiter_enabled {
            settings.global_speed_limit_bps.filter(|&v| v > 0)
        } else {
            None
        };
        let global_limiter = Arc::new(SpeedLimiter::new(effective_global_limit));
        let queue_limiters = DashMap::new();
        for q in queues {
            queue_limiters.insert(
                q.id,
                Arc::new(SpeedLimiter::new(q.speed_limit_bps.filter(|&v| v > 0))),
            );
        }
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
            queue_limiters,
            filename_lock: Mutex::new(()),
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

    pub fn update_settings(&self, mut settings: AppSettings) -> Result<AppSettings> {
        // Guard against invalid port or accidentally clearing the RPC auth token
        if settings.rpc_port < 1024 {
            bail!("RPC port must be between 1024 and 65535");
        }
        let trimmed_token = settings.rpc_token.trim().to_string();
        if trimmed_token.is_empty() {
            settings.rpc_token = crate::models::generate_rpc_token();
        } else {
            settings.rpc_token = trimmed_token;
        }
        settings.default_max_connections = settings.default_max_connections.clamp(1, MAX_CONNECTIONS_CAP);
        settings.min_split_size_bytes = settings.min_split_size_bytes.max(65_536);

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

    /// Synchronizes a queue's runtime `SpeedLimiter` ceiling (`None` or `Some(0)` disables).
    pub fn sync_queue_speed_limit(&self, queue_id: &str, speed_limit_bps: Option<u64>) {
        let clean = speed_limit_bps.filter(|&v| v > 0);
        self.queue_limiters
            .entry(queue_id.to_string())
            .and_modify(|lim| lim.set_limit_bps(clean))
            .or_insert_with(|| Arc::new(SpeedLimiter::new(clean)));
    }

    fn get_or_create_queue_limiter(&self, queue_id: &str) -> Arc<SpeedLimiter> {
        if let Some(existing) = self.queue_limiters.get(queue_id) {
            return Arc::clone(existing.value());
        }
        let initial_limit = self
            .db
            .get_queue(queue_id)
            .ok()
            .flatten()
            .and_then(|q| q.speed_limit_bps)
            .filter(|&v| v > 0);
        let lim = Arc::new(SpeedLimiter::new(initial_limit));
        self.queue_limiters
            .insert(queue_id.to_string(), Arc::clone(&lim));
        lim
    }

    /// Clears `queue_id` from all tasks belonging to a deleted queue.
    pub fn clear_queue_from_tasks(&self, queue_id: &str) {
        self.queue_limiters.remove(queue_id);
        for entry in self.tasks.iter() {
            let mut changed = false;
            {
                let mut m = entry.value().meta.write();
                if m.queue_id.as_deref() == Some(queue_id) {
                    m.queue_id = None;
                    if m.status == TaskStatus::Queued {
                        m.status = TaskStatus::Paused;
                    }
                    changed = true;
                }
            }
            if changed {
                let _ = self.db.upsert_task(&entry.value().snapshot(), None, None);
            }
        }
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

    pub fn has_task(&self, task_id: &str) -> bool {
        self.tasks.contains_key(task_id)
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

    /// Inserts a newly created external task (e.g. `yt-dlp` / `FFmpeg`), storing credentials
    /// and atomically attaching to its configured queue if `queue_id` is present.
    pub fn insert_external_task(
        &self,
        snapshot: DownloadTaskSnapshot,
        cookies: Option<&str>,
        custom_headers: Option<&HashMap<String, String>>,
    ) -> Result<()> {
        let task_id = snapshot.id.clone();
        let queue_id = snapshot.queue_id.clone();
        let is_completed = snapshot.status == TaskStatus::Completed;

        self.db.upsert_task(&snapshot, cookies, custom_headers)?;
        if let Some(ref qid) = queue_id {
            self.db.attach_task_to_queue(qid, &task_id)?;
        }
        self.tasks.insert(
            task_id.clone(),
            Arc::new(ManagedTask::from_snapshot(snapshot)),
        );
        if is_completed {
            let _ = self.db.clear_sensitive_credentials(&task_id);
        }
        Ok(())
    }

    /// Updates an already-existing external task in place. Returns `Ok(false)` without re-inserting
    /// if the task was deleted while `yt-dlp` was still shutting down (prevents zombie resurrection).
    pub fn update_external_task(
        &self,
        snapshot: DownloadTaskSnapshot,
        persist_db: bool,
    ) -> Result<bool> {
        let task_id = snapshot.id.clone();
        let is_completed = snapshot.status == TaskStatus::Completed;

        let Some(existing) = self.tasks.get(&task_id) else {
            return Ok(false);
        };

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
        drop(existing);

        if persist_db || is_completed {
            // Re-verify existence before persisting so concurrent delete cannot be undone
            if self.tasks.contains_key(&task_id) {
                self.db.upsert_task(&snapshot, None, None)?;
                if is_completed {
                    let _ = self.db.clear_sensitive_credentials(&task_id);
                }
            }
        }
        Ok(true)
    }

    /// Legacy compatibility wrapper for updating/inserting external tasks.
    pub fn upsert_external_task(&self, snapshot: DownloadTaskSnapshot) -> Result<()> {
        if self.tasks.contains_key(&snapshot.id) {
            let _ = self.update_external_task(snapshot, true)?;
        } else {
            self.insert_external_task(snapshot, None, None)?;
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

    /// Atomically reserves a collision-free filename inside `save_dir` against both disk
    /// and all currently registered tasks in `self.tasks` (case-insensitive on Windows).
    fn reserve_filename_locked(&self, save_dir: &str, desired_name: &str) -> String {
        let dir_path = Path::new(save_dir);
        let safe_desired = sanitize_filename_for_dir(desired_name, dir_path);
        let norm_dir = normalize_dir_key(save_dir);

        resolve_unique_filename_with(dir_path, &safe_desired, true, |candidate| {
            self.tasks.iter().any(|entry| {
                let m = entry.value().meta.read();
                if normalize_dir_key(&m.save_dir) != norm_dir {
                    return false;
                }
                #[cfg(windows)]
                {
                    m.file_name.eq_ignore_ascii_case(candidate)
                }
                #[cfg(not(windows))]
                {
                    m.file_name == candidate
                }
            })
        })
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

        // Validate and normalize expected checksum eagerly so typos/prefixes never silently skip checks
        let (checksum_algo, expected_checksum) = match req
            .expected_checksum
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw_exp) => {
                let (inferred_algo, clean_hex) = parse_expected_checksum(raw_exp)?;
                let resolved_algo = match (req.checksum_algo, inferred_algo) {
                    (Some(explicit), _) => {
                        let expected_len = match explicit {
                            ChecksumAlgorithm::Md5 => 32,
                            ChecksumAlgorithm::Sha256 | ChecksumAlgorithm::Blake3 => 64,
                        };
                        if clean_hex.len() != expected_len {
                            bail!(
                                "Expected checksum length {} does not match {:?} ({} hex chars)",
                                clean_hex.len(),
                                explicit,
                                expected_len
                            );
                        }
                        explicit
                    }
                    (None, Some(inferred)) => inferred,
                    (None, None) => {
                        bail!(
                            "Cannot infer checksum algorithm from {} hex characters; please choose MD5, SHA-256, or BLAKE3",
                            clean_hex.len()
                        );
                    }
                };
                (Some(resolved_algo), Some(clean_hex))
            }
            None => (req.checksum_algo, None),
        };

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
                .map(String::from)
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

            let initial_segments = build_initial_segments(
                probe.total_bytes,
                probe.resumable,
                max_connections,
                settings.min_split_size_bytes,
            );

            // Reserve unique filename and insert task atomically under filename_lock
            let managed = {
                let _fn_guard = self.filename_lock.lock();
                let file_name = self.reserve_filename_locked(&save_dir, &desired_name);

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
                    audio_only: req.audio_only.unwrap_or(false),
                    embed_subtitles: req.embed_subtitles.unwrap_or(false),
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
                    self.db.attach_task_to_queue(qid, &task_id)?;
                }

                let m = Arc::new(ManagedTask::from_snapshot(snapshot));
                m.append_log(
                    0,
                    "info",
                    format!(
                        "Bắt đầu tải xuống ({} kết nối tối đa, resumable={})",
                        max_connections, probe.resumable
                    ),
                );
                self.tasks.insert(task_id.clone(), Arc::clone(&m));
                m
            };

            self.spawn_supervisor_for_task(Arc::clone(&managed), false, false)
                .await?;
            Ok(managed.snapshot())
        } else {
            let desired_name = req
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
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

            let status = if req.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };

            let snapshot = {
                let _fn_guard = self.filename_lock.lock();
                let file_name = self.reserve_filename_locked(&save_dir, &desired_name);

                let snap = DownloadTaskSnapshot {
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
                    audio_only: req.audio_only.unwrap_or(false),
                    embed_subtitles: req.embed_subtitles.unwrap_or(false),
                    etag: None,
                    last_modified: None,
                    referer: req.referer.clone(),
                    user_agent: req.user_agent.clone(),
                    error_message: None,
                    created_at_ms,
                    completed_at_ms: None,
                };

                self.db.upsert_task(
                    &snap,
                    req.cookies.as_deref(),
                    req.custom_headers.as_ref(),
                )?;
                if let Some(ref qid) = req.queue_id {
                    self.db.attach_task_to_queue(qid, &task_id)?;
                }

                let managed = Arc::new(ManagedTask::from_snapshot(snap.clone()));
                self.tasks.insert(task_id, managed);
                snap
            };

            Ok(snapshot)
        }
    }

    pub async fn add_batch_downloads(
        &self,
        reqs: Vec<AddDownloadRequest>,
    ) -> Result<Vec<DownloadTaskSnapshot>> {
        let mut results = Vec::with_capacity(reqs.len());
        let mut stream =
            futures_util::stream::iter(reqs.into_iter().map(|r| self.add_download(r))).buffered(8);
        while let Some(item) = stream.next().await {
            results.push(item?);
        }
        Ok(results)
    }

    pub async fn pause_download(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let _life = task.lifecycle_lock.lock().await;

        let maybe_ctrl = task.supervisor.lock().await.take();
        if let Some(ctrl) = maybe_ctrl {
            ctrl.cancel_token.cancel();
            let _ = ctrl.join_handle.await;
        }

        let current_status = task.meta.read().status;
        if current_status != TaskStatus::Completed {
            let bounded = task.meta.read().total_bytes.is_some();
            task.reset_incomplete_segments_to_idle(bounded);
            task.set_status(TaskStatus::Paused, None);
            task.append_log(0, "info", "Đã tạm dừng tải xuống");
            let snap = task.snapshot();
            if self.tasks.contains_key(task_id) {
                self.db.upsert_task(&snap, None, None)?;
            }
            return Ok(snap);
        }

        Ok(task.snapshot())
    }

    pub async fn resume_download(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let _life = task.lifecycle_lock.lock().await;

        // Atomically reject already-active or completed states (prevents duplicate downloads & verify races)
        {
            let current_status = task.meta.read().status;
            if matches!(
                current_status,
                TaskStatus::Completed
                    | TaskStatus::VerifyingChecksum
                    | TaskStatus::MergingMedia
            ) {
                return Ok(task.snapshot());
            }
            let sup_guard = task.supervisor.lock().await;
            if let Some(ref ctrl) = *sup_guard {
                if !ctrl.join_handle.is_finished()
                    && matches!(current_status, TaskStatus::Downloading | TaskStatus::Probing)
                {
                    return Ok(task.snapshot());
                }
            }
        }

        let settings = self.get_settings();
        let needs_initial_probe = task.segments.read().is_empty();
        let mut resume_existing_part = true;

        if !needs_initial_probe {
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
            let existing_part = find_existing_part_path(Path::new(&save_dir), &file_name, task_id);
            let has_progress = task
                .segments
                .read()
                .iter()
                .any(|s| s.current_byte.load(Ordering::Acquire) > s.start_byte);

            if !resumable || total_bytes.is_none() || (has_progress && existing_part.is_none()) {
                let fresh_snaps = build_initial_segments(
                    total_bytes,
                    resumable && total_bytes.is_some(),
                    max_conn,
                    settings.min_split_size_bytes,
                );
                *task.segments.write() = fresh_snaps
                    .iter()
                    .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
                    .collect();
                resume_existing_part = false;
                if has_progress && existing_part.is_none() {
                    task.append_log(
                        0,
                        "warn",
                        "Không tìm thấy tệp tạm .minpart, khởi động tải lại từ đầu",
                    );
                }
            } else {
                // CRITICAL FIX: Reset any Failed/interrupted segments back to Idle before scheduling!
                task.reset_incomplete_segments_to_idle(total_bytes.is_some());
            }
        } else {
            resume_existing_part = false;
        }

        let speed_limit = task.meta.read().speed_limit_bps;
        task.task_limiter.set_limit_bps(speed_limit);
        task.set_status(
            if needs_initial_probe {
                TaskStatus::Probing
            } else {
                TaskStatus::Downloading
            },
            None,
        );
        task.append_log(0, "info", "Tiếp tục tải xuống");

        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;

        self.spawn_supervisor_for_task(Arc::clone(&task), needs_initial_probe, resume_existing_part)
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
                    TaskStatus::Downloading
                        | TaskStatus::Probing
                        | TaskStatus::Queued
                        | TaskStatus::VerifyingChecksum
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
            let _life = task.lifecycle_lock.lock().await;
            let maybe_ctrl = task.supervisor.lock().await.take();
            if let Some(ctrl) = maybe_ctrl {
                ctrl.cancel_token.cancel();
                let _ = ctrl.join_handle.await;
            }

            let (save_dir, file_name, status) = {
                let m = task.meta.read();
                (m.save_dir.clone(), m.file_name.clone(), m.status)
            };

            let dir_path = Path::new(&save_dir);
            // Always clean up isolated .minpart when deleting an incomplete task so multi-GB temp files aren't orphaned
            let scoped_part = part_file_path_for_task(dir_path, &file_name, task_id);
            let _ = tokio::fs::remove_file(&scoped_part).await;
            if status != TaskStatus::Completed || delete_file {
                let legacy_part = part_file_path(dir_path, &file_name);
                let _ = tokio::fs::remove_file(&legacy_part).await;
            }

            // Only remove final output file if the task actually completed (never delete another colliding file)
            if delete_file && status == TaskStatus::Completed {
                let final_path = dir_path.join(&file_name);
                let _ = tokio::fs::remove_file(final_path).await;
            }
        }

        self.db.delete_task(task_id)?;
        self.db.detach_task_from_queues(task_id)?;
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
        let prev_status = task.meta.read().status;
        if prev_status == TaskStatus::Completed {
            return Ok(task.snapshot());
        }

        if matches!(
            prev_status,
            TaskStatus::Downloading | TaskStatus::Probing | TaskStatus::VerifyingChecksum
        ) {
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
        let bounded = task.meta.read().total_bytes.is_some();
        task.reset_incomplete_segments_to_idle(bounded);
        task.append_log(0, "info", "Đã làm mới liên kết tải xuống (Refresh URL)");

        let snap = task.snapshot();
        self.db.upsert_task(&snap, cookies.as_deref(), None)?;

        // Always resume after refreshing URL ("Cập nhật URL & Tiếp tục")
        self.resume_download(task_id).await
    }

    pub async fn verify_task_checksum(
        &self,
        task_id: &str,
        algo: ChecksumAlgorithm,
        expected: Option<String>,
    ) -> Result<ChecksumVerifyResult> {
        let task = self.get_managed_task(task_id)?;
        let (save_dir, file_name, existing_algo, existing_expected) = {
            let m = task.meta.read();
            (
                m.save_dir.clone(),
                m.file_name.clone(),
                m.checksum_algo,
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

        // Only reuse previously saved expected checksum if the user didn't pass `expected` AND algorithm matches.
        let normalized_expected = match expected {
            Some(raw) => {
                let t = raw.trim();
                if t.is_empty() {
                    None
                } else {
                    let (_, clean_hex) = parse_expected_checksum(t)?;
                    Some(clean_hex)
                }
            }
            None => {
                if existing_algo == Some(algo) {
                    existing_expected
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                } else {
                    None
                }
            }
        };

        let computed = compute_file_checksum(&file_path, algo).await?;
        let matched = normalized_expected
            .as_ref()
            .map(|exp| exp.eq_ignore_ascii_case(&computed));

        {
            let mut m = task.meta.write();
            m.checksum_algo = Some(algo);
            m.computed_checksum = Some(computed.clone());
            m.expected_checksum = normalized_expected.clone();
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

    async fn spawn_supervisor_for_task(
        &self,
        task: Arc<ManagedTask>,
        needs_initial_probe: bool,
        resume_existing_part: bool,
    ) -> Result<()> {
        let manager = self
            .self_weak
            .upgrade()
            .context("DownloadManager has already been dropped")?;

        // Never hold `task.supervisor` lock across `prev.join_handle.await` (prevents ABBA deadlocks)
        let prev = task.supervisor.lock().await.take();
        if let Some(prev_ctrl) = prev {
            prev_ctrl.cancel_token.cancel();
            let _ = prev_ctrl.join_handle.await;
        }

        let cancel_token = CancelToken::new();
        let token_for_task = cancel_token.clone();
        let task_clone = Arc::clone(&task);

        let join_handle = tokio::spawn(async move {
            run_task_supervisor(
                manager,
                task_clone,
                token_for_task,
                needs_initial_probe,
                resume_existing_part,
            )
            .await;
        });

        let mut sup_guard = task.supervisor.lock().await;
        *sup_guard = Some(SupervisorControl {
            cancel_token,
            join_handle,
        });
        Ok(())
    }
}

fn normalize_dir_key(dir: &str) -> String {
    let trimmed = dir.trim().trim_end_matches(['\\', '/']);
    #[cfg(windows)]
    {
        trimmed.replace('/', "\\").to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed.to_string()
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
    original_url: String,
    url: String,
    resumable: bool,
    bounded: bool,
    expected_total: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
    custom_headers: Option<HashMap<String, String>>,
    writer: Arc<PartFileWriter>,
    global_limiter: Arc<SpeedLimiter>,
    queue_limiter: Option<Arc<SpeedLimiter>>,
    task_limiter: Arc<SpeedLimiter>,
}

async fn run_task_supervisor(
    manager: Arc<DownloadManager>,
    task: Arc<ManagedTask>,
    mut task_cancel_token: CancelToken,
    needs_initial_probe: bool,
    mut resume_existing_part: bool,
) {
    let task_id = task.meta.read().id.clone();

    let (cookies, custom_headers) = match manager.db.load_task_credentials(&task_id) {
        Ok(creds) => creds,
        Err(err) => {
            task.append_log(0, "error", format!("Lỗi đọc thông tin xác thực: {err:#}"));
            (None, None)
        }
    };

    // Perform initial probing inside the cancellable supervisor so Pause/Delete cancels cleanly
    // and probe errors transition cleanly to TaskStatus::Failed instead of getting stuck in Probing.
    if needs_initial_probe {
        let (orig_url, referer, user_agent, max_conn) = {
            let m = task.meta.read();
            (
                m.url.clone(),
                m.referer.clone(),
                m.user_agent.clone(),
                m.max_connections.clamp(1, MAX_CONNECTIONS_CAP),
            )
        };
        let settings = manager.get_settings();
        let probe_req = ProbeUrlRequest {
            url: orig_url,
            referer,
            user_agent,
            cookies: cookies.clone(),
        };
        let probe_res = tokio::select! {
            biased;
            _ = task_cancel_token.cancelled() => {
                return;
            }
            res = probe_url_with_headers(
                &manager.client,
                &probe_req,
                custom_headers.as_ref(),
                &settings,
            ) => res,
        };

        let probe = match probe_res {
            Ok(p) => p,
            Err(err) => {
                if task_cancel_token.is_cancelled() || !manager.has_task(&task_id) {
                    return;
                }
                let msg = format!("Lỗi kiểm tra liên kết: {err:#}");
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                return;
            }
        };

        if task_cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            return;
        }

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
        *task.segments.write() = seg_snaps
            .iter()
            .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
            .collect();

        task.set_status(TaskStatus::Downloading, None);
        if manager.has_task(&task_id) {
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
        }
        resume_existing_part = false;
    }

    // Two-pass loop: pass 0 runs probed mode; pass 1 runs only on transparent 200 OK fallback
    // (using the exact same supervisor ticker, persistence, and `task_cancel_token` without locking `task.supervisor`).
    for pass in 0..2u8 {
        if task_cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            return;
        }

        let (
            original_url,
            url,
            save_dir,
            file_name,
            total_bytes,
            resumable,
            max_connections,
            etag,
            last_modified,
            referer,
            user_agent,
            queue_id,
        ) = {
            let m = task.meta.read();
            (
                m.url.clone(),
                m.final_url.clone().unwrap_or_else(|| m.url.clone()),
                m.save_dir.clone(),
                m.file_name.clone(),
                m.total_bytes,
                m.resumable && m.total_bytes.is_some(),
                m.max_connections.clamp(1, MAX_CONNECTIONS_CAP),
                m.etag.clone(),
                m.last_modified.clone(),
                m.referer.clone(),
                m.user_agent.clone(),
                m.queue_id.clone(),
            )
        };

        let writer = match PartFileWriter::open_for_task(
            Path::new(&save_dir),
            &file_name,
            &task_id,
            total_bytes,
            resume_existing_part && pass == 0,
        ) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                let msg = format!("Không thể mở tệp tạm .minpart: {err:#}");
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                if manager.has_task(&task_id) {
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                }
                return;
            }
        };

        // Fast path for empty 0-byte files
        if total_bytes == Some(0) {
            finalize_completed_download(
                &manager,
                &task,
                &writer,
                Some(0),
                &task_cancel_token,
            )
            .await;
            return;
        }

        let queue_limiter = queue_id
            .as_deref()
            .map(|qid| manager.get_or_create_queue_limiter(qid));

        let req_ctx = WorkerRequestContext {
            client: manager.client.clone(),
            original_url,
            url,
            resumable,
            bounded: total_bytes.is_some(),
            expected_total: total_bytes,
            etag,
            last_modified,
            referer,
            user_agent,
            cookies: cookies.clone(),
            custom_headers: custom_headers.clone(),
            writer: Arc::clone(&writer),
            global_limiter: Arc::clone(&manager.global_limiter),
            queue_limiter,
            task_limiter: Arc::clone(&task.task_limiter),
        };

        // Inner token cancels workers on internal events (ServerIgnoredRange/error) WITHOUT mutating `task.supervisor`
        let workers_cancel = CancelToken::new();
        let mut join_set: JoinSet<SegmentOutcome> = JoinSet::new();

        schedule_idle_or_split_workers(
            &manager,
            &task,
            &req_ctx,
            &workers_cancel,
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

                _ = task_cancel_token.cancelled() => {
                    workers_cancel.cancel();
                    while join_set.join_next().await.is_some() {}
                    let _ = writer.flush_and_close();
                    task.reset_incomplete_segments_to_idle(total_bytes.is_some());
                    if manager.has_task(&task_id) {
                        let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                    }
                    return;
                }

                Some(join_res) = join_set.join_next() => {
                    match join_res {
                        Ok(SegmentOutcome::Completed(seg_idx)) => {
                            task.append_log(seg_idx, "info", format!("Phân đoạn #{seg_idx} hoàn tất"));
                            schedule_idle_or_split_workers(
                                &manager,
                                &task,
                                &req_ctx,
                                &workers_cancel,
                                max_connections,
                                &mut join_set,
                            );
                        }
                        Ok(SegmentOutcome::Cancelled) => {}
                        Ok(SegmentOutcome::ServerIgnoredRange) => {
                            workers_cancel.cancel();
                            while join_set.join_next().await.is_some() {}
                            fallback_single_stream = pass == 0;
                            if !fallback_single_stream {
                                fatal_error = Some("Máy chủ không hỗ trợ phân đoạn Range và thất bại ở chế độ đơn luồng".to_string());
                            }
                            break;
                        }
                        Ok(SegmentOutcome::FileChanged { reason }) => {
                            workers_cancel.cancel();
                            while join_set.join_next().await.is_some() {}
                            fatal_error = Some(reason);
                            break;
                        }
                        Ok(SegmentOutcome::Failed { index, error }) => {
                            task.append_log(index, "error", format!("Phân đoạn #{index} thất bại: {error}"));
                            workers_cancel.cancel();
                            while join_set.join_next().await.is_some() {}
                            fatal_error = Some(error);
                            break;
                        }
                        Err(join_err) => {
                            workers_cancel.cancel();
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

                    if (join_set.len() as u16) < max_connections {
                        schedule_idle_or_split_workers(
                            &manager,
                            &task,
                            &req_ctx,
                            &workers_cancel,
                            max_connections,
                            &mut join_set,
                        );
                    }

                    if now.duration_since(last_persist_instant) >= Duration::from_millis(PERSIST_INTERVAL_MS) {
                        last_persist_instant = now;
                        if manager.has_task(&task_id) {
                            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                        }
                    }
                }
            }
        }

        if task_cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            let _ = writer.flush_and_close();
            return;
        }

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
            resume_existing_part = false;
            continue;
        }

        if let Some(err_msg) = fatal_error {
            let _ = writer.flush_and_close();
            for seg in task.segments.read().iter() {
                seg.speed_bps.store(0, Ordering::Release);
                if seg.get_state() != SegmentState::Completed
                    && seg.get_state() != SegmentState::Failed
                {
                    seg.set_state(SegmentState::Idle);
                }
            }
            task.set_status(TaskStatus::Failed, Some(err_msg));
            if manager.has_task(&task_id) {
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            return;
        }

        // Verify all segments completed cleanly before finalizing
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
                if manager.has_task(&task_id) {
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                }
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

        finalize_completed_download(
            &manager,
            &task,
            &writer,
            final_size,
            &task_cancel_token,
        )
        .await;
        return;
    }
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

/// Flushes & closes `.minpart`, verifies checksum ON `.minpart` BEFORE renaming (so tampered/corrupt
/// files are never placed under the real filename), and only then commits atomic non-overwriting rename.
async fn finalize_completed_download(
    manager: &DownloadManager,
    task: &Arc<ManagedTask>,
    writer: &Arc<PartFileWriter>,
    final_size: Option<u64>,
    cancel_token: &CancelToken,
) {
    let (task_id, checksum_algo, expected_checksum) = {
        let m = task.meta.read();
        (
            m.id.clone(),
            m.checksum_algo,
            m.expected_checksum.clone(),
        )
    };

    // Step 1: Truncate, sync, and close `.minpart` handle without renaming yet
    let writer_prep = Arc::clone(writer);
    let prep_res =
        tokio::task::spawn_blocking(move || writer_prep.prepare_for_verification(final_size)).await;

    let part_path = match prep_res {
        Ok(Ok(p)) => p,
        Ok(Err(err)) => {
            let msg = format!("Lỗi đồng bộ tệp tạm tải xuống: {err:#}");
            task.append_log(0, "error", &msg);
            task.set_status(TaskStatus::Failed, Some(msg));
            if manager.has_task(&task_id) {
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            return;
        }
        Err(join_err) => {
            let msg = format!("Finalize worker panicked: {join_err}");
            task.set_status(TaskStatus::Failed, Some(msg));
            if manager.has_task(&task_id) {
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            return;
        }
    };

    // Step 2: Cancellable streaming checksum verification directly on `.minpart` BEFORE renaming
    if let Some(algo) = checksum_algo {
        if cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            return;
        }

        task.set_status(TaskStatus::VerifyingChecksum, None);
        task.append_log(0, "info", format!("Đang xác minh mã băm {algo:?}..."));
        if manager.has_task(&task_id) {
            let _ = manager.db.upsert_task(&task.snapshot(), None, None);
        }

        let hash_cancel_flag = Arc::new(AtomicBool::new(cancel_token.is_cancelled()));
        let flag_bridge = Arc::clone(&hash_cancel_flag);
        let mut tok_bridge = cancel_token.clone();
        let bridge_handle = tokio::spawn(async move {
            tok_bridge.cancelled().await;
            flag_bridge.store(true, Ordering::Release);
        });

        let hash_res =
            compute_file_checksum_cancellable(&part_path, algo, Some(hash_cancel_flag)).await;
        bridge_handle.abort();

        if cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            return;
        }

        match hash_res {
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
                        "Sai lệch mã băm {:?}: kỳ vọng {}, nhận được {} (đã giữ tệp cách ly trong .minpart)",
                        algo,
                        expected_checksum.unwrap_or_default(),
                        computed
                    );
                    task.append_log(0, "error", &msg);
                    task.set_status(TaskStatus::Failed, Some(msg));
                    if manager.has_task(&task_id) {
                        let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                    }
                    return;
                }
                task.append_log(0, "info", format!("Mã băm {algo:?} hợp lệ: {computed}"));
            }
            Err(err) => {
                let msg = format!("Không thể tính mã băm tệp: {err:#}");
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                if manager.has_task(&task_id) {
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                }
                return;
            }
        }
    }

    if cancel_token.is_cancelled() || !manager.has_task(&task_id) {
        return;
    }

    // Step 3: Commit atomic non-overwriting rename `.minpart` -> final filename
    let writer_rename = Arc::clone(writer);
    let rename_res = tokio::task::spawn_blocking(move || writer_rename.commit_rename()).await;

    let resolved_name = match rename_res {
        Ok(Ok((name, _path))) => name,
        Ok(Err(err)) => {
            let msg = format!("Lỗi đổi tên tệp hoàn tất: {err:#}");
            task.append_log(0, "error", &msg);
            task.set_status(TaskStatus::Failed, Some(msg));
            if manager.has_task(&task_id) {
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            return;
        }
        Err(join_err) => {
            let msg = format!("Rename worker panicked: {join_err}");
            task.set_status(TaskStatus::Failed, Some(msg));
            if manager.has_task(&task_id) {
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
            }
            return;
        }
    };

    {
        let mut m = task.meta.write();
        m.file_name = resolved_name;
    }

    // Scrub sensitive session cookies & auth headers upon completion
    let _ = manager.db.clear_sensitive_credentials(&task_id);

    task.set_status(TaskStatus::Completed, None);
    task.append_log(0, "info", "Hoàn tất tải xuống thành công (0ms zero-merge)");
    if manager.has_task(&task_id) {
        let _ = manager.db.upsert_task(&task.snapshot(), None, None);
    }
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

        // CRITICAL FIX (C-04): Decouple non-resumable retry reset from `ctx.bounded`!
        // Any non-resumable stream (bounded OR unbounded) retrying receives byte 0 from the server.
        if !ctx.resumable && attempt > 0 {
            seg.current_byte.store(0, Ordering::Release);
            if !ctx.bounded {
                let _ = ctx.writer.reset_to_empty();
            }
        }

        if ctx.bounded {
            let cur = seg.current_byte.load(Ordering::Acquire);
            let end = seg.end_byte.load(Ordering::Acquire);
            if cur > end {
                seg.set_state(SegmentState::Completed);
                seg.speed_bps.store(0, Ordering::Release);
                return SegmentOutcome::Completed(seg.index);
            }
        }

        seg.set_state(if attempt == 0 {
            SegmentState::Connecting
        } else {
            SegmentState::Retrying
        });

        let req_start_cur = seg.current_byte.load(Ordering::Acquire);
        let req_end = seg.end_byte.load(Ordering::Acquire);

        // CRITICAL FIX (C-08): Only send Cookie / Authorization / auth custom headers when
        // target `final_url` matches the original request origin (never leak credentials to 3rd-party CDNs).
        let allow_credentials = is_same_origin(&ctx.original_url, &ctx.url);
        let mut req_headers = build_request_headers(
            ctx.user_agent.as_deref(),
            ctx.referer.as_deref(),
            ctx.cookies.as_deref(),
            ctx.custom_headers.as_ref(),
            allow_credentials,
        );

        if ctx.resumable && ctx.bounded {
            if let Ok(hv) = reqwest::header::HeaderValue::from_str(&format!(
                "bytes={req_start_cur}-{req_end}"
            )) {
                req_headers.insert(RANGE, hv);
            }
        }

        let builder = ctx.client.get(&ctx.url).headers(req_headers);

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
            } else if status == StatusCode::PARTIAL_CONTENT {
                // Validate Content-Range byte offset & total length to prevent silent offset corruption
                if let Some((cr_start, _cr_end, cr_total)) = parse_content_range(resp.headers()) {
                    if let (Some(expected_tot), Some(actual_tot)) = (ctx.expected_total, cr_total) {
                        if actual_tot != expected_tot {
                            return SegmentOutcome::FileChanged {
                                reason: format!(
                                    "Kích thước tệp trên máy chủ đã thay đổi ({expected_tot} != {actual_tot} bytes)"
                                ),
                            };
                        }
                    }
                    if cr_start != req_start_cur {
                        if cr_start == 0 {
                            return SegmentOutcome::ServerIgnoredRange;
                        }
                        return SegmentOutcome::Failed {
                            index: seg.index,
                            error: format!(
                                "Máy chủ trả về Content-Range không khớp (kỳ vọng byte {req_start_cur}, nhận {cr_start})"
                            ),
                        };
                    }
                }
            } else {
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
                let hint = if matches!(
                    status,
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
                ) {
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
            let hint = if matches!(
                status,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
            ) {
                " (Liên kết có thể đã hết hạn — hãy dùng Refresh URL)"
            } else {
                ""
            };
            return SegmentOutcome::Failed {
                index: seg.index,
                error: format!("Máy chủ trả về lỗi HTTP {status}{hint}"),
            };
        }

        // Validate ETag (and Last-Modified fallback) on EVERY segment request to detect server-side file mutation
        if let Some(ref expected_etag) = ctx.etag {
            if let Some(actual_etag) = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if normalize_etag(actual_etag) != normalize_etag(expected_etag) {
                    return SegmentOutcome::FileChanged {
                        reason: format!(
                            "Tệp trên máy chủ đã thay đổi khi tiếp tục tải (ETag cũ {expected_etag} != mới {actual_etag})"
                        ),
                    };
                }
            }
        } else if let Some(ref expected_lm) = ctx.last_modified {
            if let Some(actual_lm) = resp
                .headers()
                .get(LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if actual_lm != expected_lm.trim() {
                    return SegmentOutcome::FileChanged {
                        reason: format!(
                            "Tệp trên máy chủ đã thay đổi (Last-Modified cũ {expected_lm} != mới {actual_lm})"
                        ),
                    };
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

                    // Hierarchical Global + Queue + Per-Task token-bucket rate limiter
                    tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            seg.speed_bps.store(0, Ordering::Release);
                            return SegmentOutcome::Cancelled;
                        }
                        _ = SpeedLimiter::acquire_hierarchical_all(
                            &ctx.global_limiter,
                            ctx.queue_limiter.as_deref(),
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
                            Ok((0usize, true))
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
                                (to_write, ctx.bounded && new_cur > end)
                            })
                        }
                    };

                    match write_outcome {
                        Ok((_, true)) => {
                            drop(resp);
                            seg.set_state(SegmentState::Completed);
                            seg.speed_bps.store(0, Ordering::Release);
                            return SegmentOutcome::Completed(seg.index);
                        }
                        Ok((written, false)) => {
                            // Reset consecutive retry counter once forward progress is made
                            if written > 0 {
                                attempt = 0;
                            }
                        }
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

        // Transient stream drop -> retry from current_byte (or 0 if non-resumable) with exponential backoff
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
