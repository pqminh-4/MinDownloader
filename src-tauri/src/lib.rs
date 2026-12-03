pub mod commands;
pub mod engine;
pub mod media;
pub mod models;
pub mod rpc_server;
pub mod scheduler;
pub mod storage;
pub mod tray;
pub mod updater;
pub mod win_native;

use commands::AppState;
use engine::DownloadManager;
use media::{CancelReason, MediaEngine};
use models::{events, TaskStatus};
use rpc_server::RpcServerController;
use scheduler::QueueScheduler;
use updater::UpdaterController;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use storage::Database;
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewWindow, WindowEvent};

const SINGLE_INSTANCE_MUTEX: &str = "Local\\MinDownloader_SingleInstance_v1";
const MAIN_WINDOW_TITLE: &str = "Min Downloader — Futuristic Glass Studio";

pub fn apply_glass_window_effects(window: &WebviewWindow, theme_mode: &str) {
    if let Ok(app_icon) = Image::from_bytes(include_bytes!("../icons/128x128@2x.png")) {
        let _ = window.set_icon(app_icon);
    }

    let target_theme = match theme_mode {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    };
    let _ = window.set_theme(target_theme);

    #[cfg(target_os = "windows")]
    {
        let effects = EffectsBuilder::new()
            .effects([Effect::Mica, Effect::Acrylic])
            .build();
        let _ = window.set_effects(effects);
    }
}

pub fn sync_all_window_themes(app: &AppHandle, theme_mode: &str) {
    for (label, win) in app.webview_windows() {
        if label == "mini-widget" {
            let target_theme = match theme_mode {
                "dark" => Some(Theme::Dark),
                "light" => Some(Theme::Light),
                _ => None,
            };
            let _ = win.set_theme(target_theme);
        } else {
            apply_glass_window_effects(&win, theme_mode);
        }
    }
}

fn resolve_db_path() -> PathBuf {
    let dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("min_downloader.db")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    // Enforce single-instance execution so SQLite, RPC port, and scheduler are never duplicated
    let _single_instance_guard =
        match win_native::SingleInstanceGuard::acquire(SINGLE_INSTANCE_MUTEX, MAIN_WINDOW_TITLE) {
            Ok(Some(guard)) => Some(guard),
            Ok(None) => {
                tracing::info!("Min Downloader is already running; activated existing window.");
                return;
            }
            Err(err) => {
                tracing::warn!("Single-instance guard unavailable: {}", err);
                None
            }
        };

    let db =
        Database::open(&resolve_db_path()).expect("Failed to open Min Downloader SQLite WAL DB");
    let manager = DownloadManager::new(db).expect("Failed to initialize DownloadManager");
    let media = MediaEngine::new();
    let scheduler = QueueScheduler::new(Arc::clone(&manager), Arc::clone(&media));

    let tray_ready = Arc::new(AtomicBool::new(false));
    let mgr_for_setup = Arc::clone(&manager);
    let media_for_setup = Arc::clone(&media);
    let sched_for_setup = Arc::clone(&scheduler);
    let tray_ready_setup = Arc::clone(&tray_ready);

    let mgr_for_win_event = Arc::clone(&manager);
    let media_for_win_event = Arc::clone(&media);
    let tray_ready_win = Arc::clone(&tray_ready);

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();

            // 1. Setup System Tray & Clipboard URL Watcher
            match tray::setup_system_tray(
                &handle,
                Arc::clone(&mgr_for_setup),
                Arc::clone(&media_for_setup),
            ) {
                Ok(()) => tray_ready_setup.store(true, Ordering::Release),
                Err(err) => {
                    tracing::error!("Failed to create system tray icon: {}", err);
                }
            }
            tray::spawn_clipboard_watcher(handle.clone(), Arc::clone(&mgr_for_setup));

            // 2. Wire Scheduler Power Safety Countdown & Queue Completion Event Emitters
            let handle_power = handle.clone();
            sched_for_setup.set_power_countdown_listener(move |payload| {
                // Bring main window to foreground on first countdown tick so user ALWAYS sees safety banner
                if !payload.cancelled && payload.remaining_seconds == 60 {
                    if let Some(w) = handle_power.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
                let _ = handle_power.emit(events::POWER_COUNTDOWN, payload);
            });
            let handle_queue_done = handle.clone();
            sched_for_setup.set_queue_completed_listener(move |payload| {
                let _ = handle_queue_done.emit(events::QUEUE_COMPLETED, payload);
            });
            sched_for_setup.spawn_background_loop();

            // 3. Create & Start Localhost RPC Bridge Controller (with live port rebinding)
            let handle_rpc = handle.clone();
            let on_intercept = Arc::new(move |payload: models::ExtensionInterceptPayload| {
                if let Some(w) = handle_rpc.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
                let _ = handle_rpc.emit(events::INTERCEPT_DOWNLOAD, payload);
            });
            let rpc_controller = RpcServerController::new(
                Arc::clone(&mgr_for_setup),
                Arc::clone(&media_for_setup),
                on_intercept,
            );
            let rpc_port = mgr_for_setup.get_settings().rpc_port;
            let rpc_boot = Arc::clone(&rpc_controller);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = rpc_boot.start_or_rebind(rpc_port).await {
                    tracing::warn!("Could not bind RPC bridge port {}: {}", rpc_port, err);
                }
            });

            let updater_controller = Arc::new(UpdaterController::new());
            updater::spawn_background_update_checker(
                handle.clone(),
                Arc::clone(&mgr_for_setup),
                Arc::clone(&updater_controller),
            );

            app.manage(AppState {
                manager: Arc::clone(&mgr_for_setup),
                media: Arc::clone(&media_for_setup),
                scheduler: Arc::clone(&sched_for_setup),
                rpc: rpc_controller,
                updater: updater_controller,
            });

            // 4. Spawn Real-Time Batched Telemetry Loop (140ms active / 600ms idle)
            let mgr_telemetry = Arc::clone(&mgr_for_setup);
            let handle_telemetry = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut completed_seen: HashSet<String> = mgr_telemetry
                    .list_downloads()
                    .into_iter()
                    .filter(|t| t.status == TaskStatus::Completed)
                    .map(|t| t.id)
                    .collect();

                loop {
                    let frame = mgr_telemetry.build_telemetry_frame();
                    let live_ids: HashSet<&str> =
                        frame.tasks.iter().map(|t| t.id.as_str()).collect();
                    completed_seen.retain(|id| live_ids.contains(id.as_str()));

                    for t in &frame.tasks {
                        if t.status == TaskStatus::Completed && completed_seen.insert(t.id.clone())
                        {
                            let _ = handle_telemetry.emit(
                                events::TASK_COMPLETED,
                                json!({
                                    "taskId": t.id,
                                    "fileName": t.file_name,
                                }),
                            );
                        }
                    }

                    let active = frame.active_task_count > 0;
                    let _ = handle_telemetry.emit(events::TELEMETRY, frame);

                    tokio::time::sleep(Duration::from_millis(if active { 140 } else { 600 })).await;
                }
            });

            // Apply initial glass theme and show Mini Dropzone if configured
            let initial_settings = mgr_for_setup.get_settings();
            sync_all_window_themes(&handle, &initial_settings.theme);

            if initial_settings.show_mini_widget {
                if let Some(w) = handle.get_webview_window("mini-widget") {
                    let _ = w.show();
                }
            }

            Ok(())
        })
        .on_window_event(move |window, event| {
            let label = window.label();
            if let WindowEvent::CloseRequested { api, .. } = event {
                if label == "main" {
                    // Always intercept close on main: either hide to tray OR gracefully shut down
                    // everything (including hidden mini-widget & active yt-dlp/HTTP tasks) and exit!
                    api.prevent_close();
                    if mgr_for_win_event.get_settings().close_to_tray
                        && tray_ready_win.load(Ordering::Acquire)
                    {
                        let _ = window.hide();
                    } else {
                        let m = Arc::clone(&mgr_for_win_event);
                        let med = Arc::clone(&media_for_win_event);
                        let app_handle = window.app_handle().clone();
                        tauri::async_runtime::spawn(async move {
                            med.cancel_all_media_tasks(CancelReason::Pause).await;
                            let _ = m.pause_all().await;
                            app_handle.exit(0);
                        });
                    }
                } else if label == "mini-widget" {
                    // Prevent Alt+F4 from permanently destroying the pre-created mini-widget window
                    api.prevent_close();
                    let _ = window.hide();
                    let mut s = mgr_for_win_event.get_settings();
                    if s.show_mini_widget {
                        s.show_mini_widget = false;
                        if let Ok(updated) = mgr_for_win_event.update_settings(s) {
                            let _ = window
                                .app_handle()
                                .emit(events::SETTINGS_CHANGED, updated);
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::probe_url,
            commands::add_download,
            commands::add_batch_downloads,
            commands::expand_batch_pattern,
            commands::pause_download,
            commands::resume_download,
            commands::pause_all,
            commands::resume_all,
            commands::delete_download,
            commands::refresh_download_url,
            commands::set_task_speed_limit,
            commands::verify_task_checksum,
            commands::list_downloads,
            commands::get_task_logs,
            commands::open_task_file,
            commands::open_task_folder,
            commands::probe_media_url,
            commands::get_binary_tools_status,
            commands::install_ytdlp,
            commands::list_queues,
            commands::save_queue,
            commands::delete_queue,
            commands::start_queue,
            commands::stop_queue,
            commands::cancel_power_action,
            commands::get_settings,
            commands::update_settings,
            commands::get_rpc_bridge_status,
            commands::get_extension_install_dir,
            commands::toggle_mini_widget,
            commands::open_transfer_window,
            commands::check_for_update,
            commands::install_available_update,
            commands::skip_update_version,
            commands::open_release_page,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Min Downloader");
}
