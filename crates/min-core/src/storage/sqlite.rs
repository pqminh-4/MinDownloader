use crate::models::{
    generate_rpc_token, AppSettings, DownloadQueue, DownloadTaskSnapshot, PostQueueAction,
    LEGACY_STATIC_RPC_TOKEN,
};
use crate::win_native::{protect_secret_string, unprotect_secret_string};
use anyhow::{bail, Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const SCHEMA_VERSION: i32 = 3;

fn is_sensitive_header_name(name: &str) -> bool {
    crate::engine::probe::is_auth_sensitive_header(name)
}

fn protect_settings_secrets(settings: &AppSettings) -> AppSettings {
    let mut copy = settings.clone();
    if !copy.rpc_token.is_empty() {
        copy.rpc_token = protect_secret_string(&copy.rpc_token);
    }
    if let Some(ref pwd) = copy.proxy.password {
        if !pwd.is_empty() {
            copy.proxy.password = Some(protect_secret_string(pwd));
        }
    }
    for rule in &mut copy.site_rules {
        if let Some(ref pwd) = rule.password {
            if !pwd.is_empty() {
                rule.password = Some(protect_secret_string(pwd));
            }
        }
        if let Some(ref mut headers) = rule.custom_headers {
            for (k, v) in headers.iter_mut() {
                if is_sensitive_header_name(k) && !v.is_empty() {
                    *v = protect_secret_string(v);
                }
            }
        }
    }
    copy
}

fn unprotect_settings_secrets(settings: &mut AppSettings) {
    if !settings.rpc_token.is_empty() {
        if let Some(plain) = unprotect_secret_string(&settings.rpc_token) {
            settings.rpc_token = plain;
        }
    }
    if let Some(ref pwd) = settings.proxy.password {
        if !pwd.is_empty() {
            settings.proxy.password = unprotect_secret_string(pwd);
        }
    }
    for rule in &mut settings.site_rules {
        if let Some(ref pwd) = rule.password {
            if !pwd.is_empty() {
                rule.password = unprotect_secret_string(pwd);
            }
        }
        if let Some(ref mut headers) = rule.custom_headers {
            for (k, v) in headers.iter_mut() {
                if is_sensitive_header_name(k) && !v.is_empty() {
                    if let Some(plain) = unprotect_secret_string(v) {
                        *v = plain;
                    }
                }
            }
        }
    }
}

pub type TaskCredentials = (Option<String>, Option<HashMap<String, String>>);

/// Thread-safe SQLite WAL persistence handle for Min Downloader.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    db_path: Option<std::path::PathBuf>,
}

impl Database {
    /// Opens (or creates) a SQLite database at `db_path` configured with WAL mode and schema migrations.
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

        Self::init_connection(conn, Some(db_path.to_path_buf()))
    }

    /// Opens an isolated in-memory SQLite database (primarily for automated tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().context("Failed to open in-memory SQLite database")?;
        Self::init_connection(conn, None)
    }

    fn init_connection(conn: Connection, db_path: Option<std::path::PathBuf>) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))
            .context("Failed to configure SQLite busy_timeout")?;

        let current_ver: i32 = conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))
            .unwrap_or(0);
        if current_ver > SCHEMA_VERSION {
            bail!(
                "Database schema version {} is newer than supported version {}; refusing downgrade to prevent data loss.",
                current_ver,
                SCHEMA_VERSION
            );
        }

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

        // Migration v3: Add normalized indexed columns to `tasks` for fast queries & dedup
        if current_ver < 3 {
            let mut existing_cols = Vec::new();
            if let Ok(mut stmt) = conn.prepare("PRAGMA table_info(tasks);") {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
                    for c in rows.flatten() {
                        existing_cols.push(c.to_ascii_lowercase());
                    }
                }
            }
            for (col, def) in [
                ("url", "TEXT"),
                ("status", "TEXT"),
                ("queue_id", "TEXT"),
                ("category", "TEXT"),
            ] {
                if !existing_cols.iter().any(|c| c == col) {
                    if let Err(err) = conn.execute(&format!("ALTER TABLE tasks ADD COLUMN {col} {def};"), []) {
                        if !err.to_string().to_ascii_lowercase().contains("duplicate column") {
                            return Err(err).with_context(|| format!("SQLite migration v3 failed adding column {col}"));
                        }
                    }
                }
            }
            conn.execute_batch(
                "
                CREATE INDEX IF NOT EXISTS idx_tasks_url ON tasks(url);
                CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
                CREATE INDEX IF NOT EXISTS idx_tasks_queue_id ON tasks(queue_id);
                ",
            )
            .context("SQLite migration v3 failed creating task indexes")?;
        }

        if current_ver < SCHEMA_VERSION {
            conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
                .context("Failed to update SQLite schema user_version")?;
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        })
    }

    /// Loads `AppSettings` from row `id = 1`. Automatically decrypts DPAPI secrets and rotates legacy RPC tokens.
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
                    unprotect_settings_secrets(&mut settings);
                    let mut needs_save = false;
                    let trimmed = settings.rpc_token.trim();
                    if trimmed.is_empty()
                        || trimmed == LEGACY_STATIC_RPC_TOKEN
                        || trimmed.starts_with(crate::win_native::DPAPI_PREFIX)
                    {
                        settings.rpc_token = generate_rpc_token();
                        needs_save = true;
                    }
                    if settings.rpc_port < 1024 {
                        settings.rpc_port = 46890;
                        needs_save = true;
                    }
                    if needs_save {
                        let protected = protect_settings_secrets(&settings);
                        if let Ok(json) = serde_json::to_string(&protected) {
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
                        "Corrupt AppSettings row in SQLite ({}); backing up raw JSON and resetting to safe defaults",
                        err
                    );
                    if let Some(ref db_p) = self.db_path {
                        if let Some(parent) = db_p.parent() {
                            let ts = chrono::Utc::now().timestamp();
                            let backup_corrupt =
                                parent.join(format!("app_settings_corrupt_{ts}.json"));
                            let _ = std::fs::write(&backup_corrupt, raw_json.as_bytes());
                        }
                    }
                }
            }
        }

        let defaults = AppSettings::default();
        let protected = protect_settings_secrets(&defaults);
        let json = serde_json::to_string(&protected).context("Failed to serialize AppSettings")?;
        conn.execute(
            "INSERT INTO app_settings (id, json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![json],
        )
        .context("Failed to persist default AppSettings")?;

        Ok(defaults)
    }

    /// Saves `AppSettings` into row `id = 1` (encrypting proxy & site-rule passwords via DPAPI).
    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let protected = protect_settings_secrets(settings);
        let json = serde_json::to_string(&protected).context("Failed to serialize AppSettings")?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO app_settings (id, json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![json],
        )
        .context("Failed to save AppSettings")?;
        Ok(())
    }

    /// Inserts or updates a task snapshot and (when provided) its DPAPI-encrypted credentials/headers.
    pub fn upsert_task(
        &self,
        task: &DownloadTaskSnapshot,
        cookies: Option<&str>,
        custom_headers: Option<&HashMap<String, String>>,
    ) -> Result<()> {
        let snapshot_json =
            serde_json::to_string(task).context("Failed to serialize DownloadTaskSnapshot")?;
        let protected_cookies = cookies.map(protect_secret_string);
        let protected_headers_json = match custom_headers {
            Some(h) => {
                let raw = serde_json::to_string(h).context("Failed to serialize custom_headers")?;
                Some(protect_secret_string(&raw))
            }
            None => None,
        };
        let status_str = serde_json::to_string(&task.status)
            .unwrap_or_default()
            .trim_matches('"')
            .to_string();
        let cat_str = serde_json::to_string(&task.category)
            .unwrap_or_default()
            .trim_matches('"')
            .to_string();

        let mut conn = self.conn.lock();
        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for upsert_task")?;

        tx.execute(
            "INSERT INTO tasks (id, snapshot_json, created_at_ms, url, status, queue_id, category)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                snapshot_json = excluded.snapshot_json,
                created_at_ms = excluded.created_at_ms,
                url = excluded.url,
                status = excluded.status,
                queue_id = excluded.queue_id,
                category = excluded.category",
            params![
                task.id,
                snapshot_json,
                task.created_at_ms,
                task.url,
                status_str,
                task.queue_id,
                cat_str
            ],
        )
        .context("Failed to upsert task row")?;

        match (protected_cookies.as_deref(), protected_headers_json.as_deref()) {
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

    /// Explicitly overwrites (or clears) cookies & sensitive headers for `task_id` (used by cross-origin Refresh URL).
    pub fn replace_task_credentials(
        &self,
        task_id: &str,
        cookies: Option<&str>,
        custom_headers: Option<&HashMap<String, String>>,
    ) -> Result<()> {
        let protected_cookies = cookies.filter(|s| !s.trim().is_empty()).map(protect_secret_string);
        let protected_headers = match custom_headers {
            Some(h) if !h.is_empty() => {
                let raw = serde_json::to_string(h).context("Failed to serialize custom_headers")?;
                Some(protect_secret_string(&raw))
            }
            _ => None,
        };

        let conn = self.conn.lock();
        if protected_cookies.is_none() && protected_headers.is_none() {
            conn.execute(
                "DELETE FROM task_credentials WHERE task_id = ?1",
                params![task_id],
            )?;
        } else {
            conn.execute(
                "INSERT INTO task_credentials (task_id, cookies, custom_headers_json)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(task_id) DO UPDATE SET
                    cookies = excluded.cookies,
                    custom_headers_json = excluded.custom_headers_json",
                params![task_id, protected_cookies, protected_headers],
            )?;
        }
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
                .and_then(|raw| unprotect_secret_string(&raw))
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
                let protected = protect_secret_string(&sanitized_json);
                tx.execute(
                    "UPDATE task_credentials SET cookies = NULL, custom_headers_json = ?2 WHERE task_id = ?1",
                    params![task_id, protected],
                )
                .context("Failed to update scrubbed task_credentials")?;
            }
        }

        tx.commit()
            .context("Failed to commit clear_sensitive_credentials")?;
        Ok(())
    }

    /// Loads stored `(cookies, custom_headers)` for `task_id`, transparently decrypting DPAPI blobs.
    /// Resilient against corrupt JSON rows (logs warning & returns None instead of failing the task).
    pub fn load_task_credentials(&self, task_id: &str) -> Result<TaskCredentials> {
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
            Some((cookies_raw, headers_raw)) => {
                let cookies = cookies_raw.and_then(|c| unprotect_secret_string(&c));
                let headers = headers_raw.and_then(|raw| {
                    let plain = unprotect_secret_string(&raw)?;
                    match serde_json::from_str::<HashMap<String, String>>(&plain) {
                        Ok(h) => Some(h),
                        Err(err) => {
                            tracing::warn!(
                                "Ignoring corrupt custom_headers_json for task {task_id}: {err}"
                            );
                            None
                        }
                    }
                });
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

    /// Resets `is_running = false` on all queues at startup so stale flags from unclean exits never auto-start tasks.
    pub fn reset_all_queues_not_running(&self) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let rows: Vec<(String, String)> = {
            let mut stmt = tx.prepare("SELECT id, queue_json FROM queues")?;
            let iter = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            iter.filter_map(|r| r.ok()).collect()
        };
        for (qid, raw) in rows {
            if let Ok(mut q) = serde_json::from_str::<DownloadQueue>(&raw) {
                if q.is_running {
                    q.is_running = false;
                    if let Ok(json) = serde_json::to_string(&q) {
                        let _ = tx.execute(
                            "UPDATE queues SET queue_json = ?2 WHERE id = ?1",
                            params![qid, json],
                        );
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Atomically saves queue metadata (name, limits, schedule, post_action) while preserving live `is_running`
    /// and `task_ids` if the queue already exists (prevents UI Save from clobbering background changes).
    pub fn update_queue_metadata(&self, incoming: &DownloadQueue) -> Result<DownloadQueue> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        Self::ensure_default_queues_tx(&tx)?;

        let existing: Option<String> = tx
            .query_row(
                "SELECT queue_json FROM queues WHERE id = ?1",
                params![incoming.id],
                |r| r.get(0),
            )
            .optional()?;

        let merged = if let Some(raw) = existing {
            if let Ok(mut cur) = serde_json::from_str::<DownloadQueue>(&raw) {
                cur.name = incoming.name.clone();
                cur.max_concurrent = incoming.max_concurrent;
                cur.speed_limit_bps = incoming.speed_limit_bps;
                cur.start_time = incoming.start_time.clone();
                cur.stop_time = incoming.stop_time.clone();
                cur.active_days = incoming.active_days.clone();
                cur.enabled_schedule = incoming.enabled_schedule;
                cur.post_action = incoming.post_action;
                cur
            } else {
                incoming.clone()
            }
        } else {
            incoming.clone()
        };

        let json = serde_json::to_string(&merged)?;
        tx.execute(
            "INSERT INTO queues (id, queue_json) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET queue_json = excluded.queue_json",
            params![merged.id, json],
        )?;
        tx.commit()?;
        Ok(merged)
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

    /// Reorders `task_ids` inside a specific queue (keeping only IDs present in that queue plus new order).
    pub fn reorder_queue_tasks(&self, queue_id: &str, ordered_ids: &[String]) -> Result<Option<DownloadQueue>> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT queue_json FROM queues WHERE id = ?1",
                params![queue_id],
                |r| r.get(0),
            )
            .optional()?;
        let updated = if let Some(raw) = existing {
            let mut q: DownloadQueue = serde_json::from_str(&raw)?;
            let mut next_order = Vec::with_capacity(q.task_ids.len());
            for id in ordered_ids {
                if q.task_ids.contains(id) && !next_order.contains(id) {
                    next_order.push(id.clone());
                }
            }
            for id in &q.task_ids {
                if !next_order.contains(id) {
                    next_order.push(id.clone());
                }
            }
            q.task_ids = next_order;
            let json = serde_json::to_string(&q)?;
            tx.execute(
                "UPDATE queues SET queue_json = ?2 WHERE id = ?1",
                params![queue_id, json],
            )?;
            Some(q)
        } else {
            None
        };
        tx.commit()?;
        Ok(updated)
    }

    /// Atomically updates ONLY `is_running` on a queue.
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
        if queue_id == "main-queue" {
            bail!("Không thể xóa Hàng đợi Chính mặc định (main-queue).");
        }
        let conn = self.conn.lock();
        conn.execute("DELETE FROM queues WHERE id = ?1", params![queue_id])
            .context("Failed to delete queue")?;
        Ok(())
    }

    /// Creates a consistent online SQLite backup snapshot atomically at `dest_path` using parameterized `VACUUM INTO ?1`.
    pub fn backup_database(&self, dest_path: &Path) -> Result<()> {
        if let Some(ref live) = self.db_path {
            let live_norm = std::fs::canonicalize(live).unwrap_or_else(|_| live.clone());
            let dest_norm = std::fs::canonicalize(dest_path)
                .unwrap_or_else(|_| dest_path.to_path_buf());
            if live_norm == dest_norm {
                bail!("Không thể sao lưu đè trực tiếp lên tệp cơ sở dữ liệu đang hoạt động.");
            }
        }
        if let Some(parent) = dest_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp_path = dest_path.with_extension(format!(
            "tmp.{}",
            uuid::Uuid::new_v4().simple()
        ));
        let tmp_str = tmp_path.to_string_lossy().to_string();
        {
            let conn = self.conn.lock();
            if let Err(err) = conn.execute("VACUUM INTO ?1", params![tmp_str]) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(err).with_context(|| {
                    format!("Failed to backup SQLite DB to {}", dest_path.display())
                });
            }
        }
        if let Err(err) = std::fs::rename(&tmp_path, dest_path) {
            // Windows rename may fail if target exists; replace safely AFTER temp backup succeeded
            if dest_path.exists() {
                let _ = std::fs::remove_file(dest_path);
                if let Err(err2) = std::fs::rename(&tmp_path, dest_path) {
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(err2).context("Failed to finalize SQLite backup file");
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(err).context("Failed to finalize SQLite backup file");
            }
        }
        Ok(())
    }

    /// Runs `PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA optimize;` to reclaim disk space.
    pub fn vacuum_and_optimize(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "
            PRAGMA wal_checkpoint(TRUNCATE);
            VACUUM;
            PRAGMA optimize;
            ",
        )
        .context("Failed to vacuum/optimize SQLite database")?;
        Ok(())
    }

    /// Flushes and truncates the SQLite WAL log cleanly (called during graceful shutdown).
    pub fn checkpoint_wal(&self) {
        let conn = self.conn.lock();
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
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
    use crate::models::{DownloadCategory, ProxyMode, ProxyProtocol, SegmentSnapshot, SegmentState, TaskStatus};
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
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        }
    }

    #[test]
    fn test_wal_settings_dpapi_tasks_credentials_backup_and_queues() {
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

        // 2. Settings + Proxy DPAPI password encryption at rest
        let mut settings = db.load_settings().unwrap();
        assert_eq!(settings.default_max_connections, 16);
        settings.default_max_connections = 24;
        settings.speed_limiter_enabled = true;
        settings.global_speed_limit_bps = Some(2_097_152);
        settings.proxy.mode = ProxyMode::Manual;
        settings.proxy.protocol = ProxyProtocol::Socks5;
        settings.proxy.host = "127.0.0.1".to_string();
        settings.proxy.port = 1080;
        settings.proxy.username = Some("alice".to_string());
        settings.proxy.password = Some("s3cr3t-proxy-pass".to_string());
        db.save_settings(&settings).unwrap();

        // Raw DB JSON must NOT contain plaintext proxy password on Windows
        #[cfg(windows)]
        {
            let raw_json: String = db
                .conn
                .lock()
                .query_row("SELECT json FROM app_settings WHERE id = 1", [], |r| r.get(0))
                .unwrap();
            assert!(!raw_json.contains("s3cr3t-proxy-pass"));
            assert!(raw_json.contains("dpapi:"));
        }

        let reloaded = db.load_settings().unwrap();
        assert_eq!(reloaded.default_max_connections, 24);
        assert_eq!(reloaded.proxy.password.as_deref(), Some("s3cr3t-proxy-pass"));

        // 3. Task CRUD + DPAPI Credentials preservation & scrubbing + Cascade delete
        let mut headers = HashMap::new();
        headers.insert("X-Auth".to_string(), "Bearer secret".to_string());
        headers.insert("Authorization".to_string(), "Bearer jwt".to_string());
        headers.insert("X-Client".to_string(), "MinStudio".to_string());
        let mut t1 = sample_task("task-1", 1_000);
        db.upsert_task(&t1, Some("session=xyz"), Some(&headers))
            .unwrap();

        t1.downloaded_bytes = 8_000_000;
        db.upsert_task(&t1, None, None).unwrap();

        let (cookies, loaded_headers) = db.load_task_credentials("task-1").unwrap();
        assert_eq!(cookies.as_deref(), Some("session=xyz"));
        assert_eq!(
            loaded_headers.unwrap().get("X-Auth").map(String::as_str),
            Some("Bearer secret")
        );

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

        // Online backup via VACUUM INTO
        let backup_path = dir.path().join("backup.db");
        db.backup_database(&backup_path).unwrap();
        assert!(backup_path.is_file());
        let backup_db = Database::open(&backup_path).unwrap();
        assert_eq!(backup_db.load_all_tasks().unwrap().len(), 2);

        // Cascade delete removes credentials row too
        db.delete_task("task-1").unwrap();
        assert_eq!(db.load_all_tasks().unwrap().len(), 1);
        assert_eq!(db.load_task_credentials("task-1").unwrap(), (None, None));

        // Main queue is protected from deletion
        assert!(db.delete_queue("main-queue").is_err());

        // Atomic metadata update preserves live task_ids & is_running
        db.attach_task_to_queue("main-queue", "task-2").unwrap();
        db.set_queue_running("main-queue", true).unwrap();
        let mut edited = db.get_queue("main-queue").unwrap().unwrap();
        edited.name = "Main Renamed".to_string();
        edited.task_ids.clear();
        edited.is_running = false;
        let merged = db.update_queue_metadata(&edited).unwrap();
        assert_eq!(merged.name, "Main Renamed");
        assert!(merged.is_running);
        assert_eq!(merged.task_ids, vec!["task-2".to_string()]);

        // 4. Verify `rpc_token` and sensitive `site_rules.custom_headers` are DPAPI-encrypted at rest
        let mut sec_settings = db.load_settings().unwrap();
        let mut rule_hdrs = HashMap::new();
        rule_hdrs.insert("X-Api-Key".to_string(), "super-secret-api-key".to_string());
        rule_hdrs.insert("X-Safe".to_string(), "plain-value".to_string());
        sec_settings.site_rules.push(crate::models::SiteRule {
            id: "r1".to_string(),
            domain_pattern: "cdn.example.com".to_string(),
            username: Some("u".to_string()),
            password: Some("site-pass".to_string()),
            user_agent: None,
            max_connections: Some(8),
            custom_headers: Some(rule_hdrs),
        });
        db.save_settings(&sec_settings).unwrap();
        let raw_db_json: String = db
            .conn
            .lock()
            .query_row("SELECT json FROM app_settings WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert!(
            !raw_db_json.contains("super-secret-api-key"),
            "Sensitive site_rule custom header must be DPAPI encrypted at rest"
        );
        assert!(
            !raw_db_json.contains(&sec_settings.rpc_token),
            "rpc_token must be DPAPI encrypted at rest"
        );
        let reloaded_sec = db.load_settings().unwrap();
        assert_eq!(reloaded_sec.rpc_token, sec_settings.rpc_token);
        assert_eq!(
            reloaded_sec.site_rules[0]
                .custom_headers
                .as_ref()
                .unwrap()
                .get("X-Api-Key")
                .map(String::as_str),
            Some("super-secret-api-key")
        );

        // 5. Refusing to overwrite live DB during backup_database
        assert!(db.backup_database(&db_path).is_err());
    }
}
