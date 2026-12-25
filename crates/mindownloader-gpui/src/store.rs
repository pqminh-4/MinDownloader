//! Shared reactive GPUI `DownloaderStore` entity driving all 4 independent windows
//! (`Main`, `CaptureWindow`, `TransferWindow`, `DropzoneWindow`), all 7 `FilterView`s,
//! all 5 `SettingsTab`s, all modals, and live `min_core::runtime::CoreRuntime` telemetry.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use min_core::engine::batch::expand_batch_pattern;
#[cfg(test)]
use min_core::engine::checksum::parse_expected_checksum;
use min_core::models::{
    AddDownloadRequest, AppSettings, BandwidthSchedule, BatchExpandRequest, BatchPreviewItem,
    BinaryToolStatus, CaptureSource, ChecksumAlgorithm, ChecksumVerifyResult, ConnectionLogEntry,
    DownloadCategory, DownloadQueue, DownloadTaskSnapshot, DuplicateUrlPolicy, MediaProbeResult,
    PostQueueAction, ProbeUrlRequest, ProbeUrlResult, ProxyMode, ProxyProtocol, RpcBridgeStatus,
    SiteRule, SniffedSubtitleHint, TaskPostAction, TaskStatus, TelemetryFrame, UpdateInfo,
    UpdateProgressEvent, UpdateTaskPropertiesRequest, events,
};
use min_core::runtime::{CapturedEventEnvelope, CoreInitConfig, CoreRuntime};
use min_core::scheduler::{PowerCountdownPayload, QueueCompletedPayload};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MoodId, ThemeMode, apply_gpui_theme,
    apply_window_backdrop,
    gpui_kit::{Context, Window},
};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::telemetry::{
    SpeedHistorySampler, ThroughputStats, format_bytes, format_speed_compact, is_active_status,
    task_progress_ratio, truncate_middle,
};
use crate::tray::{TrayAction, TrayController};

/// All 4 independent window roles sharing `Entity<DownloaderStore>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowRole {
    Main,
    CaptureWindow(String),
    TransferWindow(String),
    DropzoneWindow,
}

impl WindowRole {
    pub fn title(&self, is_vi: bool) -> String {
        match (self, is_vi) {
            (Self::Main, _) => "MinDownloader v4 · Aether Studio Pro".to_string(),
            (Self::CaptureWindow(_), true) => "MinDownloader · Cửa sổ Bắt link".to_string(),
            (Self::CaptureWindow(_), false) => "MinDownloader · Capture Link".to_string(),
            (Self::TransferWindow(_), true) => "MinDownloader · Cửa sổ Tải riêng".to_string(),
            (Self::TransferWindow(_), false) => "MinDownloader · Transfer Monitor".to_string(),
            (Self::DropzoneWindow, true) => "MinDownloader · Vùng thả nổi".to_string(),
            (Self::DropzoneWindow, false) => "MinDownloader · Floating Dropzone".to_string(),
        }
    }
}

/// All 7 persistent labeled navigation views (Zero Hidden Features).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterView {
    All,
    Active,
    Completed,
    MediaGrabber,
    Batch,
    Queues,
    Settings,
}

impl FilterView {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Active,
        Self::Completed,
        Self::MediaGrabber,
        Self::Batch,
        Self::Queues,
        Self::Settings,
    ];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::All, true) => "Tất cả tệp tải",
            (Self::All, false) => "All Downloads",
            (Self::Active, true) => "Đang tải xuống",
            (Self::Active, false) => "Downloading",
            (Self::Completed, true) => "Đã hoàn tất",
            (Self::Completed, false) => "Completed",
            (Self::MediaGrabber, true) => "Bắt Media (HLS/4K)",
            (Self::MediaGrabber, false) => "MediaGrabber (HLS)",
            (Self::Batch, true) => "Tải hàng loạt (Batch)",
            (Self::Batch, false) => "Batch Downloads",
            (Self::Queues, true) => "Hàng đợi & Lịch trình",
            (Self::Queues, false) => "Queues & Scheduler",
            (Self::Settings, true) => "Cài đặt (5 Tab)",
            (Self::Settings, false) => "Settings (5 Tabs)",
        }
    }

    pub const fn is_table_view(self) -> bool {
        matches!(self, Self::All | Self::Active | Self::Completed)
    }
}

/// All 5 explicit Settings subtabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Engine,
    Categories,
    Media,
    Extension,
    System,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Engine,
        Self::Categories,
        Self::Media,
        Self::Extension,
        Self::System,
    ];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::Engine, true) => "Động cơ & Mạng",
            (Self::Engine, false) => "Engine",
            (Self::Categories, true) => "Danh mục",
            (Self::Categories, false) => "Categories",
            (Self::Media, true) => "Media & HLS",
            (Self::Media, false) => "Media",
            (Self::Extension, true) => "Extension MV3",
            (Self::Extension, false) => "Extension",
            (Self::System, true) => "Hệ thống & Giao diện",
            (Self::System, false) => "System",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    Downloading,
    Paused,
    Queued,
    Completed,
    Failed,
}

impl StatusFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Downloading,
        Self::Paused,
        Self::Queued,
        Self::Completed,
        Self::Failed,
    ];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::All, true) => "Tất cả",
            (Self::All, false) => "All",
            (Self::Downloading, true) => "Đang tải",
            (Self::Downloading, false) => "Downloading",
            (Self::Paused, true) => "Tạm dừng",
            (Self::Paused, false) => "Paused",
            (Self::Queued, true) => "Chờ",
            (Self::Queued, false) => "Queued",
            (Self::Completed, true) => "Hoàn tất",
            (Self::Completed, false) => "Completed",
            (Self::Failed, true) => "Lỗi",
            (Self::Failed, false) => "Failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Progress,
    Speed,
    Eta,
    Date,
}

impl SortColumn {
    pub const ALL: [Self; 6] = [
        Self::Name,
        Self::Size,
        Self::Progress,
        Self::Speed,
        Self::Eta,
        Self::Date,
    ];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::Name, true) => "Tên tệp",
            (Self::Name, false) => "Name",
            (Self::Size, true) => "Dung lượng",
            (Self::Size, false) => "Size",
            (Self::Progress, true) => "Tiến độ",
            (Self::Progress, false) => "Progress",
            (Self::Speed, true) => "Tốc độ",
            (Self::Speed, false) => "Speed",
            (Self::Eta, _) => "ETA",
            (Self::Date, true) => "Ngày thêm",
            (Self::Date, false) => "Date",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFormatFilter {
    All,
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    Direct,
    Media,
}

/// Async folder/file picker targets (never blocks GPUI UI thread).
#[derive(Debug, Clone)]
pub enum FolderPickTarget {
    AddModal,
    MediaGrabber,
    Batch,
    SettingsDefaultDir,
    SettingsCategory(DownloadCategory),
    CaptureSession(String),
    SettingsYtDlpPath,
    SettingsFfmpegPath,
}

/// Pending window commands consumed by `MinDownloaderMainView`.
#[derive(Debug, Clone)]
pub enum PendingWindowRequest {
    FocusMain,
    OpenCapture(String),
    OpenTransfer(String),
    CloseTransfer(String),
    ToggleDropzone,
    SyncThemeAllWindows,
    QuitApp,
}

/// Events arriving asynchronously from `CoreRuntime`, Tokio workers, or Win32 System Tray.
#[derive(Debug, Clone)]
pub enum AsyncEvent {
    ShowMainWindow,
    ShutdownComplete,
    Telemetry(TelemetryFrame),
    Intercepted(Box<CapturedEventEnvelope>),
    InterceptBatch { added: usize, skipped: usize },
    TaskCompleted { file_name: String },
    TaskAddedOpenTransfer(String),
    DuplicatePrompt {
        req: Box<AddDownloadRequest>,
        existing_id: String,
        file_name: String,
        open_transfer: bool,
    },
    PowerCountdown(PowerCountdownPayload),
    QueueCompleted(QueueCompletedPayload),
    UpdateAvailable(UpdateInfo),
    UpdateProgress(UpdateProgressEvent),
    SettingsChanged(Box<AppSettings>),
    ProbeFinished(Result<ProbeUrlResult, String>),
    CaptureProbeFinished(String, Result<ProbeUrlResult, String>),
    CaptureMediaProbed(String, Result<MediaProbeResult, String>),
    MediaAnalyzed(Result<MediaProbeResult, String>),
    BinaryStatusLoaded(BinaryToolStatus),
    BinaryInstallDone(Result<BinaryToolStatus, String>),
    QueuesLoaded(Result<Vec<DownloadQueue>, String>),
    ChecksumDone(Result<ChecksumVerifyResult, String>),
    TaskLogsLoaded(String, Vec<ConnectionLogEntry>),
    UpdateChecked(Result<UpdateInfo, String>, bool),
    UpdateInstallDone(Result<(), String>),
    FolderPicked(FolderPickTarget, String),
    DiskFreeUpdated(Option<u64>),
    Toast { message: String, is_error: bool },
    Tray(TrayAction),
    RefreshRpcStatus(RpcBridgeStatus),
}

#[derive(Debug, Clone)]
pub struct AddDownloadForm {
    pub editing_task_id: Option<String>,
    pub url: String,
    pub probing: bool,
    pub probe_result: Option<ProbeUrlResult>,
    pub file_name: String,
    pub save_dir: String,
    pub category: DownloadCategory,
    pub max_connections: u16,
    pub speed_limit_mb_s: String,
    pub queue_id: Option<String>,
    pub start_immediately: bool,
    pub show_advanced: bool,
    pub referer: String,
    pub user_agent: String,
    pub cookies: String,
    pub auth_user: String,
    pub auth_pass: String,
    pub expected_checksum: String,
    pub checksum_algo: ChecksumAlgorithm,
    pub post_action: TaskPostAction,
}

impl AddDownloadForm {
    pub fn new(settings: &AppSettings, initial_url: Option<String>) -> Self {
        Self {
            editing_task_id: None,
            url: initial_url.unwrap_or_default(),
            probing: false,
            probe_result: None,
            file_name: String::new(),
            save_dir: settings.default_save_dir.clone(),
            category: DownloadCategory::Other,
            max_connections: settings.default_max_connections,
            speed_limit_mb_s: String::new(),
            queue_id: None,
            start_immediately: true,
            show_advanced: false,
            referer: String::new(),
            user_agent: settings.default_user_agent.clone().unwrap_or_default(),
            cookies: String::new(),
            auth_user: String::new(),
            auth_pass: String::new(),
            expected_checksum: String::new(),
            checksum_algo: ChecksumAlgorithm::Sha256,
            post_action: TaskPostAction::None,
        }
    }

    pub fn from_task(tk: &DownloadTaskSnapshot) -> Self {
        Self {
            editing_task_id: Some(tk.id.clone()),
            url: tk.url.clone(),
            probing: false,
            probe_result: None,
            file_name: tk.file_name.clone(),
            save_dir: tk.save_dir.clone(),
            category: tk.category,
            max_connections: tk.max_connections.max(1),
            speed_limit_mb_s: tk
                .speed_limit_bps
                .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
                .unwrap_or_default(),
            queue_id: tk.queue_id.clone(),
            start_immediately: false,
            show_advanced: false,
            referer: tk.referer.clone().unwrap_or_default(),
            user_agent: tk.user_agent.clone().unwrap_or_default(),
            cookies: String::new(),
            auth_user: String::new(),
            auth_pass: String::new(),
            expected_checksum: tk.expected_checksum.clone().unwrap_or_default(),
            checksum_algo: tk.checksum_algo.unwrap_or(ChecksumAlgorithm::Sha256),
            post_action: tk.post_action.unwrap_or(TaskPostAction::None),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DuplicatePromptState {
    pub req: AddDownloadRequest,
    pub existing_id: String,
    pub file_name: String,
    pub open_transfer: bool,
}

#[derive(Debug, Clone)]
pub struct RefreshUrlModalState {
    pub task_id: String,
    pub task_name: String,
    pub new_url: String,
    pub referer: String,
    pub cookies: String,
}

#[derive(Debug, Clone)]
pub struct CaptureSessionUi {
    pub capture_id: String,
    pub source: CaptureSource,
    pub url: String,
    pub page_url: Option<String>,
    pub tab_title: Option<String>,
    pub mode: CaptureMode,
    pub probing: bool,
    pub probe_result: Option<ProbeUrlResult>,
    pub media_probe: Option<MediaProbeResult>,
    pub selected_format_id: String,
    pub file_name: String,
    pub category: DownloadCategory,
    pub save_dir: String,
    pub max_connections: u16,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub sniffed_subtitles: Option<Vec<SniffedSubtitleHint>>,
    pub sync_rev: u64,
}

impl CaptureSessionUi {
    pub fn from_envelope(env: CapturedEventEnvelope, settings: &AppSettings) -> Self {
        let is_media = env.payload.is_media_stream.unwrap_or(false);
        let suggested = env
            .payload
            .file_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                env.payload
                    .url
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.split('?').next())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin")
                    .to_string()
            });
        let category = if is_media {
            DownloadCategory::Video
        } else {
            DownloadCategory::from_filename(&suggested)
        };
        let save_dir = settings
            .category_rules
            .iter()
            .find(|r| r.category == category)
            .map(|r| r.save_dir.clone())
            .unwrap_or_else(|| settings.default_save_dir.clone());
        Self {
            capture_id: env.capture_id,
            source: env.source,
            url: env.payload.url,
            page_url: env.payload.page_url,
            tab_title: env.payload.tab_title,
            mode: if is_media {
                CaptureMode::Media
            } else {
                CaptureMode::Direct
            },
            probing: false,
            probe_result: None,
            media_probe: None,
            selected_format_id: String::new(),
            file_name: suggested,
            category,
            save_dir,
            max_connections: settings.default_max_connections,
            referer: env.payload.referer,
            user_agent: env.payload.user_agent,
            cookies: env.payload.cookies,
            sniffed_subtitles: env.payload.sniffed_subtitles,
            sync_rev: 1,
        }
    }

    pub fn manual_blank(settings: &AppSettings, seed_url: Option<String>) -> Self {
        let url = seed_url.unwrap_or_default();
        let fname = if url.trim().is_empty() {
            String::new()
        } else {
            url.rsplit('/')
                .next()
                .and_then(|s| s.split('?').next())
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string()
        };
        let cat = if fname.is_empty() {
            DownloadCategory::Other
        } else {
            DownloadCategory::from_filename(&fname)
        };
        Self {
            capture_id: Uuid::new_v4().to_string(),
            source: CaptureSource::Manual,
            url,
            page_url: None,
            tab_title: None,
            mode: CaptureMode::Direct,
            probing: false,
            probe_result: None,
            media_probe: None,
            selected_format_id: String::new(),
            file_name: fname,
            category: cat,
            save_dir: settings.default_save_dir.clone(),
            max_connections: settings.default_max_connections,
            referer: None,
            user_agent: settings.default_user_agent.clone(),
            cookies: None,
            sniffed_subtitles: None,
            sync_rev: 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferMonitorState {
    pub task_id: String,
    pub pinned_on_top: bool,
    pub show_logs: bool,
    pub speed_sampler: SpeedHistorySampler,
    pub peak_bps: u64,
    pub auto_open_file: bool,
    pub auto_open_folder: bool,
    pub auto_close_on_complete: bool,
    pub completion_handled: bool,
}

impl TransferMonitorState {
    pub fn new(task_id: String, auto_close: bool, already_completed: bool) -> Self {
        Self {
            task_id,
            pinned_on_top: false,
            show_logs: false,
            speed_sampler: SpeedHistorySampler::new(60),
            peak_bps: 0,
            auto_open_file: false,
            auto_open_folder: false,
            auto_close_on_complete: auto_close,
            completion_handled: already_completed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaGrabberState {
    pub url: String,
    pub referer: String,
    pub cookies: String,
    pub sniffed_subtitles: Option<Vec<SniffedSubtitleHint>>,
    pub show_auth_drawer: bool,
    pub probing: bool,
    pub probe_result: Option<MediaProbeResult>,
    pub format_filter: MediaFormatFilter,
    pub selected_format_id: String,
    pub selected_playlist_indices: HashSet<usize>,
    pub selected_audio_ids: HashSet<String>,
    pub selected_subtitle_ids: HashSet<String>,
    pub bilingual_srt_enabled: bool,
    pub standalone_mode: String, // "muxed" | "audio_only" | "subtitle_only"
    pub output_container: String, // "mkv" | "mp4" | "m4a" | "mp3" | "srt"
    pub embed_chapters: bool,
    pub save_dir: String,
    pub installing_ytdlp: bool,
    pub installing_ffmpeg: bool,
    pub sync_rev: u64,
}

impl MediaGrabberState {
    pub fn new(default_dir: &str) -> Self {
        Self {
            url: String::new(),
            referer: String::new(),
            cookies: String::new(),
            sniffed_subtitles: None,
            show_auth_drawer: false,
            probing: false,
            probe_result: None,
            format_filter: MediaFormatFilter::All,
            selected_format_id: String::new(),
            selected_playlist_indices: HashSet::new(),
            selected_audio_ids: HashSet::new(),
            selected_subtitle_ids: HashSet::new(),
            bilingual_srt_enabled: true,
            standalone_mode: "muxed".to_string(),
            output_container: "mkv".to_string(),
            embed_chapters: true,
            save_dir: default_dir.to_string(),
            installing_ytdlp: false,
            installing_ffmpeg: false,
            sync_rev: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatchItemRow {
    pub item: BatchPreviewItem,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct BatchDownloadState {
    pub pattern: String,
    pub referer: String,
    pub cookies: String,
    pub save_dir: String,
    pub category: DownloadCategory,
    pub start_immediately: bool,
    pub items: Vec<BatchItemRow>,
}

impl BatchDownloadState {
    pub fn new(default_dir: &str) -> Self {
        Self {
            pattern: String::new(),
            referer: String::new(),
            cookies: String::new(),
            save_dir: default_dir.to_string(),
            category: DownloadCategory::Other,
            start_immediately: true,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueFormState {
    pub id: String,
    pub name: String,
    pub max_concurrent: u16,
    pub speed_limit_kb_s: String,
    pub enabled_schedule: bool,
    pub start_time: String,
    pub stop_time: String,
    pub active_days: [bool; 7],
    pub post_action: PostQueueAction,
}

impl QueueFormState {
    pub fn from_queue(q: &DownloadQueue) -> Self {
        let mut days = [false; 7];
        for &d in &q.active_days {
            if (d as usize) < 7 {
                days[d as usize] = true;
            }
        }
        Self {
            id: q.id.clone(),
            name: q.name.clone(),
            max_concurrent: q.max_concurrent,
            speed_limit_kb_s: q
                .speed_limit_bps
                .map(|b| (b / 1024).to_string())
                .unwrap_or_default(),
            enabled_schedule: q.enabled_schedule,
            start_time: q.start_time.clone().unwrap_or_else(|| "00:00".to_string()),
            stop_time: q.stop_time.clone().unwrap_or_else(|| "06:00".to_string()),
            active_days: days,
            post_action: q.post_action,
        }
    }

    pub fn to_queue(&self, existing: Option<&DownloadQueue>) -> DownloadQueue {
        let speed_limit_bps = self
            .speed_limit_kb_s
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|&kb| kb > 0)
            .map(|kb| kb.saturating_mul(1024));
        let active_days: Vec<u8> = self
            .active_days
            .iter()
            .enumerate()
            .filter_map(|(i, &on)| on.then_some(i as u8))
            .collect();
        DownloadQueue {
            id: self.id.clone(),
            name: self.name.clone(),
            max_concurrent: self.max_concurrent.clamp(1, 16),
            speed_limit_bps,
            start_time: Some(self.start_time.trim().to_string()).filter(|s| !s.is_empty()),
            stop_time: Some(self.stop_time.trim().to_string()).filter(|s| !s.is_empty()),
            active_days,
            enabled_schedule: self.enabled_schedule,
            post_action: self.post_action,
            is_running: existing.map(|q| q.is_running).unwrap_or(false),
            task_ids: existing.map(|q| q.task_ids.clone()).unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChecksumModalState {
    pub task_id: String,
    pub task_name: String,
    pub algo: ChecksumAlgorithm,
    pub expected_input: String,
    pub computing: bool,
    pub result: Option<ChecksumVerifyResult>,
}

#[derive(Debug, Clone)]
pub struct DeleteConfirmState {
    pub task_ids: Vec<String>,
    pub delete_files: bool,
}

#[derive(Debug, Clone)]
pub struct SettingsInputs {
    pub min_split_mb: String,
    pub auto_capture_mb: String,
    pub max_retries: String,
    pub connect_timeout: String,
    pub read_timeout: String,
    pub default_ua: String,
    pub global_limit_mb_s: String,
    pub bw_enabled: bool,
    pub bw_start: String,
    pub bw_stop: String,
    pub bw_limit_mb_s: String,
    pub bw_days: [bool; 7],
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_user: String,
    pub proxy_pass: String,
    pub proxy_bypass: String,
    pub rpc_port: String,
    pub category_exts: HashMap<DownloadCategory, String>,
    pub site_domain: String,
    pub site_user: String,
    pub site_pass: String,
}

impl SettingsInputs {
    pub fn from_settings(s: &AppSettings) -> Self {
        let mut bw_days = [true; 7];
        let (bw_enabled, bw_start, bw_stop, bw_limit_mb_s) =
            if let Some(ref bw) = s.bandwidth_schedule {
                bw_days = [false; 7];
                for &d in &bw.active_days {
                    if (d as usize) < 7 {
                        bw_days[d as usize] = true;
                    }
                }
                (
                    bw.enabled,
                    bw.start_time.clone(),
                    bw.stop_time.clone(),
                    bw.scheduled_speed_limit_bps
                        .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
                        .unwrap_or_default(),
                )
            } else {
                (
                    false,
                    "09:00".to_string(),
                    "18:00".to_string(),
                    "5.0".to_string(),
                )
            };

        let mut category_exts = HashMap::new();
        for rule in &s.category_rules {
            category_exts.insert(rule.category, rule.extensions.join(", "));
        }

        Self {
            min_split_mb: format!("{:.1}", s.min_split_size_bytes as f64 / (1024.0 * 1024.0)),
            auto_capture_mb: format!(
                "{:.1}",
                s.auto_capture_min_size_bytes as f64 / (1024.0 * 1024.0)
            ),
            max_retries: s.max_retries.to_string(),
            connect_timeout: s.connect_timeout_secs.to_string(),
            read_timeout: s.read_timeout_secs.to_string(),
            default_ua: s.default_user_agent.clone().unwrap_or_default(),
            global_limit_mb_s: s
                .global_speed_limit_bps
                .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
                .unwrap_or_default(),
            bw_enabled,
            bw_start,
            bw_stop,
            bw_limit_mb_s,
            bw_days,
            proxy_host: s.proxy.host.clone(),
            proxy_port: s.proxy.port.to_string(),
            proxy_user: s.proxy.username.clone().unwrap_or_default(),
            proxy_pass: s.proxy.password.clone().unwrap_or_default(),
            proxy_bypass: s.proxy.bypass.join(", "),
            rpc_port: s.rpc_port.to_string(),
            category_exts,
            site_domain: String::new(),
            site_user: String::new(),
            site_pass: String::new(),
        }
    }
}

/// Normalizes wildcard numeric/alpha ranges supporting BOTH `[01..20]` (`..` syntax)
/// AND `[01-20]` (`-` syntax) with optional `:step` before delegating to `min_core::engine::batch`.
pub fn normalize_batch_pattern(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel_close) = raw[i + 1..].find(']')
        {
            let inner = &raw[i + 1..i + 1 + rel_close];
            if let Some(pos) = inner.find("..") {
                let left = &inner[..pos];
                let right = &inner[pos + 2..];
                let (right_end, step_suffix) = match right.split_once(':') {
                    Some((r, s)) => (r, Some(s)),
                    None => (right, None),
                };
                let valid_nums = !left.is_empty()
                    && !right_end.is_empty()
                    && left.chars().all(|c| c.is_ascii_digit())
                    && right_end.chars().all(|c| c.is_ascii_digit());
                let valid_alpha = left.len() == 1
                    && right_end.len() == 1
                    && ((left.chars().all(|c| c.is_ascii_lowercase())
                        && right_end.chars().all(|c| c.is_ascii_lowercase()))
                        || (left.chars().all(|c| c.is_ascii_uppercase())
                            && right_end.chars().all(|c| c.is_ascii_uppercase())));
                if valid_nums || valid_alpha {
                    out.push('[');
                    out.push_str(left);
                    out.push('-');
                    out.push_str(right_end);
                    if let Some(step) = step_suffix {
                        out.push(':');
                        out.push_str(step);
                    }
                    out.push(']');
                    i += rel_close + 2;
                    continue;
                }
            }
        }
        if let Some(ch) = raw[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Expands wildcard URL patterns supporting both `[01..05]` and `[01-05]`, multi-URL lines,
/// and alphabetic `[a..z]` / `[a-z]` ranges.
pub fn expand_batch_urls(
    pattern: &str,
    referer: Option<String>,
) -> anyhow::Result<Vec<BatchPreviewItem>> {
    let normalized = normalize_batch_pattern(pattern);
    expand_batch_pattern(&BatchExpandRequest {
        pattern: normalized,
        referer,
    })
}

/// Verifies a computed hex digest against an optional expected hash string (supporting
/// optional prefixes like `sha256:`, `md5:`, `blake3:`, case-insensitive).
#[cfg(test)]
pub fn verify_checksum_strings(
    computed_hex: &str,
    expected_raw: &str,
) -> anyhow::Result<Option<bool>> {
    let trimmed = expected_raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let (_, clean_expected) = parse_expected_checksum(trimmed)?;
    Ok(Some(computed_hex.trim().eq_ignore_ascii_case(&clean_expected)))
}

pub struct DownloaderStore {
    pub core: Option<Arc<CoreRuntime>>,
    worker_handle: Option<tokio::runtime::Handle>,
    _fallback_rt: Option<tokio::runtime::Runtime>,
    event_tx: mpsc::UnboundedSender<AsyncEvent>,
    event_rx: mpsc::UnboundedReceiver<AsyncEvent>,
    tray: Option<TrayController>,

    // Theme & Optics (Aether Studio Pro · Velocity Azure)
    pub theme_mode: ThemeMode,
    pub backdrop_pref: BackdropPreference,
    pub backdrop_status: BackdropStatus,
    pub mood: Option<MoodId>,
    pub is_vi: bool,

    // Navigation & Table State
    pub active_view: FilterView,
    pub status_filter: StatusFilter,
    pub category_filter: Option<DownloadCategory>,
    pub search_bar_open: bool,
    pub sort_col: SortColumn,
    pub sort_asc: bool,
    pub search_query: String,
    pub checked_ids: HashSet<String>,
    pub selected_task_id: Option<String>,
    pub inspector_open: bool,
    pub inspector_logs_tab: bool,

    // Real Core Tasks & Logs (Zero Fake Data)
    pub real_tasks: Vec<DownloadTaskSnapshot>,
    pub task_logs: HashMap<String, Vec<ConnectionLogEntry>>,

    // Queues, Settings, RPC, Tools
    pub queues: Vec<DownloadQueue>,
    pub queue_form: Option<QueueFormState>,
    pub settings: AppSettings,
    pub settings_inputs: SettingsInputs,
    pub settings_tab: SettingsTab,
    pub rpc_status: RpcBridgeStatus,
    pub bin_status: BinaryToolStatus,
    pub ext_dir: Option<String>,
    pub disk_free_bytes: Option<u64>,
    pub power_countdown: Option<PowerCountdownPayload>,
    pub rpc_events: Vec<String>,

    // Telemetry Samplers
    pub total_speed_bps: u64,
    pub peak_speed_bps: u64,
    pub active_task_count: usize,
    pub global_speed_sampler: SpeedHistorySampler,

    // Sub-Workspaces & Modals
    pub quick_url: String,
    pub quick_probing: bool,
    pub quick_probe_result: Option<ProbeUrlResult>,
    pub media: MediaGrabberState,
    pub batch: BatchDownloadState,
    pub add_modal: Option<AddDownloadForm>,
    pub duplicate_modal: Option<DuplicatePromptState>,
    pub refresh_url_modal: Option<RefreshUrlModalState>,
    pub delete_modal: Option<DeleteConfirmState>,
    pub checksum_modal: Option<ChecksumModalState>,
    pub update_modal_open: bool,
    pub command_palette_open: bool,
    pub command_palette_idx: usize,
    pub context_menu_task_id: Option<String>,
    pub modal_sync_rev: u64,

    // Multi-Window Registries (all 4 WindowRoles)
    pub capture_sessions: HashMap<String, CaptureSessionUi>,
    pub transfer_monitors: HashMap<String, TransferMonitorState>,
    pub dropzone_open: bool,
    pub pending_windows: Vec<PendingWindowRequest>,
    pub shutting_down: bool,

    // Ed25519 Auto-Updater
    pub update_info: Option<UpdateInfo>,
    pub update_checking: bool,
    pub update_installing: bool,
    pub update_progress: Option<UpdateProgressEvent>,
    pub update_error: Option<String>,

    // Toast Notification
    pub toast: Option<(String, bool)>,
    pub toast_ticks_left: u32,
}

impl DownloaderStore {
    /// Boots the full live `DownloaderStore` wired to `min_core::runtime::CoreRuntime`
    /// (SQLite WAL, DownloadManager, MediaEngine, QueueScheduler, MV3 RPC Server, Clipboard Watcher)
    /// and Windows System Tray.
    pub fn new() -> Self {
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        // Wire CoreRuntime host callback -> AsyncEvent channel
        let cb_tx = event_tx.clone();
        let event_cb: min_core::runtime::HostEventCallback = Arc::new(move |ev_name, payload| {
            match ev_name {
                events::TELEMETRY => {
                    if let Ok(frame) = serde_json::from_str::<TelemetryFrame>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::Telemetry(frame));
                    }
                }
                events::INTERCEPT_DOWNLOAD => {
                    if let Ok(env) = serde_json::from_str::<CapturedEventEnvelope>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::Intercepted(Box::new(env)));
                    }
                }
                events::INTERCEPT_BATCH => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&payload) {
                        let added = val["addedCount"].as_u64().unwrap_or(0) as usize;
                        let skipped = val["skippedCount"].as_u64().unwrap_or(0) as usize;
                        let _ = cb_tx.send(AsyncEvent::InterceptBatch { added, skipped });
                    }
                }
                events::SHOW_WINDOW => {
                    let _ = cb_tx.send(AsyncEvent::ShowMainWindow);
                }
                events::TASK_COMPLETED => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&payload) {
                        let file_name = val["fileName"].as_str().unwrap_or("file").to_string();
                        let _ = cb_tx.send(AsyncEvent::TaskCompleted { file_name });
                    }
                }
                events::POWER_COUNTDOWN => {
                    if let Ok(pc) = serde_json::from_str::<PowerCountdownPayload>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::PowerCountdown(pc));
                    }
                }
                events::QUEUE_COMPLETED => {
                    if let Ok(qc) = serde_json::from_str::<QueueCompletedPayload>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::QueueCompleted(qc));
                    }
                }
                events::UPDATE_AVAILABLE => {
                    if let Ok(info) = serde_json::from_str::<UpdateInfo>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::UpdateAvailable(info));
                    }
                }
                events::UPDATE_PROGRESS => {
                    if let Ok(prog) = serde_json::from_str::<UpdateProgressEvent>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::UpdateProgress(prog));
                    }
                }
                events::SETTINGS_CHANGED => {
                    if let Ok(st) = serde_json::from_str::<AppSettings>(&payload) {
                        let _ = cb_tx.send(AsyncEvent::SettingsChanged(Box::new(st)));
                    }
                }
                _ => {}
            }
        });

        let (core, boot_error) = match CoreRuntime::start(
            CoreInitConfig {
                db_path: None,
                app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
                enable_rpc: Some(true),
                enable_clipboard: Some(true),
                enable_telemetry: Some(true),
            },
            event_cb,
        ) {
            Ok(rt) => (Some(Arc::new(rt)), None),
            Err(err) => {
                tracing::error!("CoreRuntime startup error: {err}");
                (None, Some(err.to_string()))
            }
        };

        // Reuse CoreRuntime's Tokio runtime handle; only create a lightweight fallback if core failed.
        let mut _fallback_rt = None;
        let worker_handle = core.as_ref().and_then(|c| c.tokio_handle()).or_else(|| {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .ok()?;
            let handle = rt.handle().clone();
            _fallback_rt = Some(rt);
            Some(handle)
        });

        // Start native Win32 System Tray forwarding actions into AsyncEvent channel
        let (tray_tx, mut tray_rx) = mpsc::unbounded_channel();
        let tray = TrayController::start(tray_tx);
        if let Some(ref handle) = worker_handle {
            let fwd_tx = event_tx.clone();
            handle.spawn(async move {
                while let Some(act) = tray_rx.recv().await {
                    let _ = fwd_tx.send(AsyncEvent::Tray(act));
                }
            });
        }

        let settings = core
            .as_ref()
            .map(|c| c.manager.get_settings())
            .unwrap_or_default();
        let real_tasks = core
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
                error: boot_error.clone(),
            });
        let ext_dir = core.as_ref().and_then(|c| c.get_extension_install_dir());
        let disk_free_bytes = core.as_ref().and_then(|c| c.get_disk_free_bytes(None));

        let is_vi = !settings.language.eq_ignore_ascii_case("en");
        let theme_mode = parse_theme_mode(settings.ui_theme_mode.as_deref());
        let backdrop_pref = parse_backdrop_pref(settings.ui_blur_mode.as_deref());
        let selected_task_id = real_tasks.first().map(|t| t.id.clone());

        let queue_form = queues.first().map(QueueFormState::from_queue);
        let media = MediaGrabberState::new(&settings.default_save_dir);
        let batch = BatchDownloadState::new(&settings.default_save_dir);
        let settings_inputs = SettingsInputs::from_settings(&settings);

        let mut rpc_events = Vec::new();
        if let Some(ref err) = rpc_status.error {
            rpc_events.push(format!("RPC bind warning (:{}) — {err}", rpc_status.configured_port));
        } else if rpc_status.running {
            rpc_events.push(format!(
                "MV3 RPC Bridge online on 127.0.0.1:{}",
                rpc_status.bound_port.unwrap_or(rpc_status.configured_port)
            ));
        }

        // Kick off initial async binary tools probe, RPC status sync & optional auto-update check
        if let (Some(c), Some(handle)) = (core.as_ref(), worker_handle.as_ref()) {
            let c_bin = Arc::clone(c);
            let tx_bin = event_tx.clone();
            let auto_check = settings.auto_check_updates;
            handle.spawn(async move {
                let status = c_bin.get_binary_tools_status().await;
                let _ = tx_bin.send(AsyncEvent::BinaryStatusLoaded(status));
                tokio::time::sleep(Duration::from_millis(300)).await;
                let _ = tx_bin.send(AsyncEvent::RefreshRpcStatus(c_bin.rpc.status()));
                if auto_check {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    let res = c_bin.check_for_update(false).await.map_err(|e| e.to_string());
                    let _ = tx_bin.send(AsyncEvent::UpdateChecked(res, false));
                }
            });
        }

        let toast = boot_error.map(|e| (format!("Core startup error: {e}"), true));
        let toast_ticks_left = if toast.is_some() { 80 } else { 0 };

        Self {
            core,
            worker_handle,
            _fallback_rt,
            event_tx,
            event_rx,
            tray,
            theme_mode,
            backdrop_pref,
            backdrop_status: BackdropStatus::AcrylicActive,
            mood: None,
            is_vi,
            active_view: FilterView::All,
            status_filter: StatusFilter::All,
            category_filter: None,
            search_bar_open: false,
            sort_col: SortColumn::Date,
            sort_asc: false,
            search_query: String::new(),
            checked_ids: HashSet::new(),
            selected_task_id,
            inspector_open: true,
            inspector_logs_tab: false,
            real_tasks,
            task_logs: HashMap::new(),
            queues,
            queue_form,
            settings,
            settings_inputs,
            settings_tab: SettingsTab::Engine,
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
            disk_free_bytes,
            power_countdown: None,
            rpc_events,
            total_speed_bps: 0,
            peak_speed_bps: 0,
            active_task_count: 0,
            global_speed_sampler: SpeedHistorySampler::new(60),
            quick_url: String::new(),
            quick_probing: false,
            quick_probe_result: None,
            media,
            batch,
            add_modal: None,
            duplicate_modal: None,
            refresh_url_modal: None,
            delete_modal: None,
            checksum_modal: None,
            update_modal_open: false,
            command_palette_open: false,
            command_palette_idx: 0,
            context_menu_task_id: None,
            modal_sync_rev: 1,
            capture_sessions: HashMap::new(),
            transfer_monitors: HashMap::new(),
            dropzone_open: false,
            pending_windows: Vec::new(),
            shutting_down: false,
            update_info: None,
            update_checking: false,
            update_installing: false,
            update_progress: None,
            update_error: None,
            toast,
            toast_ticks_left,
        }
    }

    pub fn event_sender(&self) -> mpsc::UnboundedSender<AsyncEvent> {
        self.event_tx.clone()
    }

    fn spawn_bg<F>(&self, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        if let Some(ref handle) = self.worker_handle {
            handle.spawn(fut);
        }
    }

    /// Lightweight offline constructor for deterministic unit tests (no OS tray / no SQLite disk I/O).
    #[cfg(test)]
    pub fn new_for_test(tasks: Vec<DownloadTaskSnapshot>) -> Self {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let handle = rt.handle().clone();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let settings = AppSettings::default();
        let selected_task_id = tasks.first().map(|t| t.id.clone());
        let media = MediaGrabberState::new(&settings.default_save_dir);
        let batch = BatchDownloadState::new(&settings.default_save_dir);
        let settings_inputs = SettingsInputs::from_settings(&settings);
        let default_queue = DownloadQueue {
            id: "main-queue".into(),
            name: "Main Queue".into(),
            max_concurrent: 4,
            speed_limit_bps: Some(10 * 1024 * 1024),
            start_time: Some("00:00".into()),
            stop_time: Some("06:00".into()),
            active_days: vec![1, 2, 3, 4, 5],
            enabled_schedule: true,
            post_action: PostQueueAction::Sleep,
            is_running: false,
            task_ids: vec![],
        };
        let queue_form = Some(QueueFormState::from_queue(&default_queue));

        Self {
            core: None,
            worker_handle: Some(handle),
            _fallback_rt: Some(rt),
            event_tx,
            event_rx,
            tray: None,
            theme_mode: ThemeMode::VisionGlass,
            backdrop_pref: BackdropPreference::Win11Acrylic,
            backdrop_status: BackdropStatus::AcrylicActive,
            mood: None,
            is_vi: true,
            active_view: FilterView::All,
            status_filter: StatusFilter::All,
            category_filter: None,
            search_bar_open: false,
            sort_col: SortColumn::Date,
            sort_asc: false,
            search_query: String::new(),
            checked_ids: HashSet::new(),
            selected_task_id,
            inspector_open: true,
            inspector_logs_tab: false,
            real_tasks: tasks,
            task_logs: HashMap::new(),
            queues: vec![default_queue],
            queue_form,
            settings,
            settings_inputs,
            settings_tab: SettingsTab::Engine,
            rpc_status: RpcBridgeStatus {
                running: true,
                bound_port: Some(46890),
                configured_port: 46890,
                error: None,
            },
            bin_status: BinaryToolStatus {
                ffmpeg_available: true,
                ffmpeg_path: Some("ffmpeg".into()),
                ffmpeg_version: Some("7.1".into()),
                ytdlp_available: true,
                ytdlp_path: Some("yt-dlp".into()),
                ytdlp_version: Some("2026.12".into()),
            },
            ext_dir: None,
            disk_free_bytes: Some(256 * 1024 * 1024 * 1024),
            power_countdown: None,
            rpc_events: Vec::new(),
            total_speed_bps: 0,
            peak_speed_bps: 0,
            active_task_count: 0,
            global_speed_sampler: SpeedHistorySampler::new(60),
            quick_url: String::new(),
            quick_probing: false,
            quick_probe_result: None,
            media,
            batch,
            add_modal: None,
            duplicate_modal: None,
            refresh_url_modal: None,
            delete_modal: None,
            checksum_modal: None,
            update_modal_open: false,
            command_palette_open: false,
            command_palette_idx: 0,
            context_menu_task_id: None,
            modal_sync_rev: 1,
            capture_sessions: HashMap::new(),
            transfer_monitors: HashMap::new(),
            dropzone_open: false,
            pending_windows: Vec::new(),
            shutting_down: false,
            update_info: None,
            update_checking: false,
            update_installing: false,
            update_progress: None,
            update_error: None,
            toast: None,
            toast_ticks_left: 0,
        }
    }

    pub fn theme(&self) -> AetherTheme {
        AetherTheme::resolve(
            AppId::MinDownloader,
            self.theme_mode,
            self.mood,
            self.backdrop_status,
        )
    }

    pub fn sync_window_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.backdrop_status = apply_window_backdrop(self.theme_mode, self.backdrop_pref, window);
        let t = self.theme();
        apply_gpui_theme(&t, Some(window), cx);
        self.pending_windows
            .push(PendingWindowRequest::SyncThemeAllWindows);
        cx.notify();
    }

    pub fn active_tasks_source(&self) -> &[DownloadTaskSnapshot] {
        &self.real_tasks
    }

    pub fn find_task(&self, id: &str) -> Option<&DownloadTaskSnapshot> {
        self.real_tasks.iter().find(|t| t.id == id)
    }

    pub fn selected_task(&self) -> Option<&DownloadTaskSnapshot> {
        self.selected_task_id
            .as_deref()
            .and_then(|id| self.find_task(id))
            .or_else(|| self.real_tasks.first())
    }

    pub fn failed_task_count(&self) -> usize {
        self.real_tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count()
    }

    pub fn queue_name_for(&self, queue_id: Option<&str>) -> Option<&str> {
        let qid = queue_id?;
        self.queues
            .iter()
            .find(|q| q.id == qid)
            .map(|q| q.name.as_str())
    }

    pub fn visible_tasks(&self) -> Vec<&DownloadTaskSnapshot> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut list: Vec<&DownloadTaskSnapshot> = self
            .real_tasks
            .iter()
            .filter(|tk| match self.active_view {
                FilterView::Active => {
                    is_active_status(tk.status) || tk.status == TaskStatus::Queued
                }
                FilterView::Completed => tk.status == TaskStatus::Completed,
                _ => true,
            })
            .filter(|tk| match self.status_filter {
                StatusFilter::All => true,
                StatusFilter::Downloading => is_active_status(tk.status),
                StatusFilter::Paused => tk.status == TaskStatus::Paused,
                StatusFilter::Queued => tk.status == TaskStatus::Queued,
                StatusFilter::Completed => tk.status == TaskStatus::Completed,
                StatusFilter::Failed => tk.status == TaskStatus::Failed,
            })
            .filter(|tk| {
                self.category_filter
                    .map(|cat| tk.category == cat)
                    .unwrap_or(true)
            })
            .filter(|tk| {
                q.is_empty()
                    || tk.file_name.to_ascii_lowercase().contains(&q)
                    || tk.url.to_ascii_lowercase().contains(&q)
            })
            .collect();

        list.sort_by(|a, b| {
            let ord = match self.sort_col {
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
                SortColumn::Eta => a
                    .eta_seconds
                    .unwrap_or(u64::MAX)
                    .cmp(&b.eta_seconds.unwrap_or(u64::MAX)),
                SortColumn::Date => a.created_at_ms.cmp(&b.created_at_ms),
            };
            if self.sort_asc { ord } else { ord.reverse() }
        });
        list
    }

    pub fn set_sort(&mut self, col: SortColumn, cx: &mut Context<Self>) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = col == SortColumn::Name;
        }
        cx.notify();
    }

    pub fn toggle_sidebar_category(
        &mut self,
        cat: Option<DownloadCategory>,
        cx: &mut Context<Self>,
    ) {
        if self.category_filter == cat {
            self.category_filter = None;
        } else {
            self.category_filter = cat;
        }
        if !self.active_view.is_table_view() {
            self.active_view = FilterView::All;
        }
        cx.notify();
    }

    pub fn category_counts_all(&self) -> [(DownloadCategory, usize); 6] {
        let mut counts = [
            (DownloadCategory::Video, 0usize),
            (DownloadCategory::Compressed, 0usize),
            (DownloadCategory::Programs, 0usize),
            (DownloadCategory::Music, 0usize),
            (DownloadCategory::Documents, 0usize),
            (DownloadCategory::Other, 0usize),
        ];
        for tk in &self.real_tasks {
            for (cat, cnt) in &mut counts {
                if *cat == tk.category {
                    *cnt += 1;
                    break;
                }
            }
        }
        counts
    }

    pub fn cycle_global_speed_limit(&mut self, cx: &mut Context<Self>) {
        let presets: [Option<u64>; 4] = [
            None,
            Some(5 * 1024 * 1024),
            Some(25 * 1024 * 1024),
            Some(100 * 1024 * 1024),
        ];
        let current = if self.settings.speed_limiter_enabled {
            self.settings.global_speed_limit_bps
        } else {
            None
        };
        let next_idx = presets
            .iter()
            .position(|&p| p == current)
            .map(|i| (i + 1) % presets.len())
            .unwrap_or(1);
        let next = presets[next_idx];
        self.settings.speed_limiter_enabled = next.is_some();
        self.settings.global_speed_limit_bps = next;
        self.settings_inputs.global_limit_mb_s = next
            .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
            .unwrap_or_default();
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        self.save_settings(cx);
    }

    pub fn show_toast(
        &mut self,
        message: impl Into<String>,
        is_error: bool,
        cx: &mut Context<Self>,
    ) {
        self.toast = Some((message.into(), is_error));
        self.toast_ticks_left = 45;
        cx.notify();
    }

    pub fn global_throughput(&self) -> ThroughputStats {
        let samples = self.global_speed_sampler.as_vec();
        ThroughputStats::compute(self.total_speed_bps, self.peak_speed_bps, &samples)
    }

    pub fn aggregate_progress(&self) -> f32 {
        let mut done: u128 = 0;
        let mut total: u128 = 0;
        for t in &self.real_tasks {
            if is_active_status(t.status) {
                done += t.downloaded_bytes as u128;
                total += t.total_bytes.unwrap_or(t.downloaded_bytes) as u128;
            }
        }
        if total == 0 {
            0.0
        } else {
            (done as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn open_add_modal(&mut self, initial_url: Option<String>, cx: &mut Context<Self>) {
        self.add_modal = Some(AddDownloadForm::new(&self.settings, initial_url));
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn open_edit_task_modal(&mut self, tk: &DownloadTaskSnapshot, cx: &mut Context<Self>) {
        self.add_modal = Some(AddDownloadForm::from_task(tk));
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn open_refresh_url_modal(&mut self, task_id: String, cx: &mut Context<Self>) {
        let Some(tk) = self.find_task(&task_id).cloned() else {
            return;
        };
        self.refresh_url_modal = Some(RefreshUrlModalState {
            task_id: tk.id,
            task_name: tk.file_name,
            new_url: tk.url,
            referer: tk.referer.unwrap_or_default(),
            cookies: String::new(),
        });
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn submit_refresh_url(
        &mut self,
        new_url: String,
        referer: String,
        cookies: String,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = self.refresh_url_modal.take() else {
            return;
        };
        let clean_url = new_url.trim().to_string();
        if clean_url.is_empty() {
            self.show_toast(
                if self.is_vi {
                    "URL mới không được để trống."
                } else {
                    "New URL must not be empty."
                },
                true,
                cx,
            );
            return;
        }
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            let tid = modal.task_id;
            let ref_opt = Some(referer.trim().to_string()).filter(|s| !s.is_empty());
            let ck_opt = Some(cookies.trim().to_string()).filter(|s| !s.is_empty());
            self.spawn_bg(async move {
                let ev = match c.refresh_task_url(&tid, clean_url, ck_opt, ref_opt).await {
                    Ok(snap) => AsyncEvent::Toast {
                        message: if is_vi {
                            format!("Đã cập nhật URL & tiếp tục tải: {}", snap.file_name)
                        } else {
                            format!("Refreshed URL & resumed: {}", snap.file_name)
                        },
                        is_error: false,
                    },
                    Err(e) => AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    },
                };
                let _ = tx.send(ev);
            });
        }
        cx.notify();
    }

    pub fn request_graceful_exit(&mut self, cx: &mut Context<Self>) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        if let Some(ref mut tray) = self.tray {
            tray.shutdown();
        }
        if let Some(ref c) = self.core {
            let c_shut = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                c_shut.shutdown_gracefully_async().await;
                let _ = tx.send(AsyncEvent::ShutdownComplete);
            });
        } else {
            self.pending_windows.push(PendingWindowRequest::QuitApp);
        }
        cx.notify();
    }

    /// Periodic UI tick (called every ~100ms): drains `AsyncEvent`s from `CoreRuntime` & Tray
    /// and expires temporary toast banners.
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;

        while let Ok(ev) = self.event_rx.try_recv() {
            dirty = true;
            self.handle_async_event(ev);
        }

        if self.toast_ticks_left > 0 {
            self.toast_ticks_left -= 1;
            if self.toast_ticks_left == 0 {
                self.toast = None;
                dirty = true;
            }
        }

        if dirty {
            cx.notify();
        }
    }

    fn refresh_disk_free_async(&self) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let bytes = tokio::task::spawn_blocking(move || c.get_disk_free_bytes(None))
                    .await
                    .ok()
                    .flatten();
                let _ = tx.send(AsyncEvent::DiskFreeUpdated(bytes));
            });
        }
    }

    fn push_rpc_event(&mut self, msg: String) {
        self.rpc_events.push(msg);
        if self.rpc_events.len() > 24 {
            self.rpc_events.remove(0);
        }
    }

    fn handle_async_event(&mut self, ev: AsyncEvent) {
        match ev {
            AsyncEvent::ShowMainWindow => {
                self.pending_windows.push(PendingWindowRequest::FocusMain);
            }
            AsyncEvent::ShutdownComplete => {
                self.pending_windows.push(PendingWindowRequest::QuitApp);
            }
            AsyncEvent::Telemetry(frame) => {
                self.real_tasks = frame.tasks;
                self.total_speed_bps = frame.total_download_speed_bps;
                self.peak_speed_bps = self.peak_speed_bps.max(frame.total_download_speed_bps);
                self.active_task_count = frame.active_task_count;
                let now = Instant::now();
                self.global_speed_sampler
                    .record(frame.total_download_speed_bps, now);

                // Prune checked_ids for deleted tasks
                self.checked_ids
                    .retain(|id| self.real_tasks.iter().any(|t| &t.id == id));

                if self.real_tasks.is_empty() {
                    self.selected_task_id = None;
                } else if self.selected_task_id.is_none()
                    || !self
                        .real_tasks
                        .iter()
                        .any(|t| Some(t.id.as_str()) == self.selected_task_id.as_deref())
                {
                    self.selected_task_id = self.real_tasks.first().map(|t| t.id.clone());
                }

                // Sync active TransferMonitorState samplers AND auto-actions on completion
                let mut open_files: Vec<String> = Vec::new();
                let mut open_folders: Vec<String> = Vec::new();
                let mut close_windows: Vec<String> = Vec::new();

                for mon in self.transfer_monitors.values_mut() {
                    if let Some(tk) = self.real_tasks.iter().find(|t| t.id == mon.task_id) {
                        mon.peak_bps = mon.peak_bps.max(tk.speed_bps);
                        mon.speed_sampler.record(tk.speed_bps, now);
                        if tk.status == TaskStatus::Completed && !mon.completion_handled {
                            mon.completion_handled = true;
                            if mon.auto_open_file {
                                open_files.push(tk.id.clone());
                            }
                            if mon.auto_open_folder {
                                open_folders.push(tk.id.clone());
                            }
                            if mon.auto_close_on_complete {
                                close_windows.push(tk.id.clone());
                            }
                        } else if tk.status != TaskStatus::Completed {
                            mon.completion_handled = false;
                        }
                    }
                }

                for tid in open_files {
                    self.open_task_file_internal(tid);
                }
                for tid in open_folders {
                    self.open_task_folder_internal(tid);
                }
                for tid in close_windows {
                    self.pending_windows
                        .push(PendingWindowRequest::CloseTransfer(tid));
                }

                if let Some(ref tray) = self.tray {
                    let tip = if self.active_task_count > 0 {
                        format!(
                            "MinDownloader GPUI · {} ({} active)",
                            format_speed_compact(self.total_speed_bps),
                            self.active_task_count
                        )
                    } else {
                        "MinDownloader GPUI · Ready".to_string()
                    };
                    tray.set_tooltip(&tip);
                }

                for (tid, logs) in frame.recent_logs {
                    self.task_logs.insert(tid, logs);
                }
            }
            AsyncEvent::Intercepted(env) => {
                self.push_rpc_event(format!(
                    "[{:?}] {}",
                    env.source,
                    truncate_middle(&env.payload.url, 52)
                ));
                if let Some(task_id) = env.quick_start_task_id {
                    self.selected_task_id = Some(task_id.clone());
                    if self.settings.auto_open_transfer_window_manual {
                        self.request_open_transfer_window(task_id);
                    }
                    self.toast = Some((
                        if self.is_vi {
                            "Đã tự động bắt & khởi chạy tác vụ tải mới!".into()
                        } else {
                            "Auto-captured & started download!".into()
                        },
                        false,
                    ));
                    self.toast_ticks_left = 40;
                } else {
                    let cid = env.capture_id.clone();
                    let ui = CaptureSessionUi::from_envelope(*env, &self.settings);
                    self.capture_sessions.insert(cid.clone(), ui);
                    self.pending_windows
                        .push(PendingWindowRequest::OpenCapture(cid));
                }
            }
            AsyncEvent::InterceptBatch { added, skipped } => {
                self.push_rpc_event(format!("Batch RPC: +{added} queued ({skipped} skipped)"));
                self.toast = Some((
                    if self.is_vi {
                        format!("Extension đã thêm {added} liên kết (bỏ qua {skipped})")
                    } else {
                        format!("Extension queued {added} link(s) ({skipped} skipped)")
                    },
                    false,
                ));
                self.toast_ticks_left = 40;
            }
            AsyncEvent::TaskCompleted { file_name } => {
                self.refresh_disk_free_async();
                self.toast = Some((
                    if self.is_vi {
                        format!("Hoàn tất tải xuống: {file_name}")
                    } else {
                        format!("Completed download: {file_name}")
                    },
                    false,
                ));
                self.toast_ticks_left = 45;
            }
            AsyncEvent::TaskAddedOpenTransfer(tid) => {
                self.selected_task_id = Some(tid.clone());
                self.request_open_transfer_window(tid);
            }
            AsyncEvent::DuplicatePrompt {
                req,
                existing_id,
                file_name,
                open_transfer,
            } => {
                self.duplicate_modal = Some(DuplicatePromptState {
                    req: *req,
                    existing_id,
                    file_name,
                    open_transfer,
                });
            }
            AsyncEvent::PowerCountdown(pc) => {
                if pc.cancelled || pc.remaining_seconds == 0 {
                    self.power_countdown = None;
                } else {
                    self.power_countdown = Some(pc);
                }
            }
            AsyncEvent::QueueCompleted(qc) => {
                self.toast = Some((
                    if self.is_vi {
                        format!(
                            "Hàng đợi '{}' hoàn tất ({} tệp)",
                            qc.queue_name, qc.completed_count
                        )
                    } else {
                        format!(
                            "Queue '{}' finished ({} files)",
                            qc.queue_name, qc.completed_count
                        )
                    },
                    false,
                ));
                self.toast_ticks_left = 50;
            }
            AsyncEvent::UpdateAvailable(info) => {
                self.update_info = Some(info);
            }
            AsyncEvent::UpdateProgress(prog) => {
                self.update_progress = Some(prog);
            }
            AsyncEvent::SettingsChanged(st) => {
                let dir_changed = self.settings.default_save_dir != st.default_save_dir;
                self.settings = *st;
                self.settings_inputs = SettingsInputs::from_settings(&self.settings);
                self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
                if let Some(ref c) = self.core {
                    self.rpc_status = c.rpc.status();
                }
                if dir_changed {
                    self.refresh_disk_free_async();
                }
            }
            AsyncEvent::ProbeFinished(res) => {
                self.quick_probing = false;
                if let Some(ref mut f) = self.add_modal {
                    f.probing = false;
                }
                match res {
                    Ok(pr) => {
                        if let Some(ref mut f) = self.add_modal {
                            if f.file_name.trim().is_empty() {
                                f.file_name = pr.suggested_file_name.clone();
                            }
                            f.category = pr.category;
                            f.save_dir = pr.default_save_dir.clone();
                            f.probe_result = Some(pr.clone());
                            self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
                        } else {
                            self.quick_probe_result = Some(pr);
                        }
                    }
                    Err(e) => {
                        self.toast = Some((e, true));
                        self.toast_ticks_left = 45;
                    }
                }
            }
            AsyncEvent::CaptureProbeFinished(cid, res) => {
                if let Some(cap) = self.capture_sessions.get_mut(&cid) {
                    cap.probing = false;
                    match res {
                        Ok(pr) => {
                            cap.file_name = pr.suggested_file_name.clone();
                            cap.category = pr.category;
                            cap.save_dir = pr.default_save_dir.clone();
                            cap.probe_result = Some(pr);
                            cap.sync_rev = cap.sync_rev.wrapping_add(1);
                        }
                        Err(e) => {
                            self.toast = Some((e, true));
                            self.toast_ticks_left = 45;
                        }
                    }
                }
            }
            AsyncEvent::CaptureMediaProbed(cid, res) => {
                if let Some(cap) = self.capture_sessions.get_mut(&cid) {
                    cap.probing = false;
                    match res {
                        Ok(mp) => {
                            if let Some(first) = mp.formats.first() {
                                cap.selected_format_id = first.format_id.clone();
                            }
                            if !mp.title.trim().is_empty() {
                                cap.file_name = format!("{}.mkv", mp.title.trim());
                            }
                            cap.category = DownloadCategory::Video;
                            cap.media_probe = Some(mp);
                            cap.sync_rev = cap.sync_rev.wrapping_add(1);
                        }
                        Err(e) => {
                            self.toast = Some((e, true));
                            self.toast_ticks_left = 45;
                        }
                    }
                }
            }
            AsyncEvent::MediaAnalyzed(res) => {
                self.media.probing = false;
                match res {
                    Ok(mp) => {
                        if let Some(first) = mp.formats.first() {
                            self.media.selected_format_id = first.format_id.clone();
                        }
                        self.media.selected_audio_ids = mp
                            .audio_tracks
                            .iter()
                            .filter(|a| a.is_default)
                            .map(|a| a.id.clone())
                            .collect();
                        self.media.selected_subtitle_ids = mp
                            .subtitle_tracks
                            .iter()
                            .filter(|s| s.is_generated_bilingual)
                            .map(|s| s.id.clone())
                            .collect();
                        self.media.selected_playlist_indices =
                            (0..mp.playlist_entries.len()).collect();
                        self.media.probe_result = Some(mp);
                    }
                    Err(e) => {
                        self.toast = Some((e, true));
                        self.toast_ticks_left = 45;
                    }
                }
            }
            AsyncEvent::BinaryStatusLoaded(st) => {
                self.bin_status = st;
            }
            AsyncEvent::BinaryInstallDone(res) => {
                self.media.installing_ytdlp = false;
                self.media.installing_ffmpeg = false;
                match res {
                    Ok(st) => {
                        self.bin_status = st;
                        self.toast = Some((
                            if self.is_vi {
                                "Cập nhật công cụ Media (yt-dlp / FFmpeg) thành công!".into()
                            } else {
                                "Media binaries updated successfully!".into()
                            },
                            false,
                        ));
                    }
                    Err(e) => {
                        self.toast = Some((e, true));
                    }
                }
                self.toast_ticks_left = 45;
            }
            AsyncEvent::QueuesLoaded(res) => {
                if let Ok(qs) = res {
                    self.queues = qs;
                    if let Some(ref f) = self.queue_form {
                        if let Some(updated) = self.queues.iter().find(|q| q.id == f.id) {
                            self.queue_form = Some(QueueFormState::from_queue(updated));
                        } else {
                            self.queue_form = self.queues.first().map(QueueFormState::from_queue);
                        }
                    } else if let Some(first) = self.queues.first() {
                        self.queue_form = Some(QueueFormState::from_queue(first));
                    }
                    self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
                }
            }
            AsyncEvent::ChecksumDone(res) => {
                if let Some(ref mut cm) = self.checksum_modal {
                    cm.computing = false;
                    match res {
                        Ok(r) => cm.result = Some(r),
                        Err(e) => {
                            self.toast = Some((e, true));
                            self.toast_ticks_left = 45;
                        }
                    }
                }
            }
            AsyncEvent::TaskLogsLoaded(tid, logs) => {
                self.task_logs.insert(tid, logs);
            }
            AsyncEvent::UpdateChecked(res, manual) => {
                self.update_checking = false;
                match res {
                    Ok(info) => {
                        self.update_error = None;
                        let avail = info.available;
                        self.update_info = Some(info);
                        if avail {
                            self.update_modal_open = true;
                        } else if manual {
                            self.toast = Some((
                                if self.is_vi {
                                    "Bạn đang dùng phiên bản MinDownloader GPUI mới nhất!".into()
                                } else {
                                    "You are running the latest version of MinDownloader GPUI!".into()
                                },
                                false,
                            ));
                            self.toast_ticks_left = 40;
                        }
                    }
                    Err(e) => {
                        self.update_error = Some(e.clone());
                        if manual {
                            self.toast = Some((e, true));
                            self.toast_ticks_left = 45;
                        }
                    }
                }
            }
            AsyncEvent::UpdateInstallDone(res) => {
                self.update_installing = false;
                if let Err(e) = res {
                    self.update_error = Some(e.clone());
                    self.toast = Some((e, true));
                    self.toast_ticks_left = 50;
                }
            }
            AsyncEvent::FolderPicked(target, path) => match target {
                FolderPickTarget::AddModal => {
                    if let Some(ref mut f) = self.add_modal {
                        f.save_dir = path;
                    }
                }
                FolderPickTarget::MediaGrabber => {
                    self.media.save_dir = path;
                }
                FolderPickTarget::Batch => {
                    self.batch.save_dir = path;
                }
                FolderPickTarget::SettingsDefaultDir => {
                    self.settings.default_save_dir = path;
                    self.refresh_disk_free_async();
                }
                FolderPickTarget::SettingsCategory(cat) => {
                    if let Some(r) = self
                        .settings
                        .category_rules
                        .iter_mut()
                        .find(|r| r.category == cat)
                    {
                        r.save_dir = path;
                    }
                }
                FolderPickTarget::CaptureSession(cid) => {
                    if let Some(cap) = self.capture_sessions.get_mut(&cid) {
                        cap.save_dir = path;
                    }
                }
                FolderPickTarget::SettingsYtDlpPath => {
                    self.settings.ytdlp_path = Some(path);
                }
                FolderPickTarget::SettingsFfmpegPath => {
                    self.settings.ffmpeg_path = Some(path);
                }
            },
            AsyncEvent::DiskFreeUpdated(bytes) => {
                self.disk_free_bytes = bytes;
            }
            AsyncEvent::Toast { message, is_error } => {
                self.toast = Some((message, is_error));
                self.toast_ticks_left = 45;
            }
            AsyncEvent::RefreshRpcStatus(st) => {
                let prev_err = self.rpc_status.error.clone();
                let prev_run = self.rpc_status.running;
                if let Some(ref err) = st.error {
                    if prev_err.as_deref() != Some(err.as_str()) {
                        self.push_rpc_event(format!("RPC Error (:{}) — {err}", st.configured_port));
                    }
                } else if st.running && !prev_run {
                    self.push_rpc_event(format!(
                        "MV3 RPC Bridge online on 127.0.0.1:{}",
                        st.bound_port.unwrap_or(st.configured_port)
                    ));
                }
                self.rpc_status = st;
            }
            AsyncEvent::Tray(act) => match act {
                TrayAction::ShowMain => {
                    self.pending_windows.push(PendingWindowRequest::FocusMain);
                }
                TrayAction::NewDownload => {
                    self.pending_windows.push(PendingWindowRequest::FocusMain);
                    self.add_modal = Some(AddDownloadForm::new(&self.settings, None));
                    self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
                }
                TrayAction::OpenMediaGrabber => {
                    self.active_view = FilterView::MediaGrabber;
                    self.pending_windows.push(PendingWindowRequest::FocusMain);
                }
                TrayAction::PauseAll => self.pause_all_internal(),
                TrayAction::ResumeAll => self.resume_all_internal(),
                TrayAction::ToggleDropzone => {
                    self.pending_windows
                        .push(PendingWindowRequest::ToggleDropzone);
                }
                TrayAction::CheckUpdate => {
                    self.pending_windows.push(PendingWindowRequest::FocusMain);
                    self.check_for_update_internal(true);
                }
                TrayAction::ExitApp => {
                    if !self.shutting_down {
                        self.shutting_down = true;
                        if let Some(ref mut tray) = self.tray {
                            tray.shutdown();
                        }
                        if let Some(ref c) = self.core {
                            let c_shut = Arc::clone(c);
                            let tx = self.event_tx.clone();
                            self.spawn_bg(async move {
                                c_shut.shutdown_gracefully_async().await;
                                let _ = tx.send(AsyncEvent::ShutdownComplete);
                            });
                        } else {
                            self.pending_windows.push(PendingWindowRequest::QuitApp);
                        }
                    }
                }
            },
        }
    }

    // =========================================================================
    // Async File / Folder Dialogs (Never blocks UI thread!)
    // =========================================================================

    pub fn pick_folder_async(&self, target: FolderPickTarget) {
        let tx = self.event_tx.clone();
        self.spawn_bg(async move {
            if let Some(handle) = rfd::AsyncFileDialog::new().pick_folder().await {
                let p = handle.path().to_string_lossy().to_string();
                let _ = tx.send(AsyncEvent::FolderPicked(target, p));
            }
        });
    }

    pub fn pick_binary_async(&self, target: FolderPickTarget) {
        let tx = self.event_tx.clone();
        self.spawn_bg(async move {
            if let Some(handle) = rfd::AsyncFileDialog::new()
                .add_filter("Executables", &["exe"])
                .pick_file()
                .await
            {
                let p = handle.path().to_string_lossy().to_string();
                let _ = tx.send(AsyncEvent::FolderPicked(target, p));
            }
        });
    }

    // =========================================================================
    // Multi-Window Dispatch Helpers (All 4 WindowRoles)
    // =========================================================================

    pub fn request_open_capture_window(&mut self, seed_url: Option<String>, cx: &mut Context<Self>) {
        let ui = CaptureSessionUi::manual_blank(&self.settings, seed_url);
        let cid = ui.capture_id.clone();
        self.capture_sessions.insert(cid.clone(), ui);
        self.pending_windows
            .push(PendingWindowRequest::OpenCapture(cid));
        cx.notify();
    }

    pub fn request_open_transfer_window(&mut self, task_id: String) {
        let auto_close = self.settings.auto_close_transfer_on_complete;
        let already_done = self
            .find_task(&task_id)
            .is_some_and(|t| t.status == TaskStatus::Completed);
        self.transfer_monitors
            .entry(task_id.clone())
            .or_insert_with(|| TransferMonitorState::new(task_id.clone(), auto_close, already_done));
        self.pending_windows
            .push(PendingWindowRequest::OpenTransfer(task_id));
    }

    pub fn request_toggle_dropzone(&mut self, cx: &mut Context<Self>) {
        self.pending_windows
            .push(PendingWindowRequest::ToggleDropzone);
        cx.notify();
    }

    // =========================================================================
    // Core Download Actions (wired 100% to min_core::runtime::CoreRuntime)
    // =========================================================================

    pub fn probe_url(&mut self, url: String, cx: &mut Context<Self>) {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.quick_probing = true;
        if let Some(ref mut f) = self.add_modal {
            f.probing = true;
        }
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let (referer, user_agent, cookies) = self
                .add_modal
                .as_ref()
                .map(|f| {
                    (
                        Some(f.referer.clone()).filter(|s| !s.trim().is_empty()),
                        Some(f.user_agent.clone()).filter(|s| !s.trim().is_empty()),
                        Some(f.cookies.clone()).filter(|s| !s.trim().is_empty()),
                    )
                })
                .unwrap_or((None, None, None));
            self.spawn_bg(async move {
                let res = c
                    .probe_url(ProbeUrlRequest {
                        url: trimmed,
                        referer,
                        user_agent,
                        cookies,
                    })
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::ProbeFinished(res));
            });
        }
        cx.notify();
    }

    pub fn probe_capture_session(&mut self, capture_id: &str, cx: &mut Context<Self>) {
        let Some(cap) = self.capture_sessions.get_mut(capture_id) else {
            return;
        };
        let url = cap.url.trim().to_string();
        if url.is_empty() {
            return;
        }
        cap.probing = true;
        let mode = cap.mode;
        let cid = capture_id.to_string();
        let referer = cap.referer.clone();
        let ua = cap.user_agent.clone();
        let cookies = cap.cookies.clone();
        let sniffed = cap.sniffed_subtitles.clone();
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                if mode == CaptureMode::Media {
                    let res = c
                        .probe_media_url(
                            &url,
                            cookies.as_deref(),
                            referer.as_deref(),
                            sniffed.as_deref(),
                        )
                        .await
                        .map_err(|e| e.to_string());
                    let _ = tx.send(AsyncEvent::CaptureMediaProbed(cid, res));
                } else {
                    let res = c
                        .probe_url(ProbeUrlRequest {
                            url,
                            referer,
                            user_agent: ua,
                            cookies,
                        })
                        .await
                        .map_err(|e| e.to_string());
                    let _ = tx.send(AsyncEvent::CaptureProbeFinished(cid, res));
                }
            });
        }
        cx.notify();
    }

    pub fn open_capture_in_media_studio(&mut self, capture_id: &str, cx: &mut Context<Self>) {
        let Some(cap) = self.capture_sessions.remove(capture_id) else {
            return;
        };
        if let Some(ref c) = self.core {
            c.dismiss_capture_session(capture_id);
        }
        let target_url = cap.page_url.unwrap_or(cap.url);
        self.media.url = target_url.clone();
        self.media.referer = cap.referer.unwrap_or_default();
        self.media.cookies = cap.cookies.unwrap_or_default();
        self.media.sniffed_subtitles = cap.sniffed_subtitles;
        if let Some(mp) = cap.media_probe {
            if !cap.selected_format_id.is_empty() {
                self.media.selected_format_id = cap.selected_format_id;
            } else if let Some(first) = mp.formats.first() {
                self.media.selected_format_id = first.format_id.clone();
            }
            self.media.probe_result = Some(mp);
        } else if !target_url.trim().is_empty() {
            self.analyze_media_url(target_url, cx);
        }
        self.media.sync_rev = self.media.sync_rev.wrapping_add(1);
        self.active_view = FilterView::MediaGrabber;
        self.pending_windows.push(PendingWindowRequest::FocusMain);
        cx.notify();
    }

    pub fn quick_add_download(&mut self, url: String, cx: &mut Context<Self>) {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            self.show_toast(
                if self.is_vi {
                    "Vui lòng nhập URL tải xuống hợp lệ."
                } else {
                    "Please enter a valid download URL."
                },
                true,
                cx,
            );
            return;
        }
        self.quick_url.clear();
        self.quick_probe_result = None;
        let req = AddDownloadRequest {
            url: trimmed,
            max_connections: Some(self.settings.default_max_connections),
            start_immediately: Some(true),
            save_dir: Some(self.settings.default_save_dir.clone()),
            ..Default::default()
        };
        self.submit_download_request(req, true, cx);
    }

    pub fn submit_download_request(
        &mut self,
        req: AddDownloadRequest,
        open_transfer_if_enabled: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            let auto_open =
                open_transfer_if_enabled && self.settings.auto_open_transfer_window_manual;
            let req_clone = req.clone();
            self.spawn_bg(async move {
                match c.add_download_smart(req).await {
                    Ok(snap) => {
                        let _ = tx.send(AsyncEvent::Toast {
                            message: if is_vi {
                                format!("Đã thêm: {}", snap.file_name)
                            } else {
                                format!("Added: {}", snap.file_name)
                            },
                            is_error: false,
                        });
                        if auto_open {
                            let _ = tx.send(AsyncEvent::TaskAddedOpenTransfer(snap.id));
                        }
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if let Some(rest) = msg.strip_prefix("DUPLICATE_URL_PROMPT:") {
                            let mut parts = rest.splitn(2, ':');
                            let existing_id = parts.next().unwrap_or_default().to_string();
                            let file_name = parts.next().unwrap_or("file").to_string();
                            let _ = tx.send(AsyncEvent::DuplicatePrompt {
                                req: Box::new(req_clone),
                                existing_id,
                                file_name,
                                open_transfer: open_transfer_if_enabled,
                            });
                        } else {
                            let _ = tx.send(AsyncEvent::Toast {
                                message: msg,
                                is_error: true,
                            });
                        }
                    }
                }
            });
        }
        cx.notify();
    }

    pub fn resolve_duplicate_prompt(
        &mut self,
        policy: Option<DuplicateUrlPolicy>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut dup) = self.duplicate_modal.take() else {
            return;
        };
        if let Some(pol) = policy {
            dup.req.duplicate_policy_override = Some(pol);
            self.submit_download_request(dup.req, dup.open_transfer, cx);
        } else {
            cx.notify();
        }
    }

    pub fn submit_add_modal(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.add_modal.take() else {
            return;
        };
        let speed_bps = form
            .speed_limit_mb_s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(|mb| (mb * 1024.0 * 1024.0) as u64);

        if let Some(task_id) = form.editing_task_id {
            if let Some(ref c) = self.core {
                let req = UpdateTaskPropertiesRequest {
                    task_id,
                    url: Some(form.url.trim().to_string()).filter(|s| !s.is_empty()),
                    file_name: Some(form.file_name.trim().to_string()).filter(|s| !s.is_empty()),
                    save_dir: Some(form.save_dir.trim().to_string()).filter(|s| !s.is_empty()),
                    category: Some(form.category),
                    max_connections: Some(form.max_connections),
                    speed_limit_bps: speed_bps,
                    referer: Some(form.referer).filter(|s| !s.trim().is_empty()),
                    user_agent: Some(form.user_agent).filter(|s| !s.trim().is_empty()),
                    cookies: Some(form.cookies).filter(|s| !s.trim().is_empty()),
                    custom_headers: None,
                    checksum_algo: Some(form.checksum_algo),
                    expected_checksum: Some(form.expected_checksum)
                        .filter(|s| !s.trim().is_empty()),
                    post_action: Some(form.post_action),
                };
                match c.update_task_properties(req) {
                    Ok(_) => self.show_toast(
                        if self.is_vi {
                            "Đã cập nhật thuộc tính tác vụ!"
                        } else {
                            "Task properties updated!"
                        },
                        false,
                        cx,
                    ),
                    Err(e) => self.show_toast(e.to_string(), true, cx),
                }
            }
            return;
        }

        let req = AddDownloadRequest {
            url: form.url.trim().to_string(),
            file_name: Some(form.file_name.trim().to_string()).filter(|s| !s.is_empty()),
            save_dir: Some(form.save_dir.trim().to_string()).filter(|s| !s.is_empty()),
            category: Some(form.category),
            max_connections: Some(form.max_connections),
            start_immediately: Some(form.start_immediately),
            queue_id: form.queue_id,
            speed_limit_bps: speed_bps,
            checksum_algo: Some(form.checksum_algo),
            expected_checksum: Some(form.expected_checksum).filter(|s| !s.trim().is_empty()),
            referer: Some(form.referer).filter(|s| !s.trim().is_empty()),
            user_agent: Some(form.user_agent).filter(|s| !s.trim().is_empty()),
            cookies: Some(form.cookies).filter(|s| !s.trim().is_empty()),
            post_action: Some(form.post_action),
            auth_username: Some(form.auth_user).filter(|s| !s.trim().is_empty()),
            auth_password: Some(form.auth_pass).filter(|s| !s.trim().is_empty()),
            ..Default::default()
        };
        self.submit_download_request(req, true, cx);
    }

    pub fn submit_capture_session(
        &mut self,
        capture_id: &str,
        start_now: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(cap) = self.capture_sessions.remove(capture_id) else {
            return;
        };
        if let Some(ref c) = self.core {
            c.dismiss_capture_session(capture_id);
        }
        let is_media = cap.mode == CaptureMode::Media;
        let req = AddDownloadRequest {
            url: cap.url,
            file_name: Some(cap.file_name).filter(|s| !s.trim().is_empty()),
            save_dir: Some(cap.save_dir).filter(|s| !s.trim().is_empty()),
            category: Some(cap.category),
            max_connections: Some(cap.max_connections),
            start_immediately: Some(start_now),
            referer: cap.referer,
            user_agent: cap.user_agent,
            cookies: cap.cookies,
            is_media_stream: Some(is_media),
            media_format_id: Some(cap.selected_format_id).filter(|s| is_media && !s.is_empty()),
            sniffed_subtitles: cap.sniffed_subtitles,
            ..Default::default()
        };
        self.submit_download_request(req, start_now, cx);
    }

    pub fn dismiss_capture_session(&mut self, capture_id: &str, cx: &mut Context<Self>) {
        self.capture_sessions.remove(capture_id);
        if let Some(ref c) = self.core {
            c.dismiss_capture_session(capture_id);
        }
        cx.notify();
    }

    pub fn pause_task(&mut self, task_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                if let Err(e) = c.pause_task(&task_id).await {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
            });
        }
        cx.notify();
    }

    pub fn resume_task(&mut self, task_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                if let Err(e) = c.resume_task(&task_id).await {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
            });
        }
        cx.notify();
    }

    pub fn retry_failed_tasks(&mut self, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            self.spawn_bg(async move {
                let ev = match c.retry_failed_tasks().await {
                    Ok(n) => AsyncEvent::Toast {
                        message: if is_vi {
                            format!("Đã thử tải lại {n} tác vụ bị lỗi.")
                        } else {
                            format!("Retried {n} failed download(s).")
                        },
                        is_error: false,
                    },
                    Err(e) => AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    },
                };
                let _ = tx.send(ev);
            });
        }
        cx.notify();
    }

    pub fn pause_all(&mut self, cx: &mut Context<Self>) {
        self.pause_all_internal();
        self.show_toast(
            if self.is_vi {
                "Đã tạm dừng tất cả tác vụ."
            } else {
                "Paused all transfers."
            },
            false,
            cx,
        );
    }

    fn pause_all_internal(&mut self) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            self.spawn_bg(async move {
                let _ = c.pause_all().await;
            });
        }
    }

    pub fn resume_all(&mut self, cx: &mut Context<Self>) {
        self.resume_all_internal();
        self.show_toast(
            if self.is_vi {
                "Đã tiếp tục tất cả tác vụ."
            } else {
                "Resumed all transfers."
            },
            false,
            cx,
        );
    }

    fn resume_all_internal(&mut self) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            self.spawn_bg(async move {
                let _ = c.resume_all().await;
            });
        }
    }

    pub fn set_task_speed_limit(
        &mut self,
        task_id: String,
        bps: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref c) = self.core
            && let Err(e) = c.set_task_speed_limit(&task_id, bps)
        {
            self.show_toast(e.to_string(), true, cx);
            return;
        }
        cx.notify();
    }

    pub fn set_task_max_connections(
        &mut self,
        task_id: String,
        max_connections: u16,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref c) = self.core
            && let Err(e) = c.set_task_max_connections(&task_id, max_connections)
        {
            self.show_toast(e.to_string(), true, cx);
            return;
        }
        cx.notify();
    }

    pub fn assign_task_to_queue(
        &mut self,
        task_id: String,
        queue_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref c) = self.core {
            match c.assign_task_to_queue(&task_id, queue_id.clone()) {
                Ok(_) => {
                    if let Ok(qs) = c.list_queues() {
                        self.queues = qs;
                    }
                    let qname = queue_id
                        .as_deref()
                        .and_then(|id| self.queue_name_for(Some(id)))
                        .unwrap_or("None");
                    self.show_toast(
                        if self.is_vi {
                            format!("Đã cập nhật hàng đợi: {qname}")
                        } else {
                            format!("Assigned queue: {qname}")
                        },
                        false,
                        cx,
                    );
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        }
    }

    pub fn reorder_queue_task(
        &mut self,
        queue_id: String,
        idx: usize,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let Some(q) = self.queues.iter().find(|q| q.id == queue_id) else {
            return;
        };
        let target = idx as isize + delta;
        if target < 0 || target as usize >= q.task_ids.len() {
            return;
        }
        let mut ids = q.task_ids.clone();
        ids.swap(idx, target as usize);
        if let Some(ref c) = self.core {
            match c.reorder_queue_tasks(&queue_id, &ids) {
                Ok(_) => {
                    if let Ok(qs) = c.list_queues() {
                        self.queues = qs;
                    }
                    cx.notify();
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        } else if let Some(slot) = self.queues.iter_mut().find(|q| q.id == queue_id) {
            slot.task_ids = ids;
            cx.notify();
        }
    }

    pub fn fetch_full_task_logs(&mut self, task_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let logs = c.get_task_logs(&task_id);
                let _ = tx.send(AsyncEvent::TaskLogsLoaded(task_id, logs));
            });
        }
        cx.notify();
    }

    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(del) = self.delete_modal.take() else {
            return;
        };
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            let count = del.task_ids.len();
            self.spawn_bg(async move {
                for tid in del.task_ids {
                    let _ = c.delete_task(&tid, del.delete_files).await;
                }
                let _ = tx.send(AsyncEvent::Toast {
                    message: if is_vi {
                        format!("Đã xóa {count} tác vụ.")
                    } else {
                        format!("Deleted {count} task(s).")
                    },
                    is_error: false,
                });
            });
        }
        self.checked_ids.clear();
        cx.notify();
    }

    pub fn open_task_file(&mut self, task_id: String, _cx: &mut Context<Self>) {
        self.open_task_file_internal(task_id);
    }

    fn open_task_file_internal(&self, task_id: String) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                if let Err(e) = c.open_task_file(&task_id).await {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
            });
        }
    }

    pub fn open_task_folder(&mut self, task_id: String, _cx: &mut Context<Self>) {
        self.open_task_folder_internal(task_id);
    }

    fn open_task_folder_internal(&self, task_id: String) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                if let Err(e) = c.open_task_folder(&task_id).await {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
            });
        }
    }

    pub fn open_checksum_modal(&mut self, task_id: String, cx: &mut Context<Self>) {
        let Some(tk) = self.find_task(&task_id).cloned() else {
            return;
        };
        let existing_res = tk
            .computed_checksum
            .clone()
            .map(|computed| ChecksumVerifyResult {
                task_id: tk.id.clone(),
                algorithm: tk.checksum_algo.unwrap_or(ChecksumAlgorithm::Sha256),
                computed_checksum: computed,
                expected_checksum: tk.expected_checksum.clone(),
                matched: tk.checksum_verified,
            });
        self.checksum_modal = Some(ChecksumModalState {
            task_id: tk.id,
            task_name: tk.file_name,
            algo: tk.checksum_algo.unwrap_or(ChecksumAlgorithm::Sha256),
            expected_input: tk.expected_checksum.unwrap_or_default(),
            computing: false,
            result: existing_res,
        });
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn run_checksum_verify(&mut self, expected_override: String, cx: &mut Context<Self>) {
        let Some(ref mut cm) = self.checksum_modal else {
            return;
        };
        cm.expected_input = expected_override.clone();
        let tid = cm.task_id.clone();
        let algo = cm.algo;
        cm.computing = true;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let expected = Some(expected_override).filter(|s| !s.trim().is_empty());
            self.spawn_bg(async move {
                let res = c
                    .verify_task_checksum(&tid, algo, expected)
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::ChecksumDone(res));
            });
        }
        cx.notify();
    }

    pub fn scan_task_defender(&mut self, task_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let msg = match c.scan_task_with_defender(&task_id).await {
                    Ok((clean, detail)) => AsyncEvent::Toast {
                        message: if clean {
                            format!("Windows Defender: An toàn ({detail})")
                        } else {
                            format!("Windows Defender cảnh báo: {detail}")
                        },
                        is_error: !clean,
                    },
                    Err(e) => AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    },
                };
                let _ = tx.send(msg);
            });
        } else {
            self.show_toast("Core runtime unavailable", true, cx);
        }
    }

    pub fn extract_task_zip(&mut self, task_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let ev = match c.extract_task_archive(&task_id).await {
                    Ok(dir) => AsyncEvent::Toast {
                        message: format!("Đã giải nén an toàn vào: {dir}"),
                        is_error: false,
                    },
                    Err(e) => AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    },
                };
                let _ = tx.send(ev);
            });
        } else {
            self.show_toast("Core runtime unavailable", true, cx);
        }
    }

    pub fn clear_completed(&mut self, _cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            self.spawn_bg(async move {
                if let Ok(n) = c.clear_completed_tasks().await {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: if is_vi {
                            format!("Đã dọn {n} tác vụ hoàn tất.")
                        } else {
                            format!("Cleared {n} completed task(s).")
                        },
                        is_error: false,
                    });
                }
            });
        }
    }

    // =========================================================================
    // MediaGrabber Actions (HLS / Multi-Audio Voiceover / Bilingual SRT)
    // =========================================================================

    pub fn analyze_media_url(&mut self, url: String, cx: &mut Context<Self>) {
        let trimmed = url.trim().to_string();
        self.media.url = trimmed.clone();
        if trimmed.is_empty() {
            self.show_toast(
                if self.is_vi {
                    "Vui lòng dán URL trang web, YouTube hoặc luồng .m3u8."
                } else {
                    "Please enter a web page, YouTube, or .m3u8 URL."
                },
                true,
                cx,
            );
            return;
        }
        self.media.probing = true;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let cookies = Some(self.media.cookies.clone()).filter(|s| !s.trim().is_empty());
            let referer = Some(self.media.referer.clone()).filter(|s| !s.trim().is_empty());
            let sniffed = self.media.sniffed_subtitles.clone();
            self.spawn_bg(async move {
                let res = c
                    .probe_media_url(
                        &trimmed,
                        cookies.as_deref(),
                        referer.as_deref(),
                        sniffed.as_deref(),
                    )
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::MediaAnalyzed(res));
            });
        }
        cx.notify();
    }

    pub fn start_media_download(&mut self, cx: &mut Context<Self>) {
        let Some(probe) = self.media.probe_result.clone() else {
            return;
        };
        let audio_ids: Vec<String> = self.media.selected_audio_ids.iter().cloned().collect();
        let mut sub_ids: Vec<String> = self
            .media
            .selected_subtitle_ids
            .iter()
            .filter(|id| {
                if self.media.bilingual_srt_enabled {
                    true
                } else {
                    !id.contains("bilingual")
                        && !probe
                            .subtitle_tracks
                            .iter()
                            .any(|st| &st.id == *id && st.is_generated_bilingual)
                }
            })
            .cloned()
            .collect();
        if self.media.bilingual_srt_enabled
            && !sub_ids.iter().any(|s| s.contains("bilingual"))
            && let Some(bi) = probe.subtitle_tracks.iter().find(|s| s.is_generated_bilingual)
        {
            sub_ids.push(bi.id.clone());
        }

        let effective_container = if self.media.standalone_mode == "subtitle_only" {
            "srt".to_string()
        } else {
            self.media.output_container.clone()
        };
        let category = match self.media.standalone_mode.as_str() {
            "audio_only" => DownloadCategory::Music,
            "subtitle_only" => DownloadCategory::Documents,
            _ => DownloadCategory::Video,
        };

        let mut targets: Vec<(String, String)> = Vec::new();
        if !probe.playlist_entries.is_empty() && !self.media.selected_playlist_indices.is_empty() {
            let mut indices: Vec<usize> =
                self.media.selected_playlist_indices.iter().copied().collect();
            indices.sort_unstable();
            for idx in indices {
                if let Some(entry) = probe.playlist_entries.get(idx) {
                    targets.push((entry.url.clone(), entry.title.clone()));
                }
            }
        }
        if targets.is_empty() {
            let target_url = if !self.media.url.trim().is_empty() {
                self.media.url.trim().to_string()
            } else {
                probe.url.clone()
            };
            targets.push((target_url, probe.title.clone()));
        }

        let open_tx = targets.len() == 1;
        for (target_url, title) in targets {
            let req = AddDownloadRequest {
                url: target_url,
                file_name: Some(format!("{title}.{effective_container}")),
                save_dir: Some(self.media.save_dir.clone()),
                category: Some(category),
                max_connections: Some(self.settings.default_max_connections),
                start_immediately: Some(true),
                referer: Some(self.media.referer.clone()).filter(|s| !s.trim().is_empty()),
                cookies: Some(self.media.cookies.clone()).filter(|s| !s.trim().is_empty()),
                is_media_stream: Some(true),
                media_format_id: Some(self.media.selected_format_id.clone())
                    .filter(|s| !s.is_empty()),
                audio_only: Some(self.media.standalone_mode == "audio_only"),
                embed_subtitles: Some(self.media.bilingual_srt_enabled || !sub_ids.is_empty()),
                selected_audio_track_ids: Some(audio_ids.clone()).filter(|v| !v.is_empty()),
                selected_subtitle_ids: Some(sub_ids.clone()).filter(|v| !v.is_empty()),
                standalone_track_mode: Some(self.media.standalone_mode.clone()),
                output_container: Some(effective_container.clone()),
                embed_chapters: Some(self.media.embed_chapters),
                sniffed_subtitles: self.media.sniffed_subtitles.clone(),
                ..Default::default()
            };
            self.submit_download_request(req, open_tx, cx);
        }
        self.active_view = FilterView::All;
    }

    pub fn install_ytdlp(&mut self, update: bool, cx: &mut Context<Self>) {
        self.media.installing_ytdlp = true;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let res = if update {
                    c.update_ytdlp().await
                } else {
                    c.install_ytdlp().await
                }
                .map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::BinaryInstallDone(res));
            });
        }
        cx.notify();
    }

    pub fn install_ffmpeg(&mut self, cx: &mut Context<Self>) {
        self.media.installing_ffmpeg = true;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let res = c.install_ffmpeg().await.map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::BinaryInstallDone(res));
            });
        }
        cx.notify();
    }

    // =========================================================================
    // Batch Wildcard & Async Import/Export + Drag-and-Drop
    // =========================================================================

    pub fn expand_batch_preview(&mut self, pattern: String, cx: &mut Context<Self>) {
        self.batch.pattern = pattern.clone();
        let ref_opt = Some(self.batch.referer.clone()).filter(|s| !s.trim().is_empty());
        match expand_batch_urls(&pattern, ref_opt) {
            Ok(items) => {
                let count = items.len();
                self.batch.items = items
                    .into_iter()
                    .map(|item| BatchItemRow {
                        item,
                        selected: true,
                    })
                    .collect();
                self.show_toast(
                    if self.is_vi {
                        format!("Đã mở rộng {count} liên kết hợp lệ!")
                    } else {
                        format!("Expanded {count} valid URLs!")
                    },
                    false,
                    cx,
                );
            }
            Err(e) => self.show_toast(e.to_string(), true, cx),
        }
    }

    pub fn submit_batch_selected(
        &mut self,
        live_pattern: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(pat) = live_pattern
            && !pat.trim().is_empty()
            && pat.trim() != self.batch.pattern.trim()
        {
            self.batch.pattern = pat.clone();
            let ref_opt = Some(self.batch.referer.clone()).filter(|s| !s.trim().is_empty());
            if let Ok(items) = expand_batch_urls(&pat, ref_opt) {
                self.batch.items = items
                    .into_iter()
                    .map(|item| BatchItemRow {
                        item,
                        selected: true,
                    })
                    .collect();
            }
        }
        let reqs: Vec<AddDownloadRequest> = self
            .batch
            .items
            .iter()
            .filter(|r| r.selected)
            .map(|r| AddDownloadRequest {
                url: r.item.url.clone(),
                file_name: Some(r.item.suggested_file_name.clone()),
                save_dir: Some(self.batch.save_dir.clone()),
                category: Some(self.batch.category),
                max_connections: Some(self.settings.default_max_connections),
                start_immediately: Some(self.batch.start_immediately),
                referer: Some(self.batch.referer.clone()).filter(|s| !s.trim().is_empty()),
                cookies: Some(self.batch.cookies.clone()).filter(|s| !s.trim().is_empty()),
                ..Default::default()
            })
            .collect();
        if reqs.is_empty() {
            self.show_toast(
                if self.is_vi {
                    "Chưa có liên kết nào được chọn để tải."
                } else {
                    "No batch URLs selected."
                },
                true,
                cx,
            );
            return;
        }
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            self.spawn_bg(async move {
                match c.add_batch_downloads(reqs).await {
                    Ok(snaps) => {
                        let _ = tx.send(AsyncEvent::Toast {
                            message: if is_vi {
                                format!("Đã thêm {} tác vụ tải hàng loạt!", snaps.len())
                            } else {
                                format!("Queued {} batch downloads!", snaps.len())
                            },
                            is_error: false,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::Toast {
                            message: e.to_string(),
                            is_error: true,
                        });
                    }
                }
            });
        }
        self.active_view = FilterView::All;
        cx.notify();
    }

    pub fn import_links_from_dialog(&mut self, _cx: &mut Context<Self>) {
        let Some(c) = self.core.clone() else {
            return;
        };
        let tx = self.event_tx.clone();
        let save_dir = Some(self.batch.save_dir.clone());
        let start_now = self.batch.start_immediately;
        let is_vi = self.is_vi;
        self.spawn_bg(async move {
            let Some(handle) = rfd::AsyncFileDialog::new()
                .add_filter("Link Lists", &["txt", "ef2", "json"])
                .pick_file()
                .await
            else {
                return;
            };
            let path = handle.path().to_path_buf();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("txt")
                .to_string();
            let Ok(content) = tokio::fs::read_to_string(&path).await else {
                let _ = tx.send(AsyncEvent::Toast {
                    message: if is_vi {
                        "Không thể đọc tệp danh sách.".into()
                    } else {
                        "Failed to read link list file.".into()
                    },
                    is_error: true,
                });
                return;
            };
            let ev = match c.import_links(&ext, &content, save_dir, None, start_now).await {
                Ok(tasks) => AsyncEvent::Toast {
                    message: if is_vi {
                        format!("Đã nhập {} liên kết từ tệp .{ext}!", tasks.len())
                    } else {
                        format!("Imported {} links from .{ext}!", tasks.len())
                    },
                    is_error: false,
                },
                Err(e) => AsyncEvent::Toast {
                    message: e.to_string(),
                    is_error: true,
                },
            };
            let _ = tx.send(ev);
        });
    }

    pub fn export_links_to_dialog(&mut self, format: &str, _cx: &mut Context<Self>) {
        let fmt = format.to_string();
        let c = self.core.clone();
        let fallback_tasks = self.real_tasks.clone();
        let tx = self.event_tx.clone();
        let is_vi = self.is_vi;
        self.spawn_bg(async move {
            let Some(handle) = rfd::AsyncFileDialog::new()
                .set_file_name(format!("mindownloader_links.{fmt}"))
                .save_file()
                .await
            else {
                return;
            };
            let path = handle.path().to_path_buf();
            let exported = if let Some(ref core) = c {
                core.export_tasks(&fmt, None)
            } else {
                min_core::engine::batch::export_tasks_to_format(&fallback_tasks, &fmt)
                    .map(|s| (s, fallback_tasks.len()))
            };
            let ev = match exported {
                Ok((content, n)) => match tokio::fs::write(&path, content).await {
                    Ok(_) => AsyncEvent::Toast {
                        message: if is_vi {
                            format!("Đã xuất {n} liên kết ra {}", path.display())
                        } else {
                            format!("Exported {n} links to {}", path.display())
                        },
                        is_error: false,
                    },
                    Err(e) => AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    },
                },
                Err(e) => AsyncEvent::Toast {
                    message: e.to_string(),
                    is_error: true,
                },
            };
            let _ = tx.send(ev);
        });
    }

    /// Handles files dragged and dropped onto Main or Dropzone windows (`.url`, `.txt`, `.ef2`, `.json`).
    pub fn import_dropped_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let Some(c) = self.core.clone() else {
            return;
        };
        let tx = self.event_tx.clone();
        let save_dir = Some(self.settings.default_save_dir.clone());
        let is_vi = self.is_vi;
        self.spawn_bg(async move {
            let mut imported_total = 0usize;
            for path in paths {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let Ok(content) = tokio::fs::read_to_string(&path).await else {
                    continue;
                };
                if ext == "url" {
                    for line in content.lines() {
                        if let Some(u) = line
                            .trim()
                            .strip_prefix("URL=")
                            .or_else(|| line.trim().strip_prefix("url="))
                        {
                            let clean = u.trim();
                            if c.capture_external_url(clean, None, CaptureSource::Dropzone)
                                .await
                                .is_ok()
                            {
                                imported_total += 1;
                            }
                        }
                    }
                } else if matches!(ext.as_str(), "txt" | "ef2" | "json")
                    && let Ok(tasks) = c
                        .import_links(&ext, &content, save_dir.clone(), None, true)
                        .await
                {
                    imported_total += tasks.len();
                }
            }
            if imported_total > 0 {
                let _ = tx.send(AsyncEvent::Toast {
                    message: if is_vi {
                        format!("Đã nhận {imported_total} liên kết từ tệp kéo-thả!")
                    } else {
                        format!("Imported {imported_total} link(s) from dropped file(s)!")
                    },
                    is_error: false,
                });
            } else {
                let _ = tx.send(AsyncEvent::Toast {
                    message: if is_vi {
                        "Hỗ trợ kéo-thả tệp .url, .txt, .ef2 hoặc .json chứa danh sách liên kết."
                            .into()
                    } else {
                        "Drop .url, .txt, .ef2, or .json files containing download URLs.".into()
                    },
                    is_error: true,
                });
            }
        });
        cx.notify();
    }

    // =========================================================================
    // Queue Manager & Scheduler Actions (wired to min_core::scheduler)
    // =========================================================================

    pub fn create_new_queue(&mut self, cx: &mut Context<Self>) {
        let q = DownloadQueue {
            id: format!("q-{}", Uuid::new_v4().simple()),
            name: if self.is_vi {
                format!("Hàng đợi {}", self.queues.len() + 1)
            } else {
                format!("Queue {}", self.queues.len() + 1)
            },
            max_concurrent: 2,
            speed_limit_bps: Some(5 * 1024 * 1024),
            start_time: Some("00:00".into()),
            stop_time: Some("06:00".into()),
            active_days: vec![1, 2, 3, 4, 5],
            enabled_schedule: false,
            post_action: PostQueueAction::None,
            is_running: false,
            task_ids: Vec::new(),
        };
        self.queue_form = Some(QueueFormState::from_queue(&q));
        if let Some(ref c) = self.core {
            if let Ok(saved) = c.save_queue(q.clone()) {
                self.queues.push(saved);
            }
        } else {
            self.queues.push(q);
        }
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn save_current_queue(&mut self, cx: &mut Context<Self>) {
        let Some(ref form) = self.queue_form else {
            return;
        };
        let existing = self.queues.iter().find(|q| q.id == form.id);
        let updated_q = form.to_queue(existing);
        if let Some(ref c) = self.core {
            match c.save_queue(updated_q) {
                Ok(saved) => {
                    if let Ok(all) = c.list_queues() {
                        self.queues = all;
                    }
                    self.queue_form = Some(QueueFormState::from_queue(&saved));
                    self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
                    self.show_toast(
                        if self.is_vi {
                            format!("Đã lưu hàng đợi '{}'!", saved.name)
                        } else {
                            format!("Saved queue '{}'!", saved.name)
                        },
                        false,
                        cx,
                    );
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        } else {
            if let Some(slot) = self.queues.iter_mut().find(|q| q.id == updated_q.id) {
                *slot = updated_q;
            } else {
                self.queues.push(updated_q);
            }
            cx.notify();
        }
    }

    pub fn delete_queue(&mut self, queue_id: String, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let _ = c.delete_queue(&queue_id).await;
                let res = c.list_queues().map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::QueuesLoaded(res));
            });
        } else {
            self.queues.retain(|q| q.id != queue_id);
        }
        self.queue_form = self.queues.first().map(QueueFormState::from_queue);
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        cx.notify();
    }

    pub fn toggle_queue_running(&mut self, queue_id: String, start: bool, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let _ = if start {
                    c.start_queue(&queue_id).await
                } else {
                    c.stop_queue(&queue_id).await
                };
                let res = c.list_queues().map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::QueuesLoaded(res));
            });
        } else if let Some(q) = self.queues.iter_mut().find(|q| q.id == queue_id) {
            q.is_running = start;
        }
        cx.notify();
    }

    pub fn cancel_power_countdown(&mut self, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            c.cancel_power_action();
        }
        self.power_countdown = None;
        cx.notify();
    }

    // =========================================================================
    // Settings, Site Rules, RPC Bridge & Ed25519 Auto-Updater Actions
    // =========================================================================

    pub fn add_site_rule(
        &mut self,
        domain: String,
        user: String,
        pass: String,
        cx: &mut Context<Self>,
    ) {
        let clean_dom = domain.trim().to_string();
        if clean_dom.is_empty() {
            self.show_toast(
                if self.is_vi {
                    "Vui lòng nhập tên miền (vd: files.example.com)."
                } else {
                    "Please enter a domain pattern (e.g. files.example.com)."
                },
                true,
                cx,
            );
            return;
        }
        self.settings.site_rules.push(SiteRule {
            id: Uuid::new_v4().to_string(),
            domain_pattern: clean_dom,
            username: Some(user.trim().to_string()).filter(|s| !s.is_empty()),
            password: Some(pass).filter(|s| !s.is_empty()),
            user_agent: None,
            max_connections: None,
            custom_headers: None,
        });
        self.settings_inputs.site_domain.clear();
        self.settings_inputs.site_user.clear();
        self.settings_inputs.site_pass.clear();
        self.modal_sync_rev = self.modal_sync_rev.wrapping_add(1);
        self.save_settings(cx);
    }

    pub fn remove_site_rule(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.settings.site_rules.len() {
            self.settings.site_rules.remove(idx);
            self.save_settings(cx);
        }
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        let mut st = self.settings.clone();
        st.language = if self.is_vi { "vi".into() } else { "en".into() };
        st.ui_theme_mode = Some(theme_mode_key(self.theme_mode).into());
        st.ui_blur_mode = Some(backdrop_pref_key(self.backdrop_pref).into());

        if let Ok(mb) = self.settings_inputs.min_split_mb.trim().parse::<f64>()
            && mb > 0.0
        {
            st.min_split_size_bytes = (mb * 1024.0 * 1024.0) as u64;
        }
        if let Ok(mb) = self.settings_inputs.auto_capture_mb.trim().parse::<f64>()
            && mb >= 0.0
        {
            st.auto_capture_min_size_bytes = (mb * 1024.0 * 1024.0) as u64;
        }
        if let Ok(r) = self.settings_inputs.max_retries.trim().parse::<u32>() {
            st.max_retries = r.min(50);
        }
        if let Ok(ct) = self.settings_inputs.connect_timeout.trim().parse::<u64>() {
            st.connect_timeout_secs = ct.clamp(3, 300);
        }
        if let Ok(rt) = self.settings_inputs.read_timeout.trim().parse::<u64>() {
            st.read_timeout_secs = rt.clamp(5, 600);
        }
        st.default_user_agent =
            Some(self.settings_inputs.default_ua.trim().to_string()).filter(|s| !s.is_empty());
        st.global_speed_limit_bps = self
            .settings_inputs
            .global_limit_mb_s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(|mb| (mb * 1024.0 * 1024.0) as u64);

        // Preserve `None` unless bandwidth schedule is enabled or was already configured
        if self.settings_inputs.bw_enabled || st.bandwidth_schedule.is_some() {
            let bw_days: Vec<u8> = self
                .settings_inputs
                .bw_days
                .iter()
                .enumerate()
                .filter_map(|(i, &on)| on.then_some(i as u8))
                .collect();
            st.bandwidth_schedule = Some(BandwidthSchedule {
                enabled: self.settings_inputs.bw_enabled,
                start_time: self.settings_inputs.bw_start.trim().to_string(),
                stop_time: self.settings_inputs.bw_stop.trim().to_string(),
                active_days: bw_days,
                scheduled_speed_limit_bps: self
                    .settings_inputs
                    .bw_limit_mb_s
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| *v > 0.0)
                    .map(|mb| (mb * 1024.0 * 1024.0) as u64),
            });
        }

        st.proxy.host = self.settings_inputs.proxy_host.trim().to_string();
        if let Ok(port) = self.settings_inputs.proxy_port.trim().parse::<u16>() {
            st.proxy.port = port;
        }
        st.proxy.username =
            Some(self.settings_inputs.proxy_user.trim().to_string()).filter(|s| !s.is_empty());
        st.proxy.password =
            Some(self.settings_inputs.proxy_pass.clone()).filter(|s| !s.is_empty());
        st.proxy.bypass = self
            .settings_inputs
            .proxy_bypass
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        if let Ok(rpc_port) = self.settings_inputs.rpc_port.trim().parse::<u16>()
            && rpc_port >= 1024
        {
            st.rpc_port = rpc_port;
        }

        for rule in &mut st.category_rules {
            if let Some(ext_str) = self.settings_inputs.category_exts.get(&rule.category) {
                rule.extensions = ext_str
                    .split(',')
                    .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }

        self.settings = st.clone();

        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let is_vi = self.is_vi;
            self.spawn_bg(async move {
                match c.update_settings_full(st).await {
                    Ok(_) => {
                        let _ = tx.send(AsyncEvent::RefreshRpcStatus(c.rpc.status()));
                        let status = c.get_binary_tools_status().await;
                        let _ = tx.send(AsyncEvent::BinaryStatusLoaded(status));
                        let _ = tx.send(AsyncEvent::Toast {
                            message: if is_vi {
                                "Đã lưu toàn bộ cài đặt vào SQLite!".into()
                            } else {
                                "Saved all settings to SQLite!".into()
                            },
                            is_error: false,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::Toast {
                            message: e.to_string(),
                            is_error: true,
                        });
                    }
                }
            });
        } else {
            self.show_toast("Settings updated", false, cx);
        }
        cx.notify();
    }

    pub fn regenerate_rpc_token(&mut self, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            match c.regenerate_rpc_token() {
                Ok(updated) => {
                    self.settings = updated;
                    self.show_toast(
                        if self.is_vi {
                            "Đã tạo khóa X-Min-Token 256-bit mới!"
                        } else {
                            "Regenerated 256-bit X-Min-Token!"
                        },
                        false,
                        cx,
                    );
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        }
    }

    pub fn copy_to_clipboard(&mut self, text: &str, label: &str, cx: &mut Context<Self>) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text.to_string());
            self.show_toast(
                if self.is_vi {
                    format!("Đã sao chép {label} vào Clipboard!")
                } else {
                    format!("Copied {label} to Clipboard!")
                },
                false,
                cx,
            );
        }
    }

    pub fn paste_from_clipboard(&self) -> Option<String> {
        arboard::Clipboard::new()
            .ok()
            .and_then(|mut cb| cb.get_text().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn capture_from_clipboard_dropzone(&mut self, cx: &mut Context<Self>) {
        let Some(url) = self.paste_from_clipboard() else {
            self.show_toast(
                if self.is_vi {
                    "Clipboard đang trống."
                } else {
                    "Clipboard is empty."
                },
                true,
                cx,
            );
            return;
        };
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let u = url.clone();
            self.spawn_bg(async move {
                if let Err(e) = c
                    .capture_external_url(&u, None, CaptureSource::Dropzone)
                    .await
                {
                    let _ = tx.send(AsyncEvent::Toast {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
            });
        } else {
            self.request_open_capture_window(Some(url), cx);
        }
    }

    pub fn check_for_update(&mut self, manual: bool, cx: &mut Context<Self>) {
        self.check_for_update_internal(manual);
        cx.notify();
    }

    fn check_for_update_internal(&mut self, manual: bool) {
        self.update_checking = true;
        self.update_error = None;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            self.spawn_bg(async move {
                let res = c.check_for_update(manual).await.map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::UpdateChecked(res, manual));
            });
        }
    }

    pub fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.update_installing {
            return;
        }
        self.update_installing = true;
        if let Some(ref c) = self.core {
            let c = Arc::clone(c);
            let tx = self.event_tx.clone();
            let tx_p = self.event_tx.clone();
            self.spawn_bg(async move {
                let res = c
                    .install_available_update(move |ev| {
                        let _ = tx_p.send(AsyncEvent::UpdateProgress(ev));
                    })
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(AsyncEvent::UpdateInstallDone(res));
            });
        }
        cx.notify();
    }

    pub fn skip_update(&mut self, cx: &mut Context<Self>) {
        if let Some(ver) = self
            .update_info
            .as_ref()
            .and_then(|u| u.latest_version.clone())
            && let Some(ref c) = self.core
        {
            let _ = c.skip_update_version(&ver);
        }
        self.update_modal_open = false;
        cx.notify();
    }

    pub fn open_release_page(&self) {
        if let Some(ref c) = self.core {
            let url = self.update_info.as_ref().map(|u| u.release_url.as_str());
            let _ = c.open_release_page(url);
        }
    }

    pub fn backup_db_dialog(&mut self, _cx: &mut Context<Self>) {
        let Some(c) = self.core.clone() else {
            return;
        };
        let tx = self.event_tx.clone();
        let is_vi = self.is_vi;
        self.spawn_bg(async move {
            let Some(handle) = rfd::AsyncFileDialog::new()
                .set_file_name("mindownloader_backup.db")
                .save_file()
                .await
            else {
                return;
            };
            let path = handle.path().to_path_buf();
            let p_clone = path.clone();
            let res = tokio::task::spawn_blocking(move || c.backup_database(&p_clone)).await;
            let ev = match res {
                Ok(Ok(())) => AsyncEvent::Toast {
                    message: if is_vi {
                        format!("Đã sao lưu SQLite vào {}", path.display())
                    } else {
                        format!("Backed up SQLite DB to {}", path.display())
                    },
                    is_error: false,
                },
                Ok(Err(e)) => AsyncEvent::Toast {
                    message: e.to_string(),
                    is_error: true,
                },
                Err(e) => AsyncEvent::Toast {
                    message: e.to_string(),
                    is_error: true,
                },
            };
            let _ = tx.send(ev);
        });
    }

    pub fn vacuum_db(&mut self, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            match c.vacuum_database() {
                Ok(_) => self.show_toast("SQLite VACUUM hoàn tất!", false, cx),
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        }
    }

    pub fn cleanup_orphans(&mut self, cx: &mut Context<Self>) {
        if let Some(ref c) = self.core {
            let n = c.cleanup_orphan_temp_files();
            self.show_toast(format!("Đã dọn {n} tệp tạm .minpart mồ côi."), false, cx);
        }
    }

    pub fn test_notification(&self) {
        if let Some(ref c) = self.core {
            c.test_notification();
        }
    }

    pub fn open_extension_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(ref dir) = self.ext_dir {
            let _ = min_core::win_native::shell_open_path(std::path::Path::new(dir));
        } else {
            let fallback = std::path::PathBuf::from("browser-extension");
            if fallback.is_dir() {
                let _ = min_core::win_native::shell_open_path(&fallback);
            } else {
                self.show_toast(
                    if self.is_vi {
                        "Chưa tìm thấy thư mục browser-extension cạnh ứng dụng."
                    } else {
                        "browser-extension directory not found next to executable."
                    },
                    true,
                    cx,
                );
            }
        }
    }

    pub fn cycle_duplicate_policy(&mut self, cx: &mut Context<Self>) {
        self.settings.duplicate_url_policy = match self.settings.duplicate_url_policy {
            DuplicateUrlPolicy::AutoRename => DuplicateUrlPolicy::Skip,
            DuplicateUrlPolicy::Skip => DuplicateUrlPolicy::ResumeExisting,
            DuplicateUrlPolicy::ResumeExisting => DuplicateUrlPolicy::Overwrite,
            DuplicateUrlPolicy::Overwrite => DuplicateUrlPolicy::Prompt,
            DuplicateUrlPolicy::Prompt => DuplicateUrlPolicy::AutoRename,
        };
        cx.notify();
    }

    pub fn cycle_proxy_mode(&mut self, mode: ProxyMode, cx: &mut Context<Self>) {
        self.settings.proxy.mode = mode;
        cx.notify();
    }

    pub fn set_proxy_protocol(&mut self, proto: ProxyProtocol, cx: &mut Context<Self>) {
        self.settings.proxy.protocol = proto;
        cx.notify();
    }

    pub fn disk_free_label(&self) -> String {
        self.disk_free_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "SSD Ready".to_string())
    }
}

fn parse_theme_mode(raw: Option<&str>) -> ThemeMode {
    match raw.unwrap_or("vision_glass") {
        "vision_glass_light" => ThemeMode::VisionGlassLight,
        "obsidian_aurora" => ThemeMode::ObsidianAurora,
        "luminous_pearl" => ThemeMode::LuminousPearl,
        "optical_lite" => ThemeMode::OpticalLite,
        _ => ThemeMode::VisionGlass,
    }
}

fn theme_mode_key(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "vision_glass",
        ThemeMode::VisionGlassLight => "vision_glass_light",
        ThemeMode::ObsidianAurora => "obsidian_aurora",
        ThemeMode::LuminousPearl => "luminous_pearl",
        ThemeMode::OpticalLite => "optical_lite",
    }
}

fn parse_backdrop_pref(raw: Option<&str>) -> BackdropPreference {
    match raw.unwrap_or("acrylic") {
        "mica" => BackdropPreference::Win11Mica,
        "clear_glass" | "clear" => BackdropPreference::ClearGlass,
        _ => BackdropPreference::Win11Acrylic,
    }
}

fn backdrop_pref_key(pref: BackdropPreference) -> &'static str {
    match pref {
        BackdropPreference::Win11Acrylic => "acrylic",
        BackdropPreference::Win11Mica => "mica",
        BackdropPreference::ClearGlass => "clear_glass",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_task(
        id: &str,
        name: &str,
        cat: DownloadCategory,
        status: TaskStatus,
        speed_bps: u64,
        created_at_ms: i64,
    ) -> DownloadTaskSnapshot {
        DownloadTaskSnapshot {
            id: id.into(),
            url: format!("https://cdn.example.com/{name}"),
            final_url: None,
            file_name: name.into(),
            save_dir: "C:\\Downloads".into(),
            category: cat,
            total_bytes: Some(1_000_000),
            downloaded_bytes: if status == TaskStatus::Completed {
                1_000_000
            } else {
                500_000
            },
            speed_bps,
            eta_seconds: if speed_bps > 0 { Some(10) } else { None },
            resumable: true,
            status,
            queue_id: Some("main-queue".into()),
            active_connections: if speed_bps > 0 { 8 } else { 0 },
            max_connections: 16,
            segments: Vec::new(),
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
            created_at_ms,
            completed_at_ms: if status == TaskStatus::Completed {
                Some(created_at_ms + 1000)
            } else {
                None
            },
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        }
    }

    #[test]
    fn all_7_filter_views_and_5_settings_tabs_defined_bilingually() {
        assert_eq!(FilterView::ALL.len(), 7);
        for v in FilterView::ALL {
            assert!(!v.label(true).is_empty());
            assert!(!v.label(false).is_empty());
        }

        assert_eq!(SettingsTab::ALL.len(), 5);
        for st in SettingsTab::ALL {
            assert!(!st.label(true).is_empty());
            assert!(!st.label(false).is_empty());
        }

        assert_eq!(StatusFilter::ALL.len(), 6);
        assert_eq!(SortColumn::ALL.len(), 6);
    }

    #[test]
    fn all_4_window_roles_have_distinct_vi_en_titles() {
        let roles = [
            WindowRole::Main,
            WindowRole::CaptureWindow("cap-1".into()),
            WindowRole::TransferWindow("tx-1".into()),
            WindowRole::DropzoneWindow,
        ];
        assert_eq!(roles.len(), 4);
        let vi_titles: HashSet<String> = roles.iter().map(|r| r.title(true)).collect();
        let en_titles: HashSet<String> = roles.iter().map(|r| r.title(false)).collect();
        assert_eq!(vi_titles.len(), 4);
        assert_eq!(en_titles.len(), 4);
    }

    #[test]
    fn batch_wildcard_url_expansion_supports_dotdot_and_hyphen() {
        let items = expand_batch_urls("https://cdn.example.com/file_[01..05].zip", None).unwrap();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].url, "https://cdn.example.com/file_01.zip");
        assert_eq!(items[4].url, "https://cdn.example.com/file_05.zip");
        assert_eq!(items[0].suggested_file_name, "file_01.zip");
        assert_eq!(items[0].category, DownloadCategory::Compressed);

        let stepped =
            expand_batch_urls("https://cdn.example.com/ep_[02..06:2]_[a..b].mp4", None).unwrap();
        assert_eq!(stepped.len(), 6);
        assert_eq!(stepped[0].url, "https://cdn.example.com/ep_02_a.mp4");
        assert_eq!(stepped[5].url, "https://cdn.example.com/ep_06_b.mp4");

        let multi = expand_batch_urls(
            "https://cdn.example.com/a_[1-2].iso\nhttps://cdn.example.com/b.pdf",
            None,
        )
        .unwrap();
        assert_eq!(multi.len(), 3);
    }

    #[test]
    fn checksum_verification_matches_and_rejects_mismatches() {
        let sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(verify_checksum_strings(sha, "").unwrap(), None);
        assert_eq!(
            verify_checksum_strings(sha, &sha.to_uppercase()).unwrap(),
            Some(true)
        );
        assert_eq!(
            verify_checksum_strings(sha, &format!("sha256:{sha}")).unwrap(),
            Some(true)
        );
        let wrong = "0".repeat(64);
        assert_eq!(verify_checksum_strings(sha, &wrong).unwrap(), Some(false));

        let md5 = "d41d8cd98f00b204e9800998ecf8427e";
        assert_eq!(
            verify_checksum_strings(md5, &format!("md5:{md5}")).unwrap(),
            Some(true)
        );
    }

    #[test]
    fn store_filtering_sorting_and_queue_form_roundtrip() {
        let tasks = vec![
            test_task(
                "t1",
                "app.iso",
                DownloadCategory::Programs,
                TaskStatus::Downloading,
                50_000_000,
                100,
            ),
            test_task(
                "t2",
                "movie.mkv",
                DownloadCategory::Video,
                TaskStatus::Downloading,
                20_000_000,
                200,
            ),
            test_task(
                "t3",
                "pack.zip",
                DownloadCategory::Compressed,
                TaskStatus::Paused,
                0,
                300,
            ),
            test_task(
                "t4",
                "tool.exe",
                DownloadCategory::Programs,
                TaskStatus::Completed,
                0,
                400,
            ),
        ];
        let mut store = DownloaderStore::new_for_test(tasks);
        assert_eq!(store.visible_tasks().len(), 4);

        store.active_view = FilterView::Completed;
        assert_eq!(store.visible_tasks().len(), 1);

        store.active_view = FilterView::Active;
        assert_eq!(store.visible_tasks().len(), 2);

        store.active_view = FilterView::All;
        store.sort_col = SortColumn::Speed;
        store.sort_asc = false;
        let sorted = store.visible_tasks();
        assert!(sorted[0].speed_bps >= sorted[1].speed_bps);

        let counts = store.category_counts_all();
        assert_eq!(counts[0], (DownloadCategory::Video, 1));
        assert_eq!(counts[1], (DownloadCategory::Compressed, 1));
        assert_eq!(counts[2], (DownloadCategory::Programs, 2));

        let qf = store.queue_form.as_ref().unwrap();
        let rebuilt = qf.to_queue(store.queues.first());
        assert_eq!(rebuilt.name, "Main Queue");
        assert_eq!(rebuilt.post_action, PostQueueAction::Sleep);
        assert_eq!(rebuilt.speed_limit_bps, Some(10 * 1024 * 1024));
    }
}
