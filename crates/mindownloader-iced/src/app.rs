//! Pure Rust Native Iced 0.14 UI for MinDownloader — MinDesign v3.2 Pro Workstation (Option 3).
//! High-density 32-thread download command workstation on VisionOS Frosted Glass (Velocity Azure).
//! Binds directly FFI-free to `min-core::runtime::CoreRuntime` & `DownloadManager`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use iced::futures::SinkExt;
use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, scrollable, slider, stack, text,
    text_input, Space,
};
use iced::{
    window, Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Size,
    Subscription, Task, Theme, Vector,
};
use min_core::models::{
    events, AddDownloadRequest, AppSettings, ConnectionLogEntry, DownloadCategory,
    DownloadTaskSnapshot, ProbeUrlRequest, ProbeUrlResult, RpcBridgeStatus, SegmentState,
    TaskStatus, TelemetryFrame, UpdateInfo, UpdateProgressEvent,
};
use min_core::runtime::{CapturedEventEnvelope, CoreInitConfig, CoreRuntime};
use minstudio_ui::chrome::{crafted_by_badge, minstudio_logo};
use minstudio_ui::dock::{bottom_action_dock, spatial_shell, FloatingDockState, SpatialShellProps};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, dock_item_style, floating_dock_style_expanded,
    ghost_btn_style, glass_card_style, glass_elevated_style, glass_input_style,
    glass_progress_style, glass_scrollable_style, glass_slider_style, header_pill_style,
    inset_box_style, primary_btn_style, topbar_style, workstation_dense_dock_style, StudioTheme,
};
use minstudio_ui::widgets::{h_divider, section_heading, v_divider};
use minstudio_ui::{
    apply_window_backdrop_with_blur, workstation_split_frame, AppId, BackdropBlurMode,
    BackdropStatus, GlassSettings, LayoutPreset, ThemeMode, DOCK_METRICS,
};
use tokio::sync::mpsc;

pub use crate::telemetry_widgets::format_bytes;
use crate::telemetry_widgets::{
    build_32_segment_slots, format_eta, format_integrity_status, format_speed_compact,
    infer_protocol, task_progress_ratio, task_status_badge, truncate_end, truncate_middle,
    velocity_sparkline, workstation_byte_ribbon, StatusTone, ThroughputStats,
};

const SPEED_SAMPLE_WINDOW: usize = 48;
const MAX_RPC_EVENTS: usize = 12;

#[derive(Debug, Clone)]
pub enum CoreSignal {
    Telemetry(TelemetryFrame),
    Intercepted(CapturedEventEnvelope),
    TaskCompleted(String),
    UpdateProgress(UpdateProgressEvent),
}

static CORE_RX: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<CoreSignal>>>> = OnceLock::new();

fn take_core_rx() -> Option<mpsc::UnboundedReceiver<CoreSignal>> {
    CORE_RX.get().and_then(|m| m.lock().ok()?.take())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterView {
    All,
    Active,
    Completed,
    Category(DownloadCategory),
    Settings,
}

#[derive(Debug, Clone)]
pub enum Message {
    DragWindow,
    MinimizeWindow,
    ToggleMaximize,
    CloseWindow,
    BackdropApplied(BackdropStatus),
    #[allow(dead_code)]
    CycleThemeMode,
    SetThemeMode(ThemeMode),
    ToggleGlassPanel,
    ApplyGlassSettings(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBackdropBlurMode(BackdropBlurMode),
    DockHover(bool),
    ToggleDockPin,
    DockAnimTick(Instant),
    CursorMoved([f32; 2]),
    WindowResized(f32, f32),
    ToggleLanguage,
    SelectFilter(FilterView),
    SearchChanged(String),

    // New Download, Paste & Probe
    UrlInputChanged(String),
    PasteUrlFromClipboard,
    ProbeUrl,
    ProbeCompleted(Result<ProbeUrlResult, String>),
    DismissProbe,
    AddDownload,
    DownloadAdded(Result<DownloadTaskSnapshot, String>),

    // Task & Queue Actions
    SelectTask(String),
    ToggleInspector,
    PauseTask(String),
    ResumeTask(String),
    DeleteTask(String, bool),
    RefreshTaskUrl(String),
    OpenTaskFolder(String),
    CopyTaskUrl(String),
    PauseAll,
    ResumeAll,
    RetryFailed,
    ClearCompleted,
    CycleSpeedLimit,
    ActionDone(Result<String, String>),

    // Extension / Clipboard Intercept
    AcceptCapture(CapturedEventEnvelope),
    DismissCapture,

    // Settings & RPC Bridge
    PickSaveDir,
    SaveDirPicked(Option<String>),
    ToggleClipboardMonitor,
    ToggleSkipCaptureDialog,
    CycleDefaultConnections,
    CopyRpcToken,
    SaveSettings,
    SettingsSaved(Result<AppSettings, String>),

    // Ed25519 Auto-Updater (latest.json + Minisign verification)
    CheckForUpdate { manual: bool },
    UpdateChecked(Result<UpdateInfo, String>, bool),
    InstallUpdate,
    UpdateInstallFinished(Result<(), String>),

    CoreEvent(CoreSignal),
    DismissToast,
}

pub struct MinDownloaderApp {
    core: Option<Arc<CoreRuntime>>,
    layout_preset: LayoutPreset,
    theme_mode: ThemeMode,
    backdrop_status: BackdropStatus,
    glass: GlassSettings,
    dock: FloatingDockState,
    glass_panel_open: bool,
    cursor_norm: [f32; 2],
    win_size: Size,
    started_at: Instant,
    last_dock_tick: Option<Instant>,
    is_vi: bool,
    filter: FilterView,
    search_query: String,

    url_input: String,
    probe_result: Option<ProbeUrlResult>,
    probing: bool,

    tasks: Vec<DownloadTaskSnapshot>,
    recent_logs: HashMap<String, Vec<ConnectionLogEntry>>,
    selected_task_id: Option<String>,
    inspector_open: bool,

    total_speed_bps: u64,
    peak_speed_bps: u64,
    active_task_count: usize,
    speed_samples_bps: Vec<u64>,

    settings: AppSettings,
    rpc_status: RpcBridgeStatus,
    rpc_events: Vec<String>,
    pending_capture: Option<CapturedEventEnvelope>,
    toast: Option<(String, bool)>,

    // Ed25519 Native Auto-Updater state
    signal_tx: mpsc::UnboundedSender<CoreSignal>,
    update_info: Option<UpdateInfo>,
    update_checking: bool,
    update_installing: bool,
    update_progress: Option<UpdateProgressEvent>,
    update_error: Option<String>,
}

impl MinDownloaderApp {
    pub fn boot() -> (Self, Task<Message>) {
        let (tx, rx) = mpsc::unbounded_channel::<CoreSignal>();
        let _ = CORE_RX.set(Mutex::new(Some(rx)));

        let cb_tx = tx.clone();
        let core_res = CoreRuntime::start(
            CoreInitConfig {
                db_path: None,
                app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
                enable_rpc: Some(true),
                enable_clipboard: Some(true),
                enable_telemetry: Some(true),
            },
            Arc::new(move |ev_name, payload| match ev_name {
                events::TELEMETRY => {
                    if let Ok(frame) = serde_json::from_str::<TelemetryFrame>(&payload) {
                        let _ = cb_tx.send(CoreSignal::Telemetry(frame));
                    }
                }
                events::INTERCEPT_DOWNLOAD => {
                    if let Ok(env) = serde_json::from_str::<CapturedEventEnvelope>(&payload) {
                        let _ = cb_tx.send(CoreSignal::Intercepted(env));
                    }
                }
                events::TASK_COMPLETED => {
                    let _ = cb_tx.send(CoreSignal::TaskCompleted(payload));
                }
                events::UPDATE_PROGRESS => {
                    if let Ok(ev) = serde_json::from_str::<UpdateProgressEvent>(&payload) {
                        let _ = cb_tx.send(CoreSignal::UpdateProgress(ev));
                    }
                }
                _ => {}
            }),
        );

        let (core, tasks, settings, rpc_status, boot_toast) = match core_res {
            Ok(rt) => {
                let rt = Arc::new(rt);
                let frame = rt.manager.build_telemetry_frame();
                let settings = rt.manager.get_settings();
                let rpc = rt.rpc.status();
                (Some(rt), frame.tasks, settings, rpc, None)
            }
            Err(err) => (
                None,
                Vec::new(),
                AppSettings::default(),
                RpcBridgeStatus {
                    running: false,
                    bound_port: None,
                    configured_port: 46890,
                    error: Some(err.to_string()),
                },
                Some((format!("CoreRuntime init error: {err}"), true)),
            ),
        };

        let first_selected = tasks.first().map(|t| t.id.clone());
        let layout_preset = LayoutPreset::default_for_app(AppId::MinDownloader);
        let initial_mode = ThemeMode::VisionGlass;
        let initial_glass = GlassSettings::balanced().with_menu_expanded_frost(0.92);
        let initial_dock = layout_preset.initial_dock_state();

        let mut initial_rpc_events = Vec::new();
        if rpc_status.running {
            let port = rpc_status.bound_port.unwrap_or(rpc_status.configured_port);
            initial_rpc_events.push(format!("[RPC] MV3 Bridge listening on 127.0.0.1:{port} ✓"));
        } else if let Some(ref err) = rpc_status.error {
            initial_rpc_events.push(format!("[RPC] Bridge offline: {}", truncate_end(err, 42)));
        }

        let silent_update_task = if let Some(rt) = core.clone() {
            Task::perform(
                async move {
                    rt.updater
                        .check_for_update(&rt.manager, false)
                        .await
                        .map_err(|e| format!("{e:#}"))
                },
                |res| Message::UpdateChecked(res, false),
            )
        } else {
            Task::none()
        };

        (
            Self {
                core,
                layout_preset,
                theme_mode: initial_mode,
                backdrop_status: BackdropStatus::AcrylicActive,
                glass: initial_glass,
                dock: initial_dock,
                glass_panel_open: false,
                cursor_norm: [-1.0, -1.0],
                win_size: Size::new(1320.0, 820.0),
                started_at: Instant::now(),
                last_dock_tick: None,
                is_vi: true,
                filter: FilterView::All,
                search_query: String::new(),
                url_input: String::new(),
                probe_result: None,
                probing: false,
                tasks,
                recent_logs: HashMap::new(),
                selected_task_id: first_selected,
                inspector_open: true,
                total_speed_bps: 0,
                peak_speed_bps: 0,
                active_task_count: 0,
                speed_samples_bps: vec![0; 24],
                settings,
                rpc_status,
                rpc_events: initial_rpc_events,
                pending_capture: None,
                toast: boot_toast,
                signal_tx: tx,
                update_info: None,
                update_checking: false,
                update_installing: false,
                update_progress: None,
                update_error: None,
            },
            Task::batch([
                apply_window_backdrop_with_blur(
                    initial_mode,
                    initial_glass.blur_mode,
                    Message::BackdropApplied,
                ),
                silent_update_task,
            ]),
        )
    }

    pub fn studio_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinDownloader,
            self.theme_mode,
            None,
            self.backdrop_status,
            self.glass,
        )
    }

    pub fn title(&self) -> String {
        format!(
            "MinDownloader v{} · {} · MinStudio",
            env!("CARGO_PKG_VERSION"),
            if self.is_vi {
                self.layout_preset.label_vi()
            } else {
                self.layout_preset.label_en()
            }
        )
    }

    pub fn theme(&self) -> Theme {
        self.studio_theme().iced_theme()
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        self.studio_theme().application_style()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![Subscription::run(core_event_stream)];
        if self.theme_mode == ThemeMode::OpticalLite {
            subs.push(iced::event::listen_with(listen_events_lite));
        } else {
            subs.push(iced::event::listen_with(listen_events_full));
        }
        if self.dock.is_animating() {
            subs.push(window::frames().map(Message::DockAnimTick));
        }
        Subscription::batch(subs)
    }

    fn sync_backdrop(&self) -> Task<Message> {
        apply_window_backdrop_with_blur(
            self.theme_mode,
            self.glass.blur_mode,
            Message::BackdropApplied,
        )
    }

    fn push_rpc_event(&mut self, line: String) {
        self.rpc_events.push(line);
        if self.rpc_events.len() > MAX_RPC_EVENTS {
            let drain = self.rpc_events.len() - MAX_RPC_EVENTS;
            self.rpc_events.drain(0..drain);
        }
    }

    fn total_active_threads(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| {
                matches!(
                    t.status,
                    TaskStatus::Downloading | TaskStatus::Probing | TaskStatus::MergingMedia
                )
            })
            .map(|t| t.active_connections as usize)
            .sum()
    }

    fn selected_task(&self) -> Option<&DownloadTaskSnapshot> {
        self.selected_task_id
            .as_deref()
            .and_then(|id| self.tasks.iter().find(|tk| tk.id == id))
            .or_else(|| self.tasks.first())
    }

    fn count_for_filter(&self, filter: FilterView) -> usize {
        match filter {
            FilterView::All | FilterView::Settings => self.tasks.len(),
            FilterView::Active => self
                .tasks
                .iter()
                .filter(|t| is_active_status(t.status))
                .count(),
            FilterView::Completed => self
                .tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count(),
            FilterView::Category(cat) => self.tasks.iter().filter(|t| t.category == cat).count(),
        }
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::DragWindow => window::oldest().and_then(window::drag),
            Message::MinimizeWindow => window::oldest().and_then(|id| window::minimize(id, true)),
            Message::ToggleMaximize => window::oldest().and_then(window::toggle_maximize),
            Message::CloseWindow => {
                if let Some(core) = self.core.clone() {
                    std::thread::spawn(move || core.shutdown_gracefully());
                }
                iced::exit()
            }
            Message::BackdropApplied(status) => {
                self.backdrop_status = status;
                Task::none()
            }
            Message::CycleThemeMode => {
                self.theme_mode = next_theme_mode(self.theme_mode);
                self.sync_backdrop()
            }
            Message::SetThemeMode(mode) => {
                self.theme_mode = mode;
                self.sync_backdrop()
            }
            Message::ToggleGlassPanel => {
                // Theme & Glass settings live exclusively inside Settings tab
                self.glass_panel_open = false;
                self.filter = FilterView::Settings;
                Task::none()
            }
            Message::ApplyGlassSettings(glass) => {
                self.glass = glass;
                self.sync_backdrop()
            }
            Message::SetBackdropFrost(v) => {
                self.glass.backdrop_frost = v.clamp(0.0, 1.0);
                Task::none()
            }
            Message::SetMenuExpandedFrost(v) => {
                self.glass.menu_expanded_frost = v.clamp(0.65, 0.98);
                Task::none()
            }
            Message::SetBackdropBlurMode(blur) => {
                self.glass.blur_mode = blur;
                self.sync_backdrop()
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                self.last_dock_tick = None;
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.last_dock_tick = None;
                Task::none()
            }
            Message::DockAnimTick(now) => {
                let dt = self
                    .last_dock_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(0.016);
                self.last_dock_tick = Some(now);
                self.dock.tick(dt);
                if !self.dock.is_animating() {
                    self.last_dock_tick = None;
                }
                Task::none()
            }
            Message::CursorMoved(pos) => {
                let w = self.win_size.width.max(1.0);
                let h = self.win_size.height.max(1.0);
                self.cursor_norm = [(pos[0] / w).clamp(0.0, 1.0), (pos[1] / h).clamp(0.0, 1.0)];
                Task::none()
            }
            Message::WindowResized(w, h) => {
                self.win_size = Size::new(w.max(1.0), h.max(1.0));
                Task::none()
            }
            Message::ToggleLanguage => {
                self.is_vi = !self.is_vi;
                Task::none()
            }
            Message::SelectFilter(f) => {
                self.filter = f;
                self.glass_panel_open = false;
                Task::none()
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                Task::none()
            }

            Message::UrlInputChanged(v) => {
                self.url_input = v;
                Task::none()
            }
            Message::PasteUrlFromClipboard => {
                let pasted = arboard::Clipboard::new()
                    .ok()
                    .and_then(|mut cb| cb.get_text().ok())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if pasted.starts_with("http://") || pasted.starts_with("https://") {
                    self.url_input = pasted;
                    self.toast = Some((
                        if self.is_vi {
                            "Đã dán URL từ clipboard — đang kiểm tra...".into()
                        } else {
                            "Pasted URL from clipboard — probing...".into()
                        },
                        false,
                    ));
                    return self.update(Message::ProbeUrl);
                }
                self.toast = Some((
                    if self.is_vi {
                        "Clipboard không chứa URL http/https hợp lệ.".into()
                    } else {
                        "Clipboard does not contain a valid http/https URL.".into()
                    },
                    true,
                ));
                Task::none()
            }
            Message::ProbeUrl => {
                let url = self.url_input.trim().to_string();
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                if url.is_empty() {
                    return Task::none();
                }
                self.probing = true;
                Task::perform(
                    async move {
                        core.manager
                            .probe_url(ProbeUrlRequest {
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
            Message::ProbeCompleted(Ok(res)) => {
                self.probing = false;
                self.probe_result = Some(res);
                Task::none()
            }
            Message::ProbeCompleted(Err(err)) => {
                self.probing = false;
                self.toast = Some((err, true));
                Task::none()
            }
            Message::DismissProbe => {
                self.probe_result = None;
                Task::none()
            }

            Message::AddDownload => {
                let url = self.url_input.trim().to_string();
                if url.is_empty() {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let max_conn = self.settings.default_max_connections;
                let suggested = self
                    .probe_result
                    .as_ref()
                    .map(|p| p.suggested_file_name.clone());
                Task::perform(
                    async move {
                        core.manager
                            .add_download(AddDownloadRequest {
                                url,
                                file_name: suggested,
                                max_connections: Some(max_conn),
                                start_immediately: Some(true),
                                ..Default::default()
                            })
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::DownloadAdded,
                )
            }
            Message::DownloadAdded(Ok(task)) => {
                self.url_input.clear();
                self.probe_result = None;
                self.selected_task_id = Some(task.id.clone());
                self.toast = Some((
                    if self.is_vi {
                        format!(
                            "Đang tải {} ({} luồng).",
                            task.file_name, task.max_connections
                        )
                    } else {
                        format!(
                            "Started {} ({} threads).",
                            task.file_name, task.max_connections
                        )
                    },
                    false,
                ));
                if let Some(core) = &self.core {
                    self.tasks = core.manager.list_downloads();
                }
                Task::none()
            }
            Message::DownloadAdded(Err(err)) => {
                self.toast = Some((err, true));
                Task::none()
            }

            Message::SelectTask(id) => {
                self.selected_task_id = Some(id);
                self.inspector_open = true;
                Task::none()
            }
            Message::ToggleInspector => {
                self.inspector_open = !self.inspector_open;
                Task::none()
            }
            Message::PauseTask(id) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.manager
                            .pause_download(&id)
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
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.manager
                            .resume_download(&id)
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
            Message::DeleteTask(id, delete_file) => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.manager
                            .delete_download(&id, delete_file)
                            .await
                            .map(|()| {
                                if is_vi {
                                    "Đã xóa tác vụ khỏi hàng đợi".to_string()
                                } else {
                                    "Removed task from queue".to_string()
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::RefreshTaskUrl(id) => {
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
                    self.toast = Some((
                        if self.is_vi {
                            "Dán URL mới vào thanh trên hoặc clipboard trước khi làm mới link."
                                .into()
                        } else {
                            "Paste a fresh URL into the bar or clipboard before refreshing URL."
                                .into()
                        },
                        true,
                    ));
                    return Task::none();
                }
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.manager
                            .refresh_download_url(&id, candidate, None, None)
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
            Message::OpenTaskFolder(id) => {
                if let Some(tk) = self.tasks.iter().find(|t| t.id == id) {
                    let save_dir = PathBuf::from(&tk.save_dir);
                    let full_file = save_dir.join(&tk.file_name);
                    let res = if full_file.exists() {
                        min_core::win_native::reveal_in_explorer(&full_file, save_dir.as_path())
                    } else {
                        min_core::win_native::shell_open_path(save_dir.as_path())
                    };
                    if let Err(err) = res {
                        self.toast = Some((err.to_string(), true));
                    }
                }
                Task::none()
            }
            Message::CopyTaskUrl(id) => {
                if let Some(tk) = self.tasks.iter().find(|t| t.id == id) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(tk.url.clone());
                        self.toast = Some((
                            if self.is_vi {
                                "Đã sao chép URL nguồn.".into()
                            } else {
                                "Copied source URL.".into()
                            },
                            false,
                        ));
                    }
                }
                Task::none()
            }
            Message::PauseAll => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let is_vi = self.is_vi;
                Task::perform(
                    async move {
                        core.manager
                            .pause_all()
                            .await
                            .map(|()| {
                                if is_vi {
                                    "Đã tạm dừng tất cả tác vụ đang tải".to_string()
                                } else {
                                    "Paused all active downloads".to_string()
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
                        core.manager
                            .resume_all()
                            .await
                            .map(|()| {
                                if is_vi {
                                    "Đã tiếp tục hàng đợi tải xuống".to_string()
                                } else {
                                    "Resumed queued downloads".to_string()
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
                        core.manager
                            .retry_failed_downloads()
                            .await
                            .map(|n| {
                                if is_vi {
                                    format!("Đã thử lại {n} tác vụ lỗi")
                                } else {
                                    format!("Retried {n} failed download(s)")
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
                        core.manager
                            .clear_completed_tasks()
                            .await
                            .map(|n| {
                                if is_vi {
                                    format!("Đã dọn {n} tác vụ hoàn tất")
                                } else {
                                    format!("Cleared {n} completed task(s)")
                                }
                            })
                            .map_err(|e| e.to_string())
                    },
                    Message::ActionDone,
                )
            }
            Message::CycleSpeedLimit => {
                let next_limit = match (
                    self.settings.speed_limiter_enabled,
                    self.settings.global_speed_limit_bps,
                ) {
                    (false, _) | (true, None) => Some(50 * 1024 * 1024),
                    (true, Some(v)) if v >= 40 * 1024 * 1024 => Some(20 * 1024 * 1024),
                    (true, Some(v)) if v >= 15 * 1024 * 1024 => Some(5 * 1024 * 1024),
                    _ => None,
                };
                self.settings.speed_limiter_enabled = next_limit.is_some();
                self.settings.global_speed_limit_bps = next_limit;
                if let Some(core) = &self.core {
                    core.manager.apply_runtime_global_speed_limit(next_limit);
                }
                let label = next_limit
                    .map(format_speed_compact)
                    .unwrap_or_else(|| "∞".to_string());
                self.toast = Some((
                    if self.is_vi {
                        format!("Giới hạn băng thông toàn cục: {label}")
                    } else {
                        format!("Global speed limit: {label}")
                    },
                    false,
                ));
                Task::none()
            }
            Message::ActionDone(Ok(msg)) => {
                if let Some(core) = &self.core {
                    self.tasks = core.manager.list_downloads();
                }
                self.toast = Some((msg, false));
                Task::none()
            }
            Message::ActionDone(Err(err)) => {
                self.toast = Some((err, true));
                Task::none()
            }

            Message::AcceptCapture(env) => {
                self.pending_capture = None;
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let max_conn = self.settings.default_max_connections;
                Task::perform(
                    async move {
                        core.manager
                            .add_download(AddDownloadRequest {
                                url: env.payload.url,
                                file_name: env.payload.file_name,
                                max_connections: Some(max_conn),
                                start_immediately: Some(true),
                                referer: env.payload.referer,
                                user_agent: env.payload.user_agent,
                                cookies: env.payload.cookies,
                                is_media_stream: env.payload.is_media_stream,
                                ..Default::default()
                            })
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::DownloadAdded,
                )
            }
            Message::DismissCapture => {
                self.pending_capture = None;
                Task::none()
            }

            Message::PickSaveDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::SaveDirPicked,
            ),
            Message::SaveDirPicked(Some(dir)) => {
                self.settings.default_save_dir = dir;
                Task::none()
            }
            Message::SaveDirPicked(None) => Task::none(),
            Message::ToggleClipboardMonitor => {
                self.settings.clipboard_monitor_enabled = !self.settings.clipboard_monitor_enabled;
                Task::none()
            }
            Message::ToggleSkipCaptureDialog => {
                self.settings.skip_capture_dialog = !self.settings.skip_capture_dialog;
                Task::none()
            }
            Message::CycleDefaultConnections => {
                self.settings.default_max_connections = match self.settings.default_max_connections
                {
                    4 => 8,
                    8 => 16,
                    16 => 32,
                    _ => 4,
                };
                Task::none()
            }
            Message::CopyRpcToken => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(self.settings.rpc_token.clone());
                    self.push_rpc_event("[RPC] X-Min-Token copied for MV3 Extension".into());
                    self.toast = Some((
                        if self.is_vi {
                            "Đã sao chép RPC Token cho Browser Extension MV3.".into()
                        } else {
                            "Copied RPC Token for MV3 Browser Extension.".into()
                        },
                        false,
                    ));
                }
                Task::none()
            }
            Message::SaveSettings => {
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                let updated = self.settings.clone();
                Task::perform(
                    async move {
                        core.manager
                            .update_settings(updated)
                            .map_err(|e| e.to_string())
                    },
                    Message::SettingsSaved,
                )
            }
            Message::SettingsSaved(Ok(saved)) => {
                self.settings = saved;
                self.toast = Some((
                    if self.is_vi {
                        "Đã lưu cấu hình MinDownloader.".into()
                    } else {
                        "Saved MinDownloader settings.".into()
                    },
                    false,
                ));
                Task::none()
            }
            Message::SettingsSaved(Err(err)) => {
                self.toast = Some((err, true));
                Task::none()
            }

            Message::CheckForUpdate { manual } => {
                if self.update_checking || self.update_installing {
                    return Task::none();
                }
                let Some(core) = self.core.clone() else {
                    return Task::none();
                };
                self.update_checking = true;
                self.update_error = None;
                Task::perform(
                    async move {
                        core.updater
                            .check_for_update(&core.manager, manual)
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    move |res| Message::UpdateChecked(res, manual),
                )
            }
            Message::UpdateChecked(Ok(info), manual) => {
                self.update_checking = false;
                self.update_error = None;
                let has_new = info.available;
                let ver_label = info
                    .latest_version
                    .clone()
                    .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
                self.update_info = Some(info);
                if has_new {
                    self.toast = Some((
                        if self.is_vi {
                            format!("Có bản cập nhật mới MinDownloader v{ver_label} (đã ký Ed25519).")
                        } else {
                            format!("MinDownloader v{ver_label} update available (Ed25519 signed).")
                        },
                        false,
                    ));
                } else if manual {
                    self.toast = Some((
                        if self.is_vi {
                            format!("Bạn đang dùng phiên bản mới nhất (v{}).", env!("CARGO_PKG_VERSION"))
                        } else {
                            format!("You are on the latest version (v{}).", env!("CARGO_PKG_VERSION"))
                        },
                        false,
                    ));
                }
                Task::none()
            }
            Message::UpdateChecked(Err(err), manual) => {
                self.update_checking = false;
                if manual {
                    self.update_error = Some(err.clone());
                    self.toast = Some((err, true));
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
                        core.updater
                            .install_available_update(
                                Arc::clone(&core.manager),
                                Arc::clone(&core.media),
                                move |ev| {
                                    let _ = tx.send(CoreSignal::UpdateProgress(ev));
                                },
                            )
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    Message::UpdateInstallFinished,
                )
            }
            Message::UpdateInstallFinished(Ok(())) => {
                self.update_installing = false;
                if let Some(core) = self.core.clone() {
                    std::thread::spawn(move || core.shutdown_gracefully());
                }
                iced::exit()
            }
            Message::UpdateInstallFinished(Err(err)) => {
                self.update_installing = false;
                self.update_error = Some(err.clone());
                self.toast = Some((err, true));
                Task::none()
            }

            Message::CoreEvent(sig) => match sig {
                CoreSignal::Telemetry(frame) => {
                    self.total_speed_bps = frame.total_download_speed_bps;
                    if frame.total_download_speed_bps > self.peak_speed_bps {
                        self.peak_speed_bps = frame.total_download_speed_bps;
                    }
                    self.active_task_count = frame.active_task_count;
                    self.tasks = frame.tasks;
                    self.recent_logs = frame.recent_logs;
                    if let Some(core) = &self.core {
                        self.rpc_status = core.rpc.status();
                    }
                    self.speed_samples_bps.push(frame.total_download_speed_bps);
                    if self.speed_samples_bps.len() > SPEED_SAMPLE_WINDOW {
                        self.speed_samples_bps.remove(0);
                    }
                    if self.selected_task_id.is_none() {
                        self.selected_task_id = self.tasks.first().map(|t| t.id.clone());
                    }
                    Task::none()
                }
                CoreSignal::Intercepted(env) => {
                    let target_name = env
                        .payload
                        .file_name
                        .clone()
                        .unwrap_or_else(|| truncate_middle(&env.payload.url, 32));
                    self.push_rpc_event(format!("[RPC] Intercepted {target_name}"));
                    if env.quick_start_task_id.is_none() {
                        self.pending_capture = Some(env);
                    }
                    Task::none()
                }
                CoreSignal::TaskCompleted(raw) => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if let Some(name) = v.get("fileName").and_then(|s| s.as_str()) {
                            self.push_rpc_event(format!("[IO] Completed {name} ✓"));
                            self.toast = Some((
                                if self.is_vi {
                                    format!("Tải hoàn tất: {name}")
                                } else {
                                    format!("Completed: {name}")
                                },
                                false,
                            ));
                        }
                    }
                    Task::none()
                }
                CoreSignal::UpdateProgress(ev) => {
                    self.update_progress = Some(ev);
                    Task::none()
                }
            },
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let t = self.studio_theme();

        let header = self.view_workstation_header(t);
        let left_dock = self.view_workstation_dock(t);

        let main_body: Element<'_, Message> = if self.filter == FilterView::Settings {
            self.view_settings(t)
        } else {
            self.view_downloads_workspace(t)
        };

        let bottom_dock = self.view_bottom_dock(t);

        let shell = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.started_at.elapsed().as_secs_f32(),
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content: main_body,
            bottom_dock: Some(bottom_dock),
            modal_overlay: None,
        });

        let mut layers: Vec<Element<'_, Message>> = vec![shell];

        if let Some((msg, is_err)) = &self.toast {
            let (bg, bc, fg) = if *is_err {
                (t.danger_bg, t.danger, t.danger_text)
            } else {
                (t.ok_bg, t.ok, t.ok_text)
            };
            layers.push(
                container(
                    container(
                        row![
                            text(msg).font(UI_MEDIUM).size(11.5).color(fg),
                            button(text("✕").size(10.5).color(fg))
                                .padding(Padding::from([2, 6]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::DismissToast),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([7, 13]))
                    .style(badge_pill_style(bg, bc, fg)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(Padding::from([64, 24]))
                .into(),
            );
        }

        if let Some(cap) = &self.pending_capture {
            let cap_clone = cap.clone();
            layers.push(
                container(
                    container(
                        column![
                            text(if self.is_vi {
                                "Phát hiện liên kết tải xuống mới"
                            } else {
                                "Captured Download Link"
                            })
                            .font(DISPLAY_SEMIBOLD)
                            .size(16.5)
                            .color(t.text_primary),
                            text(&cap.payload.url)
                                .font(MONO_MEDIUM)
                                .size(11.0)
                                .color(t.accent_text),
                            row![
                                button(
                                    text(if self.is_vi {
                                        "Tải ngay (32 luồng)"
                                    } else {
                                        "Download Now (32x)"
                                    })
                                    .font(UI_SEMIBOLD)
                                    .size(12.0),
                                )
                                .padding(Padding::from([8, 16]))
                                .style(primary_btn_style(t))
                                .on_press(Message::AcceptCapture(cap_clone)),
                                button(
                                    text(if self.is_vi { "Bỏ qua" } else { "Dismiss" })
                                        .font(UI_MEDIUM)
                                        .size(12.0),
                                )
                                .padding(Padding::from([8, 14]))
                                .style(ghost_btn_style(t, false, 999.0))
                                .on_press(Message::DismissCapture),
                            ]
                            .spacing(10),
                        ]
                        .spacing(12),
                    )
                    .width(Length::Fixed(480.0))
                    .padding(22)
                    .style(glass_elevated_style(t)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into(),
            );
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Option 3 Pro Workstation Borderless Spatial Header Capsules:
    /// Brand + v1.1.3 | Quick URL Command + Paste + Probe + Add CTA | MV3 RPC + Speed Limit + Batch + VI/EN + Window Controls.
    fn view_workstation_header(&self, t: StudioTheme) -> Element<'_, Message> {
        let height = DOCK_METRICS.header_height.max(t.palette.titlebar_height);

        // Cluster 1 (Left): Brand + Version Pill (draggable)
        let brand_pill = mouse_area(
            container(
                row![
                    minstudio_logo(19.0),
                    text("MinDownloader")
                        .font(DISPLAY_SEMIBOLD)
                        .size(13.0)
                        .color(t.text_primary),
                    container(
                        text(concat!("v", env!("CARGO_PKG_VERSION")))
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.accent_text)
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text
                    )),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(header_pill_style(t)),
        )
        .on_press(Message::DragWindow);

        // Cluster 2 (Center): Command URL + Paste + Probe + Add URL Capsule
        let url_placeholder = if self.is_vi {
            "Dán URL tệp / HLS / DASH để tăng tốc 32 luồng..."
        } else {
            "https://... Paste direct URL / HLS / DASH for 32-thread split..."
        };

        let center_capsule = container(
            row![
                text_input(url_placeholder, &self.url_input)
                    .on_input(Message::UrlInputChanged)
                    .on_submit(Message::AddDownload)
                    .font(MONO_REGULAR)
                    .size(11.5)
                    .padding(Padding::from([5, 10]))
                    .width(Length::Fixed(278.0))
                    .style(workstation_capsule_input_style(t)),
                button(
                    text(if self.is_vi { "Dán" } else { "Paste" })
                        .font(UI_MEDIUM)
                        .size(10.5)
                )
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::PasteUrlFromClipboard),
                button(
                    text(if self.probing {
                        "..."
                    } else if self.is_vi {
                        "Dò URL"
                    } else {
                        "Probe"
                    })
                    .font(UI_MEDIUM)
                    .size(10.5)
                )
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, self.probing, 999.0))
                .on_press(Message::ProbeUrl),
                button(
                    text(if self.is_vi { "+ Thêm URL" } else { "+ Add URL" })
                        .font(UI_SEMIBOLD)
                        .size(10.5)
                )
                .padding(Padding::from([4, 12]))
                .style(primary_btn_style(t))
                .on_press(Message::AddDownload),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([3, 6]))
        .style(header_pill_style(t));

        // Cluster 3 (Right): MV3 RPC Badge + Speed Limit + Batch Pause/Resume + VI/EN + Window Controls
        let rpc_port = self
            .rpc_status
            .bound_port
            .unwrap_or(self.rpc_status.configured_port);
        let rpc_label = if self.rpc_status.running {
            format!("MV3 :{rpc_port}")
        } else {
            "MV3 OFF".to_string()
        };
        let rpc_pill = button(
            text(rpc_label).font(MONO_BOLD).size(9.8).color(
                if self.rpc_status.running {
                    t.ok_text
                } else {
                    t.danger_text
                },
            ),
        )
        .padding(Padding::from([4, 9]))
        .style(workstation_status_pill_btn(
            if self.rpc_status.running { t.ok_bg } else { t.danger_bg },
            if self.rpc_status.running { t.ok } else { t.danger },
            if self.rpc_status.running {
                t.ok_text
            } else {
                t.danger_text
            },
        ))
        .on_press(Message::CopyRpcToken);

        let limit_text = if self.settings.speed_limiter_enabled {
            if let Some(lim) = self.settings.global_speed_limit_bps {
                format_speed_compact(lim)
            } else {
                "∞".to_string()
            }
        } else {
            "∞".to_string()
        };
        let limit_btn = button(
            text(format!(
                "{}: {limit_text}",
                if self.is_vi { "Giới hạn" } else { "Limit" }
            ))
            .font(MONO_MEDIUM)
            .size(9.8),
        )
        .padding(Padding::from([4, 8]))
        .style(ghost_btn_style(
            t,
            self.settings.speed_limiter_enabled && self.settings.global_speed_limit_bps.is_some(),
            999.0,
        ))
        .on_press(Message::CycleSpeedLimit);

        let mut right_items = row![rpc_pill, limit_btn]
            .spacing(4)
            .align_y(Alignment::Center);

        if let Some(ref info) = self.update_info {
            if info.available {
                let latest = info
                    .latest_version
                    .as_deref()
                    .unwrap_or("new");
                right_items = right_items.push(
                    button(
                        text(format!("↑ v{latest}"))
                            .font(MONO_BOLD)
                            .size(9.8)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([4, 8]))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(t.ok_bg)),
                        text_color: t.ok_text,
                        border: Border {
                            color: t.ok,
                            width: 1.0,
                            radius: 999.0.into(),
                        },
                        shadow: Shadow::default(),
                        snap: true,
                    })
                    .on_press(Message::SelectFilter(FilterView::Settings)),
                );
            }
        }

        let right_pill = container(
            right_items
                .push(
                    button(text("⏸").size(10.5))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::PauseAll),
                )
                .push(
                    button(text("▶").size(10.0))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::ResumeAll),
                )
                .push(
                    button(
                        text(if self.is_vi { "VI" } else { "EN" })
                            .font(MONO_BOLD)
                            .size(10.0),
                    )
                    .padding(Padding::from([4, 8]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::ToggleLanguage),
                )
                .push(v_divider(t, 14.0))
                .push(
                    button(text("–").font(UI_MEDIUM).size(12.0))
                        .padding(Padding::from([2, 8]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::MinimizeWindow),
                )
                .push(
                    button(text("□").font(UI_MEDIUM).size(10.0))
                        .padding(Padding::from([3, 8]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::ToggleMaximize),
                )
                .push(
                    button(text("✕").font(UI_MEDIUM).size(10.5))
                        .padding(Padding::from([3, 8]))
                        .style(close_btn_style(t))
                        .on_press(Message::CloseWindow),
                ),
        )
        .padding(Padding::from([3, 6]))
        .style(header_pill_style(t));

        let drag_left = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::DragWindow);
        let drag_right = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::DragWindow);

        container(
            row![brand_pill, drag_left, center_capsule, drag_right, right_pill]
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(Padding {
            top: 9.0,
            right: 14.0,
            bottom: 3.0,
            left: 14.0,
        })
        .style(topbar_style(t))
        .into()
    }

    /// Option 3 Pro Workstation Left Pinned High-Frost Dock (~92% dark frost legibility,
    /// tabular item counts, live telemetry sublabels, still unpinnable by user).
    fn view_workstation_dock(&self, t: StudioTheme) -> Element<'_, Message> {
        let show_labels = self.dock.width >= 118.0;

        let all_count = self.count_for_filter(FilterView::All);
        let active_count = self.count_for_filter(FilterView::Active);
        let done_count = self.count_for_filter(FilterView::Completed);
        let video_count = self.count_for_filter(FilterView::Category(DownloadCategory::Video));
        let archive_count =
            self.count_for_filter(FilterView::Category(DownloadCategory::Compressed));
        let program_count =
            self.count_for_filter(FilterView::Category(DownloadCategory::Programs));
        let music_count = self.count_for_filter(FilterView::Category(DownloadCategory::Music));
        let doc_count = self.count_for_filter(FilterView::Category(DownloadCategory::Documents));

        let all_sub = if self.is_vi {
            format!("{all_count} tác vụ hàng đợi")
        } else {
            format!("{all_count} tasks queued")
        };
        let active_sub = if self.total_speed_bps > 0 {
            format!("{} live", format_speed_compact(self.total_speed_bps))
        } else if self.is_vi {
            "Sẵn sàng 32 luồng".to_string()
        } else {
            "32-thread standby".to_string()
        };
        let done_sub = if self.is_vi {
            "BLAKE3 · Đã xong".to_string()
        } else {
            "BLAKE3 verified".to_string()
        };
        let rpc_port = self
            .rpc_status
            .bound_port
            .unwrap_or(self.rpc_status.configured_port);
        let rpc_sub = if self.rpc_status.running {
            format!("MV3 :{rpc_port} ON")
        } else {
            format!("MV3 :{rpc_port} OFF")
        };

        struct WsDockEntry {
            label: &'static str,
            sublabel: String,
            monogram: &'static str,
            count: Option<usize>,
            accent: Color,
            filter: FilterView,
        }

        let entries = vec![
            WsDockEntry {
                label: if self.is_vi { "Tất cả" } else { "All Downloads" },
                sublabel: all_sub,
                monogram: "AL",
                count: Some(all_count),
                accent: t.accent_from,
                filter: FilterView::All,
            },
            WsDockEntry {
                label: if self.is_vi { "Đang chạy" } else { "Active" },
                sublabel: active_sub,
                monogram: "DL",
                count: Some(active_count),
                accent: t.ok,
                filter: FilterView::Active,
            },
            WsDockEntry {
                label: if self.is_vi { "Hoàn tất" } else { "Completed" },
                sublabel: done_sub,
                monogram: "OK",
                count: Some(done_count),
                accent: t.accent_lobe3,
                filter: FilterView::Completed,
            },
            WsDockEntry {
                label: "Video / HLS",
                sublabel: "MP4 · M3U8 mux".to_string(),
                monogram: "VD",
                count: Some(video_count),
                accent: t.accent_to,
                filter: FilterView::Category(DownloadCategory::Video),
            },
            WsDockEntry {
                label: if self.is_vi { "Tệp nén" } else { "Archives" },
                sublabel: "ZIP · 7Z · ISO".to_string(),
                monogram: "AR",
                count: Some(archive_count),
                accent: t.warn,
                filter: FilterView::Category(DownloadCategory::Compressed),
            },
            WsDockEntry {
                label: if self.is_vi { "Phần mềm" } else { "Programs" },
                sublabel: "EXE · MSI · ISO".to_string(),
                monogram: "PG",
                count: Some(program_count),
                accent: t.accent_from,
                filter: FilterView::Category(DownloadCategory::Programs),
            },
            WsDockEntry {
                label: if self.is_vi { "Âm nhạc" } else { "Music" },
                sublabel: "FLAC · MP3".to_string(),
                monogram: "MU",
                count: Some(music_count),
                accent: t.accent_to,
                filter: FilterView::Category(DownloadCategory::Music),
            },
            WsDockEntry {
                label: if self.is_vi { "Tài liệu" } else { "Documents" },
                sublabel: "PDF · DOC · EPUB".to_string(),
                monogram: "DC",
                count: Some(doc_count),
                accent: t.accent_text,
                filter: FilterView::Category(DownloadCategory::Documents),
            },
            WsDockEntry {
                label: if self.is_vi { "Cài đặt & RPC" } else { "Settings & RPC" },
                sublabel: rpc_sub,
                monogram: "ST",
                count: None,
                accent: if self.rpc_status.running {
                    t.ok
                } else {
                    t.danger
                },
                filter: FilterView::Settings,
            },
        ];

        let mut list = column![].spacing(4).width(Length::Fill);

        if show_labels {
            list = list.push(
                container(
                    text(if self.is_vi { "KHÔNG GIAN" } else { "WORKSPACE" })
                        .font(MONO_MEDIUM)
                        .size(9.5)
                        .color(t.text_muted),
                )
                .padding(Padding {
                    top: 2.0,
                    right: 6.0,
                    bottom: 4.0,
                    left: 6.0,
                }),
            );
        }

        for entry in entries {
            let active = self.filter == entry.filter;
            let orb = container(
                text(entry.monogram)
                    .font(MONO_BOLD)
                    .size(9.5)
                    .color(if active {
                        t.text_on_accent
                    } else {
                        t.text_primary
                    }),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(badge_pill_style(
                if active {
                    entry.accent
                } else {
                    Color {
                        a: if t.is_dark { 0.22 } else { 0.16 },
                        ..entry.accent
                    }
                },
                if active {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.55)
                } else {
                    Color {
                        a: 0.42,
                        ..entry.accent
                    }
                },
                if active {
                    t.text_on_accent
                } else {
                    t.text_primary
                },
            ));

            let row_body: Element<'_, Message> = if show_labels {
                let mut r = row![
                    orb,
                    column![
                        text(entry.label)
                            .font(UI_SEMIBOLD)
                            .size(11.8)
                            .color(if active { t.accent_text } else { t.text_primary }),
                        text(entry.sublabel)
                            .font(MONO_REGULAR)
                            .size(9.2)
                            .color(t.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                if let Some(cnt) = entry.count {
                    r = r.push(
                        container(
                            text(cnt.to_string())
                                .font(MONO_BOLD)
                                .size(9.5)
                                .color(if active { t.accent_text } else { t.text_secondary }),
                        )
                        .padding(Padding::from([2, 6]))
                        .style(badge_pill_style(
                            if active {
                                t.accent_soft
                            } else {
                                t.surface_inset
                            },
                            if active {
                                t.accent_border
                            } else {
                                t.border_hairline
                            },
                            if active { t.accent_text } else { t.text_secondary },
                        )),
                    );
                }

                r.into()
            } else {
                container(orb)
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .into()
            };

            let btn = button(row_body)
                .width(Length::Fill)
                .padding(if show_labels {
                    Padding::from([5, 7])
                } else {
                    Padding::from([5, 4])
                })
                .style(dock_item_style(t, active))
                .on_press(Message::SelectFilter(entry.filter));

            list = list.push(btn);
        }

        let frost_pct = (self.glass.menu_expanded_frost * 100.0).round() as u32;
        let pin_label = if show_labels {
            if self.dock.pinned {
                if self.is_vi {
                    format!("● Ghim · {frost_pct}% Kính mờ")
                } else {
                    format!("● Pinned · {frost_pct}% Frost")
                }
            } else if self.is_vi {
                "○ Tự ẩn · Nhấn để ghim".to_string()
            } else {
                "○ Auto-hide · Pin".to_string()
            }
        } else if self.dock.pinned {
            "●".to_string()
        } else {
            "○".to_string()
        };

        let pin_btn = button(
            container(
                text(pin_label)
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(if self.dock.pinned {
                        t.ok_text
                    } else {
                        t.text_secondary
                    }),
            )
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([6, 6]))
        .style(ghost_btn_style(t, self.dock.pinned, 999.0))
        .on_press(Message::ToggleDockPin);

        let dock_inner = column![
            scrollable(list)
                .height(Length::Fill)
                .style(glass_scrollable_style(t)),
            Space::new().height(6),
            h_divider(t),
            Space::new().height(6),
            pin_btn,
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let dock_pinned = self.dock.pinned;
        let expand_ratio = self.dock.expand_progress();
        let pill = container(dock_inner)
            .width(Length::Fixed(self.dock.width))
            .height(Length::Fill)
            .padding(Padding::from([10, 8]))
            .style(move |theme| {
                if dock_pinned {
                    workstation_dense_dock_style(t)(theme)
                } else {
                    floating_dock_style_expanded(t, expand_ratio)(theme)
                }
            });

        mouse_area(pill)
            .on_enter(Message::DockHover(true))
            .on_exit(Message::DockHover(false))
            .into()
    }

    /// Option 3 Pro Workstation Main Workspace:
    /// Uses `workstation_split_frame` to unite Center Dense Transfer Queue + 32-Segment Byte Map
    /// with the Right Live Telemetry & 32-Thread Inspector Sidebar (`workstation_inspector_style`).
    fn view_downloads_workspace(&self, t: StudioTheme) -> Element<'_, Message> {
        let center_pane = self.view_center_transfer_stage(t);

        if self.inspector_open {
            let inspector_pane = self.view_telemetry_inspector(t);
            workstation_split_frame(t, center_pane, inspector_pane, 326.0)
        } else {
            center_pane
        }
    }

    /// Center Dense Transfer Table + Optional Probe Banner + 32-Segment Byte Map Footer.
    fn view_center_transfer_stage(&self, t: StudioTheme) -> Element<'_, Message> {
        let mut stage_col = column![].spacing(10).height(Length::Fill).width(Length::Fill);

        // Optional Probe Preview Banner
        if let Some(p) = &self.probe_result {
            let size_str = p
                .total_bytes
                .map(format_bytes)
                .unwrap_or_else(|| if self.is_vi { "Chưa rõ dung lượng" } else { "Unknown size" }.into());
            let range_tag = if p.resumable {
                "Range 32x"
            } else if self.is_vi {
                "1 Luồng"
            } else {
                "Single Stream"
            };
            stage_col = stage_col.push(
                container(
                    row![
                        container(text("PROBE").font(MONO_BOLD).size(9.5).color(t.accent_text))
                            .padding(Padding::from([2, 7]))
                            .style(badge_pill_style(
                                t.accent_soft,
                                t.accent_border,
                                t.accent_text
                            )),
                        text(format!(
                            "{}  ·  {}  ·  {}",
                            truncate_middle(&p.suggested_file_name, 42),
                            size_str,
                            range_tag
                        ))
                        .font(MONO_MEDIUM)
                        .size(11.0)
                        .color(t.text_primary)
                        .width(Length::Fill),
                        button(
                            text(if self.is_vi {
                                "+ Tải 32 luồng"
                            } else {
                                "+ Start 32x"
                            })
                            .font(UI_SEMIBOLD)
                            .size(10.5)
                        )
                        .padding(Padding::from([4, 11]))
                        .style(primary_btn_style(t))
                        .on_press(Message::AddDownload),
                        button(text("✕").size(10.5))
                            .padding(Padding::from([3, 7]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::DismissProbe),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(glass_elevated_style(t)),
            );
        }

        // Filtered Transfer Queue
        let q = self.search_query.trim().to_ascii_lowercase();
        let visible: Vec<&DownloadTaskSnapshot> = self
            .tasks
            .iter()
            .filter(|task| {
                let matches_filter = match self.filter {
                    FilterView::All | FilterView::Settings => true,
                    FilterView::Active => is_active_status(task.status),
                    FilterView::Completed => task.status == TaskStatus::Completed,
                    FilterView::Category(cat) => task.category == cat,
                };
                let matches_q = q.is_empty()
                    || task.file_name.to_ascii_lowercase().contains(&q)
                    || task.url.to_ascii_lowercase().contains(&q);
                matches_filter && matches_q
            })
            .collect();

        // Transfer Table Toolbar
        let table_toolbar = row![
            text(if self.is_vi {
                "BẢNG TÁC VỤ TẢI (120 FPS TELEMETRY)"
            } else {
                "ACTIVE TRANSFER TABLE (120 FPS TELEMETRY)"
            })
            .font(MONO_MEDIUM)
            .size(10.5)
            .color(t.text_secondary),
            Space::new().width(Length::Fill),
            text_input(
                if self.is_vi { "Lọc tệp..." } else { "Filter queue..." },
                &self.search_query,
            )
            .on_input(Message::SearchChanged)
            .font(UI_REGULAR)
            .size(11.0)
            .padding(Padding::from([4, 9]))
            .width(Length::Fixed(156.0))
            .style(glass_input_style(t)),
            button(
                text(if self.is_vi { "Thử lại" } else { "Retry" })
                    .font(UI_MEDIUM)
                    .size(10.5)
            )
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::RetryFailed),
            button(
                text(if self.is_vi { "Dọn xong" } else { "Clear Done" })
                    .font(UI_MEDIUM)
                    .size(10.5)
            )
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::ClearCompleted),
            button(
                text(if self.inspector_open {
                    if self.is_vi { "Inspector ✓" } else { "Inspector ✓" }
                } else {
                    "Inspector"
                })
                .font(MONO_MEDIUM)
                .size(10.0)
            )
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, self.inspector_open, 8.0))
            .on_press(Message::ToggleInspector),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Dense Table Column Header Row
        let col_headers = container(
            row![
                text(if self.is_vi { "TÊN TỆP" } else { "FILE NAME" })
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fill),
                text(if self.is_vi { "TRẠNG THÁI" } else { "STATUS" })
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(64.0)),
                text(if self.is_vi { "TIẾN ĐỘ" } else { "PROGRESS" })
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(118.0)),
                text(if self.is_vi { "TỐC ĐỘ" } else { "SPEED" })
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(82.0)),
                text(if self.is_vi { "LUỒNG" } else { "CONNS" })
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(48.0)),
                text("ETA")
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(54.0)),
                Space::new().width(Length::Fixed(54.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 10]));

        // Dense Transfer Rows
        let mut rows_col = column![].spacing(4).width(Length::Fill);

        if visible.is_empty() {
            rows_col = rows_col.push(
                container(
                    column![
                        text(if self.is_vi {
                            "Hàng đợi tải xuống đang trống"
                        } else {
                            "Transfer queue is clear"
                        })
                        .font(DISPLAY_SEMIBOLD)
                        .size(15.0)
                        .color(t.text_primary),
                        text(if self.is_vi {
                            "Dán URL vào thanh lệnh phía trên hoặc để MV3 Browser Extension tự động bắt tệp & luồng HLS/DASH."
                        } else {
                            "Paste any URL in the command capsule above or let the MV3 Browser Extension intercept downloads & HLS/DASH streams."
                        })
                        .font(UI_REGULAR)
                        .size(12.0)
                        .color(t.text_muted),
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(36)
                .center_x(Length::Fill),
            );
        } else {
            for (idx, task) in visible.iter().enumerate() {
                let selected = self.selected_task_id.as_deref() == Some(task.id.as_str());
                let pct = task_progress_ratio(task);
                let pct_num = (pct * 100.0).round() as u32;
                let (tag_label, tag_tone) = task_status_badge(task, self.is_vi);
                let tag_color = tone_fg(t, tag_tone);
                let is_active = task.status == TaskStatus::Downloading;

                let speed_label = if task.speed_bps > 0 {
                    format_speed_compact(task.speed_bps)
                } else {
                    "—".to_string()
                };
                let conn_label = if task.active_connections > 0 {
                    format!("{}", task.active_connections)
                } else {
                    format!("{}", task.max_connections)
                };
                let eta_label = format_eta(task.eta_seconds, task.status, self.is_vi);

                let size_meta = format!(
                    "{} / {}",
                    format_bytes(task.downloaded_bytes),
                    task.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".into())
                );

                let select_area = button(
                    row![
                        column![
                            text(truncate_end(&task.file_name, 36))
                                .font(if selected { UI_SEMIBOLD } else { UI_MEDIUM })
                                .size(12.0)
                                .color(t.text_primary),
                            text(size_meta)
                                .font(MONO_REGULAR)
                                .size(9.5)
                                .color(t.text_muted),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                        container(text(tag_label).font(MONO_BOLD).size(9.5).color(tag_color))
                            .width(Length::Fixed(64.0)),
                        row![
                            progress_bar(0.0..=1.0, pct)
                                .girth(5)
                                .length(Length::Fixed(72.0))
                                .style(glass_progress_style(t)),
                            text(format!("{pct_num:>3}%"))
                                .font(MONO_MEDIUM)
                                .size(9.8)
                                .color(t.text_secondary)
                                .width(Length::Fixed(36.0)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fixed(118.0)),
                        text(speed_label)
                            .font(MONO_BOLD)
                            .size(10.8)
                            .color(if task.speed_bps > 0 {
                                t.accent_text
                            } else {
                                t.text_muted
                            })
                            .width(Length::Fixed(82.0)),
                        text(conn_label)
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.text_secondary)
                            .width(Length::Fixed(48.0)),
                        text(eta_label)
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(if task.status == TaskStatus::Completed {
                                t.ok_text
                            } else {
                                t.text_secondary
                            })
                            .width(Length::Fixed(54.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 8]))
                .style(transparent_row_btn_style(t))
                .on_press(Message::SelectTask(task.id.clone()));

                let action_cluster = row![
                    button(text(if is_active { "⏸" } else { "▶" }).size(10.0))
                        .padding(Padding::from([4, 7]))
                        .style(ghost_btn_style(t, is_active, 7.0))
                        .on_press(if is_active {
                            Message::PauseTask(task.id.clone())
                        } else {
                            Message::ResumeTask(task.id.clone())
                        }),
                    button(text("✕").size(10.0))
                        .padding(Padding::from([4, 7]))
                        .style(ghost_btn_style(t, false, 7.0))
                        .on_press(Message::DeleteTask(task.id.clone(), false)),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .width(Length::Fixed(54.0));

                let row_container = container(
                    row![select_area, action_cluster]
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding(Padding::from([1, 4]))
                .style(workstation_row_style(t, selected, idx % 2 == 1));

                rows_col = rows_col.push(row_container);
            }
        }

        let transfer_table = container(
            column![
                table_toolbar,
                h_divider(t),
                col_headers,
                scrollable(rows_col)
                    .height(Length::Fill)
                    .width(Length::Fill)
                    .style(glass_scrollable_style(t)),
            ]
            .spacing(6)
            .height(Length::Fill)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(14)
        .style(workstation_table_panel_style(t));

        stage_col = stage_col.push(transfer_table);

        // Signature Bottom 32-Segment Byte Map Footer Strip (matches Option 3 Pro Workstation reference)
        let selected_task = self.selected_task();
        let byte_slots = build_32_segment_slots(selected_task);
        let active_seg_cnt = selected_task
            .map(|tk| {
                tk.segments
                    .iter()
                    .filter(|s| {
                        matches!(s.state, SegmentState::Downloading | SegmentState::Connecting)
                    })
                    .count()
            })
            .unwrap_or(0);
        let split_seg_cnt = selected_task
            .map(|tk| tk.segments.iter().filter(|s| s.was_split).count())
            .unwrap_or(0);

        let map_title = match selected_task {
            Some(tk) => format!(
                "32-SEGMENT BYTE MAP  ·  {}",
                truncate_middle(&tk.file_name, 38).to_uppercase()
            ),
            None => {
                if self.is_vi {
                    "32-SEGMENT BYTE MAP  ·  SẴN SÀNG TĂNG TỐC 32 LUỒNG".to_string()
                } else {
                    "32-SEGMENT BYTE MAP  ·  32-THREAD ENGINE READY".to_string()
                }
            }
        };

        let map_telemetry = if self.is_vi {
            format!("{active_seg_cnt}/32 đang chạy · {split_seg_cnt} tách động · sparse prealloc")
        } else {
            format!("{active_seg_cnt}/32 active · {split_seg_cnt} dynamic splits · sparse prealloc")
        };

        let byte_map_footer = container(
            column![
                row![
                    text(map_title)
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.text_secondary)
                        .width(Length::Fill),
                    text(map_telemetry)
                        .font(MONO_MEDIUM)
                        .size(9.8)
                        .color(t.ok_text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                workstation_byte_ribbon(t, byte_slots, 26.0),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(Padding::from([10, 14]))
        .style(workstation_table_panel_style(t));

        stage_col = stage_col.push(byte_map_footer);

        stage_col.into()
    }

    /// Option 3 Pro Workstation Right Live Telemetry & 32-Thread Inspector Sidebar.
    /// Hosted inside `workstation_split_frame` (styled with `workstation_inspector_style`).
    fn view_telemetry_inspector(&self, t: StudioTheme) -> Element<'_, Message> {
        let stats = ThroughputStats::compute(
            self.total_speed_bps,
            self.peak_speed_bps,
            &self.speed_samples_bps,
        );
        let spark_values =
            ThroughputStats::normalized_series(&self.speed_samples_bps, stats.peak_bps);

        let selected_task = self.selected_task();
        let ribbon_slots = build_32_segment_slots(selected_task);
        let done_slots = ribbon_slots
            .iter()
            .filter(|s| s.state == SegmentState::Completed || s.progress >= 0.999)
            .count();

        // Top Pinned Hero Telemetry Block: 120 FPS Throughput Sparkline + Peak/Current/Avg
        let header_row = row![
            text(if self.is_vi {
                "BẢNG ĐO TELEMETRY"
            } else {
                "TELEMETRY INSPECTOR"
            })
            .font(MONO_MEDIUM)
            .size(10.0)
            .color(t.text_muted),
            Space::new().width(Length::Fill),
            container(text("120 FPS").font(MONO_BOLD).size(9.0).color(t.accent_text))
                .padding(Padding::from([2, 6]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text
                )),
        ]
        .align_y(Alignment::Center);

        let hero_speed = text(format_speed_compact(stats.current_bps))
            .font(MONO_BOLD)
            .size(23.0)
            .color(t.accent_text);

        let stat_chip = |label: &'static str, val: String, val_color: Color| -> Element<'_, Message> {
            container(
                column![
                    text(label).font(MONO_MEDIUM).size(8.8).color(t.text_muted),
                    text(val).font(MONO_BOLD).size(10.5).color(val_color),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 8]))
            .style(inset_box_style(t))
            .into()
        };

        let stats_bar = row![
            stat_chip(
                if self.is_vi { "HIỆN TẠI" } else { "CURRENT" },
                format_speed_compact(stats.current_bps),
                t.accent_text,
            ),
            stat_chip(
                if self.is_vi { "ĐỈNH" } else { "PEAK" },
                format_speed_compact(stats.peak_bps),
                t.ok_text,
            ),
            stat_chip(
                if self.is_vi { "TRUNG BÌNH" } else { "AVERAGE" },
                format_speed_compact(stats.avg_bps),
                t.text_primary,
            ),
        ]
        .spacing(6)
        .width(Length::Fill);

        // Signature 32-Segment Byte Ribbon inside Inspector
        let ribbon_card = container(
            column![
                row![
                    text("32-SEGMENT BYTE RIBBON")
                        .font(MONO_MEDIUM)
                        .size(9.2)
                        .color(t.text_muted),
                    Space::new().width(Length::Fill),
                    text(format!("{done_slots}/32"))
                        .font(MONO_BOLD)
                        .size(9.5)
                        .color(t.ok_text),
                ]
                .align_y(Alignment::Center),
                workstation_byte_ribbon(t, ribbon_slots, 20.0),
                row![
                    text(if self.is_vi { "● Xong" } else { "● Done" })
                        .font(MONO_REGULAR)
                        .size(8.8)
                        .color(t.ok_text),
                    text(if self.is_vi { "● Đang tải" } else { "● Active" })
                        .font(MONO_REGULAR)
                        .size(8.8)
                        .color(t.accent_text),
                    text(if self.is_vi { "● Tách động" } else { "● Split" })
                        .font(MONO_REGULAR)
                        .size(8.8)
                        .color(t.accent_to),
                ]
                .spacing(10),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 10]))
        .style(inset_box_style(t));

        // Selected Transfer Details (Protocol, Active Threads, Target Folder, SHA/ETag)
        let details_box: Element<'_, Message> = if let Some(tk) = selected_task {
            let protocol = infer_protocol(tk);
            let split_cnt = tk.segments.iter().filter(|s| s.was_split).count();
            let threads_str = format!(
                "{}/{} ({} {})",
                tk.active_connections,
                tk.max_connections,
                split_cnt,
                if self.is_vi { "tách" } else { "splits" }
            );
            let folder_short = truncate_middle(&tk.save_dir, 26);
            let (integrity_str, integrity_tone) = format_integrity_status(tk, self.is_vi);

            let kv_row = |k: &'static str, v: String, vc: Color| -> Element<'_, Message> {
                row![
                    text(k)
                        .font(MONO_REGULAR)
                        .size(9.5)
                        .color(t.text_muted)
                        .width(Length::Fixed(74.0)),
                    text(v)
                        .font(MONO_MEDIUM)
                        .size(9.8)
                        .color(vc)
                        .width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            };

            container(
                column![
                    text(truncate_middle(&tk.file_name, 30))
                        .font(UI_SEMIBOLD)
                        .size(11.5)
                        .color(t.text_primary),
                    kv_row(
                        if self.is_vi { "Giao thức" } else { "Protocol" },
                        protocol.to_string(),
                        t.accent_text,
                    ),
                    kv_row(
                        if self.is_vi { "Luồng" } else { "Threads" },
                        threads_str,
                        t.text_primary,
                    ),
                    kv_row(
                        if self.is_vi { "Thư mục" } else { "Folder" },
                        folder_short,
                        t.text_secondary,
                    ),
                    kv_row(
                        "SHA / ETag",
                        integrity_str,
                        tone_fg(t, integrity_tone),
                    ),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(Padding::from([9, 10]))
            .style(inset_box_style(t))
            .into()
        } else {
            container(
                text(if self.is_vi {
                    "Chọn một tác vụ trong hàng đợi để xem chi tiết luồng, giao thức và mã băm SHA/ETag."
                } else {
                    "Select a transfer row to inspect protocol, 32-thread split state, folder, and SHA/ETag status."
                })
                .font(UI_REGULAR)
                .size(10.8)
                .color(t.text_muted),
            )
            .width(Length::Fill)
            .padding(Padding::from([10, 10]))
            .style(inset_box_style(t))
            .into()
        };

        // Live MV3 Browser Extension RPC Bridge + Connection/Event Telemetry Console
        let rpc_port = self
            .rpc_status
            .bound_port
            .unwrap_or(self.rpc_status.configured_port);
        let rpc_line = if self.rpc_status.running {
            format!("● MV3 RPC · 127.0.0.1:{rpc_port}")
        } else {
            format!("● MV3 RPC Offline (:{rpc_port})")
        };

        let mut console_col = column![
            row![
                text(rpc_line)
                    .font(MONO_BOLD)
                    .size(9.6)
                    .color(if self.rpc_status.running {
                        t.ok_text
                    } else {
                        t.danger_text
                    })
                    .width(Length::Fill),
                button(
                    text(if self.is_vi { "Chép Token" } else { "Copy Token" })
                        .font(MONO_MEDIUM)
                        .size(9.0)
                )
                .padding(Padding::from([2, 7]))
                .style(ghost_btn_style(t, false, 6.0))
                .on_press(Message::CopyRpcToken),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            h_divider(t),
        ]
        .spacing(4);

        let mut log_count = 0usize;
        if let Some(tk) = selected_task {
            if let Some(logs) = self.recent_logs.get(&tk.id) {
                for entry in logs.iter().rev().take(5) {
                    let lc = match entry.level.as_str() {
                        "error" => t.danger_text,
                        "warn" => t.warn_text,
                        _ if entry.message.contains("split") || entry.message.contains("Split") => {
                            t.accent_to
                        }
                        _ if entry.message.contains("206") || entry.message.contains("OK") => {
                            t.ok_text
                        }
                        _ => t.accent_text,
                    };
                    console_col = console_col.push(
                        text(format!(
                            "[SEG-{:02}] {}",
                            entry.segment_index,
                            truncate_end(&entry.message, 34)
                        ))
                        .font(MONO_REGULAR)
                        .size(9.5)
                        .color(lc),
                    );
                    log_count += 1;
                }
            }
        }

        for ev in self.rpc_events.iter().rev().take(3) {
            console_col = console_col.push(
                text(truncate_end(ev, 40))
                    .font(MONO_REGULAR)
                    .size(9.5)
                    .color(if ev.contains("offline") || ev.contains("error") {
                        t.danger_text
                    } else {
                        t.text_secondary
                    }),
            );
            log_count += 1;
        }

        if log_count == 0 {
            console_col = console_col.push(
                text(if self.is_vi {
                    "[SYS] Sẵn sàng nhận kết nối 32 luồng & MV3 RPC."
                } else {
                    "[SYS] Ready for 32-thread HTTP/2 Range & MV3 RPC events."
                })
                .font(MONO_REGULAR)
                .size(9.5)
                .color(t.text_muted),
            );
        }

        let rpc_console_card = container(console_col)
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(inset_box_style(t));

        // Pinned Bottom Primary Action Controls (Pause / Resume + Refresh URL / Open Folder)
        let action_bar: Element<'_, Message> = if let Some(tk) = selected_task {
            let is_active = tk.status == TaskStatus::Downloading;
            let is_done = tk.status == TaskStatus::Completed;
            let primary_label = if is_done {
                if self.is_vi {
                    "Mở thư mục"
                } else {
                    "Open Folder"
                }
            } else if is_active {
                if self.is_vi { "Tạm dừng" } else { "Pause" }
            } else if self.is_vi {
                "Tiếp tục"
            } else {
                "Resume"
            };
            let primary_msg = if is_done {
                Message::OpenTaskFolder(tk.id.clone())
            } else if is_active {
                Message::PauseTask(tk.id.clone())
            } else {
                Message::ResumeTask(tk.id.clone())
            };

            let secondary_btn = if is_done {
                button(
                    text(if self.is_vi { "Chép URL" } else { "Copy URL" })
                        .font(UI_MEDIUM)
                        .size(11.0),
                )
                .padding(Padding::from([8, 12]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::CopyTaskUrl(tk.id.clone()))
            } else {
                button(
                    text(if self.is_vi { "Đổi URL" } else { "Refresh URL" })
                        .font(UI_MEDIUM)
                        .size(11.0),
                )
                .padding(Padding::from([8, 12]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::RefreshTaskUrl(tk.id.clone()))
            };

            row![
                button(
                    container(text(primary_label).font(UI_SEMIBOLD).size(11.5))
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 14]))
                .style(primary_btn_style(t))
                .on_press(primary_msg),
                secondary_btn,
            ]
            .spacing(8)
            .width(Length::Fill)
            .into()
        } else {
            row![
                button(
                    container(
                        text(if self.is_vi { "Tiếp tục hết" } else { "Resume All" })
                            .font(UI_SEMIBOLD)
                            .size(11.5)
                    )
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 14]))
                .style(primary_btn_style(t))
                .on_press(Message::ResumeAll),
                button(
                    text(if self.is_vi { "Cài đặt" } else { "Settings" })
                        .font(UI_MEDIUM)
                        .size(11.0),
                )
                .padding(Padding::from([8, 12]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::SelectFilter(FilterView::Settings)),
            ]
            .spacing(8)
            .width(Length::Fill)
            .into()
        };

        let middle_scroll = scrollable(
            column![ribbon_card, details_box, rpc_console_card]
                .spacing(8)
                .width(Length::Fill),
        )
        .height(Length::Fill)
        .width(Length::Fill)
        .style(glass_scrollable_style(t));

        column![
            header_row,
            hero_speed,
            velocity_sparkline(t, spark_values, 64.0),
            stats_bar,
            middle_scroll,
            action_bar,
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// Dense Bottom Floating Action Dock:
    /// Global throughput pill · active tasks & threads count | 5 ThemeMode switches | live GlassSettings trigger.
    fn view_bottom_dock(&self, t: StudioTheme) -> Element<'_, Message> {
        let speed_str = format_speed_compact(self.total_speed_bps);
        let active_threads = self.total_active_threads();
        let tasks_str = if self.is_vi {
            format!(
                "{}/{} tác vụ · {} luồng",
                self.active_task_count,
                self.tasks.len(),
                active_threads
            )
        } else {
            format!(
                "{}/{} tasks · {} threads",
                self.active_task_count,
                self.tasks.len(),
                active_threads
            )
        };

        // ThemeMode & Glass Clarity controls live exclusively inside Settings & RPC tab
        let bottom_row = row![
            text(speed_str)
                .font(MONO_BOLD)
                .size(11.0)
                .color(t.accent_text),
            text("·").font(MONO_MEDIUM).size(10.5).color(t.text_muted),
            text(tasks_str)
                .font(MONO_MEDIUM)
                .size(10.2)
                .color(t.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        bottom_action_dock(t, bottom_row)
    }

    /// Option 3 Pro Workstation 2-Pane Settings & MV3 RPC Workspace.
    fn view_settings(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_clear = matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass);
        let mut mode_row = row![].spacing(6).align_y(Alignment::Center);
        for mode in ThemeMode::ALL {
            mode_row = mode_row.push(
                button(text(compact_theme_label(mode)).font(MONO_MEDIUM).size(10.5))
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, self.theme_mode == mode, 999.0))
                    .on_press(Message::SetThemeMode(mode)),
            );
        }

        let rpc_port = self
            .rpc_status
            .bound_port
            .unwrap_or(self.rpc_status.configured_port);
        let masked_token = truncate_middle(&self.settings.rpc_token, 26);

        let engine_pane = scrollable(
            column![
                container(
                    column![
                        section_heading(
                            t,
                            if self.is_vi {
                                "ĐỘNG CƠ TẢI 32 LUỒNG & LƯU TRỮ"
                            } else {
                                "32-STREAM DOWNLOAD ENGINE & STORAGE"
                            },
                        ),
                        row![
                            text(format!(
                                "{}: {}",
                                if self.is_vi { "Thư mục lưu" } else { "Save directory" },
                                self.settings.default_save_dir
                            ))
                            .font(MONO_MEDIUM)
                            .size(11.5)
                            .color(t.text_secondary)
                            .width(Length::Fill),
                            button(
                                text(if self.is_vi { "Chọn thư mục" } else { "Browse" })
                                    .font(UI_MEDIUM)
                                    .size(11.5)
                            )
                            .padding(Padding::from([7, 13]))
                            .style(ghost_btn_style(t, false, 10.0))
                            .on_press(Message::PickSaveDir),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        row![
                            button(
                                text(format!(
                                    "{}: {}",
                                    if self.is_vi { "Số luồng tối đa" } else { "Max Threads" },
                                    self.settings.default_max_connections
                                ))
                                .font(MONO_MEDIUM)
                                .size(11.5),
                            )
                            .padding(Padding::from([7, 13]))
                            .style(ghost_btn_style(t, true, 10.0))
                            .on_press(Message::CycleDefaultConnections),
                            button(
                                text(if self.settings.clipboard_monitor_enabled {
                                    if self.is_vi {
                                        "Bắt Clipboard: BẬT"
                                    } else {
                                        "Clipboard Watcher: ON"
                                    }
                                } else if self.is_vi {
                                    "Bắt Clipboard: TẮT"
                                } else {
                                    "Clipboard Watcher: OFF"
                                })
                                .font(UI_MEDIUM)
                                .size(11.5),
                            )
                            .padding(Padding::from([7, 13]))
                            .style(ghost_btn_style(
                                t,
                                self.settings.clipboard_monitor_enabled,
                                10.0
                            ))
                            .on_press(Message::ToggleClipboardMonitor),
                            button(
                                text(if self.settings.skip_capture_dialog {
                                    if self.is_vi {
                                        "Tải tức thì: BẬT"
                                    } else {
                                        "Quick Start: ON"
                                    }
                                } else if self.is_vi {
                                    "Tải tức thì: TẮT"
                                } else {
                                    "Quick Start: OFF"
                                })
                                .font(UI_MEDIUM)
                                .size(11.5),
                            )
                            .padding(Padding::from([7, 13]))
                            .style(ghost_btn_style(t, self.settings.skip_capture_dialog, 10.0))
                            .on_press(Message::ToggleSkipCaptureDialog),
                        ]
                        .spacing(8),
                        button(
                            text(if self.is_vi { "Lưu cấu hình" } else { "Save Settings" })
                                .font(UI_SEMIBOLD)
                                .size(12.0),
                        )
                        .padding(Padding::from([9, 18]))
                        .style(primary_btn_style(t))
                        .on_press(Message::SaveSettings),
                    ]
                    .spacing(12),
                )
                .width(Length::Fill)
                .padding(18)
                .style(workstation_table_panel_style(t)),
                container(
                    column![
                        section_heading(
                            t,
                            if self.is_vi {
                                "CẦU NỐI RPC EXTENSION TRÌNH DUYỆT MV3"
                            } else {
                                "MV3 BROWSER EXTENSION RPC BRIDGE"
                            },
                        ),
                        row![
                            container(
                                text(if self.rpc_status.running {
                                    format!("ONLINE · 127.0.0.1:{rpc_port}")
                                } else {
                                    format!("OFFLINE · :{rpc_port}")
                                })
                                .font(MONO_BOLD)
                                .size(10.5)
                                .color(if self.rpc_status.running {
                                    t.ok_text
                                } else {
                                    t.danger_text
                                })
                            )
                            .padding(Padding::from([4, 10]))
                            .style(badge_pill_style(
                                if self.rpc_status.running {
                                    t.ok_bg
                                } else {
                                    t.danger_bg
                                },
                                if self.rpc_status.running {
                                    t.ok
                                } else {
                                    t.danger
                                },
                                if self.rpc_status.running {
                                    t.ok_text
                                } else {
                                    t.danger_text
                                },
                            )),
                            text(format!("X-Min-Token: {masked_token}"))
                                .font(MONO_MEDIUM)
                                .size(11.0)
                                .color(t.text_secondary)
                                .width(Length::Fill),
                            button(
                                text(if self.is_vi {
                                    "Sao chép RPC Token"
                                } else {
                                    "Copy RPC Token"
                                })
                                .font(UI_SEMIBOLD)
                                .size(11.5)
                            )
                            .padding(Padding::from([7, 13]))
                            .style(ghost_btn_style(t, true, 10.0))
                            .on_press(Message::CopyRpcToken),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        crafted_by_badge(t, self.is_vi),
                    ]
                    .spacing(12),
                )
                .width(Length::Fill)
                .padding(18)
                .style(workstation_table_panel_style(t)),
                self.view_updater_card(t),
            ]
            .spacing(12),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t));

        let glass_inspector = scrollable(
            column![
                section_heading(
                    t,
                    if self.is_vi {
                        "GIAO DIỆN VISIONOS & KÍNH MỜ"
                    } else {
                        "VISIONOS THEME & GLASS OPTICS"
                    },
                ),
                mode_row,
                h_divider(t),
                row![
                    button(
                        text(if self.is_vi { "Siêu trong" } else { "Ultra Clear" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(t, is_clear, 9.0))
                    .on_press(Message::ApplyGlassSettings(GlassSettings::clear())),
                    button(
                        text(if self.is_vi { "Cân bằng" } else { "Balanced" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(
                        t,
                        !is_clear && (self.glass.backdrop_frost - 0.24).abs() < 0.05,
                        9.0,
                    ))
                    .on_press(Message::ApplyGlassSettings(
                        GlassSettings::balanced().with_menu_expanded_frost(0.92)
                    )),
                    button(
                        text(if self.is_vi { "Mờ sâu" } else { "Frosted" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(
                        t,
                        !is_clear && self.glass.backdrop_frost > 0.55,
                        9.0,
                    ))
                    .on_press(Message::ApplyGlassSettings(GlassSettings::frosted())),
                ]
                .spacing(6),
                row![
                    text(if self.is_vi { "Độ mờ nền" } else { "Backdrop Frost" })
                        .font(UI_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(t.accent_text),
                ],
                slider(
                    0.0_f32..=1.0_f32,
                    self.glass.backdrop_frost,
                    Message::SetBackdropFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    text(if self.is_vi { "Độ mờ Dock & Inspector" } else { "Dock & Inspector Frost" })
                        .font(UI_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(10.5)
                    .color(t.ok_text),
                ],
                slider(
                    0.65_f32..=0.98_f32,
                    self.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                button(
                    container(
                        text(if is_clear {
                            "ClearGlass (0-Blur)"
                        } else {
                            "Win11 Acrylic"
                        })
                        .font(MONO_MEDIUM)
                        .size(10.5),
                    )
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([7, 10]))
                .style(ghost_btn_style(t, true, 9.0))
                .on_press(Message::SetBackdropBlurMode(self.glass.blur_mode.toggle())),
            ]
            .spacing(10),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t));

        workstation_split_frame(t, engine_pane, glass_inspector, 336.0)
    }

    fn view_updater_card(&self, t: StudioTheme) -> Element<'_, Message> {
        let cur_ver = env!("CARGO_PKG_VERSION");
        let available_ver = self
            .update_info
            .as_ref()
            .filter(|u| u.available)
            .and_then(|u| u.latest_version.as_deref());

        let status_label = if self.update_installing {
            if let Some(ref prog) = self.update_progress {
                if let Some(ref m) = prog.message {
                    m.clone()
                } else {
                    format!(
                        "{} {:.0}% ({})",
                        if self.is_vi { "Đang tải bản cập nhật" } else { "Downloading update" },
                        prog.percent,
                        format_speed_compact(prog.speed_bps)
                    )
                }
            } else if self.is_vi {
                "Đang chuẩn bị cài đặt bản cập nhật Ed25519...".to_string()
            } else {
                "Preparing Ed25519 verified update...".to_string()
            }
        } else if self.update_checking {
            if self.is_vi {
                "Đang kiểm tra GitHub Releases (latest.json)...".to_string()
            } else {
                "Checking GitHub Releases (latest.json)...".to_string()
            }
        } else if let Some(ver) = available_ver {
            if self.is_vi {
                format!("Có phiên bản mới v{ver} (chữ ký mật mã Ed25519 hợp lệ)")
            } else {
                format!("New release v{ver} available (Ed25519 signed)")
            }
        } else if let Some(ref err) = self.update_error {
            truncate_end(err, 96)
        } else if self.update_info.is_some() {
            if self.is_vi {
                format!("MinDownloader v{cur_ver} đã ở phiên bản mới nhất.")
            } else {
                format!("MinDownloader v{cur_ver} is up to date.")
            }
        } else if self.is_vi {
            format!("Phiên bản hiện tại: v{cur_ver} · Tự động kiểm tra qua GitHub Releases (Ed25519)")
        } else {
            format!("Current version: v{cur_ver} · Automatic Ed25519 verified updates via GitHub Releases")
        };

        let mut actions = row![
            button(
                text(if self.update_checking {
                    if self.is_vi { "Đang kiểm tra..." } else { "Checking..." }
                } else if self.is_vi {
                    "Kiểm tra cập nhật"
                } else {
                    "Check for Updates"
                })
                .font(UI_SEMIBOLD)
                .size(11.5),
            )
            .padding(Padding::from([7, 14]))
            .style(ghost_btn_style(t, false, 10.0))
            .on_press_maybe(
                (!self.update_checking && !self.update_installing)
                    .then_some(Message::CheckForUpdate { manual: true })
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(ver) = available_ver {
            actions = actions.push(
                button(
                    text(if self.update_installing {
                        if self.is_vi {
                            "Đang cài đặt...".to_string()
                        } else {
                            "Installing...".to_string()
                        }
                    } else if self.is_vi {
                        format!("Cập nhật ngay v{ver}")
                    } else {
                        format!("Install v{ver} Now")
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([7, 16]))
                .style(primary_btn_style(t))
                .on_press_maybe((!self.update_installing).then_some(Message::InstallUpdate)),
            );
        }

        let mut col = column![
            section_heading(
                t,
                if self.is_vi {
                    "TỰ ĐỘNG CẬP NHẬT (XÁC THỰC ED25519)"
                } else {
                    "AUTO-UPDATE (ED25519 VERIFIED)"
                },
            ),
            row![
                container(
                    text(format!("v{cur_ver}"))
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(t.accent_text)
                )
                .padding(Padding::from([4, 9]))
                .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
                text(status_label)
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(if self.update_error.is_some() {
                        t.danger_text
                    } else if available_ver.is_some() {
                        t.ok_text
                    } else {
                        t.text_secondary
                    })
                    .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.update_installing {
            if let Some(ref prog) = self.update_progress {
                col = col.push(
                    progress_bar(0.0..=100.0, prog.percent as f32)
                        .girth(6.0)
                        .style(glass_progress_style(t)),
                );
            }
        }

        col = col.push(actions);

        container(col)
            .width(Length::Fill)
            .padding(18)
            .style(workstation_table_panel_style(t))
            .into()
    }

    #[allow(dead_code)]
    fn view_glass_settings_popover(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_clear = matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass);
        let presets = [
            (
                GlassSettings::clear(),
                if self.is_vi { "Siêu trong" } else { "Ultra Clear" },
            ),
            (
                GlassSettings::balanced().with_menu_expanded_frost(0.92),
                if self.is_vi { "Cân bằng" } else { "Balanced" },
            ),
            (
                GlassSettings::frosted(),
                if self.is_vi { "Mờ sâu" } else { "Deep Frosted" },
            ),
        ];
        let mut preset_row = row![].spacing(6).align_y(Alignment::Center);
        for (preset, label) in presets {
            let active = self.glass.blur_mode == preset.blur_mode
                && (self.glass.backdrop_frost - preset.backdrop_frost).abs() < 0.03;
            preset_row = preset_row.push(
                button(text(label).font(UI_SEMIBOLD).size(11.0))
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(t, active, 10.0))
                    .on_press(Message::ApplyGlassSettings(preset)),
            );
        }

        let card = container(
            column![
                row![
                    text(if self.is_vi {
                        "Chỉnh kính VisionOS"
                    } else {
                        "VisionOS Glass Settings"
                    })
                    .font(UI_SEMIBOLD)
                    .size(13.0)
                    .color(t.text_primary),
                    Space::new().width(Length::Fill),
                    container(
                        text(self.backdrop_status.label())
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                    button(text("✕").size(10.5))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::ToggleGlassPanel),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                preset_row,
                row![
                    text(if self.is_vi {
                        "Độ mờ nền xuyên thấu"
                    } else {
                        "Backdrop Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.accent_text),
                ],
                slider(
                    0.0_f32..=1.0_f32,
                    self.glass.backdrop_frost,
                    Message::SetBackdropFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    text(if self.is_vi {
                        "Độ mờ Dock & Inspector"
                    } else {
                        "Dock & Inspector Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.ok_text),
                ],
                slider(
                    0.65_f32..=0.98_f32,
                    self.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    button(text("Win11 Acrylic").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, !is_clear, 10.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::Win11Acrylic)),
                    button(text("ClearGlass (0-Blur)").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, is_clear, 10.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::ClearGlass)),
                ]
                .spacing(8),
            ]
            .spacing(9),
        )
        .width(Length::Fixed(332.0))
        .padding(16)
        .style(glass_elevated_style(t));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 16.0,
                bottom: 72.0,
                left: 16.0,
            })
            .into()
    }
}

fn is_active_status(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Downloading
            | TaskStatus::Probing
            | TaskStatus::Queued
            | TaskStatus::MergingMedia
            | TaskStatus::VerifyingChecksum
    )
}

fn compact_theme_label(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "Vision",
        ThemeMode::VisionGlassLight => "Mist",
        ThemeMode::ObsidianAurora => "Obsidian",
        ThemeMode::LuminousPearl => "Pearl",
        ThemeMode::OpticalLite => "Lite",
    }
}

fn tone_fg(t: StudioTheme, tone: StatusTone) -> Color {
    match tone {
        StatusTone::Azure => t.accent_text,
        StatusTone::Violet => t.accent_to,
        StatusTone::Emerald => t.ok_text,
        StatusTone::Amber => t.warn_text,
        StatusTone::Crimson => t.danger_text,
        StatusTone::Muted => t.text_muted,
    }
}

/// High-clarity Pro Workstation panel style for the center transfer table and byte map footer.
fn workstation_table_panel_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut s = glass_card_style(t)(theme);
        if !t.is_lite && t.is_dark {
            let alpha = (t.glass.menu_expanded_frost - 0.14).clamp(0.62, 0.88);
            s.background = Some(Background::Color(Color::from_rgba(
                0.043, 0.064, 0.125, alpha,
            )));
            s.border.radius = 20.0.into();
        } else if !t.is_lite {
            s.border.radius = 20.0.into();
        }
        s
    }
}

/// Dense Transfer Table row container style with Velocity Azure selected-row highlight.
fn workstation_row_style(
    t: StudioTheme,
    selected: bool,
    alt: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if selected {
            Color {
                a: if t.is_dark { 0.22 } else { 0.15 },
                ..t.accent_from
            }
        } else if alt {
            Color {
                a: if t.is_dark { 0.04 } else { 0.035 },
                ..t.text_primary
            }
        } else {
            Color::TRANSPARENT
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: if selected {
                    t.accent_border
                } else {
                    Color {
                        a: if t.is_dark { 0.06 } else { 0.08 },
                        ..t.border_hairline
                    }
                },
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow: if selected && !t.is_lite {
                Shadow {
                    color: Color {
                        a: 0.24,
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    }
}

fn transparent_row_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                Color {
                    a: if t.is_dark { 0.08 } else { 0.06 },
                    ..t.accent_from
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: t.text_primary,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn workstation_capsule_input_style(
    t: StudioTheme,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut s = glass_input_style(t)(theme, status);
        s.border.radius = 999.0.into();
        s
    }
}

fn workstation_status_pill_btn(
    bg: Color,
    border_c: Color,
    fg: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                Color {
                    a: (bg.a + 0.14).min(0.95),
                    ..bg
                }
            } else {
                bg
            })),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn listen_events_full(
    ev: iced::Event,
    _status: iced::event::Status,
    _win: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(sz.width, sz.height))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved([position.x, position.y]))
        }
        _ => None,
    }
}

fn listen_events_lite(
    ev: iced::Event,
    _status: iced::event::Status,
    _win: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(sz.width, sz.height))
        }
        _ => None,
    }
}

fn core_event_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, async |mut output| {
        let Some(mut rx) = take_core_rx() else {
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

pub fn next_theme_mode(mode: ThemeMode) -> ThemeMode {
    mode.next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_widgets::segments_to_ribbon;
    use min_core::models::SegmentSnapshot;

    #[test]
    fn maps_real_segments_to_normalized_ribbon() {
        let segs = vec![
            SegmentSnapshot {
                index: 0,
                start_byte: 0,
                current_byte: 500,
                end_byte: 1000,
                speed_bps: 1024,
                state: SegmentState::Downloading,
                was_split: false,
            },
            SegmentSnapshot {
                index: 1,
                start_byte: 1000,
                current_byte: 2000,
                end_byte: 2000,
                speed_bps: 0,
                state: SegmentState::Completed,
                was_split: true,
            },
        ];
        let ribbon = segments_to_ribbon(&segs);
        assert_eq!(ribbon.len(), 2);
        assert!((ribbon[0] - 0.5).abs() < 1e-4);
        assert!((ribbon[1] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn resolves_velocity_azure_for_all_five_modes() {
        for mode in ThemeMode::ALL {
            let t = StudioTheme::new(AppId::MinDownloader, mode, None);
            assert_eq!(t.palette.app, AppId::MinDownloader);
        }
    }

    #[test]
    fn pro_workstation_preset_starts_pinned_expanded() {
        let preset = LayoutPreset::default_for_app(AppId::MinDownloader);
        assert_eq!(preset, LayoutPreset::ProWorkstation);
        let dock = preset.initial_dock_state();
        assert!(dock.pinned);
        assert_eq!(dock.width, DOCK_METRICS.expanded_width);
    }

    #[test]
    fn computes_peak_current_and_average_throughput_stats() {
        let samples = vec![0, 10_000_000, 30_000_000, 20_000_000];
        let stats = ThroughputStats::compute(20_000_000, 25_000_000, &samples);
        assert_eq!(stats.current_bps, 20_000_000);
        assert_eq!(stats.peak_bps, 30_000_000);
        assert_eq!(stats.avg_bps, 20_000_000);

        let norm = ThroughputStats::normalized_series(&samples, stats.peak_bps);
        assert_eq!(norm.len(), 4);
        assert!(norm[2] > norm[1]);
    }

    #[test]
    fn builds_32_slot_byte_ribbon_and_formats_eta() {
        let slots = build_32_segment_slots(None);
        assert_eq!(slots.len(), 32);
        assert_eq!(format_eta(Some(73), TaskStatus::Downloading, false), "01:13");
        assert_eq!(format_eta(None, TaskStatus::Completed, true), "Xong");
        assert_eq!(format_eta(None, TaskStatus::Completed, false), "Done");
    }
}
