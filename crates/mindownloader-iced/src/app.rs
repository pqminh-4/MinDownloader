//! Pure Rust Native Iced 0.14 Multi-Window Daemon for Min Downloader v2.0 Pro Workstation.
//! Coordinates Main Pro Workstation, Standalone Capture Window, Per-File Transfer Progress Popup,
//! Always-on-Top Mini Dropzone Pill, Windows System Tray, Single-Instance Activation, and Win32
//! `ITaskbarList3` Taskbar Progress — routed 100% through `min_core::runtime::CoreRuntime`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{
    window, Alignment, Element, Length, Padding, Size, Subscription, Task, Theme,
};
use min_core::models::{
    events, AddDownloadRequest, AppSettings, BandwidthSchedule, BatchExpandRequest,
    BinaryToolStatus, CaptureSource, ChecksumAlgorithm, ConnectionLogEntry, DownloadCategory,
    DownloadQueue, DownloadTaskSnapshot, ProbeUrlRequest, RpcBridgeStatus, SiteRule,
    TaskPostAction, TaskStatus, TelemetryFrame, UpdateInfo, UpdateProgressEvent,
    UpdateTaskPropertiesRequest,
};
use min_core::runtime::{CapturedEventEnvelope, CoreInitConfig, CoreRuntime};
use min_core::scheduler::{PowerCountdownPayload, QueueCompletedPayload};
use min_core::win_native::{self, TaskbarProgressState};
use minstudio_ui::dock::{spatial_shell, FloatingDockState, SpatialShellProps};
use minstudio_ui::fonts::UI_MEDIUM;
use minstudio_ui::theme::{badge_pill_style, ghost_btn_style, StudioTheme};
use minstudio_ui::{
    apply_window_backdrop_for_id, run_with_window_hwnd, svg_icon, workstation_split_frame, AppId,
    BackdropStatus, GlassSettings, Icon, LayoutPreset, ThemeMode, DOCK_METRICS,
};
use tokio::sync::mpsc;

use crate::load_app_icon;
use crate::messages::{
    next_duplicate_policy, AppSignal, CaptureMode, FilterView, MediaFormatFilter, Message,
    SettingsTab, ShortcutAction, SortColumn, StatusFilter, WindowRole,
};
use crate::modals::{
    build_palette_commands, view_add_download_modal, view_checksum_modal,
    view_command_palette_modal, view_context_menu_modal, view_delete_confirm_modal,
    view_update_modal,
};
use crate::state::{
    AddDownloadForm, BatchDownloadState, BatchItemRow, CaptureWindowState, ChecksumModalState,
    CommandPaletteState, DeleteConfirmState, MediaGrabberState, QueueFormState, SettingsInputs,
    ToastItem, TransferWindowState,
};
use crate::styles::{
    blur_mode_to_str, is_active_status, parse_blur_mode, parse_theme_mode, theme_mode_to_str,
};
use crate::telemetry_widgets::{
    format_speed_compact, task_progress_ratio, truncate_middle, SpeedHistorySampler,
    ThroughputStats,
};
use crate::tray::{TrayAction, TrayController};
use crate::views::batch_view::view_batch_workspace;
use crate::views::media_grabber::view_media_grabber;
use crate::views::queue_scheduler::view_queues_workspace;
use crate::views::settings_view::view_settings_workspace;
use crate::views::workspace::{
    view_bottom_action_dock, view_downloads_workspace, view_main_dock, view_main_header,
    view_telemetry_inspector,
};
use crate::windows::capture_window::view_capture_window;
use crate::windows::dropzone_window::view_dropzone_window;
use crate::windows::transfer_window::view_transfer_window;

const MAX_RPC_EVENTS: usize = 16;
const MAX_TOASTS: usize = 3;

#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchOptions {
    pub autostart: bool,
    pub start_minimized: bool,
}

static LAUNCH_OPTS: OnceLock<LaunchOptions> = OnceLock::new();
static SIGNAL_TX: OnceLock<mpsc::UnboundedSender<AppSignal>> = OnceLock::new();
static SIGNAL_RX: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<AppSignal>>>> = OnceLock::new();

pub fn set_launch_options(opts: LaunchOptions) {
    let _ = LAUNCH_OPTS.set(opts);
}

pub fn emit_show_main_window() {
    if let Some(tx) = SIGNAL_TX.get() {
        let _ = tx.send(AppSignal::ShowMainWindow);
    }
}

fn take_signal_rx() -> Option<mpsc::UnboundedReceiver<AppSignal>> {
    SIGNAL_RX.get().and_then(|m| m.lock().ok()?.take())
}

pub struct MinDownloaderApp {
    core: Option<Arc<CoreRuntime>>,
    signal_tx: mpsc::UnboundedSender<AppSignal>,
    _tray: Option<TrayController>,
    shutting_down: bool,

    // Multi-window daemon registry
    windows: HashMap<window::Id, WindowRole>,
    window_backdrops: HashMap<window::Id, BackdropStatus>,
    window_sizes: HashMap<window::Id, (f32, f32)>,
    main_window_id: Option<window::Id>,
    dropzone_window_id: Option<window::Id>,
    captures: HashMap<String, CaptureWindowState>,
    transfers: HashMap<window::Id, TransferWindowState>,
    file_drag_hover: HashSet<window::Id>,

    // Theme & VisionOS Glass
    theme_mode: ThemeMode,
    glass: GlassSettings,
    dock: FloatingDockState,
    dock_last_tick: Option<Instant>,
    started_at: Instant,
    cursor_pos: [f32; 2],
    is_vi: bool,

    // Navigation, Table, Filter, Sort, Selection
    filter: FilterView,
    status_filter: StatusFilter,
    category_filter: Option<DownloadCategory>,
    sort_col: SortColumn,
    sort_asc: bool,
    search_query: String,
    checked_ids: HashSet<String>,
    selected_task_id: Option<String>,
    inspector_open: bool,
    inspector_logs_tab: bool,
    task_logs: HashMap<String, Vec<ConnectionLogEntry>>,

    // Quick URL Command Bar
    url_input: String,
    probing: bool,
    probe_result: Option<min_core::models::ProbeUrlResult>,

    // Core Snapshots
    tasks: Vec<DownloadTaskSnapshot>,
    queues: Vec<DownloadQueue>,
    rpc_status: RpcBridgeStatus,
    bin_status: BinaryToolStatus,
    ext_dir: Option<String>,
    settings: AppSettings,
    settings_inputs: SettingsInputs,
    settings_tab: SettingsTab,
    disk_free_bytes: Option<u64>,
    total_speed_bps: u64,
    peak_speed_bps: u64,
    active_task_count: usize,
    global_speed_sampler: SpeedHistorySampler,
    rpc_events: Vec<String>,
    power_countdown: Option<PowerCountdownPayload>,
    last_tray_tip: String,

    // Tier 1-2 Sub-Workspaces & Modals
    media: MediaGrabberState,
    batch: BatchDownloadState,
    queue_form: Option<QueueFormState>,
    add_form: Option<AddDownloadForm>,
    delete_confirm: Option<DeleteConfirmState>,
    checksum_modal: Option<ChecksumModalState>,
    command_palette: CommandPaletteState,
    context_menu_task_id: Option<String>,

    // Ed25519 Auto-Updater
    update_modal_open: bool,
    update_info: Option<UpdateInfo>,
    update_checking: bool,
    update_installing: bool,
    update_progress: Option<UpdateProgressEvent>,
    update_error: Option<String>,

    // Stacking auto-dismiss Toasts
    toasts: Vec<ToastItem>,
    next_toast_id: u64,
}

impl MinDownloaderApp {
    pub fn boot() -> (Self, Task<Message>) {
        let launch = LAUNCH_OPTS.get().copied().unwrap_or_default();
        let (tx, rx) = mpsc::unbounded_channel::<AppSignal>();
        let _ = SIGNAL_TX.set(tx.clone());
        let _ = SIGNAL_RX.set(Mutex::new(Some(rx)));

        let tx_core = tx.clone();
        let core_res = CoreRuntime::start(
            CoreInitConfig {
                app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
                ..Default::default()
            },
            Arc::new(move |event_name, payload_json| match event_name {
                events::TELEMETRY => {
                    if let Ok(frame) = serde_json::from_str::<TelemetryFrame>(&payload_json) {
                        let _ = tx_core.send(AppSignal::Telemetry(frame));
                    }
                }
                events::INTERCEPT_DOWNLOAD => {
                    if let Ok(env) = serde_json::from_str::<CapturedEventEnvelope>(&payload_json) {
                        let _ = tx_core.send(AppSignal::Intercepted(Box::new(env)));
                    }
                }
                events::INTERCEPT_BATCH => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&payload_json) {
                        let added = v.get("addedCount").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                        let skipped = v.get("skippedCount").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                        let _ = tx_core.send(AppSignal::InterceptBatch { added, skipped });
                    }
                }
                events::SHOW_WINDOW => {
                    let _ = tx_core.send(AppSignal::ShowMainWindow);
                }
                events::TASK_COMPLETED => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&payload_json) {
                        let file_name = v
                            .get("fileName")
                            .and_then(|s| s.as_str())
                            .unwrap_or_default()
                            .to_string();
                        let _ = tx_core.send(AppSignal::TaskCompleted { file_name });
                    }
                }
                events::POWER_COUNTDOWN => {
                    if let Ok(p) = serde_json::from_str::<PowerCountdownPayload>(&payload_json) {
                        let _ = tx_core.send(AppSignal::PowerCountdown(p));
                    }
                }
                events::QUEUE_COMPLETED => {
                    if let Ok(p) = serde_json::from_str::<QueueCompletedPayload>(&payload_json) {
                        let _ = tx_core.send(AppSignal::QueueCompleted(p));
                    }
                }
                events::UPDATE_AVAILABLE => {
                    if let Ok(info) = serde_json::from_str::<UpdateInfo>(&payload_json) {
                        let _ = tx_core.send(AppSignal::UpdateAvailable(info));
                    }
                }
                events::UPDATE_PROGRESS => {
                    if let Ok(ev) = serde_json::from_str::<UpdateProgressEvent>(&payload_json) {
                        let _ = tx_core.send(AppSignal::UpdateProgress(ev));
                    }
                }
                events::SETTINGS_CHANGED => {
                    if let Ok(st) = serde_json::from_str::<AppSettings>(&payload_json) {
                        let _ = tx_core.send(AppSignal::SettingsChanged(Box::new(st)));
                    }
                }
                _ => {}
            }),
        );

        let (core, boot_err) = match core_res {
            Ok(c) => (Some(Arc::new(c)), None),
            Err(e) => (None, Some(format!("CoreRuntime init failed: {e}"))),
        };

        let settings = core
            .as_ref()
            .map(|c| c.manager.get_settings())
            .unwrap_or_default();
        let tasks = core
            .as_ref()
            .map(|c| c.manager.list_downloads())
            .unwrap_or_default();
        let queues = core
            .as_ref()
            .and_then(|c| c.list_queues().ok())
            .unwrap_or_default();
        let rpc_status = core
            .as_ref()
            .map(|c| c.rpc.status())
            .unwrap_or(RpcBridgeStatus {
                running: false,
                bound_port: None,
                configured_port: settings.rpc_port,
                error: None,
            });
        let ext_dir = core.as_ref().and_then(|c| c.get_extension_install_dir());
        let disk_free_bytes = core.as_ref().and_then(|c| c.get_disk_free_bytes(None));

        // Restore persisted UI optics & language from SQLite AppSettings
        let is_vi = settings.language != "en";
        let theme_mode = parse_theme_mode(settings.ui_theme_mode.as_deref());
        let mut glass = GlassSettings::balanced().with_menu_expanded_frost(0.92);
        glass.blur_mode = parse_blur_mode(settings.ui_blur_mode.as_deref());
        if let Some(bf) = settings.ui_backdrop_frost {
            glass = glass.with_backdrop_frost(bf);
        }
        if let Some(df) = settings.ui_dock_frost {
            glass = glass.with_menu_expanded_frost(df);
        }

        let mut dock = LayoutPreset::default_for_app(AppId::MinDownloader).initial_dock_state();
        if let Some(pinned) = settings.ui_dock_pinned {
            dock.pinned = pinned;
            dock.width = if pinned {
                DOCK_METRICS.expanded_width
            } else {
                DOCK_METRICS.collapsed_width
            };
        }

        // Start native Win32 System Tray forwarding actions into AppSignal
        let (tray_tx, mut tray_rx) = mpsc::unbounded_channel::<TrayAction>();
        let tray = TrayController::start(tray_tx);
        let sig_tx_tray = tx.clone();
        std::thread::Builder::new()
            .name("min-tray-bridge".into())
            .spawn(move || {
                while let Some(act) = tray_rx.blocking_recv() {
                    if sig_tx_tray.send(AppSignal::Tray(act)).is_err() {
                        break;
                    }
                }
            })
            .ok();

        let selected_task_id = tasks.first().map(|t| t.id.clone());
        let queue_form = queues.first().map(QueueFormState::from_queue);
        let media = MediaGrabberState::new(&settings.default_save_dir);
        let batch = BatchDownloadState::new(&settings.default_save_dir);
        let settings_inputs = SettingsInputs::from_settings(&settings);

        let mut app = Self {
            core,
            signal_tx: tx,
            _tray: tray,
            shutting_down: false,
            windows: HashMap::new(),
            window_backdrops: HashMap::new(),
            window_sizes: HashMap::new(),
            main_window_id: None,
            dropzone_window_id: None,
            captures: HashMap::new(),
            transfers: HashMap::new(),
            file_drag_hover: HashSet::new(),
            theme_mode,
            glass,
            dock,
            dock_last_tick: None,
            started_at: Instant::now(),
            cursor_pos: [640.0, 380.0],
            is_vi,
            filter: FilterView::All,
            status_filter: StatusFilter::All,
            category_filter: None,
            sort_col: SortColumn::Created,
            sort_asc: false,
            search_query: String::new(),
            checked_ids: HashSet::new(),
            selected_task_id,
            inspector_open: true,
            inspector_logs_tab: false,
            task_logs: HashMap::new(),
            url_input: String::new(),
            probing: false,
            probe_result: None,
            tasks,
            queues,
            rpc_status,
            bin_status: BinaryToolStatus {
                ffmpeg_available: false,
                ffmpeg_path: None,
                ffmpeg_version: None,
                ytdlp_available: false,
                ytdlp_path: None,
                ytdlp_version: None,
            },
            ext_dir,
            settings: settings.clone(),
            settings_inputs,
            settings_tab: SettingsTab::Engine,
            disk_free_bytes,
            total_speed_bps: 0,
            peak_speed_bps: 0,
            active_task_count: 0,
            global_speed_sampler: SpeedHistorySampler::new(60),
            rpc_events: Vec::new(),
            power_countdown: None,
            last_tray_tip: String::new(),
            media,
            batch,
            queue_form,
            add_form: None,
            delete_confirm: None,
            checksum_modal: None,
            command_palette: CommandPaletteState::default(),
            context_menu_task_id: None,
            update_modal_open: false,
            update_info: None,
            update_checking: false,
            update_installing: false,
            update_progress: None,
            update_error: None,
            toasts: Vec::new(),
            next_toast_id: 1,
        };

        if let Some(err) = boot_err {
            app.push_toast(err, true);
        }

        let mut boot_tasks = Vec::new();

        // Only stay hidden in tray if explicitly started minimized OR autostart + start_minimized_to_tray
        let start_hidden = launch.start_minimized
            || (launch.autostart && settings.start_minimized_to_tray);
        if !start_hidden {
            boot_tasks.push(app.open_main_window());
        }
        if settings.show_mini_widget {
            boot_tasks.push(app.open_dropzone_window());
        }

        boot_tasks.push(app.fetch_binary_tools_status());
        if settings.auto_check_updates {
            boot_tasks.push(Task::done(Message::CheckForUpdate { manual: false }));
        }

        (app, Task::batch(boot_tasks))
    }

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(WindowRole::Capture(_)) => "Min Capture — Min Downloader".into(),
            Some(WindowRole::Transfer(tid)) => self
                .tasks
                .iter()
                .find(|t| &t.id == tid)
                .map(|t| format!("{:.0}% · {}", task_progress_ratio(t) * 100.0, t.file_name))
                .unwrap_or_else(|| "Transfer — Min Downloader".into()),
            Some(WindowRole::Dropzone) => "Min Dropzone".into(),
            _ => format!("Min Downloader v{}", env!("CARGO_PKG_VERSION")),
        }
    }

    pub fn theme(&self, id: window::Id) -> Theme {
        self.studio_theme_for(id).iced_theme()
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        let primary_status = self
            .main_window_id
            .and_then(|id| self.window_backdrops.get(&id).copied())
            .or_else(|| self.window_backdrops.values().next().copied())
            .unwrap_or(BackdropStatus::Disabled);
        let t = StudioTheme::with_glass(
            AppId::MinDownloader,
            self.theme_mode,
            None,
            primary_status,
            self.glass,
        );
        iced::theme::Style {
            background_color: minstudio_ui::window_clear_color(t, primary_status),
            text_color: t.text_primary,
        }
    }

    fn studio_theme_for(&self, id: window::Id) -> StudioTheme {
        let status = self
            .window_backdrops
            .get(&id)
            .copied()
            .unwrap_or(BackdropStatus::Disabled);
        StudioTheme::with_glass(
            AppId::MinDownloader,
            self.theme_mode,
            None,
            status,
            self.glass,
        )
    }

    fn push_toast(&mut self, msg: String, is_error: bool) {
        let dur = if is_error {
            Duration::from_millis(5500)
        } else {
            Duration::from_millis(3500)
        };
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        self.toasts.push(ToastItem {
            id,
            message: msg,
            is_error,
            expires_at: Instant::now() + dur,
        });
        while self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
    }

    fn push_rpc_event(&mut self, msg: String) {
        self.rpc_events.push(msg);
        if self.rpc_events.len() > MAX_RPC_EVENTS {
            self.rpc_events.remove(0);
        }
    }

    fn persist_ui_preferences(&mut self) -> Task<Message> {
        self.settings.language = if self.is_vi { "vi" } else { "en" }.to_string();
        self.settings.ui_theme_mode = Some(theme_mode_to_str(self.theme_mode).to_string());
        self.settings.ui_blur_mode = Some(blur_mode_to_str(self.glass.blur_mode).to_string());
        self.settings.ui_backdrop_frost = Some(self.glass.backdrop_frost);
        self.settings.ui_dock_frost = Some(self.glass.menu_expanded_frost);
        self.settings.ui_dock_pinned = Some(self.dock.pinned);

        let Some(core) = self.core.clone() else {
            return Task::none();
        };
        let st = self.settings.clone();
        Task::perform(
            async move { core.manager.update_settings(st).map_err(|e| e.to_string()) },
            |_| Message::NoOp,
        )
    }

    fn apply_backdrop_all_windows(&self) -> Task<Message> {
        let mode = self.theme_mode;
        let blur = self.glass.blur_mode;
        let tasks: Vec<Task<Message>> = self
            .windows
            .keys()
            .copied()
            .map(|id| {
                apply_window_backdrop_for_id(id, mode, blur, move |st| {
                    Message::BackdropApplied(id, st)
                })
            })
            .collect();
        Task::batch(tasks)
    }

    fn open_main_window(&mut self) -> Task<Message> {
        if let Some(id) = self.main_window_id {
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }
        #[cfg(target_os = "windows")]
        let platform_specific = window::settings::PlatformSpecific {
            drag_and_drop: true,
            skip_taskbar: false,
            undecorated_shadow: true,
            corner_preference: window::settings::platform::CornerPreference::Round,
        };
        #[cfg(not(target_os = "windows"))]
        let platform_specific = window::settings::PlatformSpecific::default();

        let (id, open_task) = window::open(window::Settings {
            size: Size::new(1320.0, 820.0),
            min_size: Some(Size::new(980.0, 620.0)),
            position: window::Position::Centered,
            decorations: false,
            resizable: true,
            transparent: true,
            exit_on_close_request: false,
            icon: load_app_icon(),
            platform_specific,
            ..Default::default()
        });
        self.main_window_id = Some(id);
        self.windows.insert(id, WindowRole::Main);
        open_task.map(Message::WindowOpened)
    }

    fn open_dropzone_window(&mut self) -> Task<Message> {
        if let Some(id) = self.dropzone_window_id {
            return window::gain_focus(id);
        }
        #[cfg(target_os = "windows")]
        let platform_specific = window::settings::PlatformSpecific {
            drag_and_drop: true,
            skip_taskbar: true,
            undecorated_shadow: true,
            corner_preference: window::settings::platform::CornerPreference::Round,
        };
        #[cfg(not(target_os = "windows"))]
        let platform_specific = window::settings::PlatformSpecific::default();

        let (id, open_task) = window::open(window::Settings {
            size: Size::new(310.0, 78.0),
            position: window::Position::Specific(iced::Point::new(40.0, 40.0)),
            decorations: false,
            resizable: false,
            transparent: true,
            level: window::Level::AlwaysOnTop,
            exit_on_close_request: false,
            icon: load_app_icon(),
            platform_specific,
            ..Default::default()
        });
        self.dropzone_window_id = Some(id);
        self.windows.insert(id, WindowRole::Dropzone);
        open_task.map(Message::WindowOpened)
    }

    fn open_transfer_window(&mut self, task_id: String) -> Task<Message> {
        if let Some((&existing_id, _)) = self
            .transfers
            .iter()
            .find(|(_, st)| st.task_id == task_id)
        {
            return Task::batch([
                window::minimize(existing_id, false),
                window::gain_focus(existing_id),
            ]);
        }
        #[cfg(target_os = "windows")]
        let platform_specific = window::settings::PlatformSpecific {
            drag_and_drop: false,
            skip_taskbar: false,
            undecorated_shadow: true,
            corner_preference: window::settings::platform::CornerPreference::Round,
        };
        #[cfg(not(target_os = "windows"))]
        let platform_specific = window::settings::PlatformSpecific::default();

        let (id, open_task) = window::open(window::Settings {
            size: Size::new(540.0, 445.0),
            min_size: Some(Size::new(460.0, 380.0)),
            position: window::Position::Centered,
            decorations: false,
            resizable: true,
            transparent: true,
            exit_on_close_request: false,
            icon: load_app_icon(),
            platform_specific,
            ..Default::default()
        });
        self.windows.insert(id, WindowRole::Transfer(task_id.clone()));
        self.transfers.insert(
            id,
            TransferWindowState::new(task_id, self.settings.auto_close_transfer_on_complete),
        );
        open_task.map(Message::WindowOpened)
    }

    fn open_capture_window(&mut self, env: CapturedEventEnvelope) -> Task<Message> {
        if !self.settings.standalone_capture_window {
            let mut form = AddDownloadForm::new(&self.settings, Some(env.payload.url.clone()));
            if let Some(ref f) = env.payload.file_name {
                form.file_name = f.clone();
            }
            if let Some(ref r) = env.payload.referer {
                form.referer = r.clone();
            }
            if let Some(ref ua) = env.payload.user_agent {
                form.user_agent = ua.clone();
            }
            if let Some(ref ck) = env.payload.cookies {
                form.cookies = ck.clone();
            }
            self.add_form = Some(form);
            return Task::batch([self.open_main_window(), Task::done(Message::AddFormProbe)]);
        }

        let cid = env.capture_id.clone();
        let cap_state = CaptureWindowState::from_envelope(env, &self.settings);
        let mode = cap_state.mode;
        self.captures.insert(cid.clone(), cap_state);

        #[cfg(target_os = "windows")]
        let platform_specific = window::settings::PlatformSpecific {
            drag_and_drop: false,
            skip_taskbar: false,
            undecorated_shadow: true,
            corner_preference: window::settings::platform::CornerPreference::Round,
        };
        #[cfg(not(target_os = "windows"))]
        let platform_specific = window::settings::PlatformSpecific::default();

        let (id, open_task) = window::open(window::Settings {
            size: Size::new(590.0, 470.0),
            min_size: Some(Size::new(500.0, 400.0)),
            position: window::Position::Centered,
            decorations: false,
            resizable: true,
            transparent: true,
            level: window::Level::AlwaysOnTop,
            exit_on_close_request: false,
            icon: load_app_icon(),
            platform_specific,
            ..Default::default()
        });
        self.windows.insert(id, WindowRole::Capture(cid.clone()));

        let probe_task = self.trigger_capture_probe(&cid, mode);
        Task::batch([open_task.map(Message::WindowOpened), probe_task])
    }

    fn trigger_capture_probe(&mut self, capture_id: &str, mode: CaptureMode) -> Task<Message> {
        let Some(core) = self.core.clone() else {
            return Task::none();
        };
        let Some(cap) = self.captures.get_mut(capture_id) else {
            return Task::none();
        };
        cap.probing = true;
        let cid = capture_id.to_string();
        let payload = cap.envelope.payload.clone();

        match mode {
            CaptureMode::Direct => Task::perform(
                async move {
                    core.probe_url(ProbeUrlRequest {
                        url: payload.url,
                        referer: payload.referer,
                        user_agent: payload.user_agent,
                        cookies: payload.cookies,
                    })
                    .await
                    .map_err(|e| e.to_string())
                },
                move |res| Message::CaptureProbeDone(cid, res),
            ),
            CaptureMode::Media => {
                let target_url = payload.page_url.unwrap_or(payload.url);
                let cookies = payload.cookies;
                let referer = payload.referer;
                let sniffed = payload.sniffed_subtitles;
                Task::perform(
                    async move {
                        core.probe_media_url(
                            &target_url,
                            cookies.as_deref(),
                            referer.as_deref(),
                            sniffed.as_deref(),
                        )
                        .await
                        .map_err(|e| e.to_string())
                    },
                    move |res| Message::CaptureMediaProbeDone(cid, res),
                )
            }
        }
    }

    fn fetch_binary_tools_status(&self) -> Task<Message> {
        let Some(core) = self.core.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { core.get_binary_tools_status().await },
            Message::BinaryToolsStatusLoaded,
        )
    }

    fn sync_taskbar_progress(&self) -> Task<Message> {
        let mut tasks = Vec::new();

        // Main window aggregate taskbar progress
        if let Some(main_id) = self.main_window_id {
            let active_list: Vec<&DownloadTaskSnapshot> = self
                .tasks
                .iter()
                .filter(|tk| is_active_status(tk.status))
                .collect();
            let (state, done, total) = if !active_list.is_empty() {
                let mut sum_done = 0u64;
                let mut sum_total = 0u64;
                for tk in &active_list {
                    if let Some(tot) = tk.total_bytes.filter(|&b| b > 0) {
                        sum_done = sum_done.saturating_add(tk.downloaded_bytes.min(tot));
                        sum_total = sum_total.saturating_add(tot);
                    }
                }
                if sum_total > 0 {
                    (TaskbarProgressState::Normal, sum_done, sum_total)
                } else {
                    (TaskbarProgressState::Indeterminate, 0, 100)
                }
            } else if self.tasks.iter().any(|tk| tk.status == TaskStatus::Failed) {
                (TaskbarProgressState::Error, 100, 100)
            } else if self.tasks.iter().any(|tk| tk.status == TaskStatus::Paused) {
                (TaskbarProgressState::Paused, 50, 100)
            } else {
                (TaskbarProgressState::NoProgress, 0, 100)
            };

            tasks.push(run_with_window_hwnd(main_id, move |hwnd| {
                win_native::set_window_taskbar_progress(hwnd, state, done, total);
                Message::TaskbarSynced
            }));
        }

        // Per-file Transfer Popup taskbar progress
        for (&win_id, tw) in &self.transfers {
            if let Some(tk) = self.tasks.iter().find(|t| t.id == tw.task_id) {
                let (state, done, total) = match tk.status {
                    TaskStatus::Downloading
                    | TaskStatus::Probing
                    | TaskStatus::MergingMedia
                    | TaskStatus::VerifyingChecksum => {
                        if let Some(tot) = tk.total_bytes.filter(|&b| b > 0) {
                            (
                                TaskbarProgressState::Normal,
                                tk.downloaded_bytes.min(tot),
                                tot,
                            )
                        } else {
                            (TaskbarProgressState::Indeterminate, 0, 100)
                        }
                    }
                    TaskStatus::Paused => (
                        TaskbarProgressState::Paused,
                        (task_progress_ratio(tk) * 1000.0) as u64,
                        1000,
                    ),
                    TaskStatus::Failed => (TaskbarProgressState::Error, 100, 100),
                    _ => (TaskbarProgressState::NoProgress, 0, 100),
                };
                tasks.push(run_with_window_hwnd(win_id, move |hwnd| {
                    win_native::set_window_taskbar_progress(hwnd, state, done, total);
                    Message::TaskbarSynced
                }));
            }
        }

        Task::batch(tasks)
    }

    fn visible_tasks(&self) -> Vec<&DownloadTaskSnapshot> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut out: Vec<&DownloadTaskSnapshot> = self
            .tasks
            .iter()
            .filter(|tk| match &self.filter {
                FilterView::All => true,
                FilterView::Active => is_active_status(tk.status),
                FilterView::Completed => tk.status == TaskStatus::Completed,
                _ => true,
            })
            .filter(|tk| match self.status_filter {
                StatusFilter::All => true,
                StatusFilter::Downloading => matches!(
                    tk.status,
                    TaskStatus::Downloading
                        | TaskStatus::Probing
                        | TaskStatus::MergingMedia
                        | TaskStatus::VerifyingChecksum
                ),
                StatusFilter::Paused => tk.status == TaskStatus::Paused,
                StatusFilter::Queued => tk.status == TaskStatus::Queued,
                StatusFilter::Completed => tk.status == TaskStatus::Completed,
                StatusFilter::Failed => tk.status == TaskStatus::Failed,
            })
            .filter(|tk| self.category_filter.is_none_or(|c| tk.category == c))
            .filter(|tk| {
                q.is_empty()
                    || tk.file_name.to_ascii_lowercase().contains(&q)
                    || tk.url.to_ascii_lowercase().contains(&q)
            })
            .collect();

        out.sort_by(|a, b| {
            let ord = match self.sort_col {
                SortColumn::Created => a.created_at_ms.cmp(&b.created_at_ms),
                SortColumn::Name => a
                    .file_name
                    .to_ascii_lowercase()
                    .cmp(&b.file_name.to_ascii_lowercase()),
                SortColumn::Size => a
                    .total_bytes
                    .unwrap_or(a.downloaded_bytes)
                    .cmp(&b.total_bytes.unwrap_or(b.downloaded_bytes)),
                SortColumn::Progress => task_progress_ratio(a)
                    .partial_cmp(&task_progress_ratio(b))
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortColumn::Speed => a.speed_bps.cmp(&b.speed_bps),
                SortColumn::Status => (a.status as u8).cmp(&(b.status as u8)),
            };
            if self.sort_asc { ord } else { ord.reverse() }
        });
        out
    }

    fn resync_selected_task(&mut self) {
        if let Some(ref sel) = self.selected_task_id {
            if !self.tasks.iter().any(|t| &t.id == sel) {
                self.selected_task_id = self.tasks.first().map(|t| t.id.clone());
            }
        } else {
            self.selected_task_id = self.tasks.first().map(|t| t.id.clone());
        }
        let live: HashSet<&str> = self.tasks.iter().map(|t| t.id.as_str()).collect();
        self.checked_ids.retain(|id| live.contains(id.as_str()));
    }

    fn apply_settings_inputs_into_settings(&mut self) {
        let inp = &self.settings_inputs;
        if let Ok(mb) = inp.min_split_mb.trim().parse::<f64>() {
            if mb > 0.0 {
                self.settings.min_split_size_bytes = (mb * 1024.0 * 1024.0) as u64;
            }
        }
        if let Ok(mb) = inp.auto_capture_mb.trim().parse::<f64>() {
            if mb >= 0.0 {
                self.settings.auto_capture_min_size_bytes = (mb * 1024.0 * 1024.0) as u64;
            }
        }
        if let Ok(v) = inp.max_retries.trim().parse::<u32>() {
            self.settings.max_retries = v.clamp(1, 50);
        }
        if let Ok(v) = inp.connect_timeout.trim().parse::<u64>() {
            self.settings.connect_timeout_secs = v.clamp(5, 180);
        }
        if let Ok(v) = inp.read_timeout.trim().parse::<u64>() {
            self.settings.read_timeout_secs = v.clamp(5, 300);
        }
        self.settings.default_user_agent =
            Some(inp.default_ua.trim().to_string()).filter(|s| !s.is_empty());

        self.settings.global_speed_limit_bps = inp
            .global_limit_mb_s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(|mb| (mb * 1024.0 * 1024.0) as u64);

        if inp.bw_enabled {
            let active_days: Vec<u8> = inp
                .bw_days
                .iter()
                .enumerate()
                .filter_map(|(i, &on)| on.then_some(i as u8))
                .collect();
            let sched_bps = inp
                .bw_limit_mb_s
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| *v > 0.0)
                .map(|mb| (mb * 1024.0 * 1024.0) as u64);
            self.settings.bandwidth_schedule = Some(BandwidthSchedule {
                enabled: true,
                start_time: inp.bw_start.trim().to_string(),
                stop_time: inp.bw_stop.trim().to_string(),
                active_days,
                scheduled_speed_limit_bps: sched_bps,
            });
        } else {
            self.settings.bandwidth_schedule = None;
        }

        self.settings.proxy.host = inp.proxy_host.trim().to_string();
        if let Ok(p) = inp.proxy_port.trim().parse::<u16>() {
            self.settings.proxy.port = p;
        }
        self.settings.proxy.username =
            Some(inp.proxy_user.trim().to_string()).filter(|s| !s.is_empty());
        self.settings.proxy.password =
            Some(inp.proxy_pass.clone()).filter(|s| !s.is_empty());
        self.settings.proxy.bypass = inp
            .proxy_bypass
            .split([',', ';'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        if let Ok(port) = inp.rpc_port.trim().parse::<u16>() {
            if port >= 1024 {
                self.settings.rpc_port = port;
            }
        }

        for rule in &mut self.settings.category_rules {
            if let Some(raw_exts) = inp.category_exts.get(&rule.category) {
                rule.extensions = raw_exts
                    .split([',', ' ', ';'])
                    .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }

        self.settings.language = if self.is_vi { "vi" } else { "en" }.to_string();
        self.settings.ui_theme_mode = Some(theme_mode_to_str(self.theme_mode).to_string());
        self.settings.ui_blur_mode = Some(blur_mode_to_str(self.glass.blur_mode).to_string());
        self.settings.ui_backdrop_frost = Some(self.glass.backdrop_frost);
        self.settings.ui_dock_frost = Some(self.glass.menu_expanded_frost);
        self.settings.ui_dock_pinned = Some(self.dock.pinned);
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // =================================================================
            // Window & Multi-Window Daemon Lifecycle
            // =================================================================
            Message::WindowOpened(id) => {
                let mode = self.theme_mode;
                let blur = self.glass.blur_mode;
                apply_window_backdrop_for_id(id, mode, blur, move |st| {
                    Message::BackdropApplied(id, st)
                })
            }
            Message::BackdropApplied(id, status) => {
                self.window_backdrops.insert(id, status);
                Task::none()
            }
            Message::TaskbarSynced | Message::NoOp => Task::none(),
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximize(id) => window::toggle_maximize(id),
            Message::WindowCloseRequested(id) => match self.windows.get(&id).cloned() {
                Some(WindowRole::Main) => {
                    if self.settings.close_to_tray {
                        window::close(id)
                    } else {
                        self.update(Message::RequestFullExit)
                    }
                }
                Some(WindowRole::Capture(cid)) => {
                    self.captures.remove(&cid);
                    if let Some(core) = &self.core {
                        core.dismiss_capture_session(&cid);
                    }
                    window::close(id)
                }
                Some(WindowRole::Transfer(_)) | Some(WindowRole::Dropzone) => window::close(id),
                None => window::close(id),
            },
            Message::WindowClosed(id) => {
                self.window_backdrops.remove(&id);
                self.window_sizes.remove(&id);
                self.file_drag_hover.remove(&id);
                if let Some(role) = self.windows.remove(&id) {
                    match role {
                        WindowRole::Main => {
                            if self.main_window_id == Some(id) {
                                self.main_window_id = None;
                            }
                        }
                        WindowRole::Dropzone => {
                            if self.dropzone_window_id == Some(id) {
                                self.dropzone_window_id = None;
                            }
                        }
                        WindowRole::Capture(cid) => {
                            self.captures.remove(&cid);
                        }
                        WindowRole::Transfer(_) => {
                            self.transfers.remove(&id);
                        }
                    }
                }
                Task::none()
            }
            Message::ShowOrFocusMainWindow => self.open_main_window(),
            Message::ToggleMiniDropzone => {
                if let Some(id) = self.dropzone_window_id {
                    window::close(id)
                } else {
                    self.open_dropzone_window()
                }
            }
            Message::OpenTransferWindow(task_id) => {
                self.context_menu_task_id = None;
                self.open_transfer_window(task_id)
            }
            Message::ToggleTransferPin(id) => {
                if let Some(tw) = self.transfers.get_mut(&id) {
                    tw.pinned_on_top = !tw.pinned_on_top;
                    let level = if tw.pinned_on_top {
                        window::Level::AlwaysOnTop
                    } else {
                        window::Level::Normal
                    };
                    return window::set_level(id, level);
                }
                Task::none()
            }
            Message::TransferToggleLogs(id) => {
                if let Some(tw) = self.transfers.get_mut(&id) {
                    tw.show_logs = !tw.show_logs;
                    if tw.show_logs {
                        if let Some(core) = &self.core {
                            let logs = core.get_task_logs(&tw.task_id);
                            self.task_logs.insert(tw.task_id.clone(), logs);
                        }
                    }
                }
                Task::none()
            }
            Message::TransferSetSpeedLimit(task_id, limit) => {
                if let Some(core) = &self.core {
                    match core.set_task_speed_limit(&task_id, limit) {
                        Ok(_) => {
                            self.tasks = core.manager.list_downloads();
                        }
                        Err(err) => self.push_toast(err.to_string(), true),
                    }
                }
                Task::none()
            }
            Message::TransferToggleAutoOpenFile(id) => {
                if let Some(tw) = self.transfers.get_mut(&id) {
                    tw.auto_open_file = !tw.auto_open_file;
                }
                Task::none()
            }
            Message::TransferToggleAutoOpenFolder(id) => {
                if let Some(tw) = self.transfers.get_mut(&id) {
                    tw.auto_open_folder = !tw.auto_open_folder;
                }
                Task::none()
            }
            Message::TransferToggleAutoClose(id) => {
                if let Some(tw) = self.transfers.get_mut(&id) {
                    tw.auto_close_on_complete = !tw.auto_close_on_complete;
                }
                Task::none()
            }
            Message::RequestFullExit => {
                if self.shutting_down {
                    return Task::none();
                }
                self.shutting_down = true;
                let Some(core) = self.core.clone() else {
                    return iced::exit();
                };
                Task::perform(
                    async move {
                        core.shutdown_gracefully_async().await;
                    },
                    |()| Message::ShutdownCompleted,
                )
            }
            Message::ShutdownCompleted => iced::exit(),

            // =================================================================
            // Theme, VisionOS Glass Optics & Dock
            // =================================================================
            Message::SetThemeMode(mode) => {
                self.theme_mode = mode;
                Task::batch([
                    self.apply_backdrop_all_windows(),
                    self.persist_ui_preferences(),
                ])
            }
            Message::ApplyGlassSettings(gs) => {
                self.glass = gs;
                Task::batch([
                    self.apply_backdrop_all_windows(),
                    self.persist_ui_preferences(),
                ])
            }
            Message::SetBackdropFrost(v) => {
                self.glass = self.glass.with_backdrop_frost(v);
                self.persist_ui_preferences()
            }
            Message::SetMenuExpandedFrost(v) => {
                self.glass = self.glass.with_menu_expanded_frost(v);
                self.persist_ui_preferences()
            }
            Message::SetBackdropBlurMode(bm) => {
                self.glass.blur_mode = bm;
                Task::batch([
                    self.apply_backdrop_all_windows(),
                    self.persist_ui_preferences(),
                ])
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                self.dock_last_tick = None;
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.dock_last_tick = None;
                self.persist_ui_preferences()
            }
            Message::DockAnimTick(now) => {
                let dt = self
                    .dock_last_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(1.0 / 60.0);
                self.dock_last_tick = Some(now);
                self.dock.tick(dt);
                Task::none()
            }
            Message::CursorMoved(_id, pos) => {
                self.cursor_pos = pos;
                Task::none()
            }
            Message::WindowResized(id, w, h) => {
                self.window_sizes.insert(id, (w, h));
                Task::none()
            }
            Message::ToggleLanguage => {
                self.is_vi = !self.is_vi;
                self.persist_ui_preferences()
            }

            // =================================================================
            // Navigation, Search, Filtering, Sorting & Multi-Select
            // =================================================================
            Message::SelectFilter(fv) => {
                self.filter = fv.clone();
                if matches!(fv, FilterView::Queues) {
                    return Task::done(Message::RefreshQueues);
                }
                if matches!(fv, FilterView::MediaGrabber | FilterView::Settings) {
                    return self.fetch_binary_tools_status();
                }
                Task::none()
            }
            Message::OpenMediaFromHeader => {
                self.filter = FilterView::MediaGrabber;
                let trimmed = self.url_input.trim().to_string();
                if !trimmed.is_empty() {
                    self.media.url = trimmed;
                    return Task::batch([
                        self.fetch_binary_tools_status(),
                        Task::done(Message::MediaAnalyze),
                    ]);
                }
                self.fetch_binary_tools_status()
            }
            Message::SetStatusFilter(sf) => {
                self.status_filter = sf;
                Task::none()
            }
            Message::SetCategoryFilter(cat) => {
                self.category_filter = cat;
                Task::none()
            }
            Message::CycleSortColumn => {
                self.sort_col = match self.sort_col {
                    SortColumn::Created => SortColumn::Name,
                    SortColumn::Name => SortColumn::Size,
                    SortColumn::Size => SortColumn::Progress,
                    SortColumn::Progress => SortColumn::Speed,
                    SortColumn::Speed => SortColumn::Status,
                    SortColumn::Status => SortColumn::Created,
                };
                Task::none()
            }
            Message::ToggleSortAsc => {
                self.sort_asc = !self.sort_asc;
                Task::none()
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::ToggleTaskChecked(id) => {
                if !self.checked_ids.remove(&id) {
                    self.checked_ids.insert(id);
                }
                Task::none()
            }
            Message::SelectAllVisible => {
                let ids: Vec<String> = self.visible_tasks().iter().map(|t| t.id.clone()).collect();
                for id in ids {
                    self.checked_ids.insert(id);
                }
                Task::none()
            }
            Message::ClearSelection => {
                self.checked_ids.clear();
                Task::none()
            }
            Message::BulkPauseSelected => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let ids: Vec<String> = self.checked_ids.iter().cloned().collect();
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        let mut ok = 0usize;
                        for id in ids {
                            if core.pause_task(&id).await.is_ok() {
                                ok += 1;
                            }
                        }
                        Ok(if is_vi {
                            format!("Đã tạm dừng {ok} tác vụ.")
                        } else {
                            format!("Paused {ok} task(s).")
                        })
                    },
                    Message::ActionDone,
                )
            }
            Message::BulkResumeSelected => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let ids: Vec<String> = self.checked_ids.iter().cloned().collect();
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        let mut ok = 0usize;
                        for id in ids {
                            if core.resume_task(&id).await.is_ok() {
                                ok += 1;
                            }
                        }
                        Ok(if is_vi {
                            format!("Đã tiếp tục {ok} tác vụ.")
                        } else {
                            format!("Resumed {ok} task(s).")
                        })
                    },
                    Message::ActionDone,
                )
            }
            Message::BulkRequestDeleteSelected => {
                if !self.checked_ids.is_empty() {
                    self.delete_confirm = Some(DeleteConfirmState {
                        task_ids: self.checked_ids.iter().cloned().collect(),
                        delete_files: false,
                    });
                }
                Task::none()
            }

            // =================================================================
            // Keyboard Shortcuts & Drag-and-Drop
            // =================================================================
            Message::KeyShortcut(act) => match act {
                ShortcutAction::CommandPalette => self.update(Message::ToggleCommandPalette),
                ShortcutAction::NewDownload => self.update(Message::OpenAddDownloadModal(None)),
                ShortcutAction::MediaGrabber => {
                    self.update(Message::SelectFilter(FilterView::MediaGrabber))
                }
                ShortcutAction::BatchDownload => {
                    self.update(Message::SelectFilter(FilterView::Batch))
                }
                ShortcutAction::Queues => self.update(Message::SelectFilter(FilterView::Queues)),
                ShortcutAction::Settings => {
                    self.update(Message::SelectFilter(FilterView::Settings))
                }
                ShortcutAction::FocusSearch => {
                    self.filter = FilterView::All;
                    Task::none()
                }
                ShortcutAction::SelectAll => self.update(Message::SelectAllVisible),
                ShortcutAction::TogglePauseSelected => {
                    if let Some(id) = self.selected_task_id.clone() {
                        if let Some(tk) = self.tasks.iter().find(|t| t.id == id) {
                            if is_active_status(tk.status) {
                                return self.update(Message::PauseTask(id));
                            } else if tk.status != TaskStatus::Completed {
                                return self.update(Message::ResumeTask(id));
                            }
                        }
                    }
                    Task::none()
                }
                ShortcutAction::OpenSelected => {
                    if let Some(id) = self.selected_task_id.clone() {
                        if self
                            .tasks
                            .iter()
                            .any(|t| t.id == id && t.status == TaskStatus::Completed)
                        {
                            return self.update(Message::OpenTaskFile(id));
                        }
                    }
                    Task::none()
                }
                ShortcutAction::DeleteSelected => {
                    if !self.checked_ids.is_empty() {
                        return self.update(Message::BulkRequestDeleteSelected);
                    }
                    if let Some(id) = self.selected_task_id.clone() {
                        return self.update(Message::RequestDeleteTask(id));
                    }
                    Task::none()
                }
                ShortcutAction::Escape => {
                    self.command_palette.open = false;
                    self.context_menu_task_id = None;
                    self.delete_confirm = None;
                    self.checksum_modal = None;
                    self.add_form = None;
                    self.update_modal_open = false;
                    Task::none()
                }
            },
            Message::FileHovered(id) => {
                self.file_drag_hover.insert(id);
                Task::none()
            }
            Message::FilesHoveredLeft(id) => {
                self.file_drag_hover.remove(&id);
                Task::none()
            }
            Message::FileDropped(id, path) => {
                self.file_drag_hover.remove(&id);
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let save_dir = self.settings.default_save_dir.clone();
                let is_vi = self.is_vi;

                if matches!(ext.as_str(), "txt" | "ef2" | "json") {
                    Task::perform(
                        async move {
                            let content = tokio::fs::read_to_string(&path)
                                .await
                                .map_err(|e| e.to_string())?;
                            let added = core
                                .import_links(&ext, &content, Some(save_dir), None, false)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(if is_vi {
                                format!("Đã nhập {} liên kết từ tệp thả vào.", added.len())
                            } else {
                                format!("Imported {} link(s) from dropped file.", added.len())
                            })
                        },
                        Message::ActionDone,
                    )
                } else if ext == "url" {
                    Task::perform(
                        async move {
                            let text = tokio::fs::read_to_string(&path)
                                .await
                                .map_err(|e| e.to_string())?;
                            let url = text
                                .lines()
                                .find_map(|l| l.trim().strip_prefix("URL="))
                                .ok_or_else(|| "No URL= entry in .url shortcut".to_string())?;
                            core.capture_external_url(url, None, CaptureSource::Dropzone)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(if is_vi {
                                "Đã bắt liên kết từ tệp .url.".into()
                            } else {
                                "Captured link from dropped .url shortcut.".into()
                            })
                        },
                        Message::ActionDone,
                    )
                } else {
                    self.push_toast(
                        if self.is_vi {
                            "Chỉ hỗ trợ kéo-thả tệp .txt, .ef2, .json hoặc .url.".into()
                        } else {
                            "Only .txt, .ef2, .json, or .url files are supported for drag-drop.".into()
                        },
                        true,
                    );
                    Task::none()
                }
            }
            Message::DropzonePasteClipboard => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let clip = arboard::Clipboard::new()
                    .ok()
                    .and_then(|mut cb| cb.get_text().ok())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if !clip.starts_with("http://") && !clip.starts_with("https://") {
                    self.push_toast(
                        if self.is_vi {
                            "Clipboard chưa có liên kết http(s):// hợp lệ.".into()
                        } else {
                            "Clipboard does not contain a valid http(s):// URL.".into()
                        },
                        true,
                    );
                    return Task::none();
                }
                Task::perform(
                    async move {
                        core.capture_external_url(&clip, None, CaptureSource::Dropzone)
                            .await
                            .map(|()| "Captured clipboard URL".to_string())
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }

            // =================================================================
            // Inline Command Bar Quick Probe & Quick Add
            // =================================================================
            Message::UrlInputChanged(v) => {
                self.url_input = v;
                // Bugfix: clear stale probe_result whenever URL text changes!
                self.probe_result = None;
                Task::none()
            }
            Message::PasteUrlFromClipboard => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    if let Ok(text) = cb.get_text() {
                        let clean = text.trim().to_string();
                        if !clean.is_empty() {
                            self.url_input = clean;
                            self.probe_result = None;
                            return Task::done(Message::ProbeUrl);
                        }
                    }
                }
                Task::none()
            }
            Message::ProbeUrl => {
                let url = self.url_input.trim().to_string();
                if url.is_empty() || self.probing {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.probing = true;
                Task::perform(
                    async move {
                        core.probe_url(ProbeUrlRequest {
                            url,
                            referer: None,
                            user_agent: None,
                            cookies: None,
                        })
                        .await
                        .map_err(|e| e.to_string())
                    },
                    Message::ProbeCompleted,
                )
            }
            Message::ProbeCompleted(res) => {
                self.probing = false;
                match res {
                    Ok(pr) => self.probe_result = Some(pr),
                    Err(e) => self.push_toast(e, true),
                }
                Task::none()
            }
            Message::DismissProbe => {
                self.probe_result = None;
                Task::none()
            }
            Message::QuickAddDownload => {
                let url = self.url_input.trim().to_string();
                if url.is_empty() {
                    return self.update(Message::OpenAddDownloadModal(None));
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let suggested = self
                    .probe_result
                    .as_ref()
                    .map(|p| p.suggested_file_name.clone());
                let max_conn = self.settings.default_max_connections;
                let auto_open = self.settings.auto_open_transfer_window_manual;
                Task::perform(
                    async move {
                        core.add_download_smart(AddDownloadRequest {
                            url,
                            file_name: suggested,
                            max_connections: Some(max_conn),
                            start_immediately: Some(true),
                            ..Default::default()
                        })
                        .await
                        .map_err(|e| e.to_string())
                    },
                    move |r| Message::DownloadAdded(r, auto_open),
                )
            }
            Message::DownloadAdded(Ok(task), open_popup) => {
                self.url_input.clear();
                self.probe_result = None;
                self.add_form = None;
                self.selected_task_id = Some(task.id.clone());
                if let Some(core) = &self.core {
                    self.tasks = core.manager.list_downloads();
                }
                self.push_toast(
                    if self.is_vi {
                        format!("Đã thêm: {} ({} luồng)", task.file_name, task.max_connections)
                    } else {
                        format!("Added: {} ({} threads)", task.file_name, task.max_connections)
                    },
                    false,
                );
                if open_popup {
                    return self.open_transfer_window(task.id);
                }
                Task::none()
            }
            Message::DownloadAdded(Err(err), _) => {
                self.push_toast(err, true);
                Task::none()
            }

            // =================================================================
            // Full Add Download / Edit Properties Modal (Tier 1)
            // =================================================================
            Message::OpenAddDownloadModal(initial) => {
                let mut form = AddDownloadForm::new(&self.settings, initial);
                if form.url.is_empty() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if let Ok(txt) = cb.get_text() {
                            let c = txt.trim().to_string();
                            if c.starts_with("http://") || c.starts_with("https://") {
                                form.url = c;
                            }
                        }
                    }
                }
                let should_probe = !form.url.is_empty();
                self.add_form = Some(form);
                if should_probe {
                    Task::done(Message::AddFormProbe)
                } else {
                    Task::none()
                }
            }
            Message::OpenEditPropertiesModal(task_id) => {
                self.context_menu_task_id = None;
                if let Some(tk) = self.tasks.iter().find(|t| t.id == task_id) {
                    let mut form = AddDownloadForm::new(&self.settings, Some(tk.url.clone()));
                    form.editing_task_id = Some(tk.id.clone());
                    form.file_name = tk.file_name.clone();
                    form.save_dir = tk.save_dir.clone();
                    form.max_connections = tk.max_connections;
                    form.speed_limit_mb_s = tk
                        .speed_limit_bps
                        .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
                        .unwrap_or_default();
                    form.queue_id = tk.queue_id.clone();
                    form.referer = tk.referer.clone().unwrap_or_default();
                    form.user_agent = tk.user_agent.clone().unwrap_or_default();
                    form.expected_checksum = tk.expected_checksum.clone().unwrap_or_default();
                    form.checksum_algo = tk.checksum_algo.unwrap_or(ChecksumAlgorithm::Sha256);
                    form.post_action = tk.post_action.unwrap_or(TaskPostAction::None);
                    self.add_form = Some(form);
                }
                Task::none()
            }
            Message::CloseAddDownloadModal => {
                self.add_form = None;
                Task::none()
            }
            Message::AddFormUrlChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.url = v;
                    f.probe_result = None;
                }
                Task::none()
            }
            Message::AddFormProbe => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(f) = &mut self.add_form else {
                    return Task::none();
                };
                let url = f.url.trim().to_string();
                if url.is_empty() {
                    return Task::none();
                }
                f.probing = true;
                let referer = Some(f.referer.clone()).filter(|s| !s.trim().is_empty());
                let ua = Some(f.user_agent.clone()).filter(|s| !s.trim().is_empty());
                let cookies = Some(f.cookies.clone()).filter(|s| !s.trim().is_empty());
                Task::perform(
                    async move {
                        core.probe_url(ProbeUrlRequest {
                            url,
                            referer,
                            user_agent: ua,
                            cookies,
                        })
                        .await
                        .map_err(|e| e.to_string())
                    },
                    Message::AddFormProbeDone,
                )
            }
            Message::AddFormProbeDone(res) => {
                if let Some(f) = &mut self.add_form {
                    f.probing = false;
                    match res {
                        Ok(pr) => {
                            if f.file_name.trim().is_empty() {
                                f.file_name = pr.suggested_file_name.clone();
                            }
                            f.probe_result = Some(pr);
                        }
                        Err(e) => self.push_toast(e, true),
                    }
                }
                Task::none()
            }
            Message::AddFormFileNameChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.file_name = v;
                }
                Task::none()
            }
            Message::AddFormPickDir => {
                let start = self
                    .add_form
                    .as_ref()
                    .map(|f| f.save_dir.clone())
                    .unwrap_or_else(|| self.settings.default_save_dir.clone());
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Message::AddFormDirPicked,
                )
            }
            Message::AddFormDirPicked(Some(dir)) => {
                if let Some(f) = &mut self.add_form {
                    f.save_dir = dir;
                }
                Task::none()
            }
            Message::AddFormDirPicked(None) => Task::none(),
            Message::AddFormSetConnections(c) => {
                if let Some(f) = &mut self.add_form {
                    f.max_connections = c;
                }
                Task::none()
            }
            Message::AddFormSpeedLimitChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.speed_limit_mb_s = v;
                }
                Task::none()
            }
            Message::AddFormSelectQueue(qid) => {
                if let Some(f) = &mut self.add_form {
                    f.queue_id = qid;
                }
                Task::none()
            }
            Message::AddFormToggleStartNow => {
                if let Some(f) = &mut self.add_form {
                    f.start_immediately = !f.start_immediately;
                }
                Task::none()
            }
            Message::AddFormToggleAdvanced => {
                if let Some(f) = &mut self.add_form {
                    f.show_advanced = !f.show_advanced;
                }
                Task::none()
            }
            Message::AddFormRefererChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.referer = v;
                }
                Task::none()
            }
            Message::AddFormUserAgentChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.user_agent = v;
                }
                Task::none()
            }
            Message::AddFormCookiesChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.cookies = v;
                }
                Task::none()
            }
            Message::AddFormAuthUserChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.auth_user = v;
                }
                Task::none()
            }
            Message::AddFormAuthPassChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.auth_pass = v;
                }
                Task::none()
            }
            Message::AddFormChecksumChanged(v) => {
                if let Some(f) = &mut self.add_form {
                    f.expected_checksum = v;
                }
                Task::none()
            }
            Message::AddFormChecksumAlgoChanged(a) => {
                if let Some(f) = &mut self.add_form {
                    f.checksum_algo = a;
                }
                Task::none()
            }
            Message::AddFormPostActionChanged(pa) => {
                if let Some(f) = &mut self.add_form {
                    f.post_action = pa;
                }
                Task::none()
            }
            Message::AddFormSubmit => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(f) = self.add_form.clone() else {
                    return Task::none();
                };
                let speed_limit_bps = f
                    .speed_limit_mb_s
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| *v > 0.0)
                    .map(|mb| (mb * 1024.0 * 1024.0) as u64);
                let clean_opt = |s: String| {
                    let t = s.trim().to_string();
                    (!t.is_empty()).then_some(t)
                };

                if let Some(task_id) = f.editing_task_id {
                    let req = UpdateTaskPropertiesRequest {
                        task_id,
                        url: clean_opt(f.url),
                        file_name: clean_opt(f.file_name),
                        save_dir: clean_opt(f.save_dir),
                        max_connections: Some(f.max_connections),
                        speed_limit_bps,
                        referer: clean_opt(f.referer),
                        user_agent: clean_opt(f.user_agent),
                        cookies: clean_opt(f.cookies),
                        checksum_algo: Some(f.checksum_algo),
                        expected_checksum: clean_opt(f.expected_checksum),
                        post_action: Some(f.post_action),
                        ..Default::default()
                    };
                    match core.update_task_properties(req) {
                        Ok(updated) => {
                            self.add_form = None;
                            self.tasks = core.manager.list_downloads();
                            self.push_toast(
                                if self.is_vi {
                                    format!("Đã lưu thuộc tính: {}", updated.file_name)
                                } else {
                                    format!("Saved properties: {}", updated.file_name)
                                },
                                false,
                            );
                        }
                        Err(err) => self.push_toast(err.to_string(), true),
                    }
                    return Task::none();
                }

                let auto_open = f.start_immediately && self.settings.auto_open_transfer_window_manual;
                let req = AddDownloadRequest {
                    url: f.url.trim().to_string(),
                    file_name: clean_opt(f.file_name),
                    save_dir: clean_opt(f.save_dir),
                    max_connections: Some(f.max_connections),
                    start_immediately: Some(f.start_immediately),
                    queue_id: f.queue_id,
                    speed_limit_bps,
                    checksum_algo: clean_opt(f.expected_checksum.clone()).map(|_| f.checksum_algo),
                    expected_checksum: clean_opt(f.expected_checksum),
                    referer: clean_opt(f.referer),
                    user_agent: clean_opt(f.user_agent),
                    cookies: clean_opt(f.cookies),
                    auth_username: clean_opt(f.auth_user),
                    auth_password: clean_opt(f.auth_pass),
                    post_action: Some(f.post_action),
                    ..Default::default()
                };
                Task::perform(
                    async move { core.add_download_smart(req).await.map_err(|e| e.to_string()) },
                    move |res| Message::DownloadAdded(res, auto_open),
                )
            }

            // =================================================================
            // Task & Queue Actions (via CoreRuntime Typed Facade)
            // =================================================================
            Message::SelectTask(id) => {
                self.selected_task_id = Some(id.clone());
                self.inspector_open = true;
                self.command_palette.open = false;
                if let Some(core) = &self.core {
                    let logs = core.get_task_logs(&id);
                    self.task_logs.insert(id, logs);
                }
                Task::none()
            }
            Message::ToggleInspector => {
                self.inspector_open = !self.inspector_open;
                Task::none()
            }
            Message::SetInspectorLogsTab(show) => {
                self.inspector_logs_tab = show;
                if show {
                    if let (Some(core), Some(id)) = (&self.core, &self.selected_task_id) {
                        let logs = core.get_task_logs(id);
                        self.task_logs.insert(id.clone(), logs);
                    }
                }
                Task::none()
            }
            Message::OpenContextMenu(id) => {
                self.selected_task_id = Some(id.clone());
                self.context_menu_task_id = Some(id);
                Task::none()
            }
            Message::CloseContextMenu => {
                self.context_menu_task_id = None;
                Task::none()
            }
            Message::PauseTask(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.pause_task(&id)
                            .await
                            .map(|t| {
                                if is_vi {
                                    format!("Đã tạm dừng {}", t.file_name)
                                } else {
                                    format!("Paused {}", t.file_name)
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ResumeTask(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.resume_task(&id)
                            .await
                            .map(|t| {
                                if is_vi {
                                    format!("Đang tiếp tục {}", t.file_name)
                                } else {
                                    format!("Resumed {}", t.file_name)
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::RequestDeleteTask(id) => {
                self.context_menu_task_id = None;
                self.delete_confirm = Some(DeleteConfirmState {
                    task_ids: vec![id],
                    delete_files: false,
                });
                Task::none()
            }
            Message::ToggleDeleteFilesFromDisk => {
                if let Some(dc) = &mut self.delete_confirm {
                    dc.delete_files = !dc.delete_files;
                }
                Task::none()
            }
            Message::CancelDelete => {
                self.delete_confirm = None;
                Task::none()
            }
            Message::ConfirmDelete => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(dc) = self.delete_confirm.take() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        let mut count = 0usize;
                        for id in dc.task_ids {
                            if core.delete_task(&id, dc.delete_files).await.is_ok() {
                                count += 1;
                            }
                        }
                        Ok(if is_vi {
                            format!("Đã xóa {count} tác vụ.")
                        } else {
                            format!("Deleted {count} task(s).")
                        })
                    },
                    Message::ActionDone,
                )
            }
            Message::RefreshTaskUrl(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let candidate = if !self.url_input.trim().is_empty() {
                    self.url_input.trim().to_string()
                } else {
                    arboard::Clipboard::new()
                        .ok()
                        .and_then(|mut cb| cb.get_text().ok())
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default()
                };
                if !candidate.starts_with("http://") && !candidate.starts_with("https://") {
                    self.push_toast(
                        if self.is_vi {
                            "Dán URL mới vào thanh trên hoặc clipboard trước khi làm mới link.".into()
                        } else {
                            "Paste a fresh http(s):// URL into the bar or clipboard first.".into()
                        },
                        true,
                    );
                    return Task::none();
                }
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.refresh_task_url(&id, candidate, None, None)
                            .await
                            .map(|t| {
                                if is_vi {
                                    format!("Đã cập nhật URL mới cho {}", t.file_name)
                                } else {
                                    format!("Refreshed URL for {}", t.file_name)
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::OpenTaskFile(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        core.open_task_file(&id)
                            .await
                            .map(|()| String::new())
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::OpenTaskFolder(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        core.open_task_folder(&id)
                            .await
                            .map(|()| String::new())
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::CopyTaskUrl(id) => {
                self.context_menu_task_id = None;
                if let Some(tk) = self.tasks.iter().find(|t| t.id == id) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(tk.url.clone());
                        self.push_toast(
                            if self.is_vi {
                                "Đã sao chép URL.".into()
                            } else {
                                "Copied URL.".into()
                            },
                            false,
                        );
                    }
                }
                Task::none()
            }
            Message::ScanTaskDefender(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.scan_task_with_defender(&id)
                            .await
                            .map(|(clean, detail)| {
                                if clean {
                                    if is_vi {
                                        format!("🛡 Windows Defender: An toàn ({detail})")
                                    } else {
                                        format!("🛡 Windows Defender: Clean ({detail})")
                                    }
                                } else {
                                    format!("⚠ Defender: {detail}")
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ExtractTaskZip(id) => {
                self.context_menu_task_id = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.extract_task_archive(&id)
                            .await
                            .map(|dir| {
                                if is_vi {
                                    format!("📦 Đã giải nén an toàn vào: {dir}")
                                } else {
                                    format!("📦 Safely extracted to: {dir}")
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::PauseAll => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.pause_all()
                            .await
                            .map(|()| {
                                if is_vi {
                                    "Đã tạm dừng tất cả tác vụ.".into()
                                } else {
                                    "Paused all downloads.".into()
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ResumeAll => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.resume_all()
                            .await
                            .map(|()| {
                                if is_vi {
                                    "Đang tiếp tục tất cả tác vụ.".into()
                                } else {
                                    "Resumed all paused downloads.".into()
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::RetryFailed => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.retry_failed_tasks()
                            .await
                            .map(|n| {
                                if is_vi {
                                    format!("Đang thử lại {n} tác vụ lỗi.")
                                } else {
                                    format!("Retrying {n} failed task(s).")
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ClearCompleted => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.clear_completed_tasks()
                            .await
                            .map(|n| {
                                if is_vi {
                                    format!("Đã dọn {n} tác vụ hoàn tất.")
                                } else {
                                    format!("Cleared {n} completed task(s).")
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::CycleSpeedLimit => {
                const PRESETS: [Option<u64>; 4] = [
                    None,
                    Some(2 * 1024 * 1024),
                    Some(10 * 1024 * 1024),
                    Some(50 * 1024 * 1024),
                ];
                let current = if self.settings.speed_limiter_enabled {
                    self.settings.global_speed_limit_bps
                } else {
                    None
                };
                let idx = PRESETS.iter().position(|p| *p == current).unwrap_or(0);
                let next = PRESETS[(idx + 1) % PRESETS.len()];
                self.settings.speed_limiter_enabled = next.is_some();
                self.settings.global_speed_limit_bps = next;
                self.settings_inputs = SettingsInputs::from_settings(&self.settings);

                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let st = self.settings.clone();
                Task::perform(
                    async move {
                        core.update_settings_full(st)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::SettingsSaved,
                )
            }
            Message::ActionDone(Ok(msg)) => {
                if let Some(core) = &self.core {
                    self.tasks = core.manager.list_downloads();
                    if let Ok(q) = core.list_queues() {
                        self.queues = q;
                    }
                    self.resync_selected_task();
                }
                if !msg.is_empty() {
                    self.push_toast(msg, false);
                }
                Task::none()
            }
            Message::ActionDone(Err(err)) => {
                self.push_toast(err, true);
                Task::none()
            }

            // =================================================================
            // Checksum Verification Modal (Tier 2)
            // =================================================================
            Message::OpenChecksumModal(task_id) => {
                self.context_menu_task_id = None;
                let (algo, expected) = self
                    .tasks
                    .iter()
                    .find(|t| t.id == task_id)
                    .map(|t| {
                        (
                            t.checksum_algo.unwrap_or(ChecksumAlgorithm::Sha256),
                            t.expected_checksum.clone().unwrap_or_default(),
                        )
                    })
                    .unwrap_or((ChecksumAlgorithm::Sha256, String::new()));
                self.checksum_modal = Some(ChecksumModalState {
                    task_id,
                    algo,
                    expected_input: expected,
                    computing: false,
                    result: None,
                });
                Task::none()
            }
            Message::CloseChecksumModal => {
                self.checksum_modal = None;
                Task::none()
            }
            Message::ChecksumAlgoSelected(algo) => {
                if let Some(cm) = &mut self.checksum_modal {
                    cm.algo = algo;
                    cm.result = None;
                }
                Task::none()
            }
            Message::ChecksumExpectedChanged(v) => {
                if let Some(cm) = &mut self.checksum_modal {
                    cm.expected_input = v;
                }
                Task::none()
            }
            Message::RunChecksumVerify => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(cm) = &mut self.checksum_modal else {
                    return Task::none();
                };
                cm.computing = true;
                let tid = cm.task_id.clone();
                let algo = cm.algo;
                let expected = Some(cm.expected_input.trim().to_string()).filter(|s| !s.is_empty());
                Task::perform(
                    async move {
                        core.verify_task_checksum(&tid, algo, expected)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ChecksumVerified,
                )
            }
            Message::ChecksumVerified(res) => {
                if let Some(cm) = &mut self.checksum_modal {
                    cm.computing = false;
                    match res {
                        Ok(r) => cm.result = Some(r),
                        Err(e) => self.push_toast(e, true),
                    }
                }
                Task::none()
            }
            Message::CopyComputedChecksum => {
                if let Some(hash) = self
                    .checksum_modal
                    .as_ref()
                    .and_then(|c| c.result.as_ref())
                    .map(|r| r.computed_checksum.clone())
                {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(hash);
                        self.push_toast(
                            if self.is_vi { "Đã sao chép mã hash.".into() } else { "Copied hash.".into() },
                            false,
                        );
                    }
                }
                Task::none()
            }

            // =================================================================
            // Media & 4K Stream Studio (Tier 1)
            // =================================================================
            Message::MediaUrlChanged(v) => {
                self.media.url = v;
                Task::none()
            }
            Message::MediaPasteUrl => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    if let Ok(txt) = cb.get_text() {
                        self.media.url = txt.trim().to_string();
                    }
                }
                Task::none()
            }
            Message::MediaRefererChanged(v) => {
                self.media.referer = v;
                Task::none()
            }
            Message::MediaCookiesChanged(v) => {
                self.media.cookies = v;
                Task::none()
            }
            Message::MediaToggleAuthDrawer => {
                self.media.show_auth_drawer = !self.media.show_auth_drawer;
                Task::none()
            }
            Message::MediaAnalyze => {
                let url = self.media.url.trim().to_string();
                if url.is_empty() || self.media.probing {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.media.probing = true;
                let cookies = Some(self.media.cookies.clone()).filter(|s| !s.trim().is_empty());
                let referer = Some(self.media.referer.clone()).filter(|s| !s.trim().is_empty());
                Task::perform(
                    async move {
                        core.probe_media_url(&url, cookies.as_deref(), referer.as_deref(), None)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::MediaAnalyzed,
                )
            }
            Message::MediaAnalyzed(res) => {
                self.media.probing = false;
                match res {
                    Ok(mp) => {
                        self.media.selected_playlist_indices.clear();
                        if mp.is_playlist {
                            for i in 0..mp.playlist_entries.len() {
                                self.media.selected_playlist_indices.insert(i);
                            }
                        }
                        if let Some(first) = mp.formats.first() {
                            self.media.selected_format_id = first.format_id.clone();
                        }
                        self.media.selected_audio_ids.clear();
                        self.media.selected_subtitle_ids.clear();
                        self.media.probe_result = Some(mp);
                    }
                    Err(e) => self.push_toast(e, true),
                }
                Task::none()
            }
            Message::MediaSetFormatFilter(f) => {
                self.media.format_filter = f;
                Task::none()
            }
            Message::MediaSelectFormat(fid) => {
                self.media.selected_format_id = fid;
                Task::none()
            }
            Message::MediaTogglePlaylistItem(idx) => {
                if !self.media.selected_playlist_indices.remove(&idx) {
                    self.media.selected_playlist_indices.insert(idx);
                }
                Task::none()
            }
            Message::MediaSelectAllPlaylist(all) => {
                self.media.selected_playlist_indices.clear();
                if all {
                    if let Some(mp) = &self.media.probe_result {
                        for i in 0..mp.playlist_entries.len() {
                            self.media.selected_playlist_indices.insert(i);
                        }
                    }
                }
                Task::none()
            }
            Message::MediaToggleAudioTrack(id) => {
                if !self.media.selected_audio_ids.remove(&id) {
                    self.media.selected_audio_ids.insert(id);
                }
                Task::none()
            }
            Message::MediaToggleSubtitleTrack(id) => {
                if !self.media.selected_subtitle_ids.remove(&id) {
                    self.media.selected_subtitle_ids.insert(id);
                }
                Task::none()
            }
            Message::MediaSetStandaloneMode(m) => {
                self.media.standalone_mode = m;
                Task::none()
            }
            Message::MediaSetContainer(c) => {
                self.media.output_container = c;
                Task::none()
            }
            Message::MediaToggleChapters => {
                self.media.embed_chapters = !self.media.embed_chapters;
                Task::none()
            }
            Message::MediaPickSaveDir => {
                let start = self.media.save_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Message::MediaSaveDirPicked,
                )
            }
            Message::MediaSaveDirPicked(Some(dir)) => {
                self.media.save_dir = dir;
                Task::none()
            }
            Message::MediaSaveDirPicked(None) => Task::none(),
            Message::MediaStartDownload => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let m = self.media.clone();
                let is_vi = self.is_vi;
                let cookies = Some(m.cookies).filter(|s| !s.trim().is_empty());
                let referer = Some(m.referer).filter(|s| !s.trim().is_empty());
                let audio_ids: Vec<String> = m.selected_audio_ids.into_iter().collect();
                let sub_ids: Vec<String> = m.selected_subtitle_ids.into_iter().collect();

                if let Some(mp) = m.probe_result.filter(|p| p.is_playlist && !p.playlist_entries.is_empty()) {
                    let chosen: Vec<String> = mp
                        .playlist_entries
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| m.selected_playlist_indices.contains(i))
                        .map(|(_, e)| e.url.clone())
                        .collect();
                    if chosen.is_empty() {
                        self.push_toast(
                            if is_vi { "Hãy chọn ít nhất 1 video trong playlist.".into() } else { "Select at least 1 playlist item.".into() },
                            true,
                        );
                        return Task::none();
                    }
                    return Task::perform(
                        async move {
                            let mut ok = 0usize;
                            for item_url in chosen {
                                let req = AddDownloadRequest {
                                    url: item_url,
                                    save_dir: Some(m.save_dir.clone()),
                                    start_immediately: Some(true),
                                    is_media_stream: Some(true),
                                    media_format_id: Some(m.selected_format_id.clone()),
                                    audio_only: Some(m.standalone_mode == "audio_only" || m.format_filter == MediaFormatFilter::Audio),
                                    embed_subtitles: Some(!sub_ids.is_empty()),
                                    selected_audio_track_ids: (!audio_ids.is_empty()).then(|| audio_ids.clone()),
                                    selected_subtitle_ids: (!sub_ids.is_empty()).then(|| sub_ids.clone()),
                                    standalone_track_mode: Some(m.standalone_mode.clone()),
                                    output_container: Some(m.output_container.clone()),
                                    embed_chapters: Some(m.embed_chapters),
                                    cookies: cookies.clone(),
                                    referer: referer.clone(),
                                    ..Default::default()
                                };
                                if core.add_download_smart(req).await.is_ok() {
                                    ok += 1;
                                }
                            }
                            Ok(if is_vi {
                                format!("Đã thêm {ok} video từ playlist vào hàng tải.")
                            } else {
                                format!("Queued {ok} playlist video(s).")
                            })
                        },
                        Message::ActionDone,
                    );
                }

                let url = m.url.trim().to_string();
                if url.is_empty() {
                    return Task::none();
                }
                let auto_open = self.settings.auto_open_transfer_window_manual;
                let req = AddDownloadRequest {
                    url,
                    save_dir: Some(m.save_dir),
                    start_immediately: Some(true),
                    is_media_stream: Some(true),
                    media_format_id: Some(m.selected_format_id),
                    audio_only: Some(m.standalone_mode == "audio_only" || m.format_filter == MediaFormatFilter::Audio),
                    embed_subtitles: Some(!sub_ids.is_empty()),
                    selected_audio_track_ids: (!audio_ids.is_empty()).then_some(audio_ids),
                    selected_subtitle_ids: (!sub_ids.is_empty()).then_some(sub_ids),
                    standalone_track_mode: Some(m.standalone_mode),
                    output_container: Some(m.output_container),
                    embed_chapters: Some(m.embed_chapters),
                    cookies,
                    referer,
                    ..Default::default()
                };
                Task::perform(
                    async move { core.add_download_smart(req).await.map_err(|e| e.to_string()) },
                    move |r| Message::DownloadAdded(r, auto_open),
                )
            }
            Message::RefreshBinaryToolsStatus => self.fetch_binary_tools_status(),
            Message::BinaryToolsStatusLoaded(st) => {
                self.bin_status = st;
                Task::none()
            }
            Message::InstallYtDlp => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.media.installing_ytdlp = true;
                Task::perform(
                    async move { core.install_ytdlp().await.map_err(|e| e.to_string()) },
                    Message::BinaryInstallDone,
                )
            }
            Message::UpdateYtDlp => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.media.installing_ytdlp = true;
                Task::perform(
                    async move { core.update_ytdlp().await.map_err(|e| e.to_string()) },
                    Message::BinaryInstallDone,
                )
            }
            Message::InstallFfmpeg => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.media.installing_ffmpeg = true;
                Task::perform(
                    async move { core.install_ffmpeg().await.map_err(|e| e.to_string()) },
                    Message::BinaryInstallDone,
                )
            }
            Message::BinaryInstallDone(res) => {
                self.media.installing_ytdlp = false;
                self.media.installing_ffmpeg = false;
                match res {
                    Ok(st) => {
                        self.bin_status = st;
                        self.push_toast(
                            if self.is_vi { "Đã cài đặt / cập nhật công cụ Media thành công ✓".into() } else { "Media tool installed / updated ✓".into() },
                            false,
                        );
                    }
                    Err(e) => self.push_toast(e, true),
                }
                Task::none()
            }

            // =================================================================
            // Batch Wildcard & Import / Export (Tier 2)
            // =================================================================
            Message::BatchPatternChanged(v) => {
                self.batch.pattern = v;
                Task::none()
            }
            Message::BatchRefererChanged(v) => {
                self.batch.referer = v;
                Task::none()
            }
            Message::BatchCookiesChanged(v) => {
                self.batch.cookies = v;
                Task::none()
            }
            Message::BatchExpandPreview => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let req = BatchExpandRequest {
                    pattern: self.batch.pattern.clone(),
                    referer: Some(self.batch.referer.clone()).filter(|s| !s.trim().is_empty()),
                };
                let res = core.expand_batch_pattern(&req).map_err(|e| e.to_string());
                self.update(Message::BatchPreviewReady(res))
            }
            Message::BatchPreviewReady(res) => {
                match res {
                    Ok(items) => {
                        self.batch.items = items
                            .into_iter()
                            .map(|item| BatchItemRow { item, selected: true })
                            .collect();
                    }
                    Err(e) => self.push_toast(e, true),
                }
                Task::none()
            }
            Message::BatchToggleItem(idx) => {
                if let Some(it) = self.batch.items.get_mut(idx) {
                    it.selected = !it.selected;
                }
                Task::none()
            }
            Message::BatchSelectAll(all) => {
                for it in &mut self.batch.items {
                    it.selected = all;
                }
                Task::none()
            }
            Message::BatchToggleStartNow => {
                self.batch.start_immediately = !self.batch.start_immediately;
                Task::none()
            }
            Message::BatchPickDir => {
                let start = self.batch.save_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Message::BatchDirPicked,
                )
            }
            Message::BatchDirPicked(Some(dir)) => {
                self.batch.save_dir = dir;
                Task::none()
            }
            Message::BatchDirPicked(None) => Task::none(),
            Message::BatchSubmitSelected => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let referer = Some(self.batch.referer.clone()).filter(|s| !s.trim().is_empty());
                let cookies = Some(self.batch.cookies.clone()).filter(|s| !s.trim().is_empty());
                let save_dir = self.batch.save_dir.clone();
                let start_now = self.batch.start_immediately;
                let reqs: Vec<AddDownloadRequest> = self
                    .batch
                    .items
                    .iter()
                    .filter(|r| r.selected)
                    .map(|r| AddDownloadRequest {
                        url: r.item.url.clone(),
                        file_name: Some(r.item.suggested_file_name.clone()),
                        save_dir: Some(save_dir.clone()),
                        start_immediately: Some(start_now),
                        referer: referer.clone(),
                        cookies: cookies.clone(),
                        ..Default::default()
                    })
                    .collect();
                if reqs.is_empty() {
                    return Task::none();
                }
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.add_batch_downloads(reqs)
                            .await
                            .map(|added| {
                                if is_vi {
                                    format!("Đã thêm {} tác vụ tải hàng loạt.", added.len())
                                } else {
                                    format!("Queued {} batch download(s).", added.len())
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ImportLinksPickFile => Task::perform(
                async move {
                    tokio::task::spawn_blocking(|| {
                        let path = rfd::FileDialog::new()
                            .add_filter("Link Lists", &["txt", "ef2", "json"])
                            .pick_file()?;
                        let ext = path
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("txt")
                            .to_ascii_lowercase();
                        let content = std::fs::read_to_string(&path).ok()?;
                        Some((ext, content))
                    })
                    .await
                    .ok()
                    .flatten()
                },
                Message::ImportLinksFilePicked,
            ),
            Message::ImportLinksFilePicked(Some((fmt, content))) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let save_dir = self.batch.save_dir.clone();
                let start_now = self.batch.start_immediately;
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.import_links(&fmt, &content, Some(save_dir), None, start_now)
                            .await
                            .map(|added| {
                                if is_vi {
                                    format!("Đã nhập {} liên kết (.{fmt}).", added.len())
                                } else {
                                    format!("Imported {} link(s) (.{fmt}).", added.len())
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::ImportLinksFilePicked(None) => Task::none(),
            Message::ExportLinks(fmt) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        let (content, count) = core.export_tasks(&fmt, None).map_err(|e| e.to_string())?;
                        let saved = tokio::task::spawn_blocking(move || {
                            let path = rfd::FileDialog::new()
                                .set_file_name(format!("min_downloads.{fmt}"))
                                .save_file()?;
                            std::fs::write(&path, content).ok()?;
                            Some(path.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten();
                        match saved {
                            Some(p) => Ok(if is_vi {
                                format!("Đã xuất {count} liên kết ra {p}")
                            } else {
                                format!("Exported {count} link(s) to {p}")
                            }),
                            None => Ok(String::new()),
                        }
                    },
                    Message::ExportLinksDone,
                )
            }
            Message::ExportLinksDone(res) => self.update(Message::ActionDone(res)),

            // =================================================================
            // Queue Manager & Time-Window Scheduler (Tier 2)
            // =================================================================
            Message::RefreshQueues => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let res = core.list_queues().map_err(|e| e.to_string());
                self.update(Message::QueuesLoaded(res))
            }
            Message::QueuesLoaded(Ok(qs)) => {
                self.queues = qs;
                if let Some(ref mut f) = self.queue_form {
                    if let Some(fresh) = self.queues.iter().find(|q| q.id == f.id) {
                        *f = QueueFormState::from_queue(fresh);
                    }
                } else if let Some(first) = self.queues.first() {
                    self.queue_form = Some(QueueFormState::from_queue(first));
                }
                Task::none()
            }
            Message::QueuesLoaded(Err(e)) => {
                self.push_toast(e, true);
                Task::none()
            }
            Message::SelectQueueForEdit(qid) => {
                if let Some(q) = self.queues.iter().find(|q| q.id == qid) {
                    self.queue_form = Some(QueueFormState::from_queue(q));
                }
                Task::none()
            }
            Message::CreateNewQueue => {
                self.queue_form = Some(QueueFormState {
                    id: format!("queue-{}", uuid::Uuid::new_v4().simple()),
                    name: if self.is_vi { "Hàng đợi ban đêm".into() } else { "Night Queue".into() },
                    max_concurrent: 2,
                    speed_limit_mb_s: String::new(),
                    enabled_schedule: false,
                    start_time: "00:00".into(),
                    stop_time: "06:00".into(),
                    active_days: [true; 7],
                    post_action: min_core::models::PostQueueAction::None,
                });
                Task::none()
            }
            Message::QueueNameChanged(v) => {
                if let Some(f) = &mut self.queue_form {
                    f.name = v;
                }
                Task::none()
            }
            Message::QueueMaxConcurrentChanged(n) => {
                if let Some(f) = &mut self.queue_form {
                    f.max_concurrent = n;
                }
                Task::none()
            }
            Message::QueueSpeedLimitChanged(v) => {
                if let Some(f) = &mut self.queue_form {
                    f.speed_limit_mb_s = v;
                }
                Task::none()
            }
            Message::QueueToggleSchedule => {
                if let Some(f) = &mut self.queue_form {
                    f.enabled_schedule = !f.enabled_schedule;
                }
                Task::none()
            }
            Message::QueueStartTimeChanged(v) => {
                if let Some(f) = &mut self.queue_form {
                    f.start_time = v;
                }
                Task::none()
            }
            Message::QueueStopTimeChanged(v) => {
                if let Some(f) = &mut self.queue_form {
                    f.stop_time = v;
                }
                Task::none()
            }
            Message::QueueToggleDay(d) => {
                if let Some(f) = &mut self.queue_form {
                    if (d as usize) < 7 {
                        f.active_days[d as usize] = !f.active_days[d as usize];
                    }
                }
                Task::none()
            }
            Message::QueuePostActionChanged(pa) => {
                if let Some(f) = &mut self.queue_form {
                    f.post_action = pa;
                }
                Task::none()
            }
            Message::SaveQueue => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(f) = &self.queue_form else {
                    return Task::none();
                };
                let existing = self.queues.iter().find(|q| q.id == f.id);
                let q = f.to_queue(existing);
                match core.save_queue(q) {
                    Ok(saved) => {
                        self.push_toast(
                            if self.is_vi {
                                format!("Đã lưu hàng đợi: {}", saved.name)
                            } else {
                                format!("Saved queue: {}", saved.name)
                            },
                            false,
                        );
                        return Task::done(Message::RefreshQueues);
                    }
                    Err(e) => self.push_toast(e.to_string(), true),
                }
                Task::none()
            }
            Message::DeleteQueue(qid) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.delete_queue(&qid)
                            .await
                            .map(|()| {
                                if is_vi { "Đã xóa hàng đợi.".into() } else { "Deleted queue.".into() }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::StartQueue(qid) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.start_queue(&qid)
                            .await
                            .map(|()| {
                                if is_vi { "Đã khởi chạy hàng đợi.".into() } else { "Started queue.".into() }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::StopQueue(qid) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.stop_queue(&qid)
                            .await
                            .map(|()| {
                                if is_vi { "Đã dừng hàng đợi.".into() } else { "Stopped queue.".into() }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::MoveQueueTask(qid, idx, move_up) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                if let Some(q) = self.queues.iter().find(|q| q.id == qid) {
                    let mut ids = q.task_ids.clone();
                    let target = if move_up {
                        idx.checked_sub(1)
                    } else if idx + 1 < ids.len() {
                        Some(idx + 1)
                    } else {
                        None
                    };
                    if let Some(t_idx) = target {
                        if idx < ids.len() && t_idx < ids.len() {
                            ids.swap(idx, t_idx);
                            if let Err(err) = core.reorder_queue_tasks(&qid, &ids) {
                                self.push_toast(err.to_string(), true);
                            } else {
                                return Task::done(Message::RefreshQueues);
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::CancelPowerCountdown => {
                if let Some(core) = &self.core {
                    core.cancel_power_action();
                }
                self.power_countdown = None;
                self.push_toast(
                    if self.is_vi { "Đã hủy hẹn giờ nguồn hệ thống.".into() } else { "Cancelled scheduled power action.".into() },
                    false,
                );
                Task::none()
            }

            // =================================================================
            // Command Palette (Ctrl+K)
            // =================================================================
            Message::ToggleCommandPalette => {
                self.command_palette.open = !self.command_palette.open;
                self.command_palette.query.clear();
                self.command_palette.highlighted = 0;
                Task::none()
            }
            Message::CommandPaletteQueryChanged(q) => {
                self.command_palette.query = q;
                self.command_palette.highlighted = 0;
                Task::none()
            }
            Message::CommandPaletteMove(delta) => {
                let len = build_palette_commands(&self.command_palette.query, &self.tasks, self.is_vi).len();
                if len > 0 {
                    let cur = self.command_palette.highlighted as isize;
                    self.command_palette.highlighted = (cur + delta).rem_euclid(len as isize) as usize;
                }
                Task::none()
            }
            Message::CommandPaletteExecute => {
                let idx = self.command_palette.highlighted;
                self.update(Message::CommandPaletteRunIndex(idx))
            }
            Message::CommandPaletteRunIndex(idx) => {
                let cmds = build_palette_commands(&self.command_palette.query, &self.tasks, self.is_vi);
                self.command_palette.open = false;
                if let Some(cmd) = cmds.into_iter().nth(idx) {
                    return self.update(cmd.action);
                }
                Task::none()
            }

            // =================================================================
            // Standalone Capture Window (Tier 1 + Tier 3)
            // =================================================================
            Message::CaptureSwitchMode(cid, mode) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.mode = mode;
                }
                self.trigger_capture_probe(&cid, mode)
            }
            Message::CaptureProbeDone(cid, res) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.probing = false;
                    if let Ok(pr) = res {
                        if cap.file_name.trim().is_empty() {
                            cap.file_name = pr.suggested_file_name.clone();
                        }
                        cap.probe_result = Some(pr);
                    }
                }
                Task::none()
            }
            Message::CaptureMediaProbeDone(cid, res) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.probing = false;
                    if let Ok(mp) = res {
                        if let Some(first) = mp.formats.first() {
                            cap.selected_format_id = first.format_id.clone();
                        }
                        cap.media_probe = Some(mp);
                    }
                }
                Task::none()
            }
            Message::CaptureFileNameChanged(cid, v) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.file_name = v;
                }
                Task::none()
            }
            Message::CapturePickDir(cid) => {
                let start = self
                    .captures
                    .get(&cid)
                    .map(|c| c.save_dir.clone())
                    .unwrap_or_else(|| self.settings.default_save_dir.clone());
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    move |dir| Message::CaptureDirPicked(cid, dir),
                )
            }
            Message::CaptureDirPicked(cid, Some(dir)) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.save_dir = dir;
                }
                Task::none()
            }
            Message::CaptureDirPicked(_, None) => Task::none(),
            Message::CaptureSetConnections(cid, c) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.max_connections = c;
                }
                Task::none()
            }
            Message::CaptureSelectFormat(cid, fid) => {
                if let Some(cap) = self.captures.get_mut(&cid) {
                    cap.selected_format_id = fid;
                }
                Task::none()
            }
            Message::CaptureDismiss(cid) => {
                self.captures.remove(&cid);
                if let Some(core) = &self.core {
                    core.dismiss_capture_session(&cid);
                }
                if let Some((&win_id, _)) = self
                    .windows
                    .iter()
                    .find(|(_, r)| matches!(r, WindowRole::Capture(id) if id == &cid))
                {
                    return window::close(win_id);
                }
                Task::none()
            }
            Message::CaptureStart(cid, start_now) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let Some(cap) = self.captures.remove(&cid) else {
                    return Task::none();
                };
                core.dismiss_capture_session(&cid);

                let close_cap_task = self
                    .windows
                    .iter()
                    .find(|(_, r)| matches!(r, WindowRole::Capture(id) if id == &cid))
                    .map(|(&wid, _)| window::close(wid))
                    .unwrap_or_else(Task::none);

                let is_media = cap.mode == CaptureMode::Media;
                let url = if is_media {
                    cap.envelope
                        .payload
                        .page_url
                        .clone()
                        .unwrap_or_else(|| cap.envelope.payload.url.clone())
                } else {
                    cap.envelope.payload.url.clone()
                };
                let req = AddDownloadRequest {
                    url,
                    file_name: (!cap.file_name.trim().is_empty()).then_some(cap.file_name),
                    save_dir: Some(cap.save_dir),
                    max_connections: Some(cap.max_connections),
                    start_immediately: Some(start_now),
                    referer: cap.envelope.payload.referer,
                    user_agent: cap.envelope.payload.user_agent,
                    cookies: cap.envelope.payload.cookies,
                    is_media_stream: Some(is_media),
                    media_format_id: is_media.then_some(cap.selected_format_id),
                    sniffed_subtitles: cap.envelope.payload.sniffed_subtitles,
                    ..Default::default()
                };
                let add_task = Task::perform(
                    async move { core.add_download_smart(req).await.map_err(|e| e.to_string()) },
                    move |res| Message::DownloadAdded(res, start_now),
                );
                Task::batch([close_cap_task, add_task])
            }

            // =================================================================
            // Comprehensive 5-Section Settings Workspace (Tier 1 + Tier 2)
            // =================================================================
            Message::SelectSettingsTab(tab) => {
                self.settings_tab = tab;
                Task::none()
            }
            Message::PickSaveDir => {
                let start = self.settings.default_save_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Message::SaveDirPicked,
                )
            }
            Message::SaveDirPicked(Some(dir)) => {
                self.settings.default_save_dir = dir;
                self.disk_free_bytes = self
                    .core
                    .as_ref()
                    .and_then(|c| c.get_disk_free_bytes(Some(&self.settings.default_save_dir)));
                Task::none()
            }
            Message::SaveDirPicked(None) => Task::none(),
            Message::CycleDefaultConnections => {
                self.settings.default_max_connections = match self.settings.default_max_connections {
                    4 => 8,
                    8 => 16,
                    16 => 32,
                    _ => 4,
                };
                Task::none()
            }
            Message::SettingsMinSplitMbChanged(v) => {
                self.settings_inputs.min_split_mb = v;
                Task::none()
            }
            Message::SettingsAutoCaptureMbChanged(v) => {
                self.settings_inputs.auto_capture_mb = v;
                Task::none()
            }
            Message::SettingsMaxRetriesChanged(v) => {
                self.settings_inputs.max_retries = v;
                Task::none()
            }
            Message::SettingsConnectTimeoutChanged(v) => {
                self.settings_inputs.connect_timeout = v;
                Task::none()
            }
            Message::SettingsReadTimeoutChanged(v) => {
                self.settings_inputs.read_timeout = v;
                Task::none()
            }
            Message::SettingsCycleDuplicatePolicy => {
                self.settings.duplicate_url_policy =
                    next_duplicate_policy(self.settings.duplicate_url_policy);
                Task::none()
            }
            Message::SettingsDefaultUaChanged(v) => {
                self.settings_inputs.default_ua = v;
                Task::none()
            }
            Message::SettingsToggleInsecureTls => {
                self.settings.allow_insecure_tls = !self.settings.allow_insecure_tls;
                Task::none()
            }
            Message::SettingsGlobalLimitChanged(v) => {
                self.settings_inputs.global_limit_mb_s = v;
                Task::none()
            }
            Message::SettingsToggleSpeedLimiter => {
                self.settings.speed_limiter_enabled = !self.settings.speed_limiter_enabled;
                Task::none()
            }
            Message::SettingsToggleBwSchedule => {
                self.settings_inputs.bw_enabled = !self.settings_inputs.bw_enabled;
                Task::none()
            }
            Message::SettingsBwStartChanged(v) => {
                self.settings_inputs.bw_start = v;
                Task::none()
            }
            Message::SettingsBwStopChanged(v) => {
                self.settings_inputs.bw_stop = v;
                Task::none()
            }
            Message::SettingsBwLimitChanged(v) => {
                self.settings_inputs.bw_limit_mb_s = v;
                Task::none()
            }
            Message::SettingsBwToggleDay(d) => {
                if (d as usize) < 7 {
                    self.settings_inputs.bw_days[d as usize] =
                        !self.settings_inputs.bw_days[d as usize];
                }
                Task::none()
            }
            Message::SettingsProxyModeChanged(m) => {
                self.settings.proxy.mode = m;
                Task::none()
            }
            Message::SettingsProxyProtocolChanged(p) => {
                self.settings.proxy.protocol = p;
                Task::none()
            }
            Message::SettingsProxyHostChanged(v) => {
                self.settings_inputs.proxy_host = v;
                Task::none()
            }
            Message::SettingsProxyPortChanged(v) => {
                self.settings_inputs.proxy_port = v;
                Task::none()
            }
            Message::SettingsProxyUserChanged(v) => {
                self.settings_inputs.proxy_user = v;
                Task::none()
            }
            Message::SettingsProxyPassChanged(v) => {
                self.settings_inputs.proxy_pass = v;
                Task::none()
            }
            Message::SettingsProxyBypassChanged(v) => {
                self.settings_inputs.proxy_bypass = v;
                Task::none()
            }
            Message::SettingsCatExtChanged(cat, v) => {
                self.settings_inputs.category_exts.insert(cat, v);
                Task::none()
            }
            Message::SettingsCatPickDir(cat) => {
                let start = self
                    .settings
                    .category_rules
                    .iter()
                    .find(|r| r.category == cat)
                    .map(|r| r.save_dir.clone())
                    .unwrap_or_else(|| self.settings.default_save_dir.clone());
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            rfd::FileDialog::new()
                                .set_directory(start)
                                .pick_folder()
                                .map(|p| p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    move |dir| Message::SettingsCatDirPicked(cat, dir),
                )
            }
            Message::SettingsCatDirPicked(cat, Some(dir)) => {
                if let Some(r) = self
                    .settings
                    .category_rules
                    .iter_mut()
                    .find(|r| r.category == cat)
                {
                    r.save_dir = dir;
                }
                Task::none()
            }
            Message::SettingsCatDirPicked(_, None) => Task::none(),
            Message::SettingsRpcPortChanged(v) => {
                self.settings_inputs.rpc_port = v;
                Task::none()
            }
            Message::CopyRpcToken => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(self.settings.rpc_token.clone());
                    self.push_toast(
                        if self.is_vi { "Đã sao chép RPC Token.".into() } else { "Copied RPC Token.".into() },
                        false,
                    );
                }
                Task::none()
            }
            Message::RegenerateRpcToken => {
                if let Some(core) = &self.core {
                    match core.regenerate_rpc_token() {
                        Ok(st) => {
                            self.settings = st;
                            self.push_toast(
                                if self.is_vi {
                                    "Đã tạo RPC Token mới! Nhớ dán lại vào Extension Popup.".into()
                                } else {
                                    "Regenerated RPC Token! Paste the new token into the Extension Popup.".into()
                                },
                                false,
                            );
                        }
                        Err(e) => self.push_toast(e.to_string(), true),
                    }
                }
                Task::none()
            }
            Message::OpenExtensionFolder => {
                if let Some(dir) = &self.ext_dir {
                    let p = PathBuf::from(dir);
                    let _ = win_native::shell_open_path(&p);
                } else {
                    self.push_toast(
                        if self.is_vi { "Chưa tìm thấy thư mục browser-extension cạnh ứng dụng.".into() } else { "browser-extension folder not found beside executable.".into() },
                        true,
                    );
                }
                Task::none()
            }
            Message::SettingsToggleClipboardMonitor => {
                self.settings.clipboard_monitor_enabled = !self.settings.clipboard_monitor_enabled;
                Task::none()
            }
            Message::SettingsToggleClipboardPopup => {
                self.settings.clipboard_popup_enabled = !self.settings.clipboard_popup_enabled;
                Task::none()
            }
            Message::SettingsToggleSkipCaptureDialog => {
                self.settings.skip_capture_dialog = !self.settings.skip_capture_dialog;
                Task::none()
            }
            Message::SettingsToggleStandaloneCapture => {
                self.settings.standalone_capture_window = !self.settings.standalone_capture_window;
                Task::none()
            }
            Message::SettingsToggleAutoOpenTransfer => {
                self.settings.auto_open_transfer_window_manual =
                    !self.settings.auto_open_transfer_window_manual;
                Task::none()
            }
            Message::SettingsToggleAutoCloseTransfer => {
                self.settings.auto_close_transfer_on_complete =
                    !self.settings.auto_close_transfer_on_complete;
                Task::none()
            }
            Message::SettingsToggleCloseToTray => {
                self.settings.close_to_tray = !self.settings.close_to_tray;
                Task::none()
            }
            Message::SettingsToggleLaunchStartup => {
                self.settings.launch_at_startup = !self.settings.launch_at_startup;
                Task::none()
            }
            Message::SettingsToggleStartMinimized => {
                self.settings.start_minimized_to_tray = !self.settings.start_minimized_to_tray;
                Task::none()
            }
            Message::SettingsToggleShowMiniWidget => {
                self.settings.show_mini_widget = !self.settings.show_mini_widget;
                if self.settings.show_mini_widget {
                    return self.open_dropzone_window();
                } else if let Some(id) = self.dropzone_window_id {
                    return window::close(id);
                }
                Task::none()
            }
            Message::SettingsToggleAutoCheckUpdates => {
                self.settings.auto_check_updates = !self.settings.auto_check_updates;
                Task::none()
            }
            Message::SettingsToggleNotifications => {
                self.settings.notifications_enabled = !self.settings.notifications_enabled;
                Task::none()
            }
            Message::SettingsToggleSound => {
                self.settings.completion_sound_enabled = !self.settings.completion_sound_enabled;
                Task::none()
            }
            Message::SettingsTestNotification => {
                if let Some(core) = &self.core {
                    core.test_notification();
                }
                Task::none()
            }
            Message::SettingsToggleAutoExtract => {
                self.settings.auto_extract_archives = !self.settings.auto_extract_archives;
                Task::none()
            }
            Message::SettingsToggleDefenderScan => {
                self.settings.antivirus_scan_enabled = !self.settings.antivirus_scan_enabled;
                Task::none()
            }
            Message::SettingsBackupDb => Task::perform(
                async move {
                    tokio::task::spawn_blocking(|| {
                        rfd::FileDialog::new()
                            .set_file_name("min_downloader_backup.db")
                            .add_filter("SQLite Database", &["db"])
                            .save_file()
                    })
                    .await
                    .ok()
                    .flatten()
                },
                Message::SettingsBackupDbPicked,
            ),
            Message::SettingsBackupDbPicked(Some(dest)) => {
                if let Some(core) = &self.core {
                    match core.backup_database(&dest) {
                        Ok(()) => self.push_toast(
                            if self.is_vi {
                                format!("Đã sao lưu SQLite an toàn tới {}", dest.display())
                            } else {
                                format!("Backed up SQLite database to {}", dest.display())
                            },
                            false,
                        ),
                        Err(e) => self.push_toast(e.to_string(), true),
                    }
                }
                Task::none()
            }
            Message::SettingsBackupDbPicked(None) => Task::none(),
            Message::SettingsVacuumDb => {
                if let Some(core) = &self.core {
                    match core.vacuum_database() {
                        Ok(()) => self.push_toast(
                            if self.is_vi { "Đã tối ưu SQLite VACUUM ✓".into() } else { "SQLite VACUUM complete ✓".into() },
                            false,
                        ),
                        Err(e) => self.push_toast(e.to_string(), true),
                    }
                }
                Task::none()
            }
            Message::SettingsCleanupOrphans => {
                if let Some(core) = &self.core {
                    let removed = core.cleanup_orphan_temp_files();
                    self.push_toast(
                        if self.is_vi {
                            format!("Đã dọn {removed} tệp tạm .minpart mồ côi.")
                        } else {
                            format!("Cleaned up {removed} orphan .minpart file(s).")
                        },
                        false,
                    );
                }
                Task::none()
            }
            Message::SiteRuleDomainChanged(v) => {
                self.settings_inputs.new_site_domain = v;
                Task::none()
            }
            Message::SiteRuleUserChanged(v) => {
                self.settings_inputs.new_site_user = v;
                Task::none()
            }
            Message::SiteRulePassChanged(v) => {
                self.settings_inputs.new_site_pass = v;
                Task::none()
            }
            Message::SiteRuleAdd => {
                let dom = self.settings_inputs.new_site_domain.trim().to_string();
                if !dom.is_empty() {
                    self.settings.site_rules.push(SiteRule {
                        id: uuid::Uuid::new_v4().to_string(),
                        domain_pattern: dom,
                        username: Some(self.settings_inputs.new_site_user.trim().to_string())
                            .filter(|s| !s.is_empty()),
                        password: Some(self.settings_inputs.new_site_pass.clone())
                            .filter(|s| !s.is_empty()),
                        user_agent: None,
                        custom_headers: None,
                        max_connections: None,
                    });
                    self.settings_inputs.new_site_domain.clear();
                    self.settings_inputs.new_site_user.clear();
                    self.settings_inputs.new_site_pass.clear();
                }
                Task::none()
            }
            Message::SiteRuleDelete(id) => {
                self.settings.site_rules.retain(|r| r.id != id);
                Task::none()
            }
            Message::SaveSettings => {
                self.apply_settings_inputs_into_settings();
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let st = self.settings.clone();
                Task::perform(
                    async move {
                        core.update_settings_full(st)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::SettingsSaved,
                )
            }
            Message::SettingsSaved(Ok(st)) => {
                self.settings = st.clone();
                self.settings_inputs = SettingsInputs::from_settings(&st);
                if let Some(core) = &self.core {
                    self.rpc_status = core.rpc.status();
                }
                self.push_toast(
                    if self.is_vi { "Đã lưu cài đặt ✓".into() } else { "Settings saved ✓".into() },
                    false,
                );
                Task::none()
            }
            Message::SettingsSaved(Err(err)) => {
                self.push_toast(err, true);
                Task::none()
            }

            // =================================================================
            // Ed25519 Auto-Updater + Modal (Tier 2)
            // =================================================================
            Message::OpenUpdateModal => {
                self.update_modal_open = true;
                if self.update_info.is_none() {
                    return Task::done(Message::CheckForUpdate { manual: true });
                }
                Task::none()
            }
            Message::CloseUpdateModal => {
                self.update_modal_open = false;
                Task::none()
            }
            Message::CheckForUpdate { manual } => {
                if self.update_checking {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.update_checking = true;
                self.update_error = None;
                Task::perform(
                    async move {
                        core.check_for_update(manual)
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    move |r| Message::UpdateChecked(r, manual),
                )
            }
            Message::UpdateChecked(Ok(info), manual) => {
                self.update_checking = false;
                self.update_error = None;
                let has_new = info.available;
                let ver = info
                    .latest_version
                    .clone()
                    .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
                self.update_info = Some(info);
                if has_new {
                    self.push_toast(
                        if self.is_vi {
                            format!("Có bản cập nhật mới MinDownloader v{ver} (đã ký Ed25519).")
                        } else {
                            format!("Update available: MinDownloader v{ver} (Ed25519 signed).")
                        },
                        false,
                    );
                } else if manual {
                    self.push_toast(
                        if self.is_vi {
                            format!("Bạn đang dùng bản mới nhất (v{}).", env!("CARGO_PKG_VERSION"))
                        } else {
                            format!("You are on the latest version (v{}).", env!("CARGO_PKG_VERSION"))
                        },
                        false,
                    );
                }
                Task::none()
            }
            Message::UpdateChecked(Err(err), manual) => {
                self.update_checking = false;
                if manual {
                    self.update_error = Some(err.clone());
                    self.push_toast(err, true);
                }
                Task::none()
            }
            Message::SkipUpdateVersion => {
                if let (Some(core), Some(ver)) = (
                    &self.core,
                    self.update_info
                        .as_ref()
                        .and_then(|u| u.latest_version.as_deref()),
                ) {
                    if let Ok(st) = core.skip_update_version(ver) {
                        self.settings = st;
                        self.update_modal_open = false;
                        self.push_toast(
                            if self.is_vi {
                                format!("Đã bỏ qua phiên bản v{ver}.")
                            } else {
                                format!("Skipped version v{ver}.")
                            },
                            false,
                        );
                    }
                }
                Task::none()
            }
            Message::OpenReleasePage => {
                if let Some(core) = &self.core {
                    let url = self.update_info.as_ref().map(|u| u.release_url.as_str());
                    if let Err(err) = core.open_release_page(url) {
                        self.push_toast(err.to_string(), true);
                    }
                }
                Task::none()
            }
            Message::InstallUpdate => {
                if self.update_installing {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.update_installing = true;
                self.update_error = None;
                let tx = self.signal_tx.clone();
                Task::perform(
                    async move {
                        core.install_available_update(move |ev| {
                            let _ = tx.send(AppSignal::UpdateProgress(ev));
                        })
                        .await
                        .map_err(|e| format!("{e:#}"))
                    },
                    Message::UpdateInstallFinished,
                )
            }
            Message::UpdateInstallFinished(Ok(())) => {
                self.update_installing = false;
                self.update(Message::RequestFullExit)
            }
            Message::UpdateInstallFinished(Err(err)) => {
                self.update_installing = false;
                self.update_error = Some(err.clone());
                self.push_toast(err, true);
                Task::none()
            }

            // =================================================================
            // Core Signals, System Tray & Toast Expiry
            // =================================================================
            Message::CoreEvent(sig) => self.handle_signal(sig),
            Message::ToastTick => {
                let now = Instant::now();
                self.toasts.retain(|t| t.expires_at > now);
                Task::none()
            }
            Message::DismissToast(id) => {
                self.toasts.retain(|t| t.id != id);
                Task::none()
            }
        }
    }

    fn handle_signal(&mut self, sig: AppSignal) -> Task<Message> {
        match sig {
            AppSignal::Telemetry(frame) => {
                let now = Instant::now();
                self.total_speed_bps = frame.total_download_speed_bps;
                if frame.total_download_speed_bps > self.peak_speed_bps {
                    self.peak_speed_bps = frame.total_download_speed_bps;
                }
                self.active_task_count = frame.active_task_count;
                self.tasks = frame.tasks;
                self.global_speed_sampler
                    .record(frame.total_download_speed_bps, now);
                if let Some(core) = &self.core {
                    self.rpc_status = core.rpc.status();
                    if self.inspector_logs_tab {
                        if let Some(ref sel) = self.selected_task_id {
                            self.task_logs
                                .insert(sel.clone(), core.get_task_logs(sel));
                        }
                    }
                }
                self.resync_selected_task();

                // Update per-window Transfer popup samplers & auto-actions on completion
                let mut followups = Vec::new();
                for (&win_id, tw) in &mut self.transfers {
                    if let Some(tk) = self.tasks.iter().find(|t| t.id == tw.task_id) {
                        tw.speed_sampler.record(tk.speed_bps, now);
                        tw.peak_bps = tw.peak_bps.max(tk.speed_bps);
                        if tw.show_logs {
                            if let Some(core) = &self.core {
                                self.task_logs
                                    .insert(tk.id.clone(), core.get_task_logs(&tk.id));
                            }
                        }
                        if tk.status == TaskStatus::Completed && !tw.completion_handled {
                            tw.completion_handled = true;
                            if tw.auto_open_file {
                                followups.push(Task::done(Message::OpenTaskFile(tk.id.clone())));
                            } else if tw.auto_open_folder {
                                followups.push(Task::done(Message::OpenTaskFolder(tk.id.clone())));
                            }
                            if tw.auto_close_on_complete {
                                followups.push(window::close(win_id));
                            }
                        }
                    }
                }

                // Update Windows System Tray tooltip live
                if let Some(tray) = &self._tray {
                    let tip = if self.active_task_count > 0 {
                        format!(
                            "Min Downloader — {} · {} active",
                            format_speed_compact(self.total_speed_bps),
                            self.active_task_count
                        )
                    } else {
                        format!("Min Downloader v{} — Ready", env!("CARGO_PKG_VERSION"))
                    };
                    if tip != self.last_tray_tip {
                        tray.set_tooltip(&tip);
                        self.last_tray_tip = tip;
                    }
                }

                followups.push(self.sync_taskbar_progress());
                Task::batch(followups)
            }
            AppSignal::Intercepted(env) => {
                let env = *env;
                let label = env
                    .payload
                    .file_name
                    .clone()
                    .unwrap_or_else(|| truncate_middle(&env.payload.url, 32));
                self.push_rpc_event(format!("[RPC] Intercepted {label}"));

                if let Some(task_id) = env.quick_start_task_id {
                    self.push_toast(
                        if self.is_vi {
                            format!("⚡ Đang tải tức thì: {label}")
                        } else {
                            format!("⚡ Quick-started: {label}")
                        },
                        false,
                    );
                    if self.settings.auto_open_transfer_window_manual {
                        return self.open_transfer_window(task_id);
                    }
                    return Task::none();
                }

                self.open_capture_window(env)
            }
            AppSignal::InterceptBatch { added, skipped } => {
                self.push_rpc_event(format!("[RPC] Batch +{added} (skipped {skipped})"));
                self.push_toast(
                    if self.is_vi {
                        format!("Extension: đã thêm {added} tác vụ (bỏ qua {skipped}).")
                    } else {
                        format!("Extension: added {added} task(s) (skipped {skipped}).")
                    },
                    false,
                );
                self.open_main_window()
            }
            AppSignal::ShowMainWindow => self.open_main_window(),
            AppSignal::TaskCompleted { file_name } => {
                if !file_name.is_empty() {
                    self.push_rpc_event(format!("[IO] Completed {file_name} ✓"));
                    self.push_toast(
                        if self.is_vi {
                            format!("Hoàn tất: {file_name}")
                        } else {
                            format!("Completed: {file_name}")
                        },
                        false,
                    );
                }
                Task::none()
            }
            AppSignal::PowerCountdown(payload) => {
                if payload.cancelled || payload.remaining_seconds == 0 {
                    self.power_countdown = None;
                } else {
                    self.power_countdown = Some(payload);
                }
                Task::none()
            }
            AppSignal::QueueCompleted(payload) => {
                self.push_toast(
                    if self.is_vi {
                        format!(
                            "Hàng đợi '{}' đã hoàn tất ({} tác vụ).",
                            payload.queue_name, payload.completed_count
                        )
                    } else {
                        format!(
                            "Queue '{}' completed ({} task(s)).",
                            payload.queue_name, payload.completed_count
                        )
                    },
                    false,
                );
                Task::done(Message::RefreshQueues)
            }
            AppSignal::UpdateAvailable(info) => {
                self.update_info = Some(info);
                Task::none()
            }
            AppSignal::UpdateProgress(ev) => {
                self.update_progress = Some(ev);
                Task::none()
            }
            AppSignal::SettingsChanged(st) => {
                let st = *st;
                self.settings = st.clone();
                self.settings_inputs = SettingsInputs::from_settings(&st);
                Task::none()
            }
            AppSignal::Tray(act) => match act {
                TrayAction::ShowMain => self.open_main_window(),
                TrayAction::NewDownload => {
                    Task::batch([self.open_main_window(), Task::done(Message::OpenAddDownloadModal(None))])
                }
                TrayAction::OpenMediaGrabber => {
                    self.filter = FilterView::MediaGrabber;
                    self.open_main_window()
                }
                TrayAction::PauseAll => self.update(Message::PauseAll),
                TrayAction::ResumeAll => self.update(Message::ResumeAll),
                TrayAction::ToggleDropzone => self.update(Message::ToggleMiniDropzone),
                TrayAction::CheckUpdate => Task::batch([
                    self.open_main_window(),
                    Task::done(Message::OpenUpdateModal),
                    Task::done(Message::CheckForUpdate { manual: true }),
                ]),
                TrayAction::ExitApp => self.update(Message::RequestFullExit),
            },
        }
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let t = self.studio_theme_for(id);
        let time_sec = self.started_at.elapsed().as_secs_f32();
        let (win_w, win_h) = self
            .window_sizes
            .get(&id)
            .copied()
            .unwrap_or((590.0, 470.0));
        let cursor_norm = [
            (self.cursor_pos[0] / win_w.max(1.0)).clamp(0.0, 1.0),
            (self.cursor_pos[1] / win_h.max(1.0)).clamp(0.0, 1.0),
        ];

        match self.windows.get(&id) {
            Some(WindowRole::Capture(cid)) => {
                if let Some(cap) = self.captures.get(cid) {
                    view_capture_window(id, cap, time_sec, cursor_norm, self.is_vi, t)
                } else {
                    Space::new().into()
                }
            }
            Some(WindowRole::Transfer(tid)) => {
                let task = self.tasks.iter().find(|tk| &tk.id == tid);
                let logs = self
                    .task_logs
                    .get(tid)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                if let Some(tw) = self.transfers.get(&id) {
                    view_transfer_window(id, tw, task, logs, time_sec, cursor_norm, self.is_vi, t)
                } else {
                    Space::new().into()
                }
            }
            Some(WindowRole::Dropzone) => {
                let active: Vec<&DownloadTaskSnapshot> = self
                    .tasks
                    .iter()
                    .filter(|tk| is_active_status(tk.status))
                    .collect();
                let agg_pct = if active.is_empty() {
                    0.0
                } else {
                    active.iter().map(|tk| task_progress_ratio(tk)).sum::<f32>()
                        / active.len() as f32
                };
                view_dropzone_window(
                    id,
                    self.total_speed_bps,
                    active.len(),
                    agg_pct,
                    self.file_drag_hover.contains(&id),
                    time_sec,
                    cursor_norm,
                    self.is_vi,
                    t,
                )
            }
            _ => self.view_main_window(id, t),
        }
    }

    fn view_main_window(&self, main_id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let active_count = self
            .tasks
            .iter()
            .filter(|tk| is_active_status(tk.status))
            .count();
        let paused_count = self
            .tasks
            .iter()
            .filter(|tk| tk.status == TaskStatus::Paused)
            .count();
        let failed_count = self
            .tasks
            .iter()
            .filter(|tk| tk.status == TaskStatus::Failed)
            .count();
        let completed_count = self
            .tasks
            .iter()
            .filter(|tk| tk.status == TaskStatus::Completed)
            .count();

        let header = view_main_header(
            main_id,
            &self.url_input,
            self.probing,
            self.filter == FilterView::MediaGrabber,
            &self.rpc_status,
            self.update_info.as_ref(),
            self.is_vi,
            t,
        );

        let left_dock = view_main_dock(
            &self.dock,
            &self.filter,
            &self.tasks,
            &self.queues,
            &self.rpc_status,
            self.total_speed_bps,
            self.disk_free_bytes,
            self.is_vi,
            t,
        );

        let show_bottom_dock = matches!(
            self.filter,
            FilterView::All | FilterView::Active | FilterView::Completed
        );
        let bottom_dock = show_bottom_dock.then(|| {
            view_bottom_action_dock(
                &self.settings,
                self.dropzone_window_id.is_some(),
                self.inspector_open,
                active_count,
                paused_count,
                self.is_vi,
                t,
            )
        });

        let center_body: Element<'_, Message> = match &self.filter {
            FilterView::MediaGrabber => view_media_grabber(&self.media, &self.bin_status, self.is_vi, t),
            FilterView::Batch => view_batch_workspace(&self.batch, self.is_vi, t),
            FilterView::Queues => view_queues_workspace(
                &self.queues,
                self.queue_form.as_ref(),
                &self.tasks,
                self.is_vi,
                t,
            ),
            FilterView::Settings => view_settings_workspace(
                self.settings_tab,
                &self.settings,
                &self.settings_inputs,
                &self.rpc_status,
                &self.bin_status,
                self.ext_dir.as_deref(),
                self.theme_mode,
                self.glass,
                self.update_info.as_ref(),
                self.update_checking,
                self.update_installing,
                self.update_progress.as_ref(),
                self.update_error.as_deref(),
                self.media.installing_ytdlp,
                self.media.installing_ffmpeg,
                self.is_vi,
                t,
            ),
            _ => {
                let visible = self.visible_tasks();
                let selected_task = self
                    .selected_task_id
                    .as_deref()
                    .and_then(|id| self.tasks.iter().find(|tk| tk.id == id));

                let main_pane = view_downloads_workspace(
                    &self.tasks,
                    &visible,
                    self.selected_task_id.as_deref(),
                    selected_task,
                    &self.checked_ids,
                    self.status_filter,
                    self.category_filter,
                    self.sort_col,
                    self.sort_asc,
                    &self.search_query,
                    self.probe_result.as_ref(),
                    self.power_countdown.as_ref(),
                    self.file_drag_hover.contains(&main_id),
                    self.total_speed_bps,
                    active_count,
                    failed_count,
                    completed_count,
                    self.is_vi,
                    t,
                );

                if self.inspector_open {
                    let samples = self.global_speed_sampler.as_vec();
                    let throughput = ThroughputStats::compute(
                        self.total_speed_bps,
                        self.peak_speed_bps,
                        &samples,
                    );
                    let series =
                        ThroughputStats::normalized_series(&samples, throughput.peak_bps);
                    let logs = self
                        .selected_task_id
                        .as_deref()
                        .and_then(|id| self.task_logs.get(id))
                        .map(|v| v.as_slice())
                        .unwrap_or(&[]);
                    let status = self
                        .window_backdrops
                        .get(&main_id)
                        .copied()
                        .unwrap_or(BackdropStatus::Disabled);
                    let inspector = view_telemetry_inspector(
                        selected_task,
                        throughput,
                        series,
                        self.inspector_logs_tab,
                        logs,
                        &self.rpc_events,
                        status,
                        self.is_vi,
                        t,
                    );
                    workstation_split_frame(t, main_pane, inspector, 330.0)
                } else {
                    main_pane
                }
            }
        };

        let (win_w, win_h) = self
            .window_sizes
            .get(&main_id)
            .copied()
            .unwrap_or((1320.0, 820.0));
        let cursor_norm = [
            (self.cursor_pos[0] / win_w.max(1.0)).clamp(0.0, 1.0),
            (self.cursor_pos[1] / win_h.max(1.0)).clamp(0.0, 1.0),
        ];
        let time_sec = self.started_at.elapsed().as_secs_f32();

        let base = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec,
            cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content: center_body,
            bottom_dock,
            modal_overlay: None,
        });

        let mut layers: Vec<Element<'_, Message>> = vec![base];

        // Active modal overlays
        if let Some(ref form) = self.add_form {
            layers.push(view_add_download_modal(form, &self.queues, self.is_vi, t));
        }
        if let Some(ref dc) = self.delete_confirm {
            layers.push(view_delete_confirm_modal(dc, self.is_vi, t));
        }
        if let Some(ref cm) = self.checksum_modal {
            let name = self
                .tasks
                .iter()
                .find(|tk| tk.id == cm.task_id)
                .map(|tk| tk.file_name.as_str())
                .unwrap_or(&cm.task_id);
            layers.push(view_checksum_modal(cm, name, self.is_vi, t));
        }
        if self.update_modal_open {
            if let Some(ref info) = self.update_info {
                layers.push(view_update_modal(
                    info,
                    self.update_installing,
                    self.update_progress.as_ref(),
                    self.update_error.as_deref(),
                    self.is_vi,
                    t,
                ));
            }
        }
        if let Some(ref tid) = self.context_menu_task_id {
            if let Some(tk) = self.tasks.iter().find(|x| &x.id == tid) {
                layers.push(view_context_menu_modal(tk, self.is_vi, t));
            }
        }
        if self.command_palette.open {
            layers.push(view_command_palette_modal(
                &self.command_palette,
                &self.tasks,
                self.is_vi,
                t,
            ));
        }

        // Bottom-right stacking auto-dismiss Toasts
        if !self.toasts.is_empty() {
            let mut toast_col = column![].spacing(6).align_x(Alignment::End);
            for toast in &self.toasts {
                let (bg, bd, fg, icon) = if toast.is_error {
                    (t.danger_bg, t.danger, t.danger_text, Icon::AlertTriangle)
                } else {
                    (t.accent_soft, t.accent_border, t.accent_text, Icon::CheckCircle)
                };
                toast_col = toast_col.push(
                    container(
                        row![
                            svg_icon(icon, 13.0, fg),
                            text(&toast.message)
                                .font(UI_MEDIUM)
                                .size(11.2)
                                .color(fg),
                            button(svg_icon(Icon::X, 11.0, fg))
                                .padding(Padding::from([3, 5]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press(Message::DismissToast(toast.id)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 12]))
                    .style(badge_pill_style(bg, bd, fg)),
                );
            }
            layers.push(
                container(toast_col)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End)
                    .padding(Padding::from([16, 18]))
                    .into(),
            );
        }

        stack(layers).into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(core_event_stream),
            window::close_requests().map(Message::WindowCloseRequested),
            window::close_events().map(Message::WindowClosed),
            iced::event::listen_with(listen_global_events),
        ];

        if self.dock.is_animating() {
            subs.push(
                iced::time::every(Duration::from_millis(16)).map(Message::DockAnimTick),
            );
        }
        if !self.toasts.is_empty() {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::ToastTick));
        }

        Subscription::batch(subs)
    }
}

fn listen_global_events(
    ev: iced::Event,
    status: iced::event::Status,
    win: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(win, sz.width, sz.height))
        }
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered(win)),
        iced::Event::Window(window::Event::FilesHoveredLeft) => Some(Message::FilesHoveredLeft(win)),
        iced::Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::FileDropped(win, path))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(win, [position.x, position.y]))
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            if modifiers.command() {
                if let keyboard::Key::Character(ref ch) = key {
                    return match ch.to_ascii_lowercase().as_str() {
                        "k" => Some(Message::KeyShortcut(ShortcutAction::CommandPalette)),
                        "n" => Some(Message::KeyShortcut(ShortcutAction::NewDownload)),
                        "m" => Some(Message::KeyShortcut(ShortcutAction::MediaGrabber)),
                        "b" => Some(Message::KeyShortcut(ShortcutAction::BatchDownload)),
                        "q" => Some(Message::KeyShortcut(ShortcutAction::Queues)),
                        "f" => Some(Message::KeyShortcut(ShortcutAction::FocusSearch)),
                        "," => Some(Message::KeyShortcut(ShortcutAction::Settings)),
                        "a" if status == iced::event::Status::Ignored => {
                            Some(Message::KeyShortcut(ShortcutAction::SelectAll))
                        }
                        _ => None,
                    };
                }
            }
            match key {
                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                    Some(Message::KeyShortcut(ShortcutAction::Escape))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowDown)
                    if status == iced::event::Status::Ignored =>
                {
                    Some(Message::CommandPaletteMove(1))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowUp)
                    if status == iced::event::Status::Ignored =>
                {
                    Some(Message::CommandPaletteMove(-1))
                }
                keyboard::Key::Named(keyboard::key::Named::Space)
                    if status == iced::event::Status::Ignored =>
                {
                    Some(Message::KeyShortcut(ShortcutAction::TogglePauseSelected))
                }
                keyboard::Key::Named(keyboard::key::Named::Enter)
                    if status == iced::event::Status::Ignored =>
                {
                    Some(Message::KeyShortcut(ShortcutAction::OpenSelected))
                }
                keyboard::Key::Named(keyboard::key::Named::Delete)
                    if status == iced::event::Status::Ignored =>
                {
                    Some(Message::KeyShortcut(ShortcutAction::DeleteSelected))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn core_event_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(128, async |mut output| {
        let Some(mut rx) = take_signal_rx() else {
            std::future::pending::<()>().await;
            return;
        };
        while let Some(sig) = rx.recv().await {
            if output.send(Message::CoreEvent(sig)).await.is_err() {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_widgets::{
        build_32_segment_slots, format_bytes, format_eta, is_single_stream_or_hls,
    };
    use min_core::models::{
        DownloadCategory, DuplicateUrlPolicy, SegmentSnapshot, SegmentState,
    };
    use minstudio_ui::BackdropBlurMode;

    fn sample_task(id: &str, name: &str, status: TaskStatus) -> DownloadTaskSnapshot {
        DownloadTaskSnapshot {
            id: id.into(),
            url: format!("https://cdn.example.com/{name}"),
            final_url: None,
            file_name: name.into(),
            save_dir: "C:\\Downloads".into(),
            category: DownloadCategory::Other,
            total_bytes: Some(10_000_000),
            downloaded_bytes: 5_000_000,
            speed_bps: 2_000_000,
            eta_seconds: Some(3),
            resumable: true,
            status,
            queue_id: None,
            active_connections: 8,
            max_connections: 16,
            segments: vec![
                SegmentSnapshot {
                    index: 0,
                    start_byte: 0,
                    current_byte: 2_500_000,
                    end_byte: 5_000_000,
                    speed_bps: 1_000_000,
                    state: SegmentState::Downloading,
                    was_split: false,
                },
                SegmentSnapshot {
                    index: 1,
                    start_byte: 5_000_000,
                    current_byte: 10_000_000,
                    end_byte: 10_000_000,
                    speed_bps: 0,
                    state: SegmentState::Completed,
                    was_split: true,
                },
            ],
            speed_limit_bps: None,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: false,
            media_format_id: None,
            audio_only: false,
            embed_subtitles: false,
            etag: None,
            last_modified: None,
            referer: None,
            user_agent: None,
            error_message: None,
            created_at_ms: 1_700_000_000,
            completed_at_ms: None,
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        }
    }

    #[test]
    fn resolves_velocity_azure_for_all_five_modes() {
        for mode in ThemeMode::ALL {
            let t = StudioTheme::new(AppId::MinDownloader, mode, None);
            assert_eq!(t.palette.app, AppId::MinDownloader);
            assert_eq!(parse_theme_mode(Some(theme_mode_to_str(mode))), mode);
        }
    }

    #[test]
    fn blur_mode_and_duplicate_policy_roundtrip() {
        for b in [BackdropBlurMode::Win11Acrylic, BackdropBlurMode::ClearGlass] {
            assert_eq!(parse_blur_mode(Some(blur_mode_to_str(b))), b);
        }
        let mut p = DuplicateUrlPolicy::AutoRename;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(p);
            p = next_duplicate_policy(p);
        }
        assert_eq!(p, DuplicateUrlPolicy::AutoRename);
        assert!(seen.contains(&DuplicateUrlPolicy::Prompt));
    }

    #[test]
    fn wall_clock_60s_sampler_advances_buckets_deterministically() {
        let mut sampler = SpeedHistorySampler::new(60);
        let t0 = Instant::now();
        sampler.record(5_000_000, t0);
        sampler.record(12_000_000, t0 + Duration::from_secs(2));
        let vec = sampler.as_vec();
        assert_eq!(vec.len(), 60);
        assert_eq!(*vec.last().unwrap(), 12_000_000);
    }

    #[test]
    fn detects_single_stream_and_hls_vs_multi_segment_range() {
        let mut range_task = sample_task("t1", "iso.bin", TaskStatus::Downloading);
        assert!(!is_single_stream_or_hls(&range_task));
        let slots = build_32_segment_slots(Some(&range_task));
        assert_eq!(slots.len(), 32);

        range_task.is_media_stream = true;
        assert!(is_single_stream_or_hls(&range_task));

        let mut non_resumable = sample_task("t2", "stream.zip", TaskStatus::Downloading);
        non_resumable.resumable = false;
        assert!(is_single_stream_or_hls(&non_resumable));
    }

    #[test]
    fn command_palette_filters_actions_and_tasks() {
        let tasks = vec![sample_task("t1", "ubuntu-24.04.iso", TaskStatus::Downloading)];
        let all = build_palette_commands("", &tasks, false);
        assert!(all.len() >= 10);
        let filtered = build_palette_commands("ubuntu", &tasks, false);
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].title.contains("ubuntu-24.04.iso"));
    }

    #[test]
    fn queue_form_and_settings_inputs_roundtrip() {
        let q = DownloadQueue {
            id: "q1".into(),
            name: "Night".into(),
            max_concurrent: 3,
            speed_limit_bps: Some(5 * 1024 * 1024),
            start_time: Some("01:00".into()),
            stop_time: Some("05:00".into()),
            active_days: vec![1, 3, 5],
            enabled_schedule: true,
            post_action: min_core::models::PostQueueAction::Sleep,
            is_running: false,
            task_ids: vec!["t1".into()],
        };
        let form = QueueFormState::from_queue(&q);
        let rebuilt = form.to_queue(Some(&q));
        assert_eq!(rebuilt.name, "Night");
        assert_eq!(rebuilt.active_days, vec![1, 3, 5]);
        assert_eq!(rebuilt.task_ids, vec!["t1".to_string()]);
        assert!(rebuilt.speed_limit_bps.is_some());

        let settings = AppSettings::default();
        let inputs = SettingsInputs::from_settings(&settings);
        assert_eq!(inputs.rpc_port, settings.rpc_port.to_string());
    }

    #[test]
    fn throughput_stats_and_eta_formatting() {
        let samples = vec![0, 10_000_000, 30_000_000, 20_000_000];
        let stats = ThroughputStats::compute(20_000_000, 25_000_000, &samples);
        assert_eq!(stats.peak_bps, 30_000_000);
        assert_eq!(stats.avg_bps, 20_000_000);
        assert_eq!(format_eta(Some(73), TaskStatus::Downloading, false), "01:13");
        assert_eq!(format_eta(None, TaskStatus::Completed, true), "Xong");
        assert_eq!(format_bytes(1024 * 1024), "1.00 MB");
    }
}
