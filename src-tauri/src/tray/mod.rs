use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{events, CaptureSource, ExtensionInterceptPayload};
use crate::window_manager::WindowCoordinator;
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

const TRAY_OPEN: &str = "tray_open";
const TRAY_RESUME_ALL: &str = "tray_resume_all";
const TRAY_PAUSE_ALL: &str = "tray_pause_all";
const TRAY_MINI_WIDGET: &str = "tray_mini_widget";
const TRAY_CHECK_UPDATE: &str = "tray_check_update";
const TRAY_QUIT: &str = "tray_quit";

pub fn setup_system_tray(
    app: &AppHandle,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    coordinator: Arc<WindowCoordinator>,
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
    let coord_menu = Arc::clone(&coordinator);
    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Min Downloader")
        .on_menu_event(move |app_handle, event| match event.id().as_ref() {
            TRAY_OPEN => {
                crate::reveal_main_window(app_handle);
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
                let currently_open = app_handle.get_webview_window("mini-widget").is_some();
                let next_vis = !currently_open;
                let mut s = mgr_menu.get_settings();
                let theme = s.theme.clone();
                if s.show_mini_widget != next_vis {
                    s.show_mini_widget = next_vis;
                    if let Ok(updated) = mgr_menu.update_settings(s) {
                        let _ = app_handle.emit(events::SETTINGS_CHANGED, updated);
                    }
                }
                let app_bg = app_handle.clone();
                let coord_bg = Arc::clone(&coord_menu);
                tauri::async_runtime::spawn(async move {
                    let _ = crate::window_manager::set_mini_widget_visible(
                        &app_bg, &coord_bg, next_vis, &theme,
                    );
                });
            }
            TRAY_CHECK_UPDATE => {
                coord_menu.emit_or_queue_main(
                    app_handle,
                    events::CHECK_UPDATE_REQUESTED,
                    true,
                    |pending, _| pending.check_update_requested = true,
                );
                crate::reveal_main_window(app_handle);
            }
            TRAY_QUIT => {
                crate::request_graceful_exit(
                    app_handle.clone(),
                    Arc::clone(&mgr_menu),
                    Arc::clone(&media_menu),
                );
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
                crate::reveal_main_window(tray.app_handle());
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardUrlMatch {
    pub url: String,
    pub is_media_stream: bool,
}

/// Checks if a parsed HTTP(S) URL points to a well-known streaming video watch page.
pub fn is_streaming_video_page_url(parsed: &Url) -> bool {
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    let path = parsed.path().trim_end_matches('/').to_ascii_lowercase();
    let query = parsed.query().unwrap_or("").to_ascii_lowercase();

    if host == "youtube.com" || host.ends_with(".youtube.com") {
        return (path == "/watch" && query.contains("v="))
            || path.starts_with("/shorts/")
            || path.starts_with("/live/");
    }
    if host == "youtu.be" {
        return path.len() > 1;
    }
    if host == "vimeo.com" || host.ends_with(".vimeo.com") {
        let seg = path.trim_start_matches('/');
        return !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit());
    }
    if host == "tiktok.com" || host.ends_with(".tiktok.com") {
        return path.contains("/video/") || path.starts_with("/t/");
    }
    if host == "bilibili.com" || host.ends_with(".bilibili.com") {
        return path.starts_with("/video/");
    }
    if host == "twitch.tv" || host.ends_with(".twitch.tv") {
        return path.starts_with("/videos/") || host.starts_with("clips.");
    }
    if host == "fb.watch" {
        return path.len() > 1;
    }
    if host == "facebook.com" || host.ends_with(".facebook.com") {
        return path.starts_with("/watch")
            || path.starts_with("/reel/")
            || path.contains("/videos/");
    }
    if host == "dailymotion.com" || host.ends_with(".dailymotion.com") {
        return path.starts_with("/video/");
    }
    false
}

/// Classifies clipboard text as either a downloadable direct file URL or a streaming media URL.
pub fn classify_clipboard_url(raw: &str, allowed_exts: &[String]) -> Option<ClipboardUrlMatch> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.contains(char::is_whitespace) {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }

    // 1. Streaming watch pages (YouTube, Vimeo, TikTok, Bilibili, Twitch, FB Watch, Dailymotion)
    if is_streaming_video_page_url(&parsed) {
        return Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: true,
        });
    }

    let path_lower = parsed.path().trim_end_matches('/').to_ascii_lowercase();
    let ext = path_lower.rsplit_once('.').map(|(_, e)| e)?;

    // 2. Adaptive streaming manifests (.m3u8 / .mpd)
    if matches!(ext, "m3u8" | "mpd") {
        return Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: true,
        });
    }

    // 3. Direct downloadable file extensions
    let builtin = [
        "zip", "rar", "7z", "tar", "gz", "xz", "zst", "iso", "exe", "msi", "dmg", "apk", "mp4",
        "mkv", "webm", "mov", "avi", "mp3", "flac", "wav", "m4a", "pdf", "epub",
    ];

    let matches_ext = builtin.contains(&ext)
        || allowed_exts
            .iter()
            .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(ext));

    if matches_ext {
        Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: false,
        })
    } else {
        None
    }
}

/// Checks if clipboard text is a clean single-line HTTP(S) URL pointing to a downloadable file or stream.
pub fn extract_downloadable_clipboard_url(raw: &str, allowed_exts: &[String]) -> Option<String> {
    classify_clipboard_url(raw, allowed_exts).map(|m| m.url)
}

pub fn spawn_clipboard_watcher(
    app: AppHandle,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    coordinator: Arc<WindowCoordinator>,
) {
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

                if let Some(matched) = classify_clipboard_url(trimmed, &custom_exts) {
                    let payload = ExtensionInterceptPayload {
                        url: matched.url.clone(),
                        page_url: if matched.is_media_stream {
                            Some(matched.url.clone())
                        } else {
                            None
                        },
                        file_name: None,
                        file_size: None,
                        mime_type: None,
                        referer: None,
                        user_agent: None,
                        cookies: None,
                        tab_title: None,
                        is_media_stream: Some(matched.is_media_stream),
                        sniffed_subtitles: None,
                    };
                    let app_cb = app.clone();
                    let mgr_cb = Arc::clone(&manager);
                    let media_cb = Arc::clone(&media);
                    let coord_cb = Arc::clone(&coordinator);
                    tauri::async_runtime::spawn(async move {
                        crate::window_manager::handle_captured_link(
                            app_cb,
                            mgr_cb,
                            media_cb,
                            coord_cb,
                            payload,
                            CaptureSource::Clipboard,
                        )
                        .await;
                    });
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

    #[test]
    fn test_classify_clipboard_url_distinguishes_direct_and_media_streams() {
        let direct = classify_clipboard_url("https://cdn.example.com/setup.exe", &[]).unwrap();
        assert!(!direct.is_media_stream);

        let hls =
            classify_clipboard_url("https://stream.example.com/live/master.m3u8?k=1", &[]).unwrap();
        assert!(hls.is_media_stream);

        let yt = classify_clipboard_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ", &[]).unwrap();
        assert!(yt.is_media_stream);

        let yt_short = classify_clipboard_url("https://youtu.be/dQw4w9WgXcQ", &[]).unwrap();
        assert!(yt_short.is_media_stream);

        // Plain YouTube homepage or Google search should not auto-pop capture dialogs
        assert!(classify_clipboard_url("https://www.youtube.com/", &[]).is_none());
        assert!(classify_clipboard_url("https://www.google.com/", &[]).is_none());
    }
}
