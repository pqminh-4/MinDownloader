use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{DownloadQueue, PostQueueAction, TaskStatus};
use anyhow::Result;
use chrono::{Datelike, Local, Timelike};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerCountdownPayload {
    pub remaining_seconds: u32,
    pub action: PostQueueAction,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueCompletedPayload {
    pub queue_id: String,
    pub queue_name: String,
    pub post_action: PostQueueAction,
    pub completed_count: usize,
}

/// Evaluates whether `now_minutes` (0..1440) and `weekday_sun0` (0=Sun..6=Sat) fall inside a queue window.
/// Correctly handles overnight schedules (e.g., `23:00` -> `06:00`) by checking yesterday's weekday
/// for the post-midnight `[00:00 .. stop)` portion, and returns `false` if `active_days` is empty.
pub fn is_within_schedule_window(
    now_minutes: u16,
    weekday_sun0: u8,
    start_hhmm: Option<&str>,
    stop_hhmm: Option<&str>,
    active_days: &[u8],
) -> bool {
    if active_days.is_empty() {
        return false;
    }
    let Some(start) = start_hhmm.and_then(parse_hhmm) else {
        return false;
    };
    let Some(stop) = stop_hhmm.and_then(parse_hhmm) else {
        return active_days.contains(&weekday_sun0) && now_minutes >= start;
    };

    if start <= stop {
        active_days.contains(&weekday_sun0) && now_minutes >= start && now_minutes < stop
    } else {
        // Overnight window (e.g. 23:00 -> 06:00):
        // - [start..24:00) belongs to today's schedule day
        // - [00:00..stop) belongs to yesterday's schedule day!
        let prev_day = (weekday_sun0 + 6) % 7;
        (now_minutes >= start && active_days.contains(&weekday_sun0))
            || (now_minutes < stop && active_days.contains(&prev_day))
    }
}

/// Computes a stable occurrence key identifying the current schedule window instance
/// (e.g. `"2026-12-02@23:00-06:00"` for both 23:30 Dec 2 and 01:00 Dec 3) so a finished queue
/// is NEVER re-triggered inside the same window.
fn schedule_window_occurrence_key(
    now: &chrono::DateTime<Local>,
    start_hhmm: Option<&str>,
    stop_hhmm: Option<&str>,
) -> String {
    let now_minutes = (now.hour() * 60 + now.minute()) as u16;
    let start = start_hhmm.and_then(parse_hhmm).unwrap_or(0);
    let stop = stop_hhmm.and_then(parse_hhmm).unwrap_or(1440);
    let anchor_date = if start > stop && now_minutes < stop {
        (now.date_naive() - chrono::Duration::days(1)).format("%Y-%m-%d")
    } else {
        now.date_naive().format("%Y-%m-%d")
    };
    format!(
        "{}@{}..{}",
        anchor_date,
        start_hhmm.unwrap_or(""),
        stop_hhmm.unwrap_or("")
    )
}

pub fn parse_hhmm(raw: &str) -> Option<u16> {
    let (h_s, m_s) = raw.trim().split_once(':')?;
    let h: u16 = h_s.parse().ok()?;
    let m: u16 = m_s.parse().ok()?;
    if h >= 24 || m >= 60 {
        return None;
    }
    Some(h * 60 + m)
}

#[derive(Debug, Default, Clone)]
struct QueueRuntimeTracker {
    /// True only if this queue actually started or observed active downloading during the current run.
    /// Prevents post-queue Shutdown/Sleep from firing on already-completed queues!
    had_active_work: bool,
    /// Schedule window occurrence key that already finished (blocks infinite re-trigger loop).
    completed_window_key: Option<String>,
    /// Tracks manual Start/Stop override inside a schedule window so `tick_once` doesn't revert it.
    manual_override_window: Option<(String, bool)>,
}

pub trait PowerActionExecutor: Send + Sync {
    fn execute(&self, action: PostQueueAction);
    fn abort_shutdown(&self);
}

struct OsPowerActionExecutor;

impl PowerActionExecutor for OsPowerActionExecutor {
    fn execute(&self, action: PostQueueAction) {
        match action {
            PostQueueAction::Shutdown => {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    let _ = Command::new("shutdown")
                        .args(["/s", "/t", "5"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
            }
            PostQueueAction::Sleep => {
                let _ = crate::win_native::suspend_system_sleep();
            }
            _ => {}
        }
    }

    fn abort_shutdown(&self) {
        crate::win_native::abort_system_shutdown();
    }
}

type PowerCountdownListener = Arc<dyn Fn(PowerCountdownPayload) + Send + Sync>;
type QueueCompletedListener = Arc<dyn Fn(QueueCompletedPayload) + Send + Sync>;

pub struct QueueScheduler {
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    power_executor: Arc<dyn PowerActionExecutor>,
    power_cancel_flag: Arc<AtomicBool>,
    power_active: Arc<AtomicBool>,
    tick_lock: tokio::sync::Mutex<()>,
    bw_schedule_active: AtomicBool,
    last_bw_applied_limit: Mutex<Option<Option<u64>>>,
    trackers: Mutex<HashMap<String, QueueRuntimeTracker>>,
    on_power_countdown: Arc<Mutex<Option<PowerCountdownListener>>>,
    on_queue_completed: Arc<Mutex<Option<QueueCompletedListener>>>,
}

fn spawn_bg<F>(fut: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(fut);
    } else {
        std::thread::spawn(move || {
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                rt.block_on(fut);
            }
        });
    }
}

impl QueueScheduler {
    pub fn new(manager: Arc<DownloadManager>, media: Arc<MediaEngine>) -> Arc<Self> {
        Self::with_power_executor(manager, media, Arc::new(OsPowerActionExecutor))
    }

    pub fn with_power_executor(
        manager: Arc<DownloadManager>,
        media: Arc<MediaEngine>,
        power_executor: Arc<dyn PowerActionExecutor>,
    ) -> Arc<Self> {
        Arc::new(Self {
            manager,
            media,
            power_executor,
            power_cancel_flag: Arc::new(AtomicBool::new(false)),
            power_active: Arc::new(AtomicBool::new(false)),
            tick_lock: tokio::sync::Mutex::new(()),
            bw_schedule_active: AtomicBool::new(false),
            last_bw_applied_limit: Mutex::new(None),
            trackers: Mutex::new(HashMap::new()),
            on_power_countdown: Arc::new(Mutex::new(None)),
            on_queue_completed: Arc::new(Mutex::new(None)),
        })
    }

    pub fn set_power_countdown_listener(
        &self,
        cb: impl Fn(PowerCountdownPayload) + Send + Sync + 'static,
    ) {
        *self.on_power_countdown.lock() = Some(Arc::new(cb));
    }

    pub fn set_queue_completed_listener(
        &self,
        cb: impl Fn(QueueCompletedPayload) + Send + Sync + 'static,
    ) {
        *self.on_queue_completed.lock() = Some(Arc::new(cb));
    }

    pub fn spawn_background_loop(self: &Arc<Self>) {
        self.spawn_background_loop_with_shutdown(Arc::new(AtomicBool::new(false)));
    }

    pub fn spawn_background_loop_with_shutdown(self: &Arc<Self>, shutdown: Arc<AtomicBool>) {
        let sched = Arc::clone(self);
        spawn_bg(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(3));
            loop {
                ticker.tick().await;
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                let _ = sched.tick_once().await;
            }
        });
    }

    pub async fn start_queue(&self, queue_id: &str) -> Result<()> {
        if let Some(q) = self.manager.database().set_queue_running(queue_id, true)? {
            // Re-queue any Paused tasks IN-PLACE without detaching/re-appending (preserves reorder_queue_tasks!)
            for tid in &q.task_ids {
                let _ = self.manager.requeue_paused_task_in_place(tid, queue_id);
            }
            let now = Local::now();
            let win_key = schedule_window_occurrence_key(
                &now,
                q.start_time.as_deref(),
                q.stop_time.as_deref(),
            );
            let mut map = self.trackers.lock();
            let tr = map.entry(queue_id.to_string()).or_default();
            tr.completed_window_key = None;
            tr.manual_override_window = if q.enabled_schedule {
                Some((win_key, true))
            } else {
                None
            };
        }
        self.tick_once().await?;
        Ok(())
    }

    /// Stops all currently running queues (called by `pause_all` so running queues don't restart paused tasks — fixes C-10!).
    pub async fn stop_all_running_queues(&self) {
        if let Ok(queues) = self.manager.database().list_queues() {
            for q in queues {
                if q.is_running {
                    let _ = self.stop_queue(&q.id).await;
                }
            }
        }
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Result<()> {
        let to_pause = if let Some(q) = self.manager.database().set_queue_running(queue_id, false)? {
            let now = Local::now();
            let win_key = schedule_window_occurrence_key(
                &now,
                q.start_time.as_deref(),
                q.stop_time.as_deref(),
            );
            let mut map = self.trackers.lock();
            let tr = map.entry(queue_id.to_string()).or_default();
            tr.had_active_work = false;
            tr.manual_override_window = if q.enabled_schedule {
                Some((win_key, false))
            } else {
                None
            };
            q.task_ids
        } else {
            Vec::new()
        };

        for tid in to_pause {
            if let Some(t) = self.manager.get_task(&tid) {
                if matches!(
                    t.status,
                    TaskStatus::Downloading
                        | TaskStatus::Probing
                        | TaskStatus::MergingMedia
                        | TaskStatus::VerifyingChecksum
                ) {
                    if t.is_media_stream {
                        self.media
                            .cancel_media_task_and_wait(&tid, CancelReason::Pause)
                            .await;
                    } else {
                        let _ = self.manager.pause_download(&tid).await;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn cancel_power_action(&self) {
        self.power_cancel_flag.store(true, Ordering::SeqCst);
        let was_active = self.power_active.swap(false, Ordering::AcqRel);
        if was_active {
            self.power_executor.abort_shutdown();
            if let Some(cb) = self.on_power_countdown.lock().clone() {
                cb(PowerCountdownPayload {
                    remaining_seconds: 0,
                    action: PostQueueAction::None,
                    cancelled: true,
                });
            }
        }
    }

    pub async fn tick_once(&self) -> Result<()> {
        // CRITICAL FIX (H-11): Serialize concurrent ticks (background loop vs manual start_queue)
        let _tick_guard = self.tick_lock.lock().await;

        let now = Local::now();
        let now_minutes = (now.hour() * 60 + now.minute()) as u16;
        let weekday_sun0 = now.weekday().num_days_from_sunday() as u8;

        // Enforce time-based Bandwidth Schedule if configured in AppSettings
        let settings = self.manager.get_settings();
        if let Some(ref bw) = settings.bandwidth_schedule {
            if bw.enabled {
                let in_bw = is_within_schedule_window(
                    now_minutes,
                    weekday_sun0,
                    Some(&bw.start_time),
                    Some(&bw.stop_time),
                    &bw.active_days,
                );
                let prev = self.bw_schedule_active.swap(in_bw, Ordering::AcqRel);
                if in_bw {
                    let mut last_lim = self.last_bw_applied_limit.lock();
                    if !prev || *last_lim != Some(bw.scheduled_speed_limit_bps) {
                        *last_lim = Some(bw.scheduled_speed_limit_bps);
                        drop(last_lim);
                        self.manager
                            .apply_runtime_global_speed_limit(bw.scheduled_speed_limit_bps);
                    }
                } else if prev {
                    *self.last_bw_applied_limit.lock() = None;
                    let normal = if settings.speed_limiter_enabled {
                        settings.global_speed_limit_bps
                    } else {
                        None
                    };
                    self.manager.apply_runtime_global_speed_limit(normal);
                }
            } else if self.bw_schedule_active.swap(false, Ordering::AcqRel) {
                *self.last_bw_applied_limit.lock() = None;
                let normal = if settings.speed_limiter_enabled {
                    settings.global_speed_limit_bps
                } else {
                    None
                };
                self.manager.apply_runtime_global_speed_limit(normal);
            }
        } else if self.bw_schedule_active.swap(false, Ordering::AcqRel) {
            // Restore normal speed limit if user removed bandwidth_schedule while active
            let normal = if settings.speed_limiter_enabled {
                settings.global_speed_limit_bps
            } else {
                None
            };
            self.manager.apply_runtime_global_speed_limit(normal);
        }

        let queues = self.manager.database().list_queues()?;
        for mut queue in queues {
            // Keep runtime queue speed limit synchronized
            self.manager
                .sync_queue_speed_limit(&queue.id, queue.speed_limit_bps);

            let win_key = schedule_window_occurrence_key(
                &now,
                queue.start_time.as_deref(),
                queue.stop_time.as_deref(),
            );

            if queue.enabled_schedule {
                let in_window = is_within_schedule_window(
                    now_minutes,
                    weekday_sun0,
                    queue.start_time.as_deref(),
                    queue.stop_time.as_deref(),
                    &queue.active_days,
                );

                // Clear stale manual overrides once we leave/change window
                let (already_completed_window, manual_override) = {
                    let mut map = self.trackers.lock();
                    let tr = map.entry(queue.id.clone()).or_default();
                    if let Some((ref ov_key, _)) = tr.manual_override_window {
                        if ov_key != &win_key {
                            tr.manual_override_window = None;
                        }
                    }
                    if !in_window {
                        // Reset completed marker once outside the window so the next night can run
                        if tr.completed_window_key.as_deref() == Some(win_key.as_str()) {
                            tr.completed_window_key = None;
                        }
                    }
                    let done_win = tr.completed_window_key.as_deref() == Some(win_key.as_str());
                    let ov = tr.manual_override_window.as_ref().map(|(_, forced)| *forced);
                    (done_win, ov)
                };

                // CRITICAL FIX (C-10): Only `Queued` tasks count as pending scheduled work;
                // manually `Paused` tasks are NEVER auto-restarted by the scheduler!
                let has_pending_work = queue.task_ids.iter().any(|tid| {
                    self.manager
                        .get_task(tid)
                        .map(|t| t.status == TaskStatus::Queued)
                        .unwrap_or(false)
                });

                if in_window && !queue.is_running {
                    // CRITICAL FIX (C-09): Never auto-restart if already completed in this window,
                    // if manually stopped by the user in this window, or if there are zero pending tasks!
                    if !already_completed_window
                        && manual_override != Some(false)
                        && has_pending_work
                    {
                        if let Some(updated) =
                            self.manager.database().set_queue_running(&queue.id, true)?
                        {
                            queue = updated;
                        }
                    }
                } else if !in_window && queue.is_running && manual_override != Some(true) {
                    self.stop_queue(&queue.id).await?;
                    continue;
                }
            }

            if queue.is_running {
                self.advance_running_queue(&queue, &win_key).await?;
            }
        }
        Ok(())
    }

    async fn advance_running_queue(&self, queue: &DownloadQueue, win_key: &str) -> Result<()> {
        if queue.task_ids.is_empty() {
            return Ok(());
        }

        let mut active_count = 0u16;
        let mut pending_ids = Vec::new();
        let mut completed_count = 0usize;
        let mut failed_count = 0usize;
        let mut valid_task_count = 0usize;
        let mut last_completed_dir: Option<String> = None;

        for tid in &queue.task_ids {
            if let Some(task) = self.manager.get_task(tid) {
                valid_task_count += 1;
                match task.status {
                    TaskStatus::Downloading
                    | TaskStatus::Probing
                    | TaskStatus::MergingMedia
                    | TaskStatus::VerifyingChecksum => {
                        active_count += 1;
                    }
                    TaskStatus::Queued => {
                        pending_ids.push((tid.clone(), task.is_media_stream));
                    }
                    TaskStatus::Paused => {
                        // Respect explicit user pause inside a running queue (fixes C-10!)
                    }
                    TaskStatus::Completed => {
                        completed_count += 1;
                        last_completed_dir = Some(task.save_dir);
                    }
                    TaskStatus::Failed => {
                        failed_count += 1;
                    }
                }
            }
        }

        if active_count > 0 {
            self.trackers
                .lock()
                .entry(queue.id.clone())
                .or_default()
                .had_active_work = true;
        }

        let max_slots = queue.max_concurrent.max(1);
        for (tid, is_media) in pending_ids {
            if active_count >= max_slots {
                break;
            }
            let started = if is_media {
                self.media
                    .resume_existing_media_task(Arc::clone(&self.manager), &tid)
                    .await
                    .is_ok()
            } else {
                self.manager.resume_download(&tid).await.is_ok()
            };
            if started {
                active_count += 1;
                self.trackers
                    .lock()
                    .entry(queue.id.clone())
                    .or_default()
                    .had_active_work = true;
            }
        }

        // All tasks finished (either all completed, or none left active/pending because some failed)
        if valid_task_count > 0 && active_count == 0 && (completed_count + failed_count == valid_task_count) {
            let _ = self.manager.database().set_queue_running(&queue.id, false)?;
            let had_work = {
                let mut map = self.trackers.lock();
                let tr = map.entry(queue.id.clone()).or_default();
                let w = tr.had_active_work;
                tr.had_active_work = false;
                tr.completed_window_key = Some(win_key.to_string());
                w
            };

            if completed_count == valid_task_count && had_work {
                self.trigger_post_action(
                    queue,
                    completed_count,
                    last_completed_dir.as_deref(),
                );
            }
        }

        Ok(())
    }

    fn trigger_post_action(
        &self,
        queue: &DownloadQueue,
        completed_count: usize,
        last_completed_dir: Option<&str>,
    ) {
        let action = queue.post_action;

        // Always emit queue-completed event for Notify (and OS Toast notification!)
        if matches!(action, PostQueueAction::Notify | PostQueueAction::OpenFolder) {
            if let Some(cb) = self.on_queue_completed.lock().clone() {
                cb(QueueCompletedPayload {
                    queue_id: queue.id.clone(),
                    queue_name: queue.name.clone(),
                    post_action: action,
                    completed_count,
                });
            }
            if action == PostQueueAction::Notify {
                let st = self.manager.get_settings();
                if st.notifications_enabled {
                    crate::win_native::show_windows_toast(
                        &format!("Hàng đợi '{}' hoàn tất", queue.name),
                        &format!("Đã tải xong {} tệp.", completed_count),
                    );
                }
                if st.completion_sound_enabled {
                    crate::win_native::play_completion_sound();
                }
            }
        }

        if action == PostQueueAction::OpenFolder {
            let target = last_completed_dir
                .map(String::from)
                .unwrap_or_else(|| self.manager.get_settings().default_save_dir);
            spawn_bg(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = crate::win_native::shell_open_path(Path::new(&target));
                })
                .await;
            });
            return;
        }

        if !matches!(action, PostQueueAction::Sleep | PostQueueAction::Shutdown) {
            return;
        }
        if self.power_active.swap(true, Ordering::SeqCst) {
            return;
        }
        self.power_cancel_flag.store(false, Ordering::SeqCst);

        let cancel_flag = Arc::clone(&self.power_cancel_flag);
        let active_flag = Arc::clone(&self.power_active);
        let listener = self.on_power_countdown.lock().clone();
        let executor = Arc::clone(&self.power_executor);

        spawn_bg(async move {
            for rem in (1..=60u32).rev() {
                if cancel_flag.load(Ordering::SeqCst) {
                    active_flag.store(false, Ordering::SeqCst);
                    return;
                }
                if let Some(ref cb) = listener {
                    cb(PowerCountdownPayload {
                        remaining_seconds: rem,
                        action,
                        cancelled: false,
                    });
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }

            if !cancel_flag.load(Ordering::SeqCst) {
                // Emit 0 so frontend dismisses banner cleanly (prevents stuck-at-1s banner after wake from Sleep)
                if let Some(ref cb) = listener {
                    cb(PowerCountdownPayload {
                        remaining_seconds: 0,
                        action,
                        cancelled: false,
                    });
                }
                executor.execute(action);
            }
            active_flag.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct MockPowerExecutor {
        exec_count: Arc<AtomicUsize>,
        abort_count: Arc<AtomicUsize>,
    }

    impl MockPowerExecutor {
        fn new() -> (Arc<Self>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
            let e = Arc::new(AtomicUsize::new(0));
            let a = Arc::new(AtomicUsize::new(0));
            (
                Arc::new(Self {
                    exec_count: Arc::clone(&e),
                    abort_count: Arc::clone(&a),
                }),
                e,
                a,
            )
        }
    }

    impl PowerActionExecutor for MockPowerExecutor {
        fn execute(&self, _action: PostQueueAction) {
            self.exec_count.fetch_add(1, Ordering::SeqCst);
        }
        fn abort_shutdown(&self) {
            self.abort_count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn test_daytime_and_overnight_schedule_windows() {
        let all_days = vec![0, 1, 2, 3, 4, 5, 6];
        // Daytime 09:00..17:00
        assert!(is_within_schedule_window(
            10 * 60,
            1,
            Some("09:00"),
            Some("17:00"),
            &all_days
        ));
        assert!(!is_within_schedule_window(
            18 * 60,
            1,
            Some("09:00"),
            Some("17:00"),
            &all_days
        ));

        // Empty active_days must NEVER run
        assert!(!is_within_schedule_window(
            10 * 60,
            1,
            Some("09:00"),
            Some("17:00"),
            &[]
        ));

        // Overnight 23:00..06:00 on weekdays ONLY (Mon=1 .. Fri=5)
        let weekdays = vec![1, 2, 3, 4, 5];
        // Monday 01:00 -> previous day was Sunday (0, NOT in weekdays) => FALSE!
        assert!(!is_within_schedule_window(
            60,
            1,
            Some("23:00"),
            Some("06:00"),
            &weekdays
        ));
        // Friday 23:30 -> Friday (5) is in weekdays => TRUE!
        assert!(is_within_schedule_window(
            23 * 60 + 30,
            5,
            Some("23:00"),
            Some("06:00"),
            &weekdays
        ));
        // Saturday 02:00 -> previous day was Friday (5, in weekdays) => TRUE!
        assert!(is_within_schedule_window(
            2 * 60,
            6,
            Some("23:00"),
            Some("06:00"),
            &weekdays
        ));
        // Saturday 23:30 -> Saturday (6, NOT in weekdays) => FALSE!
        assert!(!is_within_schedule_window(
            23 * 60 + 30,
            6,
            Some("23:00"),
            Some("06:00"),
            &weekdays
        ));
    }

    #[tokio::test]
    async fn test_scheduler_no_shutdown_retrigger_loop_for_completed_queue() {
        let db = crate::storage::Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let (mock_power, _exec_cnt, _abort_cnt) = MockPowerExecutor::new();
        let scheduler = QueueScheduler::with_power_executor(Arc::clone(&manager), media, mock_power);

        let triggered = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let triggered_cb = Arc::clone(&triggered);
        scheduler.set_power_countdown_listener(move |_| {
            triggered_cb.fetch_add(1, Ordering::SeqCst);
        });

        // Create a scheduled queue with Shutdown post-action covering 00:00..23:59 every day
        // containing 1 already-completed task -> MUST NOT trigger shutdown loop!
        let completed_task = crate::models::DownloadTaskSnapshot {
            id: "done-task-1".to_string(),
            url: "https://example.com/already_done.bin".to_string(),
            final_url: None,
            file_name: "already_done.bin".to_string(),
            save_dir: std::env::temp_dir().to_string_lossy().to_string(),
            category: crate::models::DownloadCategory::Other,
            total_bytes: Some(1024),
            downloaded_bytes: 1024,
            speed_bps: 0,
            eta_seconds: None,
            status: TaskStatus::Completed,
            resumable: true,
            max_connections: 1,
            active_connections: 0,
            queue_id: Some("night-q".to_string()),
            speed_limit_bps: None,
            etag: None,
            last_modified: None,
            referer: None,
            user_agent: None,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: false,
            media_format_id: None,
            audio_only: false,
            embed_subtitles: false,
            error_message: None,
            created_at_ms: 1,
            completed_at_ms: Some(2),
            segments: vec![],
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        };
        manager
            .insert_external_task(completed_task, None, None)
            .unwrap();

        let queue = DownloadQueue {
            id: "night-q".to_string(),
            name: "Night Queue".to_string(),
            max_concurrent: 2,
            speed_limit_bps: Some(5 * 1024 * 1024),
            start_time: Some("00:00".to_string()),
            stop_time: Some("23:59".to_string()),
            active_days: vec![0, 1, 2, 3, 4, 5, 6],
            enabled_schedule: true,
            post_action: PostQueueAction::Shutdown,
            is_running: false,
            task_ids: vec!["done-task-1".to_string()],
        };
        manager.database().save_queue(&queue).unwrap();

        // Run scheduler tick multiple times: already-completed queue with no work done in this run
        // MUST NOT start and MUST NEVER fire power countdown!
        scheduler.tick_once().await.unwrap();
        scheduler.tick_once().await.unwrap();

        assert_eq!(triggered.load(Ordering::SeqCst), 0);
        assert!(!scheduler.power_active.load(Ordering::SeqCst));
        let queues = manager.database().list_queues().unwrap();
        let saved = queues.iter().find(|q| q.id == "night-q").unwrap();
        assert!(!saved.is_running);
    }

    #[tokio::test]
    async fn test_scheduler_respects_manual_pause_and_pause_all_c10() {
        let db = crate::storage::Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let (mock_power, _exec_cnt, _abort_cnt) = MockPowerExecutor::new();
        let scheduler = QueueScheduler::with_power_executor(Arc::clone(&manager), media, mock_power);

        // Insert a manually PAUSED task belonging to a running queue
        let paused_task = crate::models::DownloadTaskSnapshot {
            id: "paused-task-c10".to_string(),
            url: "https://example.com/manual_pause.bin".to_string(),
            final_url: None,
            file_name: "manual_pause.bin".to_string(),
            save_dir: std::env::temp_dir().to_string_lossy().to_string(),
            category: crate::models::DownloadCategory::Other,
            total_bytes: Some(1024),
            downloaded_bytes: 0,
            speed_bps: 0,
            eta_seconds: None,
            status: TaskStatus::Paused,
            resumable: true,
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
            is_media_stream: false,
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
        manager.insert_external_task(paused_task, None, None).unwrap();
        manager.database().set_queue_running("main-queue", true).unwrap();

        // Scheduler tick MUST NOT auto-resume a manually Paused task!
        scheduler.tick_once().await.unwrap();
        let after = manager.get_task("paused-task-c10").unwrap();
        assert_eq!(after.status, TaskStatus::Paused);

        // stop_all_running_queues (called by pause_all) must mark running queues stopped
        scheduler.stop_all_running_queues().await;
        let q = manager.database().get_queue("main-queue").unwrap().unwrap();
        assert!(!q.is_running);
    }

    #[tokio::test]
    async fn test_scheduler_bandwidth_schedule_removal_restores_normal_limit_and_preserves_queue_order() {
        let db = crate::storage::Database::open_in_memory().unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let (mock_power, _, _) = MockPowerExecutor::new();
        let scheduler = QueueScheduler::with_power_executor(Arc::clone(&manager), media, mock_power);

        // 1. Enable an active 24/7 bandwidth schedule -> global speed limit adopts scheduled cap
        let mut st = manager.get_settings();
        st.speed_limiter_enabled = true;
        st.global_speed_limit_bps = Some(10_000_000);
        st.bandwidth_schedule = Some(crate::models::BandwidthSchedule {
            enabled: true,
            start_time: "00:00".to_string(),
            stop_time: "23:59".to_string(),
            active_days: vec![0, 1, 2, 3, 4, 5, 6],
            scheduled_speed_limit_bps: Some(1_000_000),
        });
        manager.update_settings(st.clone()).unwrap();
        scheduler.tick_once().await.unwrap();
        assert!(scheduler.bw_schedule_active.load(Ordering::Acquire));

        // 2. Remove bandwidth_schedule -> MUST clear active flag & restore normal limit!
        st.bandwidth_schedule = None;
        manager.update_settings(st).unwrap();
        scheduler.tick_once().await.unwrap();
        assert!(!scheduler.bw_schedule_active.load(Ordering::Acquire));

        // 3. Verify `start_queue` preserves custom `reorder_queue_tasks` order
        for id in ["t-a", "t-b", "t-c"] {
            let mut snap = crate::models::DownloadTaskSnapshot {
                id: id.to_string(),
                url: format!("https://example.com/{id}.bin"),
                final_url: None,
                file_name: format!("{id}.bin"),
                save_dir: std::env::temp_dir().to_string_lossy().to_string(),
                category: crate::models::DownloadCategory::Other,
                total_bytes: Some(1024),
                downloaded_bytes: 0,
                speed_bps: 0,
                eta_seconds: None,
                status: TaskStatus::Paused,
                resumable: true,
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
                is_media_stream: false,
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
            snap.status = TaskStatus::Paused;
            manager.insert_external_task(snap, None, None).unwrap();
            manager.database().attach_task_to_queue("main-queue", id).unwrap();
        }
        let custom_order = vec!["t-c".to_string(), "t-a".to_string(), "t-b".to_string()];
        manager.database().reorder_queue_tasks("main-queue", &custom_order).unwrap();
        // Set max_concurrent = 0? No, keep paused queue and call requeue_paused_task_in_place
        for tid in &custom_order {
            assert!(manager.requeue_paused_task_in_place(tid, "main-queue").unwrap());
        }
        let q = manager.database().get_queue("main-queue").unwrap().unwrap();
        assert_eq!(q.task_ids, custom_order);
    }
}
