use crate::models::{
    generate_rpc_token, AppSettings, DownloadQueue, DownloadTaskSnapshot, PostQueueAction,
    LEGACY_STATIC_RPC_TOKEN,
};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const SCHEMA_VERSION: i32 = 2;

fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cookie"
            | "authorization"
            | "proxy-authorization"
            | "x-auth"
            | "x-auth-token"
            | "x-api-key"
            | "x-access-token"
            | "x-csrf-token"
            | "x-xsrf-token"
            | "api-key"
            | "apikey"
    ) || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("auth")
}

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
            PRAGMA secure_delete = ON;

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

        let current_ver: i32 = conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))
            .unwrap_or(0);
        if current_ver < SCHEMA_VERSION {
            let _ = conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"));
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Loads `AppSettings` from row `id = 1`. If empty or corrupt, initializes `AppSettings::default()`.
    /// Automatically rotates legacy hardcoded or blank RPC tokens to a fresh 256-bit random token.
    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock();
        let existing: Option<String> = conn
            .query_row("SELECT json FROM app_settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .context("Failed to query app_settings")?;

        if let Some(raw_json) = existing {
            match serde_json::from_str::<AppSettings>(&raw_json) {
                Ok(mut settings) => {
                    let mut needs_save = false;
                    let trimmed = settings.rpc_token.trim();
                    if trimmed.is_empty() || trimmed == LEGACY_STATIC_RPC_TOKEN {
                        settings.rpc_token = generate_rpc_token();
                        needs_save = true;
                    }
                    if settings.rpc_port < 1024 {
                        settings.rpc_port = 46890;
                        needs_save = true;
                    }
                    if needs_save {
                        if let Ok(json) = serde_json::to_string(&settings) {
                            let _ = conn.execute(
                                "INSERT INTO app_settings (id, json) VALUES (1, ?1)
                                 ON CONFLICT(id) DO UPDATE SET json = excluded.json",
                                params![json],
                            );
                        }
                    }
                    return Ok(settings);
                }
                Err(err) => {
                    tracing::error!(
                        "Corrupt AppSettings row in SQLite ({}); resetting to safe defaults",
                        err
                    );
                }
            }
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

    /// Scrubs sensitive cookies and auth/token custom headers for `task_id` upon task completion.
    pub fn clear_sensitive_credentials(&self, task_id: &str) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin transaction for clear_sensitive_credentials")?;

        let existing_headers: Option<Option<String>> = tx
            .query_row(
                "SELECT custom_headers_json FROM task_credentials WHERE task_id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .optional()
            .context("Failed to read task_credentials for scrubbing")?;

        if let Some(headers_opt) = existing_headers {
            let remaining: HashMap<String, String> = headers_opt
                .and_then(|raw| serde_json::from_str::<HashMap<String, String>>(&raw).ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|(k, _)| !is_sensitive_header_name(k))
                .collect();

            if remaining.is_empty() {
                tx.execute(
                    "DELETE FROM task_credentials WHERE task_id = ?1",
                    params![task_id],
                )
                .context("Failed to delete scrubbed task_credentials row")?;
            } else {
                let sanitized_json = serde_json::to_string(&remaining)
                    .context("Failed to serialize scrubbed custom_headers")?;
                tx.execute(
                    "UPDATE task_credentials SET cookies = NULL, custom_headers_json = ?2 WHERE task_id = ?1",
                    params![task_id, sanitized_json],
                )
                .context("Failed to update scrubbed task_credentials")?;
            }
        }

        tx.commit()
            .context("Failed to commit clear_sensitive_credentials")?;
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
            match serde_json::from_str::<DownloadTaskSnapshot>(&json) {
                Ok(snapshot) => tasks.push(snapshot),
                Err(err) => {
                    tracing::error!("Skipping corrupt task snapshot row in SQLite: {}", err);
                }
            }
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
            match serde_json::from_str::<DownloadQueue>(&json) {
                Ok(q) => queues.push(q),
                Err(err) => {
                    tracing::error!("Skipping corrupt queue row in SQLite: {}", err);
                }
            }
        }
        Ok(queues)
    }

    fn ensure_default_queues_tx(tx: &rusqlite::Transaction<'_>) -> Result<()> {
        let count: i64 = tx
            .query_row("SELECT COUNT(*) FROM queues", [], |row| row.get(0))
            .context("Failed to count queues")?;
        if count == 0 {
            for queue in Self::default_queues() {
                let json =
                    serde_json::to_string(&queue).context("Failed to serialize default queue")?;
                tx.execute(
                    "INSERT INTO queues (id, queue_json) VALUES (?1, ?2)",
                    params![queue.id, json],
                )
                .context("Failed to insert default queue")?;
            }
        }
        Ok(())
    }

    /// Atomically appends `task_id` to `queue_id.task_ids` inside a single SQLite transaction.
    pub fn attach_task_to_queue(&self, queue_id: &str, task_id: &str) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin transaction for attach_task_to_queue")?;
        Self::ensure_default_queues_tx(&tx)?;

        let existing: Option<String> = tx
            .query_row(
                "SELECT queue_json FROM queues WHERE id = ?1",
                params![queue_id],
                |r| r.get(0),
            )
            .optional()
            .context("Failed to query queue in attach_task_to_queue")?;

        if let Some(raw) = existing {
            let mut queue: DownloadQueue =
                serde_json::from_str(&raw).context("Failed to deserialize queue")?;
            if !queue.task_ids.iter().any(|id| id == task_id) {
                queue.task_ids.push(task_id.to_string());
                let updated_json =
                    serde_json::to_string(&queue).context("Failed to serialize queue")?;
                tx.execute(
                    "UPDATE queues SET queue_json = ?2 WHERE id = ?1",
                    params![queue.id, updated_json],
                )
                .context("Failed to update queue in attach_task_to_queue")?;
            }
        }
        tx.commit()
            .context("Failed to commit attach_task_to_queue")?;
        Ok(())
    }

    /// Atomically removes `task_id` from all queues inside a single SQLite transaction.
    pub fn detach_task_from_queues(&self, task_id: &str) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin transaction for detach_task_from_queues")?;

        let rows: Vec<(String, String)> = {
            let mut stmt = tx
                .prepare("SELECT id, queue_json FROM queues")
                .context("Failed to prepare detach_task_from_queues")?;
            let iter = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .context("Failed to query queues for detach")?;
            iter.filter_map(|r| r.ok()).collect()
        };

        for (qid, raw) in rows {
            if let Ok(mut q) = serde_json::from_str::<DownloadQueue>(&raw) {
                let before = q.task_ids.len();
                q.task_ids.retain(|id| id != task_id);
                if q.task_ids.len() != before {
                    if let Ok(updated_json) = serde_json::to_string(&q) {
                        let _ = tx.execute(
                            "UPDATE queues SET queue_json = ?2 WHERE id = ?1",
                            params![qid, updated_json],
                        );
                    }
                }
            }
        }

        tx.commit()
            .context("Failed to commit detach_task_from_queues")?;
        Ok(())
    }

    /// Atomically updates ONLY `is_running` on a queue so concurrent `task_ids` / schedule edits
    /// are never clobbered by background scheduler ticks.
    pub fn set_queue_running(&self, queue_id: &str, is_running: bool) -> Result<Option<DownloadQueue>> {
        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin transaction for set_queue_running")?;
        Self::ensure_default_queues_tx(&tx)?;

        let existing: Option<String> = tx
            .query_row(
                "SELECT queue_json FROM queues WHERE id = ?1",
                params![queue_id],
                |r| r.get(0),
            )
            .optional()
            .context("Failed to query queue in set_queue_running")?;

        let updated = if let Some(raw) = existing {
            let mut queue: DownloadQueue =
                serde_json::from_str(&raw).context("Failed to deserialize queue")?;
            if queue.is_running != is_running {
                queue.is_running = is_running;
                let updated_json =
                    serde_json::to_string(&queue).context("Failed to serialize queue")?;
                tx.execute(
                    "UPDATE queues SET queue_json = ?2 WHERE id = ?1",
                    params![queue.id, updated_json],
                )
                .context("Failed to update queue running state")?;
            }
            Some(queue)
        } else {
            None
        };

        tx.commit().context("Failed to commit set_queue_running")?;
        Ok(updated)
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
            audio_only: false,
            embed_subtitles: false,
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
        headers.insert("Authorization".to_string(), "Bearer jwt".to_string());
        headers.insert("X-Client".to_string(), "MinStudio".to_string());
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

        // Scrubbing upon completion strips cookies AND sensitive auth headers while preserving harmless headers
        db.clear_sensitive_credentials("task-1").unwrap();
        let (scrubbed_cookies, remaining_headers) = db.load_task_credentials("task-1").unwrap();
        assert!(scrubbed_cookies.is_none());
        let rem = remaining_headers.expect("non-sensitive header should remain");
        assert!(!rem.contains_key("X-Auth"));
        assert!(!rem.contains_key("Authorization"));
        assert_eq!(rem.get("X-Client").map(String::as_str), Some("MinStudio"));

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
