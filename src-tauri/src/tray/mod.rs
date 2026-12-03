use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::events;
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use url::Url;

const TRAY_OPEN: &str = "tray_open";
const TRAY_RESUME_ALL: &str = "tray_resume_all";
const TRAY_PAUSE_ALL: &str = "tray_pause_all";
const TRAY_MINI_WIDGET: &str = "tray_mini_widget";
const TRAY_CHECK_UPDATE: &str = "tray_check_update";
const TRAY_QUIT: &str = "tray_quit";

pub fn setup_system_tray<R: Runtime>(
    app: &AppHandle<R>,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
) -> Result<()> {
    let open_item = MenuItem::with_id(app, TRAY_OPEN, "Mở Min Downloader", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let resume_item =
        MenuItem::with_id(app, TRAY_RESUME_ALL, "Tiếp tục tất cả", true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, TRAY_PAUSE_ALL, "Tạm dừng tất cả", true, None::<&str>)?;
    let mini_item = MenuItem::with_id(
        app,
        TRAY_MINI_WIDGET,
        "Hiện / Ẩn Mini Dropzone",
        true,
        None::<&str>,
    )?;
    let update_item = MenuItem::with_id(
        app,
        TRAY_CHECK_UPDATE,
        "Kiểm tra cập nhật...",
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, TRAY_QUIT, "Thoát hoàn toàn", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &open_item,
            &sep1,
            &resume_item,
            &pause_item,
            &mini_item,
            &update_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let mgr_menu = Arc::clone(&manager);
    let media_menu = Arc::clone(&media);
    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Min Downloader — Futuristic Multi-Segment Studio")
        .on_menu_event(move |app_handle, event| match event.id().as_ref() {
            TRAY_OPEN => {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
            TRAY_RESUME_ALL => {
                let m = Arc::clone(&mgr_menu);
                let med = Arc::clone(&media_menu);
                tauri::async_runtime::spawn(async move {
                    let _ = m.resume_all().await;
                    med.resume_all_paused_media(m).await;
                });
            }
            TRAY_PAUSE_ALL => {
                let m = Arc::clone(&mgr_menu);
                let med = Arc::clone(&media_menu);
                tauri::async_runtime::spawn(async move {
                    med.cancel_all_media_tasks(CancelReason::Pause).await;
                    let _ = m.pause_all().await;
                });
            }
            TRAY_MINI_WIDGET => {
                if let Some(w) = app_handle.get_webview_window("mini-widget") {
                    let vis = w.is_visible().unwrap_or(false);
                    let next_vis = !vis;
                    if next_vis {
                        let _ = w.show();
                        let _ = w.set_focus();
                    } else {
                        let _ = w.hide();
                    }
                    let mut s = mgr_menu.get_settings();
                    if s.show_mini_widget != next_vis {
                        s.show_mini_widget = next_vis;
                        if let Ok(updated) = mgr_menu.update_settings(s) {
                            let _ = app_handle.emit(events::SETTINGS_CHANGED, updated);
                        }
                    }
                }
            }
            TRAY_CHECK_UPDATE => {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
                let _ = app_handle.emit(events::CHECK_UPDATE_REQUESTED, true);
            }
            TRAY_QUIT => {
                let m = Arc::clone(&mgr_menu);
                let med = Arc::clone(&media_menu);
                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    med.cancel_all_media_tasks(CancelReason::Pause).await;
                    let _ = m.pause_all().await;
                    handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(w) = tray.app_handle().get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
        });

    if let Ok(tray_icon) = Image::from_bytes(include_bytes!("../../icons/tray-icon.png")) {
        builder = builder.icon(tray_icon);
    } else if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

/// Checks if clipboard text is a clean single-line HTTP(S) URL pointing to a downloadable file or stream.
pub fn extract_downloadable_clipboard_url(raw: &str, allowed_exts: &[String]) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.contains(char::is_whitespace) {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }

    let path_lower = parsed.path().trim_end_matches('/').to_ascii_lowercase();
    let ext = path_lower.rsplit_once('.').map(|(_, e)| e)?;

    let builtin = [
        "zip", "rar", "7z", "tar", "gz", "xz", "zst", "iso", "exe", "msi", "dmg", "apk", "mp4",
        "mkv", "webm", "mov", "avi", "m3u8", "mpd", "mp3", "flac", "wav", "m4a", "pdf", "epub",
    ];

    let matches_ext = builtin.contains(&ext)
        || allowed_exts
            .iter()
            .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(ext));

    if matches_ext {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn spawn_clipboard_watcher<R: Runtime>(app: AppHandle<R>, manager: Arc<DownloadManager>) {
    std::thread::spawn(move || {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(cb) => cb,
            Err(_) => return,
        };

        let mut last_seq = crate::win_native::clipboard_sequence_number();
        let mut last_hash: Option<[u8; 32]> = clipboard
            .get_text()
            .ok()
            .map(|t| *blake3::hash(t.trim().as_bytes()).as_bytes());

        loop {
            std::thread::sleep(Duration::from_millis(1000));

            // On Windows, skip opening the clipboard completely unless sequence number changed!
            #[cfg(windows)]
            {
                let cur_seq = crate::win_native::clipboard_sequence_number();
                if cur_seq == last_seq {
                    continue;
                }
                last_seq = cur_seq;
            }

            let settings = manager.get_settings();
            if !settings.clipboard_monitor_enabled {
                // Keep hash/sequence synced while paused so re-enabling doesn't fire on stale content
                #[cfg(not(windows))]
                if let Ok(text) = clipboard.get_text() {
                    last_hash = Some(*blake3::hash(text.trim().as_bytes()).as_bytes());
                }
                continue;
            }

            if let Ok(text) = clipboard.get_text() {
                let trimmed = text.trim();
                let cur_hash = *blake3::hash(trimmed.as_bytes()).as_bytes();
                if last_hash == Some(cur_hash) {
                    continue;
                }
                last_hash = Some(cur_hash);

                if trimmed.is_empty() || trimmed.len() > 2048 {
                    continue;
                }

                let custom_exts: Vec<String> = settings
                    .category_rules
                    .iter()
                    .flat_map(|r| r.extensions.iter().cloned())
                    .collect();

                if let Some(valid_url) = extract_downloadable_clipboard_url(trimmed, &custom_exts) {
                    let _ = app.emit(events::CLIPBOARD_URL, valid_url);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_downloadable_clipboard_url() {
        assert_eq!(
            extract_downloadable_clipboard_url(
                "https://releases.ubuntu.com/26.04/ubuntu-desktop.iso?mirror=vn",
                &[]
            )
            .as_deref(),
            Some("https://releases.ubuntu.com/26.04/ubuntu-desktop.iso?mirror=vn")
        );
        // Trailing slash after file extension should also be recognized
        assert_eq!(
            extract_downloadable_clipboard_url("https://example.com/archive.zip/", &[]).as_deref(),
            Some("https://example.com/archive.zip/")
        );
        assert!(
            extract_downloadable_clipboard_url("https://google.com/search?q=idm", &[]).is_none()
        );
        assert!(extract_downloadable_clipboard_url("not a url .zip", &[]).is_none());
    }
}
