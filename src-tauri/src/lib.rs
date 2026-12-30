pub mod commands;
pub mod tray;
pub mod updater;
pub mod window_manager;

pub use min_core::{
    engine, media, models, native_messaging, rpc_server, scheduler, storage, win_native,
};

use commands::AppState;
use engine::DownloadManager;
use media::{CancelReason, MediaEngine};
use models::{events, AppSettings, TaskStatus};
use rpc_server::RpcServerController;
use scheduler::QueueScheduler;
use updater::UpdaterController;
use window_manager::WindowCoordinator;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use storage::Database;
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewWindow, WindowEvent};

const SINGLE_INSTANCE_MUTEX: &str = "Local\\MinDownloader_SingleInstance_v1";
const SINGLE_INSTANCE_ACTIVATE_EVENT: &str = "Local\\MinDownloader_ActivateMain_v1";
const MAIN_WINDOW_TITLE: &str = "Min Downloader";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchFlags {
    pub autostart: bool,
    pub force_minimized: bool,
}

impl LaunchFlags {
    pub fn suppresses_single_instance_activation(self) -> bool {
        self.autostart || self.force_minimized
    }
}

pub fn parse_launch_flags<I, S>(args: I) -> LaunchFlags
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut flags = LaunchFlags::default();
    for arg in args {
        let normalized = arg.as_ref().trim().to_ascii_lowercase();
        match normalized.as_str() {
            "--autostart" | "/autostart" => flags.autostart = true,
            "--minimized" | "--hidden" | "/minimized" | "/hidden" => flags.force_minimized = true,
            _ => {}
        }
    }
    flags
}

/// Decides whether the main window (and floating Mini Dropzone) should stay hidden in the System Tray on boot.
/// Safety invariant: if the system tray icon failed to initialize (`tray_ready == false`), always show the window.
pub fn should_start_hidden(flags: LaunchFlags, settings: &AppSettings, tray_ready: bool) -> bool {
    if !tray_ready {
        return false;
    }
    flags.force_minimized || (flags.autostart && settings.start_minimized_to_tray)
}

/// Marks that the application is intentionally exiting so `RunEvent::ExitRequested`
/// allows process termination instead of keeping the tray daemon alive.
pub fn mark_explicit_exit(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.explicit_exit.store(true, Ordering::Release);
    }
}

/// Gracefully stops clipboard watcher, active scheduled queues, media/HTTP tasks,
/// localhost RPC server, flushes SQLite WAL, and terminates the process cleanly (P1-02).
pub fn request_graceful_exit_app(app: AppHandle) {
    mark_explicit_exit(&app);
    tauri::async_runtime::spawn(async move {
        if let Some(state) = app.try_state::<AppState>() {
            state.clipboard_shutdown.store(true, Ordering::Release);
            let (lock, cvar) = &*state.clipboard_wake;
            if let Ok(mut guard) = lock.lock() {
                *guard = true;
                cvar.notify_all();
            }
            state.scheduler.stop_all_running_queues().await;
            state
                .media
                .cancel_all_media_tasks(CancelReason::Pause)
                .await;
            let _ = state.manager.pause_all().await;
            state.rpc.stop().await;
            state.manager.database().checkpoint_wal();
        }
        app.exit(0);
    });
}

/// Reveals and focuses the main studio window, dynamically recreating its WebView2
/// off the UI thread when it was previously destroyed to System Tray to reclaim RAM.
pub fn reveal_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        let _ = w.set_focus();
        return;
    }

    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let theme = state.manager.get_settings().theme;
    let coord = Arc::clone(&state.coordinator);
    let app_bg = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = window_manager::open_or_focus_main_window(&app_bg, &coord, &theme) {
            tracing::error!("Failed to recreate main studio window: {}", err);
        }
    });
}

fn schedule_delayed_working_set_trim(delay_ms: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        win_native::trim_process_working_set();
    });
}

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
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    // Native Messaging Host mode: browser spawned min-downloader.exe with stdio pipes to fetch
    // rpc_port & X-Min-Token automatically without launching GUI or touching SingleInstanceGuard.
    if native_messaging::is_native_messaging_invocation(&raw_args) {
        if let Err(err) = native_messaging::run_stdio_host(&resolve_db_path()) {
            eprintln!("Min Downloader native messaging host error: {err:#}");
        }
        return;
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let launch_flags = parse_launch_flags(&raw_args);

    // Enforce single-instance execution so SQLite, RPC port, and scheduler are never duplicated.
    // A duplicate silent launch (--autostart / --minimized) exits quietly without popping up a hidden window.
    let single_instance_guard = match win_native::SingleInstanceGuard::acquire(
        SINGLE_INSTANCE_MUTEX,
        SINGLE_INSTANCE_ACTIVATE_EVENT,
        MAIN_WINDOW_TITLE,
        launch_flags.suppresses_single_instance_activation(),
    ) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            tracing::info!(
                "Min Downloader is already running (suppress_activation={}).",
                launch_flags.suppresses_single_instance_activation()
            );
            return;
        }
        Err(err) => {
            tracing::warn!("Single-instance guard unavailable: {}", err);
            None
        }
    };

    // Clean up any leftover temporary media cookie/proxy files from an abrupt previous crash (P1-11)
    let _ = media::cleanup_stale_media_temp_files();

    let db_path = resolve_db_path();
    let db = match Database::open(&db_path) {
        Ok(db) => db,
        Err(err) => {
            win_native::show_fatal_error_dialog(
                "Min Downloader — Lỗi khởi động CSDL",
                &format!(
                    "Không thể mở cơ sở dữ liệu tại:\n{}\n\nChi tiết: {err:#}\n\nVui lòng kiểm tra quyền ghi thư mục hoặc xem tệp có đang bị phần mềm khác khóa không.",
                    db_path.display()
                ),
            );
            return;
        }
    };
    let manager = match DownloadManager::new(db) {
        Ok(m) => m,
        Err(err) => {
            win_native::show_fatal_error_dialog(
                "Min Downloader — Lỗi khởi tạo Engine",
                &format!("Không thể khởi tạo trình quản lý tải xuống:\n{err:#}"),
            );
            return;
        }
    };
    let media = MediaEngine::new();
    let scheduler = QueueScheduler::new(Arc::clone(&manager), Arc::clone(&media));
    let coordinator = Arc::new(WindowCoordinator::new());

    let tray_ready = Arc::new(AtomicBool::new(false));
    let explicit_exit = Arc::new(AtomicBool::new(false));
    let clipboard_shutdown = Arc::new(AtomicBool::new(false));
    let clipboard_wake = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let last_minimize_trim_ms = Arc::new(AtomicI64::new(0));

    let mgr_for_setup = Arc::clone(&manager);
    let media_for_setup = Arc::clone(&media);
    let sched_for_setup = Arc::clone(&scheduler);
    let coord_for_setup = Arc::clone(&coordinator);
    let tray_ready_setup = Arc::clone(&tray_ready);
    let explicit_exit_setup = Arc::clone(&explicit_exit);
    let clip_shut_setup = Arc::clone(&clipboard_shutdown);
    let clip_wake_setup = Arc::clone(&clipboard_wake);

    let mgr_for_win_event = Arc::clone(&manager);
    let coord_for_win_event = Arc::clone(&coordinator);
    let tray_ready_win = Arc::clone(&tray_ready);
    let last_trim_win = Arc::clone(&last_minimize_trim_ms);
    let explicit_exit_run = Arc::clone(&explicit_exit);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();

            // 1. Setup System Tray, Single-Instance Activation Listener, Graceful Exit Event & Clipboard Watcher
            let tray_menu_handles = match tray::setup_system_tray(
                &handle,
                Arc::clone(&mgr_for_setup),
                Arc::clone(&media_for_setup),
                Arc::clone(&sched_for_setup),
                Arc::clone(&coord_for_setup),
            ) {
                Ok(handles) => {
                    tray_ready_setup.store(true, Ordering::Release);
                    Some(handles)
                }
                Err(err) => {
                    tracing::error!("Failed to create system tray icon: {}", err);
                    None
                }
            };
            let tray_ok = tray_menu_handles.is_some();
            if let Some(mut guard) = single_instance_guard {
                let handle_activate = handle.clone();
                guard.start_activation_listener(move || {
                    reveal_main_window(&handle_activate);
                });
                app.manage(guard);
            }
            let handle_ext_exit = handle.clone();
            win_native::start_graceful_exit_listener(move || {
                request_graceful_exit_app(handle_ext_exit.clone());
            });
            tray::spawn_clipboard_watcher(
                handle.clone(),
                Arc::clone(&mgr_for_setup),
                Arc::clone(&media_for_setup),
                Arc::clone(&coord_for_setup),
                Arc::clone(&clip_shut_setup),
                Arc::clone(&clip_wake_setup),
            );

            // 2. Wire Scheduler Power Safety Countdown & Queue Completion Event Emitters
            let handle_power = handle.clone();
            let coord_power = Arc::clone(&coord_for_setup);
            sched_for_setup.set_power_countdown_listener(move |payload| {
                let should_reveal = !payload.cancelled && payload.remaining_seconds == 60;
                coord_power.emit_or_queue_main(
                    &handle_power,
                    events::POWER_COUNTDOWN,
                    payload,
                    |pending, ev| {
                        pending.power_countdown = if ev.cancelled || ev.remaining_seconds == 0 {
                            None
                        } else {
                            Some(ev)
                        };
                    },
                );
                // Bring main window to foreground on first countdown tick so user ALWAYS sees safety banner
                if should_reveal {
                    reveal_main_window(&handle_power);
                }
            });
            let handle_queue_done = handle.clone();
            sched_for_setup.set_queue_completed_listener(move |payload| {
                if !handle_queue_done.webview_windows().is_empty() {
                    let _ = handle_queue_done.emit(events::QUEUE_COMPLETED, payload);
                }
            });
            let sched_boot = Arc::clone(&sched_for_setup);
            tauri::async_runtime::spawn(async move {
                sched_boot.spawn_background_loop();
            });

            // 3. Create & Start Localhost RPC Bridge Controller (with live port rebinding)
            //    Dispatch capture asynchronously so /api/v1/intercept returns HTTP 200 in <2ms
            //    (well under the browser extension's 850ms timeout to prevent double-downloads).
            let handle_rpc = handle.clone();
            let mgr_rpc = Arc::clone(&mgr_for_setup);
            let media_rpc = Arc::clone(&media_for_setup);
            let coord_rpc = Arc::clone(&coord_for_setup);
            let on_intercept = Arc::new(move |payload: models::ExtensionInterceptPayload| {
                let app_cb = handle_rpc.clone();
                let mgr_cb = Arc::clone(&mgr_rpc);
                let media_cb = Arc::clone(&media_rpc);
                let coord_cb = Arc::clone(&coord_rpc);
                tauri::async_runtime::spawn(async move {
                    window_manager::handle_captured_link(
                        app_cb,
                        mgr_cb,
                        media_cb,
                        coord_cb,
                        payload,
                        models::CaptureSource::Extension,
                    )
                    .await;
                });
            });
            let rpc_controller = RpcServerController::new(
                Arc::clone(&mgr_for_setup),
                Arc::clone(&media_for_setup),
                on_intercept,
            );
            let handle_pair = handle.clone();
            let coord_pair = Arc::clone(&coord_for_setup);
            rpc_controller.set_pair_request_listener(move |ev| {
                coord_pair.emit_or_queue_main(
                    &handle_pair,
                    events::EXTENSION_PAIR_REQUEST,
                    ev,
                    |pending, req| pending.extension_pair_request = Some(req),
                );
                reveal_main_window(&handle_pair);
            });
            let handle_show = handle.clone();
            rpc_controller.set_show_window_listener(move || {
                reveal_main_window(&handle_show);
            });
            let sched_for_rpc_pause = Arc::clone(&sched_for_setup);
            rpc_controller.set_pause_all_queues_listener(move || {
                let sc = Arc::clone(&sched_for_rpc_pause);
                async move {
                    sc.stop_all_running_queues().await;
                }
            });
            let rpc_port = mgr_for_setup.get_settings().rpc_port;
            let rpc_boot = Arc::clone(&rpc_controller);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = rpc_boot.start_or_rebind(rpc_port).await {
                    tracing::warn!("Could not bind RPC bridge port {}: {}", rpc_port, err);
                }
            });

            // Auto-register Native Messaging Host manifests & HKCU registry keys in release builds
            #[cfg(not(debug_assertions))]
            {
                if let Ok(exe_path) = std::env::current_exe() {
                    let manifest_dir = native_messaging::default_native_messaging_dir();
                    if let Err(err) = native_messaging::register_native_messaging_hosts(
                        &manifest_dir,
                        &exe_path,
                        None,
                        true,
                    ) {
                        tracing::warn!("Could not register Native Messaging Host: {}", err);
                    }
                }
            }

            let updater_controller = Arc::new(UpdaterController::new());
            updater::spawn_background_update_checker(
                handle.clone(),
                Arc::clone(&mgr_for_setup),
                Arc::clone(&updater_controller),
                Arc::clone(&coord_for_setup),
            );

            app.manage(AppState {
                manager: Arc::clone(&mgr_for_setup),
                media: Arc::clone(&media_for_setup),
                scheduler: Arc::clone(&sched_for_setup),
                rpc: rpc_controller,
                updater: updater_controller,
                coordinator: Arc::clone(&coord_for_setup),
                explicit_exit: explicit_exit_setup,
                tray_menu: tray_menu_handles,
                clipboard_shutdown: clip_shut_setup,
                clipboard_wake: clip_wake_setup,
            });

            // 4. Spawn Window-Aware Telemetry Loop:
            //    - 0 WebView2 windows open: 0 JSON telemetry emitted (pure low-power tray daemon)
            //    - Active transfers with UI open: 140ms live cadence
            //    - Idle with UI open: emit only on state change or gentle 2000ms heartbeat
            let mgr_telemetry = Arc::clone(&mgr_for_setup);
            let handle_telemetry = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut completed_seen: HashSet<String> = mgr_telemetry
                    .list_downloads()
                    .into_iter()
                    .filter(|t| t.status == TaskStatus::Completed)
                    .map(|t| t.id)
                    .collect();
                let mut last_idle_digest: Option<(usize, u64, usize)> = None;
                let mut last_idle_emit = std::time::Instant::now();

                loop {
                    let has_windows = !handle_telemetry.webview_windows().is_empty();
                    if !has_windows {
                        // Track completion transitions cleanly while hidden without serializing WebView frames
                        let tasks = mgr_telemetry.list_downloads();
                        let live_ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
                        completed_seen.retain(|id| live_ids.contains(id.as_str()));
                        let any_active = tasks.iter().any(|t| {
                            matches!(
                                t.status,
                                TaskStatus::Downloading
                                    | TaskStatus::Probing
                                    | TaskStatus::MergingMedia
                                    | TaskStatus::VerifyingChecksum
                            )
                        });
                        for t in &tasks {
                            if t.status == TaskStatus::Completed {
                                completed_seen.insert(t.id.clone());
                            }
                        }
                        last_idle_digest = None;
                        tokio::time::sleep(Duration::from_millis(if any_active { 600 } else { 1500 })).await;
                        continue;
                    }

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
                    if active {
                        last_idle_digest = None;
                        let _ = handle_telemetry.emit(events::TELEMETRY, frame);
                        tokio::time::sleep(Duration::from_millis(140)).await;
                    } else {
                        let total_dl: u64 = frame.tasks.iter().map(|t| t.downloaded_bytes).sum();
                        let completed_cnt = frame
                            .tasks
                            .iter()
                            .filter(|t| t.status == TaskStatus::Completed)
                            .count();
                        let digest = (frame.tasks.len(), total_dl, completed_cnt);
                        let changed = last_idle_digest != Some(digest);
                        if changed || last_idle_emit.elapsed() >= Duration::from_millis(2000) {
                            last_idle_digest = Some(digest);
                            last_idle_emit = std::time::Instant::now();
                            let _ = handle_telemetry.emit(events::TELEMETRY, frame);
                        }
                        tokio::time::sleep(Duration::from_millis(650)).await;
                    }
                }
            });

            // 5. Reconcile Windows Startup Registry with SQLite settings (release builds only so
            //    `pnpm tauri dev` never overwrites an installed production Registry Run path):
            //    - Auto-upgrade existing v1.0.0–v1.0.3 registry entries to include `--autostart`
            //    - Adopt startup entry enabled during fresh GlassSetup installation into SQLite settings
            #[allow(unused_mut)]
            let mut initial_settings = mgr_for_setup.get_settings();
            #[cfg(not(debug_assertions))]
            {
                if initial_settings.launch_at_startup {
                    if let Err(err) = win_native::set_launch_at_startup(true) {
                        tracing::warn!("Could not refresh Windows startup registry entry: {}", err);
                    }
                } else if win_native::is_launch_at_startup_enabled() {
                    initial_settings.launch_at_startup = true;
                    if let Ok(synced) = mgr_for_setup.update_settings(initial_settings.clone()) {
                        initial_settings = synced;
                    }
                    let _ = win_native::set_launch_at_startup(true);
                }
            }

            if should_start_hidden(launch_flags, &initial_settings, tray_ok) {
                tracing::info!(
                    "Min Downloader started in ultra-light System Tray mode with 0 WebView2 windows (autostart={}, force_minimized={}).",
                    launch_flags.autostart,
                    launch_flags.force_minimized
                );
                schedule_delayed_working_set_trim(300);
            } else {
                if let Err(err) = window_manager::open_or_focus_main_window(
                    &handle,
                    &coord_for_setup,
                    &initial_settings.theme,
                ) {
                    tracing::error!("Failed to open initial main window: {}", err);
                }
                if initial_settings.show_mini_widget {
                    if let Err(err) = window_manager::open_or_focus_mini_widget(
                        &handle,
                        &coord_for_setup,
                        &initial_settings.theme,
                    ) {
                        tracing::warn!("Failed to open initial Mini Dropzone: {}", err);
                    }
                }
            }

            Ok(())
        })
        .on_window_event(move |window, event| {
            let label = window.label();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if label == "main" {
                        if mgr_for_win_event.get_settings().close_to_tray
                            && tray_ready_win.load(Ordering::Acquire)
                        {
                            // Destroy WebView2 completely when closing to System Tray so Chromium
                            // releases ~175 MB RAM; `RunEvent::ExitRequested` keeps Rust tray daemon alive.
                            coord_for_win_event.set_main_ready(false);
                        } else {
                            api.prevent_close();
                            request_graceful_exit_app(window.app_handle().clone());
                        }
                    } else if label == "mini-widget" {
                        // Let mini-widget destroy cleanly to reclaim memory and sync setting off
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
                WindowEvent::Resized(_) if label == "main" => {
                    if window.is_minimized().unwrap_or(false) {
                        let now_ms = chrono::Utc::now().timestamp_millis();
                        let prev = last_trim_win.load(Ordering::Relaxed);
                        if now_ms - prev >= 5_000 {
                            last_trim_win.store(now_ms, Ordering::Relaxed);
                            schedule_delayed_working_set_trim(200);
                        }
                    }
                }
                WindowEvent::Destroyed => {
                    if label == "main" {
                        coord_for_win_event.set_main_ready(false);
                        schedule_delayed_working_set_trim(450);
                    } else if label == "mini-widget" {
                        schedule_delayed_working_set_trim(450);
                    } else {
                        coord_for_win_event.on_window_destroyed(label);
                    }
                }
                _ => {}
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
            commands::update_ytdlp,
            commands::install_ffmpeg,
            commands::update_task_properties,
            commands::assign_task_to_queue,
            commands::set_task_max_connections,
            commands::clear_completed_tasks,
            commands::retry_failed_downloads,
            commands::cleanup_orphan_temp_files,
            commands::import_links_from_file,
            commands::export_tasks_to_file,
            commands::backup_database,
            commands::vacuum_database,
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
            commands::get_native_messaging_status,
            commands::register_native_messaging_host,
            commands::approve_extension_pairing,
            commands::reject_extension_pairing,
            commands::toggle_mini_widget,
            commands::consume_pending_main_events,
            commands::open_transfer_window,
            commands::get_capture_session,
            commands::dismiss_capture_session,
            commands::promote_capture_to_transfer,
            commands::capture_external_url,
            commands::reveal_main_window_cmd,
            commands::check_for_update,
            commands::install_available_update,
            commands::skip_update_version,
            commands::open_release_page,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Min Downloader")
        .run(move |_app_handle, event| {
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
                // Only keep tray daemon alive when the last window closed (`code.is_none()`),
                // never block programmatic `app.exit(code)` calls (P1-02).
                if code.is_none() && !explicit_exit_run.load(Ordering::Acquire) {
                    api.prevent_exit();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_launch_flags_variants() {
        assert_eq!(parse_launch_flags(Vec::<&str>::new()), LaunchFlags::default());

        let auto = parse_launch_flags(["--autostart"]);
        assert!(auto.autostart);
        assert!(!auto.force_minimized);
        assert!(auto.suppresses_single_instance_activation());

        let auto_upper = parse_launch_flags(["--AUTOSTART"]);
        assert!(auto_upper.autostart);

        let mini = parse_launch_flags(["--minimized"]);
        assert!(!mini.autostart);
        assert!(mini.force_minimized);
        assert!(mini.suppresses_single_instance_activation());

        let hidden = parse_launch_flags(["/hidden"]);
        assert!(hidden.force_minimized);
    }

    #[test]
    fn test_should_start_hidden_matrix_and_tray_safety_fallback() {
        let mut settings = AppSettings::default();
        assert!(settings.start_minimized_to_tray);

        // Normal launch always shows main window
        assert!(!should_start_hidden(LaunchFlags::default(), &settings, true));

        // --autostart hides when start_minimized_to_tray is true AND tray is ready
        let auto = LaunchFlags {
            autostart: true,
            force_minimized: false,
        };
        assert!(should_start_hidden(auto, &settings, true));

        // Safety fallback: if System Tray failed to create, NEVER hide the main window
        assert!(!should_start_hidden(auto, &settings, false));

        // Respect user turning OFF start_minimized_to_tray
        settings.start_minimized_to_tray = false;
        assert!(!should_start_hidden(auto, &settings, true));

        // Explicit --minimized overrides start_minimized_to_tray when tray is ready
        let forced = LaunchFlags {
            autostart: false,
            force_minimized: true,
        };
        assert!(should_start_hidden(forced, &settings, true));
        assert!(!should_start_hidden(forced, &settings, false));
    }

    #[test]
    fn test_legacy_settings_json_defaults_start_minimized_to_tray_true() {
        let legacy_json = r#"{
            "language": "vi",
            "theme": "dark",
            "closeToTray": true,
            "launchAtStartup": true
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.launch_at_startup);
        assert!(parsed.start_minimized_to_tray);
        assert!(parsed.standalone_capture_window);
        assert!(!parsed.skip_capture_dialog);
        assert!(parsed.clipboard_popup_enabled);
        assert!(!parsed.auto_open_transfer_window_manual);
        assert!(!parsed.auto_close_transfer_on_complete);
    }
}
