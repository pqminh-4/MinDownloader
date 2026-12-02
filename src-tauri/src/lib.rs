pub mod commands;
pub mod engine;
pub mod media;
pub mod models;
pub mod rpc_server;
pub mod scheduler;
pub mod storage;
pub mod tray;

use commands::AppState;
use engine::DownloadManager;
use media::MediaEngine;
use models::{events, TaskStatus};
use scheduler::QueueScheduler;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use storage::Database;
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewWindow, WindowEvent};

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

    let db = Database::open(&resolve_db_path()).expect("Failed to open Min Downloader SQLite WAL DB");
    let manager = DownloadManager::new(db).expect("Failed to initialize DownloadManager");
    let media = MediaEngine::new();
    let scheduler = QueueScheduler::new(Arc::clone(&manager));

    let mgr_for_setup = Arc::clone(&manager);
    let sched_for_setup = Arc::clone(&scheduler);
    let mgr_for_win_event = Arc::clone(&manager);

    tauri::Builder::default()
        .manage(AppState {
            manager,
            media,
            scheduler,
        })
        .setup(move |app| {
            let handle = app.handle().clone();

            // 1. Setup System Tray & Clipboard URL Watcher
            let _ = tray::setup_system_tray(&handle, Arc::clone(&mgr_for_setup));
            tray::spawn_clipboard_watcher(handle.clone(), Arc::clone(&mgr_for_setup));

            // 2. Wire Scheduler Power Safety Countdown Event Emitter
            let handle_power = handle.clone();
            sched_for_setup.set_power_countdown_listener(move |payload| {
                let _ = handle_power.emit(events::POWER_COUNTDOWN, payload);
            });
            sched_for_setup.spawn_background_loop();

            // 3. Start Localhost RPC Bridge Server (127.0.0.1:46890) for Chrome/Edge Extension
            let rpc_port = mgr_for_setup.get_settings().rpc_port;
            let mgr_rpc = Arc::clone(&mgr_for_setup);
            let handle_rpc = handle.clone();
            tauri::async_runtime::spawn(async move {
                let on_intercept = Arc::new(move |payload: models::ExtensionInterceptPayload| {
                    if let Some(w) = handle_rpc.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                    let _ = handle_rpc.emit(events::INTERCEPT_DOWNLOAD, payload);
                });
                if let Err(err) =
                    rpc_server::spawn_rpc_bridge_server(rpc_port, mgr_rpc, on_intercept).await
                {
                    tracing::warn!("Could not bind RPC bridge port {}: {}", rpc_port, err);
                }
            });

            // 4. Spawn Real-Time Batched Telemetry Loop (150ms active / 600ms idle)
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

            // Show Mini Dropzone on startup if enabled in persisted settings
            let initial_theme = mgr_for_setup.get_settings().theme.clone();
            sync_all_window_themes(&handle, &initial_theme);

            if mgr_for_setup.get_settings().show_mini_widget {
                if let Some(w) = handle.get_webview_window("mini-widget") {
                    let _ = w.show();
                }
            }

            Ok(())
        })
        .on_window_event(move |window, event| {
            // IDM-style Close-to-Tray behavior on main window
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if mgr_for_win_event.get_settings().close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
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
            commands::toggle_mini_widget,
            commands::open_transfer_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Min Downloader");
}
