use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{
    events, AddDownloadRequest, AppSettings, BatchExpandRequest, BatchPreviewItem,
    BinaryToolStatus, CaptureSessionSnapshot, CaptureSource, ChecksumAlgorithm,
    ChecksumVerifyResult, ConnectionLogEntry, DownloadQueue, DownloadTaskSnapshot,
    ExtensionInterceptPayload, MediaProbeResult, NativeMessagingStatus, ProbeUrlRequest,
    ProbeUrlResult, RpcBridgeStatus, SniffedSubtitleHint, TaskStatus, UpdateInfo,
};
use crate::rpc_server::RpcServerController;
use crate::scheduler::QueueScheduler;
use crate::updater::{validate_release_url, UpdaterController};
use crate::window_manager::{PendingMainEvents, WindowCoordinator};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub struct AppState {
    pub manager: Arc<DownloadManager>,
    pub media: Arc<MediaEngine>,
    pub scheduler: Arc<QueueScheduler>,
    pub rpc: Arc<RpcServerController>,
    pub updater: Arc<UpdaterController>,
    pub coordinator: Arc<WindowCoordinator>,
    pub explicit_exit: Arc<AtomicBool>,
}

fn err_str(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub async fn probe_url(
    state: State<'_, AppState>,
    req: ProbeUrlRequest,
) -> Result<ProbeUrlResult, String> {
    state.manager.probe_url(req).await.map_err(err_str)
}

#[tauri::command]
pub async fn add_download(
    state: State<'_, AppState>,
    req: AddDownloadRequest,
) -> Result<DownloadTaskSnapshot, String> {
    if req.is_media_stream.unwrap_or(false) {
        return state
            .media
            .start_media_download(Arc::clone(&state.manager), req)
            .await
            .map_err(err_str);
    }
    state.manager.add_download(req).await.map_err(err_str)
}

#[tauri::command]
pub async fn add_batch_downloads(
    state: State<'_, AppState>,
    reqs: Vec<AddDownloadRequest>,
) -> Result<Vec<DownloadTaskSnapshot>, String> {
    state
        .manager
        .add_batch_downloads(reqs)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub fn expand_batch_pattern(
    state: State<'_, AppState>,
    req: BatchExpandRequest,
) -> Result<Vec<BatchPreviewItem>, String> {
    state.manager.expand_batch(&req).map_err(err_str)
}

#[tauri::command]
pub async fn pause_download(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<DownloadTaskSnapshot, String> {
    if state
        .manager
        .get_task(&task_id)
        .map(|t| t.is_media_stream)
        .unwrap_or(false)
    {
        state
            .media
            .cancel_media_task_and_wait(&task_id, CancelReason::Pause)
            .await;
        if let Some(snap) = state.manager.get_task(&task_id) {
            return Ok(snap);
        }
    }
    state.manager.pause_download(&task_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn resume_download(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<DownloadTaskSnapshot, String> {
    if let Some(existing) = state.manager.get_task(&task_id) {
        if existing.is_media_stream {
            return state
                .media
                .resume_existing_media_task(Arc::clone(&state.manager), &task_id)
                .await
                .map_err(err_str);
        }
    }
    state.manager.resume_download(&task_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn pause_all(state: State<'_, AppState>) -> Result<(), String> {
    state
        .media
        .cancel_all_media_tasks(CancelReason::Pause)
        .await;
    state.manager.pause_all().await.map_err(err_str)
}

#[tauri::command]
pub async fn resume_all(state: State<'_, AppState>) -> Result<(), String> {
    let http_res = state.manager.resume_all().await;
    state
        .media
        .resume_all_paused_media(Arc::clone(&state.manager))
        .await;
    http_res.map_err(err_str)
}

#[tauri::command]
pub async fn delete_download(
    state: State<'_, AppState>,
    task_id: String,
    delete_file: bool,
) -> Result<(), String> {
    let maybe_save_dir = state.manager.get_task(&task_id).map(|t| t.save_dir);
    // Wait for any active yt-dlp/ffmpeg/hls task tree to terminate & release file locks before deletion
    state
        .media
        .cancel_media_task_and_wait(&task_id, CancelReason::Delete)
        .await;
    if let Some(sd) = maybe_save_dir {
        let hls_tmp = crate::media::hls_downloader::temp_hls_work_dir(Path::new(&sd), &task_id);
        let _ = tokio::fs::remove_dir_all(hls_tmp).await;
    }
    state
        .manager
        .delete_download(&task_id, delete_file)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn refresh_download_url(
    state: State<'_, AppState>,
    task_id: String,
    new_url: String,
    cookies: Option<String>,
    referer: Option<String>,
) -> Result<DownloadTaskSnapshot, String> {
    state
        .manager
        .refresh_download_url(&task_id, new_url, cookies, referer)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub fn set_task_speed_limit(
    state: State<'_, AppState>,
    task_id: String,
    speed_limit_bps: Option<u64>,
) -> Result<DownloadTaskSnapshot, String> {
    state
        .manager
        .set_task_speed_limit(&task_id, speed_limit_bps)
        .map_err(err_str)
}

#[tauri::command]
pub async fn verify_task_checksum(
    state: State<'_, AppState>,
    task_id: String,
    algo: ChecksumAlgorithm,
    expected: Option<String>,
) -> Result<ChecksumVerifyResult, String> {
    state
        .manager
        .verify_task_checksum(&task_id, algo, expected)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadTaskSnapshot>, String> {
    Ok(state.manager.list_downloads())
}

#[tauri::command]
pub fn get_task_logs(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<ConnectionLogEntry>, String> {
    Ok(state.manager.get_task_logs(&task_id))
}

#[tauri::command]
pub fn open_task_file(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let task = state
        .manager
        .get_task(&task_id)
        .ok_or_else(|| format!("Task not found: {task_id}"))?;
    if task.status != TaskStatus::Completed {
        return Err("Tác vụ chưa tải hoàn tất nên không thể mở tệp.".to_string());
    }
    let file_path = Path::new(&task.save_dir).join(&task.file_name);
    if !file_path.is_file() {
        return Err(format!("Tệp chưa tồn tại trên ổ đĩa: {}", file_path.display()));
    }

    // CRITICAL SECURITY FIX (C-02): Direct Win32 ShellExecuteW — NEVER invoke `cmd /C start`!
    crate::win_native::shell_open_path(&file_path).map_err(err_str)
}

#[tauri::command]
pub fn open_task_folder(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let task = state
        .manager
        .get_task(&task_id)
        .ok_or_else(|| format!("Task not found: {task_id}"))?;
    let dir_path = Path::new(&task.save_dir);
    let file_path = dir_path.join(&task.file_name);

    // Uses native Win32 SHOpenFolderAndSelectItems (handles spaces, commas & Unicode cleanly)
    crate::win_native::reveal_in_explorer(&file_path, dir_path).map_err(err_str)
}

#[tauri::command]
pub async fn probe_media_url(
    state: State<'_, AppState>,
    url: String,
    cookies: Option<String>,
    referer: Option<String>,
    sniffed_subtitles: Option<Vec<SniffedSubtitleHint>>,
) -> Result<MediaProbeResult, String> {
    let settings = state.manager.get_settings();
    state
        .media
        .probe_media_url(
            &url,
            cookies.as_deref(),
            referer.as_deref(),
            sniffed_subtitles.as_deref(),
            &settings,
        )
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_binary_tools_status(
    state: State<'_, AppState>,
) -> Result<BinaryToolStatus, String> {
    let settings = state.manager.get_settings();
    Ok(state.media.get_binary_status(&settings).await)
}

#[tauri::command]
pub async fn install_ytdlp(state: State<'_, AppState>) -> Result<BinaryToolStatus, String> {
    let settings = state.manager.get_settings();
    state.media.install_ytdlp(&settings).await.map_err(err_str)
}

#[tauri::command]
pub fn list_queues(state: State<'_, AppState>) -> Result<Vec<DownloadQueue>, String> {
    state.manager.database().list_queues().map_err(err_str)
}

#[tauri::command]
pub fn save_queue(
    state: State<'_, AppState>,
    mut queue: DownloadQueue,
) -> Result<DownloadQueue, String> {
    queue.name = queue.name.trim().to_string();
    if queue.name.is_empty() {
        return Err("Tên hàng đợi không được để trống.".to_string());
    }
    queue.max_concurrent = queue.max_concurrent.clamp(1, 16);
    queue.speed_limit_bps = queue.speed_limit_bps.filter(|&v| v > 0);
    if queue.enabled_schedule && queue.active_days.is_empty() {
        return Err("Vui lòng chọn ít nhất 1 ngày hoạt động khi bật lịch tự động.".to_string());
    }

    state
        .manager
        .database()
        .save_queue(&queue)
        .map_err(err_str)?;
    state
        .manager
        .sync_queue_speed_limit(&queue.id, queue.speed_limit_bps);
    Ok(queue)
}

#[tauri::command]
pub async fn delete_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), String> {
    let _ = state.scheduler.stop_queue(&queue_id).await;
    state.manager.clear_queue_from_tasks(&queue_id);
    state
        .manager
        .database()
        .delete_queue(&queue_id)
        .map_err(err_str)
}

#[tauri::command]
pub async fn start_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), String> {
    state.scheduler.start_queue(&queue_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn stop_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), String> {
    state.scheduler.stop_queue(&queue_id).await.map_err(err_str)
}

#[tauri::command]
pub fn cancel_power_action(state: State<'_, AppState>) -> Result<(), String> {
    state.scheduler.cancel_power_action();
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.manager.get_settings())
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let prev = state.manager.get_settings();
    let updated = state.manager.update_settings(settings).map_err(err_str)?;

    // 1. Apply or reconcile Windows Startup registry entry if startup settings changed
    if updated.launch_at_startup != prev.launch_at_startup
        || (updated.launch_at_startup
            && updated.start_minimized_to_tray != prev.start_minimized_to_tray)
    {
        if let Err(err) = crate::win_native::set_launch_at_startup(updated.launch_at_startup) {
            tracing::warn!("Could not update Windows startup registration: {}", err);
        }
    }

    // 2. Gracefully rebind RPC bridge server if port changed
    if updated.rpc_port != prev.rpc_port {
        if let Err(err) = state.rpc.start_or_rebind(updated.rpc_port).await {
            tracing::warn!("Failed to rebind RPC bridge to port {}: {}", updated.rpc_port, err);
        }
    }

    // 3. Invalidate cached binary paths if ffmpeg/yt-dlp path changed
    if updated.ffmpeg_path != prev.ffmpeg_path || updated.ytdlp_path != prev.ytdlp_path {
        state.media.invalidate_binary_cache().await;
    }

    // 4. Reconcile dynamic Mini Dropzone window lifecycle (create on enable, destroy on disable)
    if updated.show_mini_widget != prev.show_mini_widget {
        if let Err(err) = crate::window_manager::set_mini_widget_visible(
            &app,
            &state.coordinator,
            updated.show_mini_widget,
            &updated.theme,
        ) {
            tracing::warn!("Could not update Mini Dropzone visibility: {}", err);
        }
    }

    // 5. Synchronize theme & full settings across ALL open windows (main, mini-widget, transfer-*)
    crate::sync_all_window_themes(&app, &updated.theme);
    let _ = app.emit(events::SETTINGS_CHANGED, updated.clone());

    Ok(updated)
}

#[tauri::command]
pub fn get_rpc_bridge_status(state: State<'_, AppState>) -> Result<RpcBridgeStatus, String> {
    Ok(state.rpc.status())
}

#[tauri::command]
pub fn get_extension_install_dir() -> Result<Option<String>, String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ext_dir = dir.join("browser-extension");
            if ext_dir.is_dir() {
                return Ok(Some(ext_dir.to_string_lossy().to_string()));
            }
        }
    }
    if let Some(local) = dirs::data_local_dir() {
        let fallback = local.join("Min Downloader").join("browser-extension");
        if fallback.is_dir() {
            return Ok(Some(fallback.to_string_lossy().to_string()));
        }
    }
    Ok(None)
}

#[tauri::command]
pub fn get_native_messaging_status() -> Result<NativeMessagingStatus, String> {
    let manifest_dir = crate::native_messaging::default_native_messaging_dir();
    Ok(crate::native_messaging::get_native_messaging_status(
        &manifest_dir,
    ))
}

#[tauri::command]
pub fn register_native_messaging_host(
    extra_chromium_extension_id: Option<String>,
) -> Result<NativeMessagingStatus, String> {
    let exe_path = std::env::current_exe().map_err(err_str)?;
    let manifest_dir = crate::native_messaging::default_native_messaging_dir();
    crate::native_messaging::register_native_messaging_hosts(
        &manifest_dir,
        &exe_path,
        extra_chromium_extension_id.as_deref(),
        true,
    )
    .map_err(err_str)
}

#[tauri::command]
pub fn approve_extension_pairing(
    state: State<'_, AppState>,
    request_id: String,
) -> Result<bool, String> {
    let Some(origin) = state.rpc.approve_pairing(request_id.trim()) else {
        return Ok(false);
    };
    // Automatically whitelist Chromium extension origin in Native Messaging Host so future
    // restarts/updates auto-sync without needing another pairing click.
    if origin.starts_with("chrome-extension://") || origin.starts_with("extension://") {
        if let Ok(exe_path) = std::env::current_exe() {
            let manifest_dir = crate::native_messaging::default_native_messaging_dir();
            if let Err(err) = crate::native_messaging::register_native_messaging_hosts(
                &manifest_dir,
                &exe_path,
                Some(&origin),
                true,
            ) {
                tracing::warn!(
                    "Pairing approved for {} but Native Messaging manifest update failed: {}",
                    origin,
                    err
                );
            }
        }
    }
    Ok(true)
}

#[tauri::command]
pub fn reject_extension_pairing(
    state: State<'_, AppState>,
    request_id: String,
) -> Result<(), String> {
    state.rpc.reject_pairing(request_id.trim());
    Ok(())
}

#[tauri::command]
pub async fn toggle_mini_widget(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: Option<bool>,
) -> Result<bool, String> {
    let currently_open = app.get_webview_window("mini-widget").is_some();
    let target = visible.unwrap_or(!currently_open);
    let theme = state.manager.get_settings().theme;

    crate::window_manager::set_mini_widget_visible(&app, &state.coordinator, target, &theme)
        .map_err(err_str)?;

    let mut cur_settings = state.manager.get_settings();
    if cur_settings.show_mini_widget != target {
        cur_settings.show_mini_widget = target;
        if let Ok(updated) = state.manager.update_settings(cur_settings) {
            let _ = app.emit(events::SETTINGS_CHANGED, updated);
        }
    }

    Ok(target)
}

#[tauri::command]
pub fn consume_pending_main_events(state: State<'_, AppState>) -> PendingMainEvents {
    state.coordinator.take_pending_main_events_and_mark_ready()
}

#[tauri::command]
pub async fn open_transfer_window(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let theme = state.manager.get_settings().theme;
    // IMPORTANT (Windows WebView2): Never build a WebviewWindow from a synchronous command;
    // running inside `pub async fn` executes off the Win32 UI thread and prevents WebView2 deadlocks.
    crate::window_manager::open_or_focus_transfer_window(&app, &state.coordinator, &theme, &task_id)
        .map(|_| ())
        .map_err(err_str)
}

#[tauri::command]
pub fn get_capture_session(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<Option<CaptureSessionSnapshot>, String> {
    Ok(state.coordinator.get_capture_session(&capture_id))
}

#[tauri::command]
pub fn dismiss_capture_session(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<(), String> {
    state.coordinator.dismiss_capture_session(&capture_id);
    Ok(())
}

#[tauri::command]
pub async fn promote_capture_to_transfer(
    window: WebviewWindow,
    state: State<'_, AppState>,
    capture_id: String,
    task_id: String,
) -> Result<(), String> {
    let file_name = state
        .manager
        .get_task(&task_id)
        .map(|t| t.file_name)
        .unwrap_or_default();
    crate::window_manager::promote_capture_window_in_place(
        &state.coordinator,
        &window,
        &capture_id,
        &task_id,
        &file_name,
    );
    Ok(())
}

#[tauri::command]
pub async fn capture_external_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    source: Option<CaptureSource>,
    is_media_stream: Option<bool>,
) -> Result<(), String> {
    let clean = url.trim().to_string();
    let parsed = url::Url::parse(&clean).map_err(|_| "URL không hợp lệ.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Chỉ hỗ trợ liên kết http:// hoặc https://.".to_string());
    }

    let resolved_media = is_media_stream.unwrap_or_else(|| {
        crate::tray::classify_clipboard_url(&clean, &[])
            .map(|m| m.is_media_stream)
            .unwrap_or(false)
    });

    let payload = ExtensionInterceptPayload {
        url: clean.clone(),
        page_url: if resolved_media { Some(clean) } else { None },
        file_name: None,
        file_size: None,
        mime_type: None,
        referer: None,
        user_agent: None,
        cookies: None,
        tab_title: None,
        is_media_stream: Some(resolved_media),
        sniffed_subtitles: None,
    };

    crate::window_manager::handle_captured_link(
        app,
        Arc::clone(&state.manager),
        Arc::clone(&state.media),
        Arc::clone(&state.coordinator),
        payload,
        source.unwrap_or(CaptureSource::Dropzone),
    )
    .await;

    Ok(())
}

#[tauri::command]
pub async fn reveal_main_window_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: Option<String>,
) -> Result<(), String> {
    if let Some(id) = task_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        state.coordinator.emit_or_queue_main(
            &app,
            events::FOCUS_TASK,
            id,
            |pending, tid| pending.focus_task_id = Some(tid),
        );
    }
    let theme = state.manager.get_settings().theme;
    crate::window_manager::open_or_focus_main_window(&app, &state.coordinator, &theme)
        .map_err(err_str)
}

#[tauri::command]
pub async fn check_for_update(
    app: AppHandle,
    state: State<'_, AppState>,
    manual: Option<bool>,
) -> Result<UpdateInfo, String> {
    let info = state
        .updater
        .check_for_update(&app, &state.manager, manual.unwrap_or(true))
        .await
        .map_err(err_str)?;
    if info.available {
        let _ = app.emit(events::UPDATE_AVAILABLE, info.clone());
    }
    Ok(info)
}

#[tauri::command]
pub async fn install_available_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .updater
        .install_available_update(&app, Arc::clone(&state.manager), Arc::clone(&state.media))
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn skip_update_version(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<AppSettings, String> {
    let mut settings = state.manager.get_settings();
    let clean = version.trim().trim_start_matches('v').to_string();
    settings.skipped_update_version = if clean.is_empty() { None } else { Some(clean) };
    let updated = state.manager.update_settings(settings).map_err(err_str)?;
    let _ = app.emit(events::SETTINGS_CHANGED, updated.clone());
    Ok(updated)
}

#[tauri::command]
pub async fn open_release_page(url: Option<String>) -> Result<(), String> {
    let target = url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(crate::updater::DEFAULT_RELEASE_URL);
    let validated = validate_release_url(target).map_err(err_str)?;
    crate::win_native::open_external_url(&validated).map_err(err_str)
}
