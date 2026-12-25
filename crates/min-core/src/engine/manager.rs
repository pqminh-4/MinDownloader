use crate::engine::batch::{expand_batch_pattern, extract_zip_archive};
use crate::engine::checksum::{
    compute_file_checksum, compute_file_checksum_cancellable, expected_hex_length,
    parse_expected_checksum,
};
use crate::engine::limiter::SpeedLimiter;
use crate::engine::probe::{
    build_http_client_from_settings, build_multi_socket_http_client_from_settings,
    build_request_headers, determine_filename, is_same_origin, parse_content_range,
    probe_url_with_client, probe_url_with_headers, query_disk_free_bytes,
    resolve_category_and_save_dir, sanitize_filename_for_dir, send_with_safe_redirects,
};
use crate::engine::segment_io::{
    find_existing_part_path, part_file_path, part_file_path_for_task, resolve_unique_filename_with,
    PartFileWriter,
};
use crate::models::{
    AddDownloadRequest, AppSettings, BatchExpandRequest, BatchPreviewItem, ChecksumAlgorithm,
    ChecksumVerifyResult, ConnectionLogEntry, DownloadTaskSnapshot, DuplicateUrlPolicy,
    ProbeUrlRequest, ProbeUrlResult, SegmentSnapshot, SegmentState, SiteRule, TaskPostAction,
    TaskStatus, TelemetryFrame, UpdateTaskPropertiesRequest,
};
use crate::storage::Database;
use anyhow::{anyhow, bail, Context, Result};
use dashmap::DashMap;
use futures_util::StreamExt;
use parking_lot::{Mutex, RwLock};
use reqwest::header::{ETAG, LAST_MODIFIED, RANGE, RETRY_AFTER};
use reqwest::{Method, StatusCode};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use url::Url;

const MAX_CONNECTIONS_CAP: u16 = 32;
const MAX_TASK_LOGS: usize = 200;
const RECENT_TELEMETRY_LOGS: usize = 40;
const SUPERVISOR_TICK_MS: u64 = 200;
const PERSIST_INTERVAL_MS: u64 = 1500;
const SPEED_WINDOW_MS: u64 = 1500;
const WORKER_WRITE_BUFFER_BYTES: usize = 512 * 1024; // 512 KiB coalesced disk write per segment
const WORKER_WRITE_FLUSH_MS: u64 = 150; // Max flush delay on slow connections
const MAX_SPEED_SPLIT_FLOOR_BYTES: u64 = 32 * 1024 * 1024; // Cap speed-aware split floor at 32 MiB
const SINGLE_STREAM_SERIALIZATION_DETECT_MS: u64 = 3000; // Detect 1-conn/IP server serialization after 3s
const SINGLE_STREAM_MIN_PRIMARY_BYTES: u64 = 256 * 1024; // Primary segment must have flowed >= 256 KiB before collapse
const DISK_HEADROOM_BYTES: u64 = 100 * 1024 * 1024; // 100 MiB safety margin
const PROGRESS_RESET_ADVANCE_BYTES: u64 = 256 * 1024; // 256 KiB genuine progress required to reset retry count

/// Smooth sliding-window throughput estimator that eliminates 250ms tick jitter
/// and synthetic zero-dips when individual segments complete.
pub(crate) struct SlidingSpeedMeter {
    window: Duration,
    samples: VecDeque<(Instant, u64)>,
    smoothed_bps: f64,
}

impl SlidingSpeedMeter {
    pub(crate) fn new(window: Duration, initial_bytes: u64, now: Instant) -> Self {
        let mut samples = VecDeque::with_capacity(16);
        samples.push_back((now, initial_bytes));
        Self {
            window,
            samples,
            smoothed_bps: 0.0,
        }
    }

    pub(crate) fn record_and_compute(&mut self, now: Instant, total_bytes: u64) -> u64 {
        self.samples.push_back((now, total_bytes));
        // Retain the anchor just at/past `window` so elapsed span stays close to `self.window`
        while self.samples.len() > 2
            && now.duration_since(self.samples[1].0) >= self.window
        {
            self.samples.pop_front();
        }

        let Some(&(t0, b0)) = self.samples.front() else {
            return 0;
        };
        let dt = now.duration_since(t0).as_secs_f64();
        if dt < 0.05 {
            return self.smoothed_bps.round() as u64;
        }

        let raw_bps = total_bytes.saturating_sub(b0) as f64 / dt;
        if self.smoothed_bps <= 1.0 {
            self.smoothed_bps = raw_bps;
        } else {
            self.smoothed_bps = (raw_bps * 0.30) + (self.smoothed_bps * 0.70);
        }
        self.smoothed_bps.round() as u64
    }
}

/// Computes speed-aware dynamic split threshold so fast segments with < 2s of work
/// remaining are never disrupted by cold TLS handshakes, while slow/stalled segments
/// are still immediately split at `base_min_split`.
pub(crate) fn compute_effective_split_threshold(base_min_split: u64, seg_speed_bps: u64) -> u64 {
    let speed_floor = seg_speed_bps
        .saturating_mul(2)
        .min(MAX_SPEED_SPLIT_FLOOR_BYTES);
    base_min_split.max(speed_floor)
}

fn encode_basic_auth(username: &str, password: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let raw = format!("{username}:{password}");
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    format!("Basic {out}")
}

fn find_matching_site_rule<'a>(url_str: &str, rules: &'a [SiteRule]) -> Option<&'a SiteRule> {
    let parsed = Url::parse(url_str).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    rules.iter().find(|r| {
        let pat = r.domain_pattern.trim().to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        if let Some(suffix) = pat.strip_prefix("*.") {
            host == suffix || host.ends_with(&format!(".{suffix}"))
        } else {
            host == pat || host.ends_with(&format!(".{pat}"))
        }
    })
}

fn parse_retry_after_ms(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(secs.clamp(1, 60) * 1000);
    }
    None
}

fn backoff_with_jitter_ms(base_ms: u64, attempt: u32, seg_idx: u16) -> u64 {
    let exp = base_ms
        .clamp(100, 10_000)
        .saturating_mul(1u64 << attempt.saturating_sub(1).min(6))
        .min(30_000);
    // Deterministic lightweight jitter (±20%) avoiding thundering herd across 32 workers
    let seed = (now_ms() as u64).wrapping_mul(6364136223846793005).wrapping_add(seg_idx as u64);
    let jitter = (seed % ((exp / 5).max(1) * 2)).saturating_sub(exp / 5);
    exp.saturating_add(jitter).max(100)
}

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
    /// Reserved write cursor (includes at most 1 in-flight pipelined write).
    pub current_byte: Arc<AtomicU64>,
    /// Crash-safe byte offset guaranteed committed to the OS file handle.
    pub committed_byte: Arc<AtomicU64>,
    /// Monotonic network bytes received on this segment for smooth real-time speed metering.
    pub received_bytes: Arc<AtomicU64>,
    pub end_byte: Arc<AtomicU64>,
    pub speed_bps: Arc<AtomicU64>,
    state: AtomicU8,
    pub was_split: AtomicBool,
    /// Synchronizes chunk boundary clamping/writes with mid-flight dynamic segment splitting.
    /// Held only for microseconds over synchronous memory ops; never across `.await`.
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
            committed_byte: Arc::new(AtomicU64::new(current_byte)),
            received_bytes: Arc::new(AtomicU64::new(current_byte.saturating_sub(start_byte))),
            end_byte: Arc::new(AtomicU64::new(end_byte)),
            speed_bps: Arc::new(AtomicU64::new(0)),
            state: AtomicU8::new(state_to_u8(state)),
            was_split: AtomicBool::new(was_split),
            split_lock: Mutex::new(()),
        }
    }

    fn from_snapshot(snap: &SegmentSnapshot) -> Self {
        let seg = Self::new(
            snap.index,
            snap.start_byte,
            snap.current_byte,
            snap.end_byte,
            snap.state,
            snap.was_split,
        );
        seg.speed_bps.store(snap.speed_bps, Ordering::Release);
        seg
    }

    fn get_state(&self) -> SegmentState {
        u8_to_state(self.state.load(Ordering::Acquire))
    }

    fn set_state(&self, state: SegmentState) {
        self.state.store(state_to_u8(state), Ordering::Release);
    }

    fn to_snapshot(&self, bounded: bool) -> SegmentSnapshot {
        let cur = self.committed_byte.load(Ordering::Acquire);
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
    allow_insecure_tls: AtomicBool,
    /// Monotonic network bytes received across all segments for glitch-free task speed metering.
    bytes_received_total: Arc<AtomicU64>,
    /// Smoothed task-level throughput (1.5s sliding window) immune to segment-completion dips.
    task_speed_bps: AtomicU64,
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
        let initial_speed = if snapshot.status == TaskStatus::Downloading {
            snapshot.speed_bps
        } else {
            0
        };
        let (done_tx, done_rx) = watch::channel(snapshot.status);

        Self {
            meta: RwLock::new(snapshot),
            segments: RwLock::new(rt_segments),
            logs: Mutex::new(VecDeque::with_capacity(64)),
            task_limiter: limiter,
            allow_insecure_tls: AtomicBool::new(false),
            bytes_received_total: Arc::new(AtomicU64::new(0)),
            task_speed_bps: AtomicU64::new(initial_speed),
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
                let measured_task_speed = self.task_speed_bps.load(Ordering::Acquire);
                let effective_speed = if measured_task_speed > 0 {
                    measured_task_speed
                } else if total_speed > 0 {
                    total_speed
                } else if snap.is_media_stream {
                    snap.speed_bps
                } else {
                    0
                };
                snap.speed_bps = effective_speed;
                if snap.is_media_stream {
                    snap.active_connections = snap.active_connections.max(active_conns);
                } else {
                    snap.active_connections = active_conns;
                }
                snap.eta_seconds = match (snap.total_bytes, effective_speed) {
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
        if status != TaskStatus::Downloading {
            self.task_speed_bps.store(0, Ordering::Release);
        }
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
        self.task_speed_bps.store(0, Ordering::Release);
        let segs = self.segments.read();
        for seg in segs.iter() {
            seg.speed_bps.store(0, Ordering::Release);
            let cur = seg.committed_byte.load(Ordering::Acquire);
            seg.current_byte.store(cur, Ordering::Release);
            let done = bounded && cur > seg.end_byte.load(Ordering::Acquire);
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
    client: RwLock<reqwest::Client>,
    range_client: RwLock<reqwest::Client>,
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
        // Reset any stale `is_running = true` flags left from a previous crash so queues never unexpectedly auto-fire
        let _ = db.reset_all_queues_not_running();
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
        let client = build_http_client_from_settings(&settings, false)?;
        let range_client = build_multi_socket_http_client_from_settings(&settings, false)?;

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
            client: RwLock::new(client),
            range_client: RwLock::new(range_client),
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

    pub fn http_client(&self) -> reqwest::Client {
        self.client.read().clone()
    }

    pub fn range_http_client(&self) -> reqwest::Client {
        self.range_client.read().clone()
    }

    pub fn global_limiter(&self) -> Arc<SpeedLimiter> {
        Arc::clone(&self.global_limiter)
    }

    pub fn task_limiter(&self, task_id: &str) -> Option<Arc<SpeedLimiter>> {
        self.tasks
            .get(task_id)
            .map(|e| Arc::clone(&e.value().task_limiter))
    }

    pub fn queue_limiter(&self, queue_id: &str) -> Arc<SpeedLimiter> {
        self.get_or_create_queue_limiter(queue_id)
    }

    /// Sets an effective runtime global speed limit override (used by BandwidthSchedule).
    pub fn apply_runtime_global_speed_limit(&self, limit_bps: Option<u64>) {
        self.global_limiter.set_limit_bps(limit_bps.filter(|&v| v > 0));
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings.read().clone()
    }

    pub fn update_settings(&self, mut settings: AppSettings) -> Result<AppSettings> {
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
        settings.max_retries = settings.max_retries.clamp(1, 30);
        settings.retry_base_delay_ms = settings.retry_base_delay_ms.clamp(100, 10_000);
        settings.connect_timeout_secs = settings.connect_timeout_secs.clamp(5, 120);
        settings.read_timeout_secs = settings.read_timeout_secs.clamp(10, 300);

        // Rebuild HTTP clients BEFORE saving so invalid proxy/CA config fails fast without corrupting settings!
        let new_client = build_http_client_from_settings(&settings, false)?;
        let new_range_client = build_multi_socket_http_client_from_settings(&settings, false)?;

        self.db.save_settings(&settings)?;
        let effective_limit = if settings.speed_limiter_enabled {
            settings.global_speed_limit_bps.filter(|&v| v > 0)
        } else {
            None
        };
        self.global_limiter.set_limit_bps(effective_limit);
        *self.client.write() = new_client;
        *self.range_client.write() = new_range_client;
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
        // Atomic .entry() avoids overwriting a concurrent sync_queue_speed_limit() update
        Arc::clone(
            self.queue_limiters
                .entry(queue_id.to_string())
                .or_insert_with(|| Arc::new(SpeedLimiter::new(initial_limit)))
                .value(),
        )
    }

    /// Clears `queue_id` from all tasks belonging to a deleted queue and immediately unthrottles active workers.
    pub fn clear_queue_from_tasks(&self, queue_id: &str) {
        if let Some((_, removed_lim)) = self.queue_limiters.remove(queue_id) {
            removed_lim.set_limit_bps(None);
        }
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

    /// Assigns (or removes) a task from a queue atomically across memory and SQLite.
    pub fn assign_task_to_queue(
        &self,
        task_id: &str,
        queue_id: Option<String>,
    ) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let clean_qid = queue_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        self.db.detach_task_from_queues(task_id)?;
        if let Some(ref qid) = clean_qid {
            self.db.attach_task_to_queue(qid, task_id)?;
        }

        {
            let mut m = task.meta.write();
            m.queue_id = clean_qid.clone();
            if clean_qid.is_some() && m.status == TaskStatus::Paused {
                m.status = TaskStatus::Queued;
            } else if clean_qid.is_none() && m.status == TaskStatus::Queued {
                m.status = TaskStatus::Paused;
            }
        }
        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;
        Ok(snap)
    }

    /// Re-queues a `Paused` task belonging to `queue_id` IN-PLACE without detaching/re-appending,
    /// preserving the user's explicit `reorder_queue_tasks` priority ordering.
    pub fn requeue_paused_task_in_place(&self, task_id: &str, queue_id: &str) -> Result<bool> {
        let task = self.get_managed_task(task_id)?;
        let changed = {
            let mut m = task.meta.write();
            if m.queue_id.as_deref() == Some(queue_id) && m.status == TaskStatus::Paused {
                m.status = TaskStatus::Queued;
                true
            } else {
                false
            }
        };
        if changed {
            let snap = task.snapshot();
            self.db.upsert_task(&snap, None, None)?;
        }
        Ok(changed)
    }

    /// Explicitly marks a non-completed task as `Paused` (used when pausing `Queued` media tasks).
    pub fn mark_task_paused(&self, task_id: &str) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let is_done = task.meta.read().status == TaskStatus::Completed;
        if !is_done {
            task.set_status(TaskStatus::Paused, None);
        }
        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;
        Ok(snap)
    }

    /// Dynamically updates `max_connections` for a task (applied live on next supervisor tick!).
    pub fn set_task_max_connections(
        &self,
        task_id: &str,
        max_connections: u16,
    ) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(task_id)?;
        let clamped = max_connections.clamp(1, MAX_CONNECTIONS_CAP);
        {
            task.meta.write().max_connections = clamped;
        }
        let snap = task.snapshot();
        self.db.upsert_task(&snap, None, None)?;
        Ok(snap)
    }

    /// Updates editable properties of a non-active (Paused / Queued / Failed) task.
    pub fn update_task_properties(
        &self,
        req: UpdateTaskPropertiesRequest,
    ) -> Result<DownloadTaskSnapshot> {
        let task = self.get_managed_task(&req.task_id)?;
        {
            let st = task.meta.read().status;
            if matches!(
                st,
                TaskStatus::Downloading
                    | TaskStatus::Probing
                    | TaskStatus::MergingMedia
                    | TaskStatus::VerifyingChecksum
            ) {
                bail!("Hãy tạm dừng tác vụ trước khi chỉnh sửa thuộc tính.");
            }
        }

        if let Some(ref new_url) = req.url {
            let trimmed = new_url.trim();
            let parsed = Url::parse(trimmed).with_context(|| format!("Invalid URL: {trimmed}"))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                bail!("Chỉ hỗ trợ liên kết http:// hoặc https://.");
            }
        }

        let (validated_algo, validated_expected) = match req
            .expected_checksum
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => {
                let (inferred, hex) = parse_expected_checksum(raw)?;
                let algo = req.checksum_algo.or(inferred);
                if let Some(a) = algo {
                    let exp_len = expected_hex_length(a);
                    if hex.len() != exp_len {
                        bail!("Độ dài mã băm ({}) không khớp với {:?} ({} ký tự hex).", hex.len(), a, exp_len);
                    }
                }
                (algo, Some(hex))
            }
            None => (req.checksum_algo, None),
        };

        let (cross_origin_changed, old_part_path, new_part_path) = {
            let _fn_guard = self.filename_lock.lock();
            let mut m = task.meta.write();
            let old_url = m.url.clone();
            let old_sd = m.save_dir.clone();
            let old_fn = m.file_name.clone();
            let mut cross_origin = false;

            if let Some(ref u) = req.url {
                let clean = u.trim().to_string();
                if m.url != clean {
                    cross_origin = !is_same_origin(&old_url, &clean);
                    m.url = clean.clone();
                    m.final_url = Some(clean);
                    if cross_origin {
                        m.etag = None;
                        m.last_modified = None;
                        m.segments.clear();
                        task.segments.write().clear();
                    }
                }
            }
            if let Some(ref sd) = req.save_dir {
                let clean_sd = sd.trim();
                if !clean_sd.is_empty() && m.status != TaskStatus::Completed {
                    let _ = std::fs::create_dir_all(clean_sd);
                    m.save_dir = clean_sd.to_string();
                }
            }
            if let Some(ref fname) = req.file_name {
                let clean_fn = fname.trim();
                if !clean_fn.is_empty() && m.status != TaskStatus::Completed {
                    let target_sd = m.save_dir.clone();
                    let sanitized = sanitize_filename_for_dir(clean_fn, Path::new(&target_sd));
                    if sanitized != old_fn || target_sd != old_sd {
                        m.file_name = self.reserve_filename_locked(&target_sd, &sanitized);
                    }
                }
            }
            if let Some(cat) = req.category {
                m.category = cat;
            }
            if let Some(mc) = req.max_connections {
                m.max_connections = mc.clamp(1, MAX_CONNECTIONS_CAP);
            }
            if let Some(sl) = req.speed_limit_bps {
                let clean_sl = if sl == 0 { None } else { Some(sl) };
                m.speed_limit_bps = clean_sl;
                task.task_limiter.set_limit_bps(clean_sl);
            }
            if let Some(ref r) = req.referer {
                m.referer = Some(r.trim().to_string()).filter(|s| !s.is_empty());
            }
            if let Some(ref ua) = req.user_agent {
                m.user_agent = Some(ua.trim().to_string()).filter(|s| !s.is_empty());
            }
            if validated_algo.is_some() {
                m.checksum_algo = validated_algo;
            }
            if req.expected_checksum.is_some() {
                m.expected_checksum = validated_expected;
            }
            if let Some(pa) = req.post_action {
                m.post_action = Some(pa);
            }
            let moved = (old_sd != m.save_dir || old_fn != m.file_name) && m.status != TaskStatus::Completed;
            let old_p = if moved {
                find_existing_part_path(Path::new(&old_sd), &old_fn, &req.task_id)
            } else {
                None
            };
            let new_p = if moved {
                Some(part_file_path_for_task(Path::new(&m.save_dir), &m.file_name, &req.task_id))
            } else {
                None
            };
            (cross_origin, old_p, new_p)
        };

        if let (Some(src_part), Some(dst_part)) = (old_part_path, new_part_path) {
            if src_part.is_file() && src_part != dst_part {
                if let Err(rename_err) = std::fs::rename(&src_part, &dst_part) {
                    // Fallback for cross-drive moves (e.g. C:\ -> D:\ returning ERROR_NOT_SAME_DEVICE)
                    if std::fs::copy(&src_part, &dst_part).is_ok() {
                        let _ = std::fs::remove_file(&src_part);
                    } else {
                        tracing::warn!(
                            "Could not move .minpart {} -> {}: {}",
                            src_part.display(),
                            dst_part.display(),
                            rename_err
                        );
                    }
                }
            }
        }

        let snap = task.snapshot();
        if req.cookies.is_some() || req.custom_headers.is_some() || cross_origin_changed {
            let (existing_cookies, existing_headers) =
                self.db.load_task_credentials(&req.task_id).unwrap_or((None, None));
            let next_cookies = if let Some(c) = req.cookies.as_deref() {
                Some(c)
            } else if cross_origin_changed {
                None
            } else {
                existing_cookies.as_deref()
            };
            let scrubbed_headers = if cross_origin_changed {
                existing_headers.map(|h| {
                    h.into_iter()
                        .filter(|(k, _)| !crate::engine::probe::is_auth_sensitive_header(k))
                        .collect::<HashMap<_, _>>()
                })
            } else {
                existing_headers
            };
            let next_headers = req.custom_headers.as_ref().or(scrubbed_headers.as_ref());
            self.db
                .replace_task_credentials(&req.task_id, next_cookies, next_headers)?;
        }
        self.db.upsert_task(&snap, None, None)?;
        Ok(snap)
    }

    /// Removes all completed tasks from the list (keeps files on disk). Returns number removed.
    pub async fn clear_completed_tasks(&self) -> Result<usize> {
        let ids: Vec<String> = self
            .tasks
            .iter()
            .filter_map(|e| {
                if e.value().meta.read().status == TaskStatus::Completed {
                    Some(e.key().clone())
                } else {
                    None
                }
            })
            .collect();
        let count = ids.len();
        for id in ids {
            let _ = self.delete_download(&id, false).await;
        }
        Ok(count)
    }

    /// Scans default & category download folders and removes orphan `.minpart` files / `.min_hls_*` dirs
    /// that do not belong to any tracked task.
    pub fn cleanup_orphan_temp_files(&self) -> usize {
        let settings = self.get_settings();
        let mut dirs_to_scan: Vec<std::path::PathBuf> =
            vec![std::path::PathBuf::from(&settings.default_save_dir)];
        for rule in &settings.category_rules {
            if !rule.save_dir.trim().is_empty() {
                let p = std::path::PathBuf::from(&rule.save_dir);
                if !dirs_to_scan.contains(&p) {
                    dirs_to_scan.push(p);
                }
            }
        }
        for entry in self.tasks.iter() {
            let sd = entry.value().meta.read().save_dir.clone();
            if !sd.trim().is_empty() {
                let p = std::path::PathBuf::from(&sd);
                if !dirs_to_scan.contains(&p) {
                    dirs_to_scan.push(p);
                }
            }
        }

        let active_id_prefixes: Vec<String> = self
            .tasks
            .iter()
            .map(|e| {
                e.key()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .take(8)
                    .collect::<String>()
            })
            .collect();
        let active_ids: Vec<String> = self.tasks.iter().map(|e| e.key().clone()).collect();
        let active_legacy_names: Vec<String> = self
            .tasks
            .iter()
            .map(|e| format!("{}.minpart", e.value().meta.read().file_name))
            .collect();

        let mut removed = 0usize;
        for dir in dirs_to_scan {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.is_dir() && name.starts_with(".min_hls_") {
                    let suffix = name.trim_start_matches(".min_hls_");
                    if !active_ids.iter().any(|id| id.starts_with(suffix))
                        && std::fs::remove_dir_all(&path).is_ok()
                    {
                        removed += 1;
                    }
                } else if path.is_file() && name.ends_with(".minpart") {
                    let matched_active = active_id_prefixes
                        .iter()
                        .any(|p| !p.is_empty() && name.contains(&format!(".{p}.minpart")))
                        || active_legacy_names
                            .iter()
                            .any(|legacy| legacy.eq_ignore_ascii_case(&name));
                    if !matched_active && std::fs::remove_file(&path).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
        removed
    }

    pub async fn probe_url(&self, req: ProbeUrlRequest) -> Result<ProbeUrlResult> {
        let settings = self.get_settings();
        let client = self.http_client();
        probe_url_with_client(&client, &req, &settings).await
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
        let live_speed = if status == TaskStatus::Downloading {
            snapshot.speed_bps
        } else {
            0
        };
        existing
            .value()
            .task_speed_bps
            .store(live_speed, Ordering::Release);
        *existing.value().meta.write() = snapshot.clone();
        if !snapshot.segments.is_empty() {
            *existing.value().segments.write() = snapshot
                .segments
                .iter()
                .map(|s| Arc::new(RuntimeSegment::from_snapshot(s)))
                .collect();
        } else {
            existing.value().segments.write().clear();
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

        // Duplicate URL policy enforcement
        if let Some(existing) = self.tasks.iter().find(|e| e.value().meta.read().url == trimmed_url) {
            let existing_id = existing.key().clone();
            let existing_snap = existing.value().snapshot();
            drop(existing);
            let policy = req
                .duplicate_policy_override
                .unwrap_or(settings.duplicate_url_policy);
            match policy {
                DuplicateUrlPolicy::Skip => return Ok(existing_snap),
                DuplicateUrlPolicy::ResumeExisting => {
                    if !existing_snap.is_media_stream
                        && matches!(existing_snap.status, TaskStatus::Paused | TaskStatus::Failed | TaskStatus::Queued)
                    {
                        return self.resume_download(&existing_id).await;
                    }
                    return Ok(existing_snap);
                }
                DuplicateUrlPolicy::Overwrite => {
                    let _ = self.delete_download(&existing_id, true).await;
                }
                DuplicateUrlPolicy::Prompt => {
                    bail!(
                        "DUPLICATE_URL_PROMPT:{}:{}",
                        existing_id,
                        existing_snap.file_name
                    );
                }
                DuplicateUrlPolicy::AutoRename => {}
            }
        }

        // Apply matching SiteRule (User-Agent, Basic Auth, custom headers, max connections)
        let matched_rule = find_matching_site_rule(&trimmed_url, &settings.site_rules).cloned();
        let mut merged_headers = req.custom_headers.clone().unwrap_or_default();
        if let Some(ref rule) = matched_rule {
            if let Some(ref rh) = rule.custom_headers {
                for (k, v) in rh {
                    merged_headers.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            if let (Some(ref u), Some(ref p)) = (&rule.username, &rule.password) {
                if !u.trim().is_empty() && !merged_headers.keys().any(|k| k.eq_ignore_ascii_case("authorization")) {
                    merged_headers.insert("Authorization".to_string(), encode_basic_auth(u, p));
                }
            }
        }
        if let Some(u) = req.auth_username.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let p = req.auth_password.as_deref().unwrap_or("");
            merged_headers.insert("Authorization".to_string(), encode_basic_auth(u, p));
        }
        let effective_custom_headers = if merged_headers.is_empty() {
            None
        } else {
            Some(merged_headers)
        };
        let effective_user_agent = req
            .user_agent
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| matched_rule.as_ref().and_then(|r| r.user_agent.clone()))
            .or_else(|| settings.default_user_agent.clone());

        let task_id = uuid::Uuid::new_v4().to_string();
        let created_at_ms = now_ms();
        let max_connections = req
            .max_connections
            .or_else(|| matched_rule.as_ref().and_then(|r| r.max_connections))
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
                        let expected_len = expected_hex_length(explicit);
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
                            "Cannot infer checksum algorithm from {} hex characters; please choose CRC32, MD5, SHA-1, SHA-256, SHA-512, or BLAKE3",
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
                user_agent: effective_user_agent.clone(),
                cookies: req.cookies.clone(),
            };
            let client = if req.allow_insecure_tls.unwrap_or(false) && !settings.allow_insecure_tls {
                build_http_client_from_settings(&settings, true)?
            } else {
                self.http_client()
            };
            let probe = probe_url_with_headers(
                &client,
                &probe_req,
                effective_custom_headers.as_ref(),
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

            // Pre-flight disk space check (require total_bytes + 100 MiB safety margin)
            if let (Some(total), Some(free)) = (probe.total_bytes, query_disk_free_bytes(Path::new(&save_dir))) {
                let required = total.saturating_add(DISK_HEADROOM_BYTES);
                if total > 0 && free < required {
                    bail!(
                        "Không đủ dung lượng ổ đĩa tại {}: cần {:.1} MB (+100 MB dự phòng), hiện chỉ còn {:.1} MB.",
                        save_dir,
                        total as f64 / (1024.0 * 1024.0),
                        free as f64 / (1024.0 * 1024.0)
                    );
                }
            }

            let effective_max_conns = if !probe.resumable || probe.total_bytes.is_none() {
                1
            } else {
                max_connections
            };
            let initial_segments = build_initial_segments(
                probe.total_bytes,
                probe.resumable,
                effective_max_conns,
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
                    max_connections: effective_max_conns,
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
                    user_agent: effective_user_agent.clone(),
                    error_message: None,
                    created_at_ms,
                    completed_at_ms: None,
                    post_action: req.post_action,
                    av_scan_status: None,
                    extracted_dir: None,
                };

                self.db.upsert_task(
                    &snapshot,
                    req.cookies.as_deref(),
                    effective_custom_headers.as_ref(),
                )?;
                if let Some(ref qid) = req.queue_id {
                    self.db.attach_task_to_queue(qid, &task_id)?;
                }

                let m = Arc::new(ManagedTask::from_snapshot(snapshot));
                m.allow_insecure_tls
                    .store(req.allow_insecure_tls.unwrap_or(false), Ordering::Release);
                m.append_log(
                    0,
                    "info",
                    format!(
                        "Bắt đầu tải xuống ({} kết nối tối đa, resumable={})",
                        effective_max_conns, probe.resumable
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
                    user_agent: effective_user_agent,
                    error_message: None,
                    created_at_ms,
                    completed_at_ms: None,
                    post_action: req.post_action,
                    av_scan_status: None,
                    extracted_dir: None,
                };

                self.db.upsert_task(
                    &snap,
                    req.cookies.as_deref(),
                    effective_custom_headers.as_ref(),
                )?;
                if let Some(ref qid) = req.queue_id {
                    self.db.attach_task_to_queue(qid, &task_id)?;
                }

                let managed = Arc::new(ManagedTask::from_snapshot(snap.clone()));
                managed
                    .allow_insecure_tls
                    .store(req.allow_insecure_tls.unwrap_or(false), Ordering::Release);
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
        let mut first_err: Option<anyhow::Error> = None;
        let mut stream =
            futures_util::stream::iter(reqs.into_iter().map(|r| self.add_download(r))).buffered(8);
        while let Some(item) = stream.next().await {
            match item {
                Ok(snap) => results.push(snap),
                Err(err) => {
                    tracing::warn!("Batch item failed: {err:#}");
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                }
            }
        }
        if results.is_empty() {
            if let Some(err) = first_err {
                return Err(err);
            }
        }
        Ok(results)
    }

    /// Retries all failed non-media downloads. Returns count of tasks resumed.
    pub async fn retry_failed_downloads(&self) -> Result<usize> {
        let ids: Vec<String> = self
            .tasks
            .iter()
            .filter_map(|e| {
                let m = e.value().meta.read();
                if !m.is_media_stream && m.status == TaskStatus::Failed {
                    Some(e.key().clone())
                } else {
                    None
                }
            })
            .collect();
        let mut count = 0usize;
        for id in ids {
            if self.resume_download(&id).await.is_ok() {
                count += 1;
            }
        }
        Ok(count)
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
            let (save_dir, file_name, resumable, total_bytes, max_conn, checksum_failed) = {
                let m = task.meta.read();
                (
                    m.save_dir.clone(),
                    m.file_name.clone(),
                    m.resumable,
                    m.total_bytes,
                    m.max_connections,
                    m.checksum_verified == Some(false),
                )
            };
            let existing_part = find_existing_part_path(Path::new(&save_dir), &file_name, task_id);
            let (has_progress, max_written_byte) = {
                let segs = task.segments.read();
                let mut prog = false;
                let mut max_b = 0u64;
                for s in segs.iter() {
                    let cur = s.current_byte.load(Ordering::Acquire);
                    if cur > s.start_byte {
                        prog = true;
                        max_b = max_b.max(cur);
                    }
                }
                (prog, max_b)
            };
            let part_truncated = existing_part
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| has_progress && m.len() < max_written_byte)
                .unwrap_or(false);

            // CRITICAL FIX (H-01 & H-06): Reset all segments to byte 0 and overwrite `.minpart`
            // if previous checksum verification FAILED, or `.minpart` is missing or truncated on disk!
            if checksum_failed
                || !resumable
                || total_bytes.is_none()
                || (has_progress && existing_part.is_none())
                || part_truncated
            {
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
                {
                    let mut m = task.meta.write();
                    m.computed_checksum = None;
                    m.checksum_verified = None;
                }
                resume_existing_part = false;
                if checksum_failed {
                    task.append_log(
                        0,
                        "warn",
                        "Tệp tạm trước đó sai lệch mã băm (checksum mismatch) — đặt lại toàn bộ phân đoạn để tải lại từ đầu",
                    );
                } else if part_truncated {
                    task.append_log(
                        0,
                        "warn",
                        "Phát hiện tệp tạm .minpart bị cắt ngắn trên ổ đĩa — đặt lại để tải lại toàn vẹn",
                    );
                } else if has_progress && existing_part.is_none() {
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
        let (prev_status, old_url, is_media) = {
            let _life = task.lifecycle_lock.lock().await;
            let m = task.meta.read();
            if m.status == TaskStatus::Completed {
                return Ok(task.snapshot());
            }
            (m.status, m.url.clone(), m.is_media_stream)
        };

        if matches!(
            prev_status,
            TaskStatus::Downloading | TaskStatus::Probing | TaskStatus::VerifyingChecksum
        ) {
            let _ = self.pause_download(task_id).await?;
        }

        // Prepare credentials & run network re-probe OUTSIDE `lifecycle_lock` so pause/delete
        // are never stalled for 20s+ during network probes!
        let cross_origin = !is_same_origin(&old_url, &trimmed);
        let (old_cookies, old_headers) = self
            .db
            .load_task_credentials(task_id)
            .unwrap_or((None, None));

        let effective_cookies = if let Some(ref c) = cookies {
            let ct = c.trim();
            if ct.is_empty() { None } else { Some(ct.to_string()) }
        } else if cross_origin {
            None
        } else {
            old_cookies
        };

        let mut effective_headers = if cross_origin {
            old_headers.map(|h| {
                h.into_iter()
                    .filter(|(k, _)| !crate::engine::probe::is_auth_sensitive_header(k))
                    .collect::<HashMap<_, _>>()
            })
        } else {
            old_headers
        };
        if is_media {
            // Clear stale persisted Native HLS spec so MediaEngine re-probes the refreshed URL
            if let Some(ref mut h) = effective_headers {
                h.remove(crate::media::hls_downloader::HLS_SPEC_HEADER_KEY);
            }
        }

        let mut reprobe_meta: Option<ProbeUrlResult> = None;
        if !is_media {
            let settings = self.get_settings();
            let ua = task.meta.read().user_agent.clone();
            let eff_ref = referer.clone().or_else(|| task.meta.read().referer.clone());
            let probe_req = ProbeUrlRequest {
                url: trimmed.clone(),
                referer: eff_ref,
                user_agent: ua,
                cookies: effective_cookies.clone(),
            };
            let client = if task.allow_insecure_tls.load(Ordering::Acquire) && !settings.allow_insecure_tls {
                build_http_client_from_settings(&settings, true).unwrap_or_else(|_| self.http_client())
            } else {
                self.http_client()
            };
            if let Ok(p) = probe_url_with_headers(
                &client,
                &probe_req,
                effective_headers.as_ref(),
                &settings,
            )
            .await
            {
                reprobe_meta = Some(p);
            }
        }

        {
            let _life = task.lifecycle_lock.lock().await;
            self.db.replace_task_credentials(
                task_id,
                effective_cookies.as_deref(),
                effective_headers.as_ref(),
            )?;

            {
                let mut m = task.meta.write();
                m.url = trimmed.clone();
                m.final_url = Some(
                    reprobe_meta
                        .as_ref()
                        .map(|p| p.final_url.clone())
                        .unwrap_or(trimmed),
                );
                if let Some(ref p) = reprobe_meta {
                    // If server file size changed on new mirror, clear segments so resume restarts cleanly
                    if m.total_bytes.is_some() && p.total_bytes.is_some() && m.total_bytes != p.total_bytes {
                        m.segments.clear();
                        task.segments.write().clear();
                    }
                    m.total_bytes = p.total_bytes.or(m.total_bytes);
                    m.resumable = p.resumable;
                    m.etag = p.etag.clone();
                    m.last_modified = p.last_modified.clone();
                } else if cross_origin {
                    m.etag = None;
                    m.last_modified = None;
                }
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
            task.append_log(
                0,
                "info",
                if cross_origin {
                    "Đã làm mới liên kết tải xuống sang nguồn mới (đã xóa thông tin xác thực cũ)"
                } else {
                    "Đã làm mới liên kết tải xuống (Refresh URL)"
                },
            );

            let snap = task.snapshot();
            self.db.upsert_task(&snap, None, None)?;
        }

        if is_media {
            // Caller (runtime / commands) resumes media tasks via MediaEngine
            return Ok(task.snapshot());
        }

        // Always resume HTTP tasks after refreshing URL ("Cập nhật URL & Tiếp tục")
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
                    let exp_len = expected_hex_length(algo);
                    if clean_hex.len() != exp_len {
                        bail!(
                            "Expected checksum length {} does not match {:?} (expected {} hex chars)",
                            clean_hex.len(),
                            algo,
                            exp_len
                        );
                    }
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
    fallback_client: reqwest::Client,
    use_h2_fallback: Arc<AtomicBool>,
    secondary_rate_limits: Arc<AtomicU32>,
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
    max_retries: u32,
    retry_base_delay_ms: u64,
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
        let client = if task.allow_insecure_tls.load(Ordering::Acquire) {
            build_http_client_from_settings(&settings, true)
                .unwrap_or_else(|_| manager.http_client())
        } else {
            manager.http_client()
        };
        let probe_res = tokio::select! {
            biased;
            _ = task_cancel_token.cancelled() => {
                return;
            }
            res = probe_url_with_headers(
                &client,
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

        // Pre-flight disk space check on deferred/queued task initial probe
        let save_dir_check = task.meta.read().save_dir.clone();
        if let (Some(total), Some(free)) = (probe.total_bytes, query_disk_free_bytes(Path::new(&save_dir_check))) {
            let required = total.saturating_add(DISK_HEADROOM_BYTES);
            if total > 0 && free < required {
                let msg = format!(
                    "Không đủ dung lượng ổ đĩa tại {}: cần {:.1} MB (+100 MB dự phòng), hiện còn {:.1} MB",
                    save_dir_check,
                    total as f64 / (1024.0 * 1024.0),
                    free as f64 / (1024.0 * 1024.0)
                );
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                return;
            }
        }

        let effective_max_conn = if !probe.resumable || probe.total_bytes.is_none() {
            1
        } else {
            max_conn
        };
        let seg_snaps = build_initial_segments(
            probe.total_bytes,
            probe.resumable,
            effective_max_conn,
            settings.min_split_size_bytes,
        );
        {
            let _fn_guard = manager.filename_lock.lock();
            let mut m = task.meta.write();
            // Upgrade generic fallback filename from Content-Disposition discovered during initial probe
            if (m.file_name.starts_with("download.") || m.file_name.starts_with("download ("))
                && !probe.suggested_file_name.is_empty()
                && probe.suggested_file_name != "download.bin"
            {
                let sd = m.save_dir.clone();
                drop(m);
                let better = manager.reserve_filename_locked(&sd, &probe.suggested_file_name);
                m = task.meta.write();
                m.file_name = better;
            }
            m.final_url = Some(probe.final_url);
            m.total_bytes = probe.total_bytes;
            m.resumable = probe.resumable;
            m.max_connections = effective_max_conn;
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

    // Multi-pass loop: pass 0 runs probed mode; subsequent pass handles transparent 200 OK fallback
    // or seamless single-stream auto-collapse (preserving already-written bytes in `.minpart`!).
    for pass in 0..3u8 {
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

        // Offload blocking NTFS/FAT32/SMB `.minpart` creation & preallocation to blocking pool (fixes H-03)
        let sd_open = save_dir.clone();
        let fn_open = file_name.clone();
        let tid_open = task_id.clone();
        let resume_open = resume_existing_part;
        let open_res = tokio::task::spawn_blocking(move || {
            PartFileWriter::open_for_task(
                Path::new(&sd_open),
                &fn_open,
                &tid_open,
                total_bytes,
                resume_open,
            )
        })
        .await;

        let writer = match open_res {
            Ok(Ok(w)) => Arc::new(w),
            Ok(Err(err)) => {
                let msg = format!("Không thể mở tệp tạm .minpart: {err:#}");
                task.append_log(0, "error", &msg);
                task.set_status(TaskStatus::Failed, Some(msg));
                if manager.has_task(&task_id) {
                    let _ = manager.db.upsert_task(&task.snapshot(), None, None);
                }
                return;
            }
            Err(join_err) => {
                let msg = format!("PartFileWriter open task panicked: {join_err}");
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

        let settings_now = manager.get_settings();
        let task_insecure = task.allow_insecure_tls.load(Ordering::Acquire);
        let general_client = if task_insecure && !settings_now.allow_insecure_tls {
            build_http_client_from_settings(&settings_now, true)
                .unwrap_or_else(|_| manager.http_client())
        } else {
            manager.http_client()
        };
        let worker_client = if resumable && total_bytes.is_some() && max_connections > 1 {
            if task_insecure && !settings_now.allow_insecure_tls {
                build_multi_socket_http_client_from_settings(&settings_now, true)
                    .unwrap_or_else(|_| manager.range_http_client())
            } else {
                manager.range_http_client()
            }
        } else {
            general_client.clone()
        };
        let req_ctx = WorkerRequestContext {
            client: worker_client,
            fallback_client: general_client,
            use_h2_fallback: Arc::new(AtomicBool::new(false)),
            secondary_rate_limits: Arc::new(AtomicU32::new(0)),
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
            max_retries: settings_now.max_retries.clamp(1, 30),
            retry_base_delay_ms: settings_now.retry_base_delay_ms.clamp(100, 10_000),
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

        let speed_window = Duration::from_millis(SPEED_WINDOW_MS);
        let init_now = Instant::now();
        let mut task_speed_meter = SlidingSpeedMeter::new(
            speed_window,
            task.bytes_received_total.load(Ordering::Acquire),
            init_now,
        );
        let mut seg_speed_meters: HashMap<u16, SlidingSpeedMeter> = {
            let segs = task.segments.read();
            segs.iter()
                .map(|s| {
                    (
                        s.index,
                        SlidingSpeedMeter::new(
                            speed_window,
                            s.received_bytes.load(Ordering::Acquire),
                            init_now,
                        ),
                    )
                })
                .collect()
        };
        let mut last_persist_instant = init_now;
        let mut persist_handle: Option<JoinHandle<()>> = None;
        let mut ticker = tokio::time::interval(Duration::from_millis(SUPERVISOR_TICK_MS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let mut fatal_error: Option<String> = None;
        let mut fallback_single_stream = false;
        let mut collapse_to_single_stream = false;
        let mut first_rx_instant: Option<Instant> = None;

        while !join_set.is_empty() {
            tokio::select! {
                biased;

                _ = task_cancel_token.cancelled() => {
                    workers_cancel.cancel();
                    while join_set.join_next().await.is_some() {}
                    if let Some(h) = persist_handle.take() {
                        let _ = h.await;
                    }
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
                            let live_max = task.meta.read().max_connections.clamp(1, MAX_CONNECTIONS_CAP);
                            schedule_idle_or_split_workers(
                                &manager,
                                &task,
                                &req_ctx,
                                &workers_cancel,
                                live_max,
                                &mut join_set,
                            );
                        }
                        Ok(SegmentOutcome::Cancelled) => {}
                        Ok(SegmentOutcome::ServerIgnoredRange) => {
                            workers_cancel.cancel();
                            while join_set.join_next().await.is_some() {}
                            fallback_single_stream = resumable && pass < 2;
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

                    // 1. Task-level 1.5s sliding-window throughput (immune to segment completion dips)
                    let task_rx_total = task.bytes_received_total.load(Ordering::Acquire);
                    if task_rx_total > 0 && first_rx_instant.is_none() {
                        first_rx_instant = Some(now);
                    }
                    let smooth_task_bps = task_speed_meter.record_and_compute(now, task_rx_total);
                    task.task_speed_bps.store(smooth_task_bps, Ordering::Release);

                    // 2. Per-segment 1.5s sliding-window throughput + single-connection server detection
                    let mut seg0_rx: u64 = 0;
                    let mut secondary_with_rx: usize = 0;
                    let mut secondary_stalled: usize = 0;
                    {
                        let segs = task.segments.read();
                        for seg in segs.iter() {
                            let rx = seg.received_bytes.load(Ordering::Acquire);
                            if seg.index == 0 {
                                seg0_rx = rx;
                            } else if rx > 0 {
                                secondary_with_rx += 1;
                            } else if matches!(
                                seg.get_state(),
                                SegmentState::Connecting | SegmentState::Retrying | SegmentState::Downloading
                            ) {
                                secondary_stalled += 1;
                            }
                            if matches!(seg.get_state(), SegmentState::Downloading | SegmentState::Connecting) {
                                let meter = seg_speed_meters
                                    .entry(seg.index)
                                    .or_insert_with(|| SlidingSpeedMeter::new(speed_window, rx, now));
                                let smoothed = meter.record_and_compute(now, rx);
                                seg.speed_bps.store(smoothed, Ordering::Release);
                            } else {
                                seg.speed_bps.store(0, Ordering::Release);
                            }
                        }
                    }

                    // Auto-detect single-connection/IP servers (explicit 429/503 on secondary sockets OR
                    // silent serialization where only segment #0 streams while all secondary workers stay at 0B)
                    if pass == 0 && max_connections > 1 && req_ctx.resumable && req_ctx.bounded {
                        let rl_hits = req_ctx.secondary_rate_limits.load(Ordering::Relaxed);
                        let explicit_cap = rl_hits >= 2 && seg0_rx >= 65_536 && secondary_with_rx == 0;
                        let silent_serial = first_rx_instant.is_some_and(|t0| {
                            now.duration_since(t0) >= Duration::from_millis(SINGLE_STREAM_SERIALIZATION_DETECT_MS)
                        }) && join_set.len() >= 2
                            && seg0_rx >= SINGLE_STREAM_MIN_PRIMARY_BYTES
                            && secondary_with_rx == 0
                            && secondary_stalled >= 1;

                        if explicit_cap || silent_serial {
                            workers_cancel.cancel();
                            while join_set.join_next().await.is_some() {}
                            collapse_to_single_stream = true;
                            break;
                        }
                    }

                    let live_max_conns = task.meta.read().max_connections.clamp(1, MAX_CONNECTIONS_CAP);
                    if (join_set.len() as u16) < live_max_conns {
                        schedule_idle_or_split_workers(
                            &manager,
                            &task,
                            &req_ctx,
                            &workers_cancel,
                            live_max_conns,
                            &mut join_set,
                        );
                    }

                    // 3. Non-blocking SQLite WAL persistence offloaded to blocking pool every 1500ms
                    if now.duration_since(last_persist_instant) >= Duration::from_millis(PERSIST_INTERVAL_MS) {
                        let prev_done = persist_handle.as_ref().is_none_or(|h| h.is_finished());
                        if prev_done && manager.has_task(&task_id) {
                            last_persist_instant = now;
                            let snap = task.snapshot();
                            let db = manager.db.clone();
                            persist_handle = Some(tokio::task::spawn_blocking(move || {
                                let _ = db.upsert_task(&snap, None, None);
                            }));
                        }
                    }
                }
            }
        }

        if let Some(h) = persist_handle.take() {
            let _ = h.await;
        }
        task.task_speed_bps.store(0, Ordering::Release);

        if task_cancel_token.is_cancelled() || !manager.has_task(&task_id) {
            let _ = writer.flush_and_close();
            return;
        }

        if collapse_to_single_stream {
            let _ = writer.flush_and_close();
            let (seg0_committed, secondary_committed) = {
                let segs = task.segments.read();
                let mut s0 = 0u64;
                let mut other = 0u64;
                for s in segs.iter() {
                    let done = s.committed_byte.load(Ordering::Acquire).saturating_sub(s.start_byte);
                    if s.index == 0 {
                        s0 = s.committed_byte.load(Ordering::Acquire);
                    } else {
                        other = other.saturating_add(done);
                    }
                }
                (s0, other)
            };

            if secondary_committed == 0 {
                if let Some(total) = total_bytes {
                    let unified = SegmentSnapshot {
                        index: 0,
                        start_byte: 0,
                        current_byte: seg0_committed.min(total),
                        end_byte: total.saturating_sub(1),
                        speed_bps: 0,
                        state: SegmentState::Idle,
                        was_split: false,
                    };
                    {
                        let mut m = task.meta.write();
                        m.max_connections = 1;
                        m.segments = vec![unified.clone()];
                    }
                    *task.segments.write() = vec![Arc::new(RuntimeSegment::from_snapshot(&unified))];
                    task.append_log(
                        0,
                        "info",
                        format!(
                            "Tự phát hiện máy chủ chỉ cho phép 1 kết nối đồng thời — gộp về đơn luồng (không tách phân đoạn), tiếp tục từ byte {}",
                            seg0_committed
                        ),
                    );
                }
            } else {
                {
                    let mut m = task.meta.write();
                    m.max_connections = 1;
                }
                task.reset_incomplete_segments_to_idle(total_bytes.is_some());
                task.append_log(
                    0,
                    "info",
                    "Tự phát hiện máy chủ giới hạn 1 kết nối đồng thời — hạ về 1 luồng tuần tự để tránh lỗi kết nối.",
                );
            }
            resume_existing_part = true;
            continue;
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
                m.max_connections = 1;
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

/// Inspects active segments using speed-aware work-stealing to find the slowest straggler
/// whose remaining span warrants a new TCP/TLS connection (>= max(min_split_threshold, 2s of work)).
/// Uses strict two-phase locking (never holds `segments.write()` while locking `victim.split_lock` — fixes H-03)
/// to atomically shrink `victim.end_byte` to `mid` and append the stolen segment `[mid + 1 .. old_end]`.
fn try_dynamic_split(
    task: &Arc<ManagedTask>,
    min_split_threshold: u64,
) -> Option<Arc<RuntimeSegment>> {
    // Phase 1: Pick straggler victim with longest estimated remaining time under brief read lock
    let victim = {
        let segs = task.segments.read();
        if segs.len() >= 128 {
            return None;
        }
        segs.iter()
            .filter(|s| {
                if !matches!(
                    s.get_state(),
                    SegmentState::Downloading | SegmentState::Connecting
                ) {
                    return false;
                }
                let cur = s.current_byte.load(Ordering::Acquire);
                let end = s.end_byte.load(Ordering::Acquire);
                let rem = end.saturating_sub(cur);
                let spd = s.speed_bps.load(Ordering::Relaxed);
                rem >= compute_effective_split_threshold(min_split_threshold, spd)
            })
            .max_by_key(|s| {
                let cur = s.current_byte.load(Ordering::Acquire);
                let end = s.end_byte.load(Ordering::Acquire);
                let rem = end.saturating_sub(cur);
                // Floor at 256 KiB/s so genuinely stalled / slow stragglers rank highest
                let eff_speed = s.speed_bps.load(Ordering::Relaxed).max(256 * 1024);
                rem.saturating_mul(1000) / eff_speed
            })?
            .clone()
    };

    // Phase 2: Shrink victim end_byte atomically under victim.split_lock (no segments lock held)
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
        let victim_speed = victim.speed_bps.load(Ordering::Relaxed);
        let eff_threshold = compute_effective_split_threshold(min_split_threshold, victim_speed);
        if remaining < eff_threshold {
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

    // Phase 3: Append new segment under brief segments write lock
    let (mid, old_end) = split_bounds?;
    let new_start = mid + 1;
    let (next_index, new_seg) = {
        let mut segs = task.segments.write();
        let idx = segs.len() as u16;
        let seg = Arc::new(RuntimeSegment::new(
            idx,
            new_start,
            new_start,
            old_end,
            SegmentState::Connecting,
            false,
        ));
        segs.push(Arc::clone(&seg));
        (idx, seg)
    };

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
    // Snapshot other active task filenames in the same directory so commit_rename avoids colliding with them (fixes H-06)
    let reserved_peers: Vec<String> = {
        let _fn_guard = manager.filename_lock.lock();
        let my_dir = normalize_dir_key(&task.meta.read().save_dir);
        manager
            .tasks
            .iter()
            .filter(|e| e.key() != &task_id)
            .filter_map(|e| {
                let m = e.value().meta.read();
                if normalize_dir_key(&m.save_dir) == my_dir {
                    Some(m.file_name.clone())
                } else {
                    None
                }
            })
            .collect()
    };

    let writer_rename = Arc::clone(writer);
    let rename_res = tokio::task::spawn_blocking(move || {
        writer_rename.commit_rename_with(|cand| {
            reserved_peers.iter().any(|p| {
                #[cfg(windows)]
                {
                    p.eq_ignore_ascii_case(cand)
                }
                #[cfg(not(windows))]
                {
                    p == cand
                }
            })
        })
    })
    .await;

    let (resolved_name, final_path) = match rename_res {
        Ok(Ok((name, path))) => (name, path),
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
        m.file_name = resolved_name.clone();
    }

    // Scrub sensitive session cookies & auth headers upon completion
    let _ = manager.db.clear_sensitive_credentials(&task_id);

    // Step 4: Optional post-download Windows Defender scan & Zip-Slip-safe Auto-Extract
    let settings = manager.get_settings();
    let task_post = task.meta.read().post_action.unwrap_or(TaskPostAction::None);
    let do_scan = settings.antivirus_scan_enabled
        || matches!(
            task_post,
            TaskPostAction::DefenderScan | TaskPostAction::AutoExtractAndScan
        );
    let do_extract = settings.auto_extract_archives
        || matches!(
            task_post,
            TaskPostAction::AutoExtract | TaskPostAction::AutoExtractAndScan
        );

    let mut av_clean = true;
    if do_scan {
        let scan_path = final_path.clone();
        match tokio::task::spawn_blocking(move || crate::win_native::scan_file_with_defender(&scan_path))
            .await
        {
            Ok(Ok((clean, msg))) => {
                av_clean = clean;
                task.meta.write().av_scan_status = Some(msg.clone());
                task.append_log(0, if clean { "info" } else { "error" }, msg);
            }
            Ok(Err(err)) => {
                let msg = format!("Bỏ qua quét Defender: {err:#}");
                task.meta.write().av_scan_status = Some(msg.clone());
                task.append_log(0, "warn", msg);
            }
            Err(_) => {}
        }
    }

    if do_extract && av_clean {
        let is_zip = final_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zip"))
            .unwrap_or(false);
        if is_zip {
            let ext_path = final_path.clone();
            match tokio::task::spawn_blocking(move || extract_zip_archive(&ext_path)).await {
                Ok(Ok(extracted_dir)) => {
                    let dir_str = extracted_dir.to_string_lossy().to_string();
                    task.meta.write().extracted_dir = Some(dir_str.clone());
                    task.append_log(0, "info", format!("Đã tự động giải nén vào: {dir_str}"));
                }
                Ok(Err(err)) => {
                    task.append_log(0, "warn", format!("Tự động giải nén thất bại: {err:#}"));
                }
                Err(_) => {}
            }
        }
    }

    task.set_status(TaskStatus::Completed, None);
    task.append_log(0, "info", "Hoàn tất tải xuống thành công (0ms zero-merge)");
    if manager.has_task(&task_id) {
        let _ = manager.db.upsert_task(&task.snapshot(), None, None);
    }

    if settings.notifications_enabled {
        crate::win_native::show_windows_toast(
            "Min Downloader — Tải hoàn tất",
            &resolved_name,
        );
    }
    if settings.completion_sound_enabled {
        crate::win_native::play_completion_sound();
    }
}

fn normalize_etag(raw: &str) -> &str {
    raw.trim().trim_start_matches("W/").trim_start_matches("w/")
}

struct InFlightWrite {
    offset: u64,
    new_cur: u64,
    reached_end: bool,
    handle: JoinHandle<Result<()>>,
}

/// Awaits an in-flight pipelined disk write and advances `committed_byte` on success,
/// or rolls back `current_byte` on I/O failure.
async fn await_in_flight_write(
    pending: &mut Option<InFlightWrite>,
    seg: &RuntimeSegment,
    ctx_resumable: bool,
    high_water_byte: &mut u64,
    attempt: &mut u32,
) -> std::result::Result<bool, SegmentOutcome> {
    let Some(in_flight) = pending.take() else {
        return Ok(false);
    };
    match in_flight.handle.await {
        Ok(Ok(())) => {
            seg.committed_byte.store(in_flight.new_cur, Ordering::Release);
            // CRITICAL FIX (C-03): Only reset retry attempt counter when resumable AND
            // genuinely advancing >= 256 KiB beyond the previous high-water mark!
            if ctx_resumable
                && in_flight.new_cur >= high_water_byte.saturating_add(PROGRESS_RESET_ADVANCE_BYTES)
            {
                *high_water_byte = in_flight.new_cur;
                *attempt = 0;
            }
            Ok(in_flight.reached_end)
        }
        Ok(Err(io_err)) => {
            // Roll back uncommitted cursor on disk write failure
            let _guard = seg.split_lock.lock();
            seg.current_byte.store(in_flight.offset, Ordering::Release);
            seg.set_state(SegmentState::Failed);
            seg.speed_bps.store(0, Ordering::Release);
            Err(SegmentOutcome::Failed {
                index: seg.index,
                error: format!("Lỗi ghi ổ đĩa: {io_err:#}"),
            })
        }
        Err(join_err) => {
            let _guard = seg.split_lock.lock();
            seg.current_byte.store(in_flight.offset, Ordering::Release);
            seg.set_state(SegmentState::Failed);
            seg.speed_bps.store(0, Ordering::Release);
            Err(SegmentOutcome::Failed {
                index: seg.index,
                error: format!("Disk I/O worker panicked: {join_err}"),
            })
        }
    }
}

/// Coalesced double-buffered pipelined disk flush.
/// When `wait_completion == false`, spawns the 512 KiB write on the blocking pool and immediately
/// returns so the network socket keeps draining in parallel with SSD I/O.
/// When `wait_completion == true` (cancel, EOF, error, or segment end), waits until all buffered
/// bytes are durably handed to the OS file handle before returning.
async fn flush_buffer_pipelined(
    buf: &mut Vec<u8>,
    pending: &mut Option<InFlightWrite>,
    seg: &RuntimeSegment,
    ctx: &WorkerRequestContext,
    high_water_byte: &mut u64,
    attempt: &mut u32,
    wait_completion: bool,
) -> std::result::Result<bool, SegmentOutcome> {
    if await_in_flight_write(pending, seg, ctx.resumable, high_water_byte, attempt).await? {
        buf.clear();
        return Ok(true);
    }

    if buf.is_empty() {
        return Ok(false);
    }

    // Reserve exact clamped byte range under split_lock WITHOUT performing disk I/O inside the lock!
    // Dynamic split can never touch `[cur .. cur + to_write)` once `current_byte` advances (fixes H-03).
    let write_plan = {
        let _guard = seg.split_lock.lock();
        let cur = seg.current_byte.load(Ordering::Acquire);
        let end = seg.end_byte.load(Ordering::Acquire);

        if ctx.bounded && cur > end {
            None
        } else {
            let to_write = if ctx.bounded {
                let rem = (end - cur) + 1;
                (buf.len() as u64).min(rem) as usize
            } else {
                buf.len()
            };
            let new_cur = cur + to_write as u64;
            seg.current_byte.store(new_cur, Ordering::Release);
            Some((cur, to_write, new_cur, ctx.bounded && new_cur > end))
        }
    };

    let Some((write_offset, to_write, new_cur, reached_end)) = write_plan else {
        buf.clear();
        return Ok(true);
    };

    if to_write == 0 {
        buf.clear();
        return Ok(reached_end);
    }

    // Swap out the buffer with zero extra memcpy; allocate fresh capacity for pipelined socket reads
    let next_cap = if wait_completion || reached_end {
        0
    } else {
        WORKER_WRITE_BUFFER_BYTES + 32_768
    };
    let mut payload = std::mem::replace(buf, Vec::with_capacity(next_cap));
    payload.truncate(to_write);

    let writer_io = Arc::clone(&ctx.writer);
    let handle = tokio::task::spawn_blocking(move || writer_io.write_at(write_offset, &payload));
    *pending = Some(InFlightWrite {
        offset: write_offset,
        new_cur,
        reached_end,
        handle,
    });

    if wait_completion || reached_end {
        await_in_flight_write(pending, seg, ctx.resumable, high_water_byte, attempt).await
    } else {
        Ok(false)
    }
}

async fn run_segment_worker(
    ctx: WorkerRequestContext,
    task: Arc<ManagedTask>,
    seg: Arc<RuntimeSegment>,
    mut cancel_token: CancelToken,
) -> SegmentOutcome {
    let mut attempt = 0u32;
    let max_retries = ctx.max_retries.max(1);
    // CRITICAL FIX (C-03): Track high-water mark so non-resumable streams (which reset to byte 0 on retry)
    // and stuttering resumable streams CANNOT loop infinitely by resetting `attempt = 0` on tiny chunks!
    let mut high_water_byte: u64 = seg.committed_byte.load(Ordering::Acquire);

    loop {
        if cancel_token.is_cancelled() {
            seg.speed_bps.store(0, Ordering::Release);
            return SegmentOutcome::Cancelled;
        }

        // Any non-resumable stream (bounded OR unbounded) retrying receives byte 0 from the server.
        if !ctx.resumable && attempt > 0 {
            seg.current_byte.store(0, Ordering::Release);
            seg.committed_byte.store(0, Ordering::Release);
            seg.received_bytes.store(0, Ordering::Release);
            if !ctx.bounded {
                let w = Arc::clone(&ctx.writer);
                let _ = tokio::task::spawn_blocking(move || w.reset_to_empty()).await;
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

        // Only send Cookie / Authorization / auth custom headers when target matches original origin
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

        let parsed_target = match Url::parse(&ctx.url) {
            Ok(u) => u,
            Err(e) => {
                seg.set_state(SegmentState::Failed);
                seg.speed_bps.store(0, Ordering::Release);
                return SegmentOutcome::Failed {
                    index: seg.index,
                    error: format!("URL phân đoạn không hợp lệ: {e}"),
                };
            }
        };

        // Prefer dedicated multi-socket HTTP/1.1 client for parallel Range streams; transparently
        // fall back to HTTP/2 adaptive-window client if the origin rejects HTTP/1.1.
        let active_client = if ctx.use_h2_fallback.load(Ordering::Acquire) {
            &ctx.fallback_client
        } else {
            &ctx.client
        };

        // CRITICAL FIX (H-04): Follow redirects manually while stripping ALL sensitive headers across origins!
        let send_res = tokio::select! {
            biased;
            _ = cancel_token.cancelled() => {
                seg.speed_bps.store(0, Ordering::Release);
                return SegmentOutcome::Cancelled;
            }
            res = send_with_safe_redirects(active_client, Method::GET, parsed_target, req_headers, 10) => res,
        };

        let mut resp = match send_res {
            Ok((r, _final_u)) => r,
            Err(net_err) => {
                // Only flip globally to HTTP/2 fallback when HTTP/1.1 protocol error occurs,
                // NOT on a single transient timeout/reset on 1 of 32 sockets.
                let err_txt = format!("{net_err:#}").to_ascii_lowercase();
                let is_proto_err = err_txt.contains("http2")
                    || err_txt.contains("h2")
                    || err_txt.contains("alpn")
                    || err_txt.contains("protocol");
                if attempt == 0 && is_proto_err && !ctx.use_h2_fallback.swap(true, Ordering::AcqRel) {
                    task.append_log(
                        seg.index,
                        "info",
                        "Chuyển sang HTTP/2 Adaptive Window dự phòng cho kết nối phân đoạn",
                    );
                    continue;
                }
                attempt += 1;
                if attempt > max_retries {
                    seg.set_state(SegmentState::Failed);
                    seg.speed_bps.store(0, Ordering::Release);
                    return SegmentOutcome::Failed {
                        index: seg.index,
                        error: format!("Lỗi kết nối mạng sau {max_retries} lần thử: {net_err:#}"),
                    };
                }
                let backoff_ms = backoff_with_jitter_ms(ctx.retry_base_delay_ms, attempt, seg.index);
                task.append_log(
                    seg.index,
                    "warn",
                    format!(
                        "Thử lại lần {attempt}/{max_retries} sau {backoff_ms}ms ({net_err:#})"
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
        // Rare HTTP/2-only origin rejecting HTTP/1.1 -> switch seamlessly to adaptive HTTP/2 fallback
        if matches!(
            status,
            StatusCode::UPGRADE_REQUIRED | StatusCode::HTTP_VERSION_NOT_SUPPORTED
        ) && !ctx.use_h2_fallback.swap(true, Ordering::AcqRel)
        {
            task.append_log(
                seg.index,
                "info",
                format!("Máy chủ yêu cầu nâng cấp giao thức (HTTP {status}), chuyển sang HTTP/2 Adaptive Window"),
            );
            continue;
        }
        if ctx.resumable && ctx.bounded {
            if status == StatusCode::OK {
                let seg_count = task.segments.read().len();
                if req_start_cur > 0 || seg_count > 1 {
                    return SegmentOutcome::ServerIgnoredRange;
                }
                if let (Some(expected_tot), Some(actual_cl)) = (ctx.expected_total, resp.content_length()) {
                    if actual_cl != expected_tot {
                        return SegmentOutcome::FileChanged {
                            reason: format!(
                                "Kích thước tệp trên máy chủ đã thay đổi ({expected_tot} != {actual_cl} bytes)"
                            ),
                        };
                    }
                }
            } else if status == StatusCode::PARTIAL_CONTENT {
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
                if is_transient && attempt < max_retries {
                    if seg.index > 0
                        && matches!(
                            status,
                            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
                        )
                    {
                        ctx.secondary_rate_limits.fetch_add(1, Ordering::Relaxed);
                    }
                    attempt += 1;
                    let backoff_ms = parse_retry_after_ms(resp.headers())
                        .unwrap_or_else(|| backoff_with_jitter_ms(ctx.retry_base_delay_ms, attempt, seg.index));
                    task.append_log(
                        seg.index,
                        "warn",
                        format!("HTTP {status}, thử lại {attempt}/{max_retries} sau {backoff_ms}ms..."),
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
            if is_transient && attempt < max_retries {
                attempt += 1;
                let backoff_ms = parse_retry_after_ms(resp.headers())
                    .unwrap_or_else(|| backoff_with_jitter_ms(ctx.retry_base_delay_ms, attempt, seg.index));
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

        // Coalescing 512 KiB RAM buffer + 1 pipelined in-flight disk write so network I/O
        // never stalls on every 16 KiB TLS chunk!
        let mut write_buf: Vec<u8> = Vec::with_capacity(WORKER_WRITE_BUFFER_BYTES + 32_768);
        let mut buf_last_flush = Instant::now();
        let mut pending_write: Option<InFlightWrite> = None;

        let stream_err: anyhow::Error = loop {
            if ctx.bounded {
                let cur = seg.current_byte.load(Ordering::Acquire);
                let end = seg.end_byte.load(Ordering::Acquire);
                if cur > end {
                    if let Err(outcome) = flush_buffer_pipelined(
                        &mut write_buf,
                        &mut pending_write,
                        &seg,
                        &ctx,
                        &mut high_water_byte,
                        &mut attempt,
                        true,
                    )
                    .await
                    {
                        return outcome;
                    }
                    drop(resp);
                    seg.set_state(SegmentState::Completed);
                    seg.speed_bps.store(0, Ordering::Release);
                    return SegmentOutcome::Completed(seg.index);
                }
            }

            let chunk_res = tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    let _ = flush_buffer_pipelined(
                        &mut write_buf,
                        &mut pending_write,
                        &seg,
                        &ctx,
                        &mut high_water_byte,
                        &mut attempt,
                        true,
                    )
                    .await;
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

                    // Hierarchical Global + Queue + Per-Task FIFO rate limiter
                    tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            let _ = flush_buffer_pipelined(
                                &mut write_buf,
                                &mut pending_write,
                                &seg,
                                &ctx,
                                &mut high_water_byte,
                                &mut attempt,
                                true,
                            )
                            .await;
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

                    // Count genuine network bytes immediately (lock-free) for smooth real-time speedometer
                    let counted_bytes = if ctx.bounded {
                        let cur = seg.current_byte.load(Ordering::Acquire);
                        let end = seg.end_byte.load(Ordering::Acquire);
                        let projected = cur.saturating_add(write_buf.len() as u64);
                        let rem = end.saturating_add(1).saturating_sub(projected);
                        (chunk.len() as u64).min(rem)
                    } else {
                        chunk.len() as u64
                    };
                    if counted_bytes > 0 {
                        seg.received_bytes.fetch_add(counted_bytes, Ordering::Relaxed);
                        task.bytes_received_total.fetch_add(counted_bytes, Ordering::Relaxed);
                    }

                    write_buf.extend_from_slice(&chunk);

                    let hit_end = if ctx.bounded {
                        let cur = seg.current_byte.load(Ordering::Acquire);
                        let end = seg.end_byte.load(Ordering::Acquire);
                        cur.saturating_add(write_buf.len() as u64) > end
                    } else {
                        false
                    };

                    if hit_end
                        || write_buf.len() >= WORKER_WRITE_BUFFER_BYTES
                        || buf_last_flush.elapsed() >= Duration::from_millis(WORKER_WRITE_FLUSH_MS)
                    {
                        buf_last_flush = Instant::now();
                        match flush_buffer_pipelined(
                            &mut write_buf,
                            &mut pending_write,
                            &seg,
                            &ctx,
                            &mut high_water_byte,
                            &mut attempt,
                            hit_end,
                        )
                        .await
                        {
                            Ok(true) => {
                                drop(resp);
                                seg.set_state(SegmentState::Completed);
                                seg.speed_bps.store(0, Ordering::Release);
                                return SegmentOutcome::Completed(seg.index);
                            }
                            Ok(false) => {}
                            Err(failed_outcome) => return failed_outcome,
                        }
                    }
                }
                Ok(None) => {
                    // Drain any remaining buffered bytes + in-flight disk write before checking completion
                    match flush_buffer_pipelined(
                        &mut write_buf,
                        &mut pending_write,
                        &seg,
                        &ctx,
                        &mut high_water_byte,
                        &mut attempt,
                        true,
                    )
                    .await
                    {
                        Ok(_) => {}
                        Err(failed_outcome) => return failed_outcome,
                    }

                    if !ctx.bounded {
                        seg.set_state(SegmentState::Completed);
                        seg.speed_bps.store(0, Ordering::Release);
                        return SegmentOutcome::Completed(seg.index);
                    }
                    let cur = seg.committed_byte.load(Ordering::Acquire);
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
                    // Flush all cleanly received bytes before retrying so resume skips already-downloaded data
                    if let Err(failed_outcome) = flush_buffer_pipelined(
                        &mut write_buf,
                        &mut pending_write,
                        &seg,
                        &ctx,
                        &mut high_water_byte,
                        &mut attempt,
                        true,
                    )
                    .await
                    {
                        return failed_outcome;
                    }
                    break anyhow::Error::from(read_err);
                }
            }
        };

        // Transient stream drop -> retry from current_byte (or 0 if non-resumable) with jittered backoff
        attempt += 1;
        if attempt > max_retries {
            seg.set_state(SegmentState::Failed);
            seg.speed_bps.store(0, Ordering::Release);
            return SegmentOutcome::Failed {
                index: seg.index,
                error: format!(
                    "Luồng tải bị gián đoạn quá {max_retries} lần thử: {stream_err:#}"
                ),
            };
        }
        let backoff_ms = backoff_with_jitter_ms(ctx.retry_base_delay_ms, attempt, seg.index);
        task.append_log(
            seg.index,
            "warn",
            format!("Mất kết nối giữa chừng ({stream_err}), thử lại {attempt}/{max_retries} sau {backoff_ms}ms..."),
        );
        seg.speed_bps.store(0, Ordering::Release);
        tokio::select! {
            biased;
            _ = cancel_token.cancelled() => return SegmentOutcome::Cancelled,
            _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
        }
    }
}
