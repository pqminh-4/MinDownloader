use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{events, AppSettings, UpdateInfo, UpdateProgressEvent};
use crate::rpc_server::RpcServerController;
use crate::scheduler::QueueScheduler;
use crate::win_native;
use crate::window_manager::WindowCoordinator;
use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

pub const DEFAULT_RELEASE_URL: &str = "https://github.com/pqminh-4/MinDownloader/releases/latest";
const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/pqminh-4/MinDownloader/";

/// Safely validates that an external release URL points strictly to this project's GitHub repo over HTTPS.
pub fn validate_release_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|e| anyhow!("URL phát hành không hợp lệ: {e}"))?;
    if parsed.scheme() != "https" {
        bail!("Chỉ cho phép mở liên kết HTTPS an toàn.");
    }
    if parsed.host_str() != Some("github.com") {
        bail!("Liên kết không thuộc github.com.");
    }
    let normalized = parsed.as_str();
    if !normalized.starts_with(ALLOWED_RELEASE_PREFIX) {
        bail!("Liên kết không thuộc kho lưu trữ chính thức MinDownloader.");
    }
    Ok(normalized.to_string())
}

fn format_release_tag_url(version: &str) -> String {
    let clean = version.trim().trim_start_matches('v');
    format!("https://github.com/pqminh-4/MinDownloader/releases/tag/v{clean}")
}

fn format_update_date(update: &Update) -> Option<String> {
    if let Some(date) = update.date {
        return Some(format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            date.month() as u8,
            date.day()
        ));
    }
    update
        .raw_json
        .get("pub_date")
        .and_then(|v| v.as_str())
        .map(|s| s.chars().take(10).collect())
}

fn normalize_version_str(v: &str) -> String {
    v.trim().trim_start_matches('v').to_string()
}

struct ResetBoolGuard<'a>(&'a AtomicBool);
impl<'a> Drop for ResetBoolGuard<'a> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub struct UpdaterController {
    cached_update: tokio::sync::Mutex<Option<Update>>,
    installing: AtomicBool,
}

impl Default for UpdaterController {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterController {
    pub fn new() -> Self {
        Self {
            cached_update: tokio::sync::Mutex::new(None),
            installing: AtomicBool::new(false),
        }
    }

    fn build_updater(
        &self,
        app: &AppHandle,
        settings: &AppSettings,
    ) -> Result<tauri_plugin_updater::Updater> {
        let mut builder = app
            .updater_builder()
            .timeout(Duration::from_secs(settings.connect_timeout_secs.clamp(10, 60)));

        if let Some(proxy_str) = crate::engine::probe::format_cli_proxy_url(settings) {
            if let Ok(proxy_url) = Url::parse(&proxy_str) {
                builder = builder.proxy(proxy_url);
            }
        }

        if let Some(scope_arg) = win_native::detect_nsis_install_scope_arg() {
            builder = builder.installer_args([scope_arg]);
        }

        builder
            .build()
            .map_err(|e| anyhow!("Không thể khởi tạo trình cập nhật: {e}"))
    }

    /// Checks GitHub Releases `latest.json` via `tauri-plugin-updater`.
    /// When `manual == false`, versions matching `settings.skipped_update_version` are suppressed.
    pub async fn check_for_update(
        &self,
        app: &AppHandle,
        manager: &DownloadManager,
        manual: bool,
    ) -> Result<UpdateInfo> {
        let current_version = app.package_info().version.to_string();
        let checked_at_ms = Utc::now().timestamp_millis();

        let settings = manager.get_settings();
        let updater = self.build_updater(app, &settings)?;
        let maybe_update = updater
            .check()
            .await
            .map_err(|e| anyhow!("Không thể kiểm tra bản cập nhật: {e}"))?;

        let Some(update) = maybe_update else {
            let mut guard = self.cached_update.lock().await;
            *guard = None;
            return Ok(UpdateInfo {
                available: false,
                current_version,
                latest_version: None,
                release_notes: None,
                published_at: None,
                release_url: DEFAULT_RELEASE_URL.to_string(),
                checked_at_ms,
            });
        };

        let latest_version = normalize_version_str(&update.version);
        let release_notes = update
            .body
            .clone()
            .filter(|s| !s.trim().is_empty());
        let published_at = format_update_date(&update);
        let release_url = format_release_tag_url(&latest_version);

        // Cache the verified Update handle so "Update Now" does not need a second network check
        {
            let mut guard = self.cached_update.lock().await;
            *guard = Some(update);
        }

        let settings = manager.get_settings();
        let is_skipped = !manual
            && settings
                .skipped_update_version
                .as_deref()
                .map(|s| normalize_version_str(s).eq_ignore_ascii_case(&latest_version))
                .unwrap_or(false);

        Ok(UpdateInfo {
            available: !is_skipped,
            current_version,
            latest_version: Some(latest_version),
            release_notes,
            published_at,
            release_url,
            checked_at_ms,
        })
    }

    /// Downloads the signed installer with live progress events, verifies Ed25519 signature,
    /// safely pauses all active queues/HTTP/yt-dlp downloads, stops RPC & flushes SQLite WAL,
    /// and triggers in-place NSIS upgrade + relaunch (P1-02, P1-05, P2-07).
    pub async fn install_available_update(
        &self,
        app: &AppHandle,
        manager: Arc<DownloadManager>,
        media: Arc<MediaEngine>,
        scheduler: Arc<QueueScheduler>,
        rpc: Arc<RpcServerController>,
    ) -> Result<()> {
        if self
            .installing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            bail!("Quá trình cập nhật đang diễn ra.");
        }
        let _reset = ResetBoolGuard(&self.installing);

        let emit_progress = |stage: &str,
                             downloaded: u64,
                             total: Option<u64>,
                             percent: f64,
                             speed_bps: u64,
                             message: Option<String>| {
            let _ = app.emit(
                events::UPDATE_PROGRESS,
                UpdateProgressEvent {
                    stage: stage.to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes: total,
                    percent,
                    speed_bps,
                    message,
                },
            );
        };

        // 1. Obtain cached Update or perform fresh check
        let update = {
            let mut guard = self.cached_update.lock().await;
            guard.take()
        };

        let update = match update {
            Some(u) => u,
            None => {
                emit_progress("checking", 0, None, 0.0, 0, None);
                let settings = manager.get_settings();
                let updater = self.build_updater(app, &settings)?;
                match updater.check().await {
                    Ok(Some(u)) => u,
                    Ok(None) => {
                        emit_progress("idle", 0, None, 0.0, 0, None);
                        bail!("Ứng dụng đã ở phiên bản mới nhất.");
                    }
                    Err(err) => {
                        let msg = format!("Không thể kết nối máy chủ cập nhật: {err}");
                        emit_progress("error", 0, None, 0.0, 0, Some(msg.clone()));
                        bail!(msg);
                    }
                }
            }
        };

        let target_version = normalize_version_str(&update.version);

        // 2. Stream download + real-time speed/percentage telemetry + Ed25519 signature check
        emit_progress("downloading", 0, None, 0.0, 0, None);

        let app_dl = app.clone();
        let started = Instant::now();
        let mut downloaded_total: u64 = 0;
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        let app_verify = app.clone();
        let bytes = match update
            .download(
                move |chunk_len, content_len| {
                    downloaded_total = downloaded_total.saturating_add(chunk_len as u64);
                    let now = Instant::now();
                    let finished_chunk = content_len
                        .map(|t| downloaded_total >= t)
                        .unwrap_or(false);
                    if finished_chunk || now.duration_since(last_emit) >= Duration::from_millis(120) {
                        last_emit = now;
                        let elapsed = started.elapsed().as_secs_f64().max(0.05);
                        let speed_bps = (downloaded_total as f64 / elapsed) as u64;
                        let percent = content_len
                            .filter(|&t| t > 0)
                            .map(|t| ((downloaded_total as f64 / t as f64) * 100.0).min(100.0))
                            .unwrap_or(0.0);
                        let _ = app_dl.emit(
                            events::UPDATE_PROGRESS,
                            UpdateProgressEvent {
                                stage: "downloading".to_string(),
                                downloaded_bytes: downloaded_total,
                                total_bytes: content_len,
                                percent,
                                speed_bps,
                                message: None,
                            },
                        );
                    }
                },
                move || {
                    let _ = app_verify.emit(
                        events::UPDATE_PROGRESS,
                        UpdateProgressEvent {
                            stage: "verifying".to_string(),
                            downloaded_bytes: downloaded_total,
                            total_bytes: Some(downloaded_total),
                            percent: 100.0,
                            speed_bps: 0,
                            message: None,
                        },
                    );
                },
            )
            .await
        {
            Ok(b) => b,
            Err(err) => {
                // Restore cached update so user can click "Try Again" immediately
                {
                    let mut guard = self.cached_update.lock().await;
                    *guard = Some(update);
                }
                let msg = format!("Tải hoặc xác thực gói cập nhật thất bại: {err}");
                emit_progress("error", 0, None, 0.0, 0, Some(msg.clone()));
                bail!(msg);
            }
        };

        let verified_size = bytes.len() as u64;

        // 3. Gracefully stop scheduled queues, pause all active yt-dlp & HTTP downloads, stop RPC, and flush SQLite WAL
        emit_progress(
            "pausing_tasks",
            verified_size,
            Some(verified_size),
            100.0,
            0,
            None,
        );
        scheduler.stop_all_running_queues().await;
        media.cancel_all_media_tasks(CancelReason::Pause).await;
        let _ = manager.pause_all().await;
        rpc.stop().await;
        manager.database().checkpoint_wal();

        // 4. Launch verified NSIS installer (passive mode + /UPDATE + /R relaunch)
        emit_progress(
            "installing",
            verified_size,
            Some(verified_size),
            100.0,
            0,
            None,
        );

        // Give frontend ~150ms to paint the "Installing..." state before Windows exits the process
        tokio::time::sleep(Duration::from_millis(150)).await;
        crate::mark_explicit_exit(app);

        match update.install(&bytes) {
            Ok(()) => Ok(()),
            Err(install_err) => {
                // On Windows Per-Machine (Program Files), fall back to explicit ShellExecuteW("runas")
                // using the ALREADY Ed25519-verified installer bytes if elevation was required.
                #[cfg(windows)]
                {
                    let err_text = install_err.to_string();
                    let needs_elevation = err_text.contains("740")
                        || err_text.to_ascii_lowercase().contains("elevation")
                        || err_text.to_ascii_lowercase().contains("access is denied");
                    if needs_elevation {
                        if let Ok(temp_path) =
                            min_core::updater_native::create_private_temp_installer_path(
                                &target_version,
                            )
                        {
                            use std::io::Write;
                            let written = std::fs::OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .open(&temp_path)
                                .and_then(|mut f| f.write_all(&bytes));
                            if written.is_ok() {
                                let scope_flag = win_native::detect_nsis_install_scope_arg()
                                    .map(|s| format!(" {s}"))
                                    .unwrap_or_default();
                                let args = format!("/P /UPDATE /R{scope_flag}");
                                if win_native::launch_elevated_updater(&temp_path, &args).is_ok() {
                                    crate::mark_explicit_exit(app);
                                    app.exit(0);
                                    return Ok(());
                                }
                            }
                        }
                    }
                }

                // Restore update in cache so retry works cleanly (e.g. if user cancelled UAC)
                {
                    let mut guard = self.cached_update.lock().await;
                    *guard = Some(update);
                }
                let msg = format!("Không thể khởi chạy trình cài đặt cập nhật: {install_err}");
                emit_progress(
                    "error",
                    verified_size,
                    Some(verified_size),
                    100.0,
                    0,
                    Some(msg.clone()),
                );
                bail!(msg);
            }
        }
    }
}

/// Spawns a lightweight background loop that checks for updates 4s after launch and every 6 hours.
pub fn spawn_background_update_checker(
    app: AppHandle,
    manager: Arc<DownloadManager>,
    updater: Arc<UpdaterController>,
    coordinator: Arc<WindowCoordinator>,
) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(4)).await;

        loop {
            if manager.get_settings().auto_check_updates {
                match updater.check_for_update(&app, &manager, false).await {
                    Ok(info) if info.available => {
                        tracing::info!(
                            "New Min Downloader update available: {:?} (current: {})",
                            info.latest_version,
                            info.current_version
                        );
                        coordinator.emit_or_queue_main(
                            &app,
                            events::UPDATE_AVAILABLE,
                            info,
                            |pending, upd| pending.update_available = Some(upd),
                        );
                    }
                    Ok(_) => {
                        tracing::debug!("Min Downloader is up to date.");
                    }
                    Err(err) => {
                        // Silent background failure (offline / transient GitHub timeout)
                        tracing::debug!("Background update check skipped: {}", err);
                    }
                }
            }

            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AppSettings;

    #[test]
    fn test_validate_release_url_accepts_official_repo_only() {
        assert!(validate_release_url(
            "https://github.com/pqminh-4/MinDownloader/releases/latest"
        )
        .is_ok());
        assert!(validate_release_url(
            "https://github.com/pqminh-4/MinDownloader/releases/tag/v1.0.2"
        )
        .is_ok());

        assert!(validate_release_url("http://github.com/pqminh-4/MinDownloader/releases").is_err());
        assert!(validate_release_url("https://evil.example.com/MinDownloader").is_err());
        assert!(validate_release_url("https://github.com/other/repo").is_err());
        assert!(validate_release_url("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(validate_release_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn test_legacy_settings_json_deserializes_with_auto_update_defaults() {
        let legacy_json = r#"{
            "language": "vi",
            "theme": "dark",
            "defaultSaveDir": "C:\\Downloads",
            "defaultMaxConnections": 16
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.auto_check_updates);
        assert!(parsed.skipped_update_version.is_none());
    }
}
