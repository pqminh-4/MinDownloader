use crate::engine::DownloadManager;
use crate::models::{DownloadQueue, PostQueueAction, TaskStatus};
use anyhow::Result;
use chrono::{Datelike, Local, Timelike};
use parking_lot::Mutex;
use serde::Serialize;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerCountdownPayload {
    pub remaining_seconds: u32,
    pub action: PostQueueAction,
    pub cancelled: bool,
}

/// Evaluates whether `now_minutes` (0..1440) and `weekday_sun0` (0=Sun..6=Sat) fall inside a queue window.
/// Correctly handles overnight schedules such as `23:00` -> `06:00`.
pub fn is_within_schedule_window(
    now_minutes: u16,
    weekday_sun0: u8,
    start_hhmm: Option<&str>,
    stop_hhmm: Option<&str>,
    active_days: &[u8],
) -> bool {
    if !active_days.is_empty() && !active_days.contains(&weekday_sun0) {
        return false;
    }
    let Some(start) = start_hhmm.and_then(parse_hhmm) else {
        return false;
    };
    let Some(stop) = stop_hhmm.and_then(parse_hhmm) else {
        return now_minutes >= start;
    };

    if start <= stop {
        now_minutes >= start && now_minutes < stop
    } else {
        // Overnight window (e.g. 23:00 -> 06:00)
        now_minutes >= start || now_minutes < stop
    }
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

pub struct QueueScheduler {
    manager: Arc<DownloadManager>,
    power_cancel_flag: Arc<AtomicBool>,
    power_active: Arc<AtomicBool>,
    on_power_countdown: Arc<Mutex<Option<Arc<dyn Fn(PowerCountdownPayload) + Send + Sync>>>>,
}

fn spawn_bg<F>(fut: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(fut);
    } else {
        tauri::async_runtime::spawn(fut);
    }
}

impl QueueScheduler {
    pub fn new(manager: Arc<DownloadManager>) -> Arc<Self> {
        Arc::new(Self {
            manager,
            power_cancel_flag: Arc::new(AtomicBool::new(false)),
            power_active: Arc::new(AtomicBool::new(false)),
            on_power_countdown: Arc::new(Mutex::new(None)),
        })
    }

    pub fn set_power_countdown_listener(
        &self,
        cb: impl Fn(PowerCountdownPayload) + Send + Sync + 'static,
    ) {
        *self.on_power_countdown.lock() = Some(Arc::new(cb));
    }

    pub fn spawn_background_loop(self: &Arc<Self>) {
        let sched = Arc::clone(self);
        spawn_bg(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(3));
            loop {
                ticker.tick().await;
                let _ = sched.tick_once().await;
            }
        });
    }

    pub async fn start_queue(&self, queue_id: &str) -> Result<()> {
        let mut queues = self.manager.database().list_queues()?;
        if let Some(q) = queues.iter_mut().find(|q| q.id == queue_id) {
            q.is_running = true;
            self.manager.database().save_queue(q)?;
        }
        self.tick_once().await?;
        Ok(())
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Result<()> {
        let mut queues = self.manager.database().list_queues()?;
        let mut to_pause = Vec::new();
        if let Some(q) = queues.iter_mut().find(|q| q.id == queue_id) {
            q.is_running = false;
            to_pause = q.task_ids.clone();
            self.manager.database().save_queue(q)?;
        }
        for tid in to_pause {
            if let Some(t) = self.manager.get_task(&tid) {
                if t.status == TaskStatus::Downloading {
                    let _ = self.manager.pause_download(&tid).await;
                }
            }
        }
        Ok(())
    }

    pub fn cancel_power_action(&self) {
        self.power_cancel_flag.store(true, Ordering::SeqCst);
        if let Some(cb) = self.on_power_countdown.lock().clone() {
            cb(PowerCountdownPayload {
                remaining_seconds: 0,
                action: PostQueueAction::None,
                cancelled: true,
            });
        }
    }

    pub async fn tick_once(&self) -> Result<()> {
        let now = Local::now();
        let now_minutes = (now.hour() * 60 + now.minute()) as u16;
        let weekday_sun0 = now.weekday().num_days_from_sunday() as u8;

        let queues = self.manager.database().list_queues()?;
        for mut queue in queues {
            if queue.enabled_schedule {
                let should_run = is_within_schedule_window(
                    now_minutes,
                    weekday_sun0,
                    queue.start_time.as_deref(),
                    queue.stop_time.as_deref(),
                    &queue.active_days,
                );
                if should_run && !queue.is_running {
                    queue.is_running = true;
                    self.manager.database().save_queue(&queue)?;
                } else if !should_run && queue.is_running {
                    self.stop_queue(&queue.id).await?;
                    continue;
                }
            }

            if queue.is_running {
                self.advance_running_queue(&mut queue).await?;
            }
        }
        Ok(())
    }

    async fn advance_running_queue(&self, queue: &mut DownloadQueue) -> Result<()> {
        if queue.task_ids.is_empty() {
            return Ok(());
        }

        let mut active_count = 0u16;
        let mut pending_ids = Vec::new();
        let mut completed_count = 0usize;
        let mut valid_task_count = 0usize;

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
                    TaskStatus::Queued | TaskStatus::Paused => {
                        pending_ids.push(tid.clone());
                    }
                    TaskStatus::Completed => {
                        completed_count += 1;
                    }
                    TaskStatus::Failed => {}
                }
            }
        }

        let max_slots = queue.max_concurrent.max(1);
        for tid in pending_ids {
            if active_count >= max_slots {
                break;
            }
            if self.manager.resume_download(&tid).await.is_ok() {
                active_count += 1;
            }
        }

        // All tasks in queue finished -> execute post-queue action once
        if valid_task_count > 0 && completed_count == valid_task_count {
            queue.is_running = false;
            self.manager.database().save_queue(queue)?;
            self.trigger_post_action(queue.post_action);
        }

        Ok(())
    }

    fn trigger_post_action(&self, action: PostQueueAction) {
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
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    match action {
                        PostQueueAction::Shutdown => {
                            let _ = Command::new("shutdown")
                                .args(["/s", "/t", "5"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        PostQueueAction::Sleep => {
                            let _ = Command::new("rundll32.exe")
                                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        _ => {}
                    }
                }
            }
            active_flag.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // Overnight 23:00..06:00
        assert!(is_within_schedule_window(
            23 * 60 + 30,
            2,
            Some("23:00"),
            Some("06:00"),
            &all_days
        ));
        assert!(is_within_schedule_window(
            2 * 60 + 15,
            3,
            Some("23:00"),
            Some("06:00"),
            &all_days
        ));
        assert!(!is_within_schedule_window(
            14 * 60,
            3,
            Some("23:00"),
            Some("06:00"),
            &all_days
        ));
    }
}
