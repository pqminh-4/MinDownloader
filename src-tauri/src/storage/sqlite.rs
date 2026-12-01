use crate::models::{AppSettings, DownloadQueue, DownloadTaskSnapshot, PostQueueAction};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Thread-safe SQLite WAL persistence handle for Min Downloader.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens (or creates) a SQLite database at `db_path` configured with WAL mode.
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).with_context(|| {
                    format!("Failed to create database directory: {}", parent.display())
                })?;
            }
        }

        let conn = Connection::open(db_path)
            .with_context(|| format!("Failed to open SQLite database at {}", db_path.display()))?;

        Self::init_connection(conn)
    }

    /// Opens an isolated in-memory SQLite database (primarily for automated tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().context("Failed to open in-memory SQLite database")?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))
            .context("Failed to configure SQLite busy_timeout")?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS app_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                snapshot_json TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tasks_created_at_ms
                ON tasks(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS task_credentials (
                task_id TEXT PRIMARY KEY,
                cookies TEXT,
                custom_headers_json TEXT,
                FOREIGN KEY(task_id) REFERENCES tasks(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS queues (
                id TEXT PRIMARY KEY,
                queue_json TEXT NOT NULL
            );
            ",
        )
        .context("Failed to initialize SQLite schema and WAL pragmas")?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Loads `AppSettings` from row `id = 1`. If empty, initializes and persists `AppSettings::default()`.
    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock();
        let existing: Option<String> = conn
            .query_row("SELECT json FROM app_settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .context("Failed to query app_settings")?;

        if let Some(raw_json) = existing {
            let settings: AppSettings =
                serde_json::from_str(&raw_json).context("Failed to deserialize AppSettings")?;
            return Ok(settings);
        }

        let defaults = AppSettings::default();
        let json = serde_json::to_string(&defaults).context("Failed to serialize AppSettings")?;
        conn.execute(
            "INSERT INTO app_settings (id, json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![json],
        )
        .context("Failed to persist default AppSettings")?;

        Ok(defaults)
    }

    /// Saves `AppSettings` into row `id = 1`.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(settings).context("Failed to serialize AppSettings")?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO app_settings (id, json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![json],
        )
        .context("Failed to save AppSettings")?;
        Ok(())
    }

    /// Inserts or updates a task snapshot and (when provided) its associated credentials/headers.
    /// Passing `None` for `cookies` or `custom_headers` preserves any previously stored values
    /// so periodic progress updates do not clobber resume credentials; use `clear_sensitive_credentials`
    /// to scrub cookies upon completion.
    pub fn upsert_task(
        &self,
        task: &DownloadTaskSnapshot,
        cookies: Option<&str>,
        custom_headers: Option<&HashMap<String, String>>,
    ) -> Result<()> {
        let snapshot_json =
            serde_json::to_string(task).context("Failed to serialize DownloadTaskSnapshot")?;
        let headers_json = match custom_headers {
            Some(h) => Some(serde_json::to_string(h).context("Failed to serialize custom_headers")?),
            None => None,
        };

        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for upsert_task")?;

        tx.execute(
            "INSERT INTO tasks (id, snapshot_json, created_at_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET
                snapshot_json = excluded.snapshot_json,
                created_at_ms = excluded.created_at_ms",
            params![task.id, snapshot_json, task.created_at_ms],
        )
        .context("Failed to upsert task row")?;

        match (cookies, headers_json.as_deref()) {
            (Some(c), Some(h)) => {
                tx.execute(
                    "INSERT INTO task_credentials (task_id, cookies, custom_headers_json)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(task_id) DO UPDATE SET
                        cookies = excluded.cookies,
                        custom_headers_json = excluded.custom_headers_json",
                    params![task.id, c, h],
                )
                .context("Failed to upsert task_credentials")?;
            }
            (Some(c), None) => {
                tx.execute(
                    "INSERT INTO task_credentials (task_id, cookies, custom_headers_json)
                     VALUES (?1, ?2, NULL)
                     ON CONFLICT(task_id) DO UPDATE SET
                        cookies = excluded.cookies",
                    params![task.id, c],
                )
                .context("Failed to upsert task cookies")?;
            }
            (None, Some(h)) => {
                tx.execute(
                    "INSERT INTO task_credentials (task_id, cookies, custom_headers_json)
                     VALUES (?1, NULL, ?2)
                     ON CONFLICT(task_id) DO UPDATE SET
                        custom_headers_json = excluded.custom_headers_json",
                    params![task.id, h],
                )
                .context("Failed to upsert task custom_headers")?;
            }
            (None, None) => {}
        }

        tx.commit()
            .context("Failed to commit upsert_task transaction")?;
        Ok(())
    }

    /// Scrubs sensitive cookies for `task_id` upon task completion.
    pub fn clear_sensitive_credentials(&self, task_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE task_credentials SET cookies = NULL WHERE task_id = ?1",
            params![task_id],
        )
        .context("Failed to clear sensitive credentials")?;
        Ok(())
    }

    /// Loads stored `(cookies, custom_headers)` for `task_id`.
    pub fn load_task_credentials(
        &self,
        task_id: &str,
    ) -> Result<(Option<String>, Option<HashMap<String, String>>)> {
        let conn = self.conn.lock();
        let row: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT cookies, custom_headers_json FROM task_credentials WHERE task_id = ?1",
                params![task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .context("Failed to query task_credentials")?;

        match row {
            None => Ok((None, None)),
            Some((cookies, headers_raw)) => {
                let headers = match headers_raw {
                    Some(raw) => Some(
                        serde_json::from_str::<HashMap<String, String>>(&raw)
                            .context("Failed to deserialize custom_headers_json")?,
                    ),
                    None => None,
                };
                Ok((cookies, headers))
            }
        }
    }

    /// Loads a single task snapshot by ID.
    pub fn load_task(&self, task_id: &str) -> Result<Option<DownloadTaskSnapshot>> {
        let conn = self.conn.lock();
        let raw: Option<String> = conn
            .query_row(
                "SELECT snapshot_json FROM tasks WHERE id = ?1",
                params![task_id],
                |row| row.get(0),
            )
            .optional()
            .context("Failed to query task by id")?;

        match raw {
            Some(json) => {
                let snapshot = serde_json::from_str(&json)
                    .context("Failed to deserialize DownloadTaskSnapshot")?;
                Ok(Some(snapshot))
            }
            None => Ok(None),
        }
    }

    /// Loads all persisted tasks ordered by `created_at_ms DESC`.
    pub fn load_all_tasks(&self) -> Result<Vec<DownloadTaskSnapshot>> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT snapshot_json FROM tasks ORDER BY created_at_ms DESC, rowid DESC")
            .context("Failed to prepare load_all_tasks query")?;

        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .context("Failed to query tasks")?;

        let mut tasks = Vec::new();
        for row in rows {
            let json = row.context("Failed to read snapshot_json row")?;
            let snapshot: DownloadTaskSnapshot =
                serde_json::from_str(&json).context("Failed to deserialize task snapshot")?;
            tasks.push(snapshot);
        }
        Ok(tasks)
    }

    /// Deletes a task (and cascades deletion to `task_credentials`).
    pub fn delete_task(&self, task_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM tasks WHERE id = ?1", params![task_id])
            .context("Failed to delete task")?;
        Ok(())
    }

    /// Lists all download queues. Seeds `"main-queue"` and `"night-queue"` if the table is empty.
    pub fn list_queues(&self) -> Result<Vec<DownloadQueue>> {
        let mut conn = self.conn.lock();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queues", [], |row| row.get(0))
            .context("Failed to count queues")?;

        if count == 0 {
            let defaults = Self::default_queues();
            let tx = conn
                .transaction()
                .context("Failed to begin transaction to seed default queues")?;
            for queue in &defaults {
                let json =
                    serde_json::to_string(queue).context("Failed to serialize default queue")?;
                tx.execute(
                    "INSERT INTO queues (id, queue_json) VALUES (?1, ?2)",
                    params![queue.id, json],
                )
                .context("Failed to insert default queue")?;
            }
            tx.commit().context("Failed to commit default queues")?;
            return Ok(defaults);
        }

        let mut stmt = conn
            .prepare(
                "SELECT queue_json FROM queues
                 ORDER BY CASE
                    WHEN id = 'main-queue' THEN 0
                    WHEN id = 'night-queue' THEN 1
                    ELSE 2
                 END, id ASC",
            )
            .context("Failed to prepare list_queues query")?;

        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .context("Failed to query queues")?;

        let mut queues = Vec::new();
        for row in rows {
            let json = row.context("Failed to read queue_json row")?;
            let q: DownloadQueue =
                serde_json::from_str(&json).context("Failed to deserialize DownloadQueue")?;
            queues.push(q);
        }
        Ok(queues)
    }

    /// Gets a single queue by ID (after ensuring default queues exist).
    pub fn get_queue(&self, queue_id: &str) -> Result<Option<DownloadQueue>> {
        let queues = self.list_queues()?;
        Ok(queues.into_iter().find(|q| q.id == queue_id))
    }

    /// Inserts or updates a `DownloadQueue`.
    pub fn save_queue(&self, queue: &DownloadQueue) -> Result<()> {
        let json = serde_json::to_string(queue).context("Failed to serialize DownloadQueue")?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO queues (id, queue_json) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET queue_json = excluded.queue_json",
            params![queue.id, json],
        )
        .context("Failed to save queue")?;
        Ok(())
    }

    /// Deletes a `DownloadQueue` by ID.
    pub fn delete_queue(&self, queue_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM queues WHERE id = ?1", params![queue_id])
            .context("Failed to delete queue")?;
        Ok(())
    }

    fn default_queues() -> Vec<DownloadQueue> {
        vec![
            DownloadQueue {
                id: "main-queue".to_string(),
                name: "Hàng đợi Chính".to_string(),
                max_concurrent: 4,
                speed_limit_bps: None,
                start_time: None,
                stop_time: None,
                active_days: vec![0, 1, 2, 3, 4, 5, 6],
                enabled_schedule: false,
                post_action: PostQueueAction::None,
                is_running: false,
                task_ids: Vec::new(),
            },
            DownloadQueue {
                id: "night-queue".to_string(),
                name: "Tải đêm (00:00 - 06:00)".to_string(),
                max_concurrent: 4,
                speed_limit_bps: None,
                start_time: Some("00:00".to_string()),
                stop_time: Some("06:00".to_string()),
                active_days: vec![0, 1, 2, 3, 4, 5, 6],
                enabled_schedule: false,
                post_action: PostQueueAction::None,
                is_running: false,
                task_ids: Vec::new(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DownloadCategory, SegmentSnapshot, SegmentState, TaskStatus};
    use tempfile::tempdir;

    fn sample_task(id: &str, created_at_ms: i64) -> DownloadTaskSnapshot {
        DownloadTaskSnapshot {
            id: id.to_string(),
            url: format!("https://example.com/{id}.iso"),
            final_url: Some(format!("https://cdn.example.com/{id}.iso")),
            file_name: format!("{id}.iso"),
            save_dir: "C:\\Downloads".to_string(),
            category: DownloadCategory::Programs,
            total_bytes: Some(10_485_760),
            downloaded_bytes: 5_242_880,
            speed_bps: 0,
            eta_seconds: None,
            resumable: true,
            status: TaskStatus::Paused,
            queue_id: Some("main-queue".to_string()),
            active_connections: 0,
            max_connections: 8,
            segments: vec![SegmentSnapshot {
                index: 0,
                start_byte: 0,
                current_byte: 5_242_880,
                end_byte: 10_485_759,
                speed_bps: 0,
                state: SegmentState::Idle,
                was_split: false,
            }],
            speed_limit_bps: None,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: false,
            media_format_id: None,
            etag: Some("\"etag-1\"".to_string()),
            last_modified: None,
            referer: Some("https://example.com".to_string()),
            user_agent: None,
            error_message: None,
            created_at_ms,
            completed_at_ms: None,
        }
    }

    #[test]
    fn test_wal_settings_tasks_credentials_and_queues() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("min_downloader.db");
        let db = Database::open(&db_path).unwrap();

        // 1. Verify WAL journal mode on file-backed DB
        {
            let conn = db.conn.lock();
            let mode: String = conn
                .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
                .unwrap();
            assert_eq!(mode.to_ascii_lowercase(), "wal");
        }

        // 2. Settings default & update persistence
        let mut settings = db.load_settings().unwrap();
        assert_eq!(settings.default_max_connections, 16);
        settings.default_max_connections = 24;
        settings.speed_limiter_enabled = true;
        settings.global_speed_limit_bps = Some(2_097_152);
        db.save_settings(&settings).unwrap();

        let reloaded = db.load_settings().unwrap();
        assert_eq!(reloaded.default_max_connections, 24);
        assert_eq!(reloaded.global_speed_limit_bps, Some(2_097_152));

        // 3. Task CRUD + Credentials preservation & scrubbing + Cascade delete
        let mut headers = HashMap::new();
        headers.insert("X-Auth".to_string(), "Bearer secret".to_string());
        let mut t1 = sample_task("task-1", 1_000);
        db.upsert_task(&t1, Some("session=xyz"), Some(&headers))
            .unwrap();

        // Progress update with (None, None) must NOT wipe existing credentials
        t1.downloaded_bytes = 8_000_000;
        db.upsert_task(&t1, None, None).unwrap();

        let (cookies, loaded_headers) = db.load_task_credentials("task-1").unwrap();
        assert_eq!(cookies.as_deref(), Some("session=xyz"));
        assert_eq!(
            loaded_headers.unwrap().get("X-Auth").map(String::as_str),
            Some("Bearer secret")
        );

        // Scrubbing cookies upon completion preserves non-cookie custom headers
        db.clear_sensitive_credentials("task-1").unwrap();
        let (scrubbed_cookies, remaining_headers) = db.load_task_credentials("task-1").unwrap();
        assert!(scrubbed_cookies.is_none());
        assert!(remaining_headers.is_some());

        let t2 = sample_task("task-2", 2_000);
        db.upsert_task(&t2, None, None).unwrap();
        let all = db.load_all_tasks().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "task-2");
        assert_eq!(all[1].id, "task-1");
        assert_eq!(all[1].downloaded_bytes, 8_000_000);

        // Cascade delete removes credentials row too
        db.delete_task("task-1").unwrap();
        assert_eq!(db.load_all_tasks().unwrap().len(), 1);
        assert_eq!(db.load_task_credentials("task-1").unwrap(), (None, None));

        // 4. Default queue seeding & queue CRUD
        let queues = db.list_queues().unwrap();
        assert_eq!(queues.len(), 2);
        assert_eq!(queues[0].id, "main-queue");
        assert_eq!(queues[0].name, "Hàng đợi Chính");
        assert_eq!(queues[0].max_concurrent, 4);
        assert_eq!(queues[1].id, "night-queue");
        assert_eq!(queues[1].name, "Tải đêm (00:00 - 06:00)");
        assert_eq!(queues[1].start_time.as_deref(), Some("00:00"));
        assert_eq!(queues[1].stop_time.as_deref(), Some("06:00"));
        assert_eq!(queues[1].active_days, vec![0, 1, 2, 3, 4, 5, 6]);
        assert!(!queues[1].enabled_schedule);

        let custom_q = DownloadQueue {
            id: "custom-queue".to_string(),
            name: "Custom Queue".to_string(),
            max_concurrent: 2,
            speed_limit_bps: Some(500_000),
            start_time: None,
            stop_time: None,
            active_days: vec![1, 2, 3, 4, 5],
            enabled_schedule: false,
            post_action: PostQueueAction::Notify,
            is_running: true,
            task_ids: vec!["task-2".to_string()],
        };
        db.save_queue(&custom_q).unwrap();
        assert_eq!(db.list_queues().unwrap().len(), 3);
        db.delete_queue("custom-queue").unwrap();
        assert_eq!(db.list_queues().unwrap().len(), 2);
    }
}
