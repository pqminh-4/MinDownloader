use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{events, CaptureSource};
use crate::scheduler::QueueScheduler;
use crate::window_manager::WindowCoordinator;
use anyhow::Result;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

const TRAY_OPEN: &str = "tray_open";
const TRAY_RESUME_ALL: &str = "tray_resume_all";
const TRAY_PAUSE_ALL: &str = "tray_pause_all";
const TRAY_MINI_WIDGET: &str = "tray_mini_widget";
const TRAY_CHECK_UPDATE: &str = "tray_check_update";
const TRAY_QUIT: &str = "tray_quit";

struct TrayLabels {
    open: &'static str,
    resume_all: &'static str,
    pause_all: &'static str,
    mini_widget: &'static str,
    check_update: &'static str,
    quit: &'static str,
}

fn labels_for_lang(lang: &str) -> TrayLabels {
    if lang.trim().eq_ignore_ascii_case("en") {
        TrayLabels {
            open: "Open Min Downloader",
            resume_all: "Resume All",
            pause_all: "Pause All",
            mini_widget: "Show / Hide Mini Dropzone",
            check_update: "Check for Updates...",
            quit: "Quit Completely",
        }
    } else {
        TrayLabels {
            open: "Mở Min Downloader",
            resume_all: "Tiếp tục tất cả",
            pause_all: "Tạm dừng tất cả",
            mini_widget: "Hiện / Ẩn Mini Dropzone",
            check_update: "Kiểm tra cập nhật...",
            quit: "Thoát hoàn toàn",
        }
    }
}

/// Holds live references to the System Tray menu items so switching UI language
/// immediately updates the tray menu text without restarting the app (P2-03).
pub struct TrayMenuHandles {
    open_item: MenuItem<Wry>,
    resume_item: MenuItem<Wry>,
    pause_item: MenuItem<Wry>,
    mini_item: MenuItem<Wry>,
    update_item: MenuItem<Wry>,
    quit_item: MenuItem<Wry>,
}

impl TrayMenuHandles {
    pub fn refresh_language(&self, lang: &str) {
        let lbl = labels_for_lang(lang);
        let _ = self.open_item.set_text(lbl.open);
        let _ = self.resume_item.set_text(lbl.resume_all);
        let _ = self.pause_item.set_text(lbl.pause_all);
        let _ = self.mini_item.set_text(lbl.mini_widget);
        let _ = self.update_item.set_text(lbl.check_update);
        let _ = self.quit_item.set_text(lbl.quit);
    }
}

pub fn setup_system_tray(
    app: &AppHandle,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    scheduler: Arc<QueueScheduler>,
    coordinator: Arc<WindowCoordinator>,
) -> Result<Arc<TrayMenuHandles>> {
    let initial_lang = manager.get_settings().language;
    let lbl = labels_for_lang(&initial_lang);

    let open_item = MenuItem::with_id(app, TRAY_OPEN, lbl.open, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let resume_item = MenuItem::with_id(app, TRAY_RESUME_ALL, lbl.resume_all, true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, TRAY_PAUSE_ALL, lbl.pause_all, true, None::<&str>)?;
    let mini_item = MenuItem::with_id(app, TRAY_MINI_WIDGET, lbl.mini_widget, true, None::<&str>)?;
    let update_item =
        MenuItem::with_id(app, TRAY_CHECK_UPDATE, lbl.check_update, true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, TRAY_QUIT, lbl.quit, true, None::<&str>)?;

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

    let handles = Arc::new(TrayMenuHandles {
        open_item,
        resume_item,
        pause_item,
        mini_item,
        update_item,
        quit_item,
    });

    let mgr_menu = Arc::clone(&manager);
    let media_menu = Arc::clone(&media);
    let sched_menu = Arc::clone(&scheduler);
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
                let sc = Arc::clone(&sched_menu);
                tauri::async_runtime::spawn(async move {
                    sc.stop_all_running_queues().await;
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
                crate::request_graceful_exit_app(app_handle.clone());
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
    Ok(handles)
}

/// Delegates directly to `min_core::clipboard::spawn_clipboard_watcher` so retry backoff on
/// Windows autostart/RDP locks, clipboard handle re-acquisition, and `/playlist?list=` detection
/// remain single-sourced with zero duplicated regressions (P1-07).
pub fn spawn_clipboard_watcher(
    app: AppHandle,
    manager: Arc<DownloadManager>,
    media: Arc<MediaEngine>,
    coordinator: Arc<WindowCoordinator>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<(Mutex<bool>, Condvar)>,
) {
    let mgr_cb_outer = Arc::clone(&manager);
    let on_detected = Arc::new(move |payload: crate::models::ExtensionInterceptPayload| {
        let app_cb = app.clone();
        let mgr_cb = Arc::clone(&mgr_cb_outer);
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
    });

    let _ = min_core::clipboard::spawn_clipboard_watcher(manager, shutdown, wake, on_detected);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_labels_vi_and_en() {
        assert_eq!(labels_for_lang("vi").open, "Mở Min Downloader");
        assert_eq!(labels_for_lang("en").open, "Open Min Downloader");
        assert_eq!(labels_for_lang("EN").quit, "Quit Completely");
    }

    #[test]
    fn test_core_clipboard_classifier_includes_playlist() {
        let matched = min_core::clipboard::classify_clipboard_url(
            "https://www.youtube.com/playlist?list=PL1234567890",
            &[],
        )
        .expect("YouTube playlist URL should be classified as media");
        assert!(matched.is_media_stream);
    }
}
