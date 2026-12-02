use crate::engine::DownloadManager;
use crate::media::MediaEngine;
use crate::models::{
    AddDownloadRequest, AppSettings, BatchExpandRequest, BatchPreviewItem, BinaryToolStatus,
    ChecksumAlgorithm, ChecksumVerifyResult, ConnectionLogEntry, DownloadQueue,
    DownloadTaskSnapshot, MediaProbeResult, ProbeUrlRequest, ProbeUrlResult,
};
use crate::scheduler::QueueScheduler;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub struct AppState {
    pub manager: Arc<DownloadManager>,
    pub media: Arc<MediaEngine>,
    pub scheduler: Arc<QueueScheduler>,
}

fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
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
    state.manager.add_batch_downloads(reqs).await.map_err(err_str)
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
    state.media.cancel_media_task(&task_id);
    state.manager.pause_download(&task_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn resume_download(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<DownloadTaskSnapshot, String> {
    if let Some(existing) = state.manager.get_task(&task_id) {
        if existing.is_media_stream {
            let (cookies, _) = state
                .manager
                .database()
                .load_task_credentials(&task_id)
                .unwrap_or((None, None));
            let _ = state.manager.delete_download(&task_id, false).await;
            return state
                .media
                .start_media_download(
                    Arc::clone(&state.manager),
                    AddDownloadRequest {
                        url: existing.url,
                        file_name: Some(existing.file_name),
                        save_dir: Some(existing.save_dir),
                        category: Some(existing.category),
                        start_immediately: Some(true),
                        queue_id: existing.queue_id,
                        referer: existing.referer,
                        user_agent: existing.user_agent,
                        cookies,
                        is_media_stream: Some(true),
                        media_format_id: existing.media_format_id,
                        ..Default::default()
                    },
                )
                .await
                .map_err(err_str);
        }
    }
    state.manager.resume_download(&task_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn pause_all(state: State<'_, AppState>) -> Result<(), String> {
    state.manager.pause_all().await.map_err(err_str)
}

#[tauri::command]
pub async fn resume_all(state: State<'_, AppState>) -> Result<(), String> {
    state.manager.resume_all().await.map_err(err_str)
}

#[tauri::command]
pub async fn delete_download(
    state: State<'_, AppState>,
    task_id: String,
    delete_file: bool,
) -> Result<(), String> {
    state.media.cancel_media_task(&task_id);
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
    let file_path = Path::new(&task.save_dir).join(&task.file_name);
    if !file_path.exists() {
        return Err(format!("Tệp chưa tồn tại trên ổ đĩa: {}", file_path.display()));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("cmd")
            .args(["/C", "start", "", &file_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(err_str)?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_task_folder(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let task = state
        .manager
        .get_task(&task_id)
        .ok_or_else(|| format!("Task not found: {task_id}"))?;
    let dir_path = Path::new(&task.save_dir);
    let file_path = dir_path.join(&task.file_name);

    #[cfg(windows)]
    {
        if file_path.exists() {
            Command::new("explorer")
                .arg(format!("/select,{}", file_path.display()))
                .spawn()
                .map_err(err_str)?;
        } else {
            let _ = std::fs::create_dir_all(dir_path);
            Command::new("explorer")
                .arg(dir_path)
                .spawn()
                .map_err(err_str)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn probe_media_url(
    state: State<'_, AppState>,
    url: String,
    cookies: Option<String>,
) -> Result<MediaProbeResult, String> {
    let settings = state.manager.get_settings();
    state
        .media
        .probe_media_url(&url, cookies.as_deref(), &settings)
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
    queue: DownloadQueue,
) -> Result<DownloadQueue, String> {
    state
        .manager
        .database()
        .save_queue(&queue)
        .map_err(err_str)?;
    Ok(queue)
}

#[tauri::command]
pub fn delete_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), String> {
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
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let updated = state.manager.update_settings(settings).map_err(err_str)?;
    crate::sync_all_window_themes(&app, &updated.theme);
    Ok(updated)
}

#[tauri::command]
pub fn toggle_mini_widget(app: AppHandle, visible: Option<bool>) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("mini-widget") {
        let cur = win.is_visible().unwrap_or(false);
        let target = visible.unwrap_or(!cur);
        if target {
            win.show().map_err(err_str)?;
            let _ = win.set_focus();
        } else {
            win.hide().map_err(err_str)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn open_transfer_window(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let safe_id: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect();
    let label = format!("transfer-{safe_id}");

    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = format!("index.html?window=transfer-popup&taskId={task_id}");
    let win = WebviewWindowBuilder::new(&app, label, WebviewUrl::App(url.into()))
        .title("Min Downloader — Tiến độ tải trực tiếp")
        .inner_size(640.0, 500.0)
        .min_inner_size(540.0, 420.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .build()
        .map_err(err_str)?;

    let theme = state.manager.get_settings().theme;
    crate::apply_glass_window_effects(&win, &theme);

    Ok(())
}
