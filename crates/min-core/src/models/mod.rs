use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Probing,
    Queued,
    Downloading,
    MergingMedia,
    VerifyingChecksum,
    Paused,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DownloadCategory {
    Compressed,
    Programs,
    Video,
    Music,
    Documents,
    Other,
}

impl DownloadCategory {
    pub fn from_filename(filename: &str) -> Self {
        let ext = filename
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" => Self::Compressed,
            "exe" | "msi" | "msix" | "iso" | "img" | "dmg" | "deb" | "rpm" | "apk" => {
                Self::Programs
            }
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "ts" | "m4v" | "m3u8" => Self::Video,
            "mp3" | "flac" | "wav" | "aac" | "ogg" | "m4a" | "opus" => Self::Music,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "csv"
            | "epub" => Self::Documents,
            _ => Self::Other,
        }
    }

    pub fn subfolder_name(&self) -> &'static str {
        match self {
            Self::Compressed => "Compressed",
            Self::Programs => "Programs",
            Self::Video => "Video",
            Self::Music => "Music",
            Self::Documents => "Documents",
            Self::Other => "General",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake3,
    Crc32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    #[default]
    None,
    System,
    Manual,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyProtocol {
    #[default]
    Http,
    Https,
    Socks5,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub bypass: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateUrlPolicy {
    #[default]
    AutoRename,
    Prompt,
    Overwrite,
    Skip,
    ResumeExisting,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskPostAction {
    #[default]
    None,
    AutoExtract,
    DefenderScan,
    AutoExtractAndScan,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct BandwidthSchedule {
    pub enabled: bool,
    pub start_time: String, // "HH:MM"
    pub stop_time: String,  // "HH:MM"
    pub active_days: Vec<u8>,
    pub scheduled_speed_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteRule {
    pub id: String,
    pub domain_pattern: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub user_agent: Option<String>,
    pub custom_headers: Option<HashMap<String, String>>,
    pub max_connections: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub index: u32,
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub duration_seconds: Option<u64>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskPropertiesRequest {
    pub task_id: String,
    pub url: Option<String>,
    pub file_name: Option<String>,
    pub save_dir: Option<String>,
    pub category: Option<DownloadCategory>,
    pub max_connections: Option<u16>,
    pub speed_limit_bps: Option<u64>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub custom_headers: Option<HashMap<String, String>>,
    pub checksum_algo: Option<ChecksumAlgorithm>,
    pub expected_checksum: Option<String>,
    pub post_action: Option<TaskPostAction>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SegmentState {
    Idle,
    Connecting,
    Downloading,
    Completed,
    Retrying,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentSnapshot {
    pub index: u16,
    pub start_byte: u64,
    pub current_byte: u64,
    pub end_byte: u64,
    pub speed_bps: u64,
    pub state: SegmentState,
    pub was_split: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionLogEntry {
    pub timestamp_ms: i64,
    pub segment_index: u16,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTaskSnapshot {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub final_url: Option<String>,
    pub file_name: String,
    pub save_dir: String,
    pub category: DownloadCategory,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
    #[serde(default)]
    pub resumable: bool,
    pub status: TaskStatus,
    #[serde(default)]
    pub queue_id: Option<String>,
    #[serde(default)]
    pub active_connections: u16,
    #[serde(default)]
    pub max_connections: u16,
    #[serde(default)]
    pub segments: Vec<SegmentSnapshot>,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub checksum_algo: Option<ChecksumAlgorithm>,
    #[serde(default)]
    pub expected_checksum: Option<String>,
    #[serde(default)]
    pub computed_checksum: Option<String>,
    #[serde(default)]
    pub checksum_verified: Option<bool>,
    #[serde(default)]
    pub is_media_stream: bool,
    #[serde(default)]
    pub media_format_id: Option<String>,
    #[serde(default)]
    pub audio_only: bool,
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub completed_at_ms: Option<i64>,
    #[serde(default)]
    pub post_action: Option<TaskPostAction>,
    #[serde(default)]
    pub av_scan_status: Option<String>,
    #[serde(default)]
    pub extracted_dir: Option<String>,
    #[serde(default)]
    pub allow_insecure_tls: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDownloadRequest {
    pub url: String,
    pub file_name: Option<String>,
    pub save_dir: Option<String>,
    pub category: Option<DownloadCategory>,
    pub max_connections: Option<u16>,
    pub start_immediately: Option<bool>,
    pub queue_id: Option<String>,
    pub speed_limit_bps: Option<u64>,
    pub checksum_algo: Option<ChecksumAlgorithm>,
    pub expected_checksum: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub custom_headers: Option<HashMap<String, String>>,
    pub is_media_stream: Option<bool>,
    pub media_format_id: Option<String>,
    pub audio_only: Option<bool>,
    pub embed_subtitles: Option<bool>,
    #[serde(default)]
    pub selected_audio_track_ids: Option<Vec<String>>,
    #[serde(default)]
    pub selected_subtitle_ids: Option<Vec<String>>,
    #[serde(default)]
    pub standalone_track_mode: Option<String>,
    #[serde(default)]
    pub output_container: Option<String>,
    #[serde(default)]
    pub embed_chapters: Option<bool>,
    #[serde(default)]
    pub sniffed_subtitles: Option<Vec<SniffedSubtitleHint>>,
    #[serde(default)]
    pub post_action: Option<TaskPostAction>,
    #[serde(default)]
    pub auth_username: Option<String>,
    #[serde(default)]
    pub auth_password: Option<String>,
    #[serde(default)]
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub duplicate_resolution: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeUrlRequest {
    pub url: String,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeUrlResult {
    pub url: String,
    pub final_url: String,
    pub suggested_file_name: String,
    pub content_type: Option<String>,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub category: DownloadCategory,
    pub default_save_dir: String,
    pub disk_free_bytes: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchExpandRequest {
    pub pattern: String,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPreviewItem {
    pub url: String,
    pub suggested_file_name: String,
    pub category: DownloadCategory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormatOption {
    pub format_id: String,
    pub ext: String,
    pub resolution: String,
    pub fps: Option<f32>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize_approx: Option<u64>,
    pub is_audio_only: bool,
    pub has_audio: bool,
    pub has_video: bool,
    pub label: String,
    #[serde(default)]
    pub stream_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaAudioTrackOption {
    pub id: String,
    pub label: String,
    pub language: Option<String>,
    pub stream_url: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSubtitleTrackOption {
    pub id: String,
    pub label: String,
    pub language: Option<String>,
    pub url: String,
    pub format: String,
    #[serde(default)]
    pub is_generated_bilingual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaEpisodeChapter {
    pub number: u32,
    pub title: String,
    pub start_seconds: f64,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SniffedSubtitleHint {
    pub url: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbeResult {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub is_playlist: bool,
    pub playlist_count: Option<u32>,
    pub formats: Vec<MediaFormatOption>,
    pub ytdlp_available: bool,
    pub ffmpeg_available: bool,
    #[serde(default)]
    pub engine_type: Option<String>,
    #[serde(default)]
    pub master_url: Option<String>,
    #[serde(default)]
    pub audio_tracks: Vec<MediaAudioTrackOption>,
    #[serde(default)]
    pub subtitle_tracks: Vec<MediaSubtitleTrackOption>,
    #[serde(default)]
    pub chapters: Vec<MediaEpisodeChapter>,
    #[serde(default)]
    pub playlist_entries: Vec<PlaylistEntry>,
    #[serde(default)]
    pub stream_warning: Option<String>,
    #[serde(default)]
    pub stream_downloadable: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PostQueueAction {
    None,
    Notify,
    OpenFolder,
    Sleep,
    Shutdown,
}

pub const LEGACY_STATIC_RPC_TOKEN: &str = "min-dl-local-bridge-v1";

/// Generates a 256-bit cryptographically random hex token (64 chars) using OS CSPRNG via UUID v4.
pub fn generate_rpc_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadQueue {
    pub id: String,
    pub name: String,
    #[serde(default = "default_queue_max_concurrent")]
    pub max_concurrent: u16,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub stop_time: Option<String>,
    #[serde(default)]
    pub active_days: Vec<u8>,
    #[serde(default)]
    pub enabled_schedule: bool,
    #[serde(default = "default_post_queue_action")]
    pub post_action: PostQueueAction,
    #[serde(default)]
    pub is_running: bool,
    #[serde(default)]
    pub task_ids: Vec<String>,
}

fn default_queue_max_concurrent() -> u16 {
    4
}

fn default_post_queue_action() -> PostQueueAction {
    PostQueueAction::None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRule {
    pub category: DownloadCategory,
    #[serde(default)]
    pub extensions: Vec<String>,
    pub save_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language: String,
    pub theme: String,
    pub default_save_dir: String,
    pub default_max_connections: u16,
    pub min_split_size_bytes: u64,
    pub global_speed_limit_bps: Option<u64>,
    pub speed_limiter_enabled: bool,
    pub clipboard_monitor_enabled: bool,
    pub close_to_tray: bool,
    pub launch_at_startup: bool,
    pub start_minimized_to_tray: bool,
    pub show_mini_widget: bool,
    pub rpc_port: u16,
    pub rpc_token: String,
    pub ffmpeg_path: Option<String>,
    pub ytdlp_path: Option<String>,
    pub category_rules: Vec<CategoryRule>,
    pub auto_capture_min_size_bytes: u64,
    pub auto_check_updates: bool,
    pub skipped_update_version: Option<String>,
    pub standalone_capture_window: bool,
    pub skip_capture_dialog: bool,
    pub clipboard_popup_enabled: bool,
    pub auto_open_transfer_window_manual: bool,
    pub auto_close_transfer_on_complete: bool,
    pub proxy: ProxySettings,
    pub max_retries: u32,
    pub retry_base_delay_ms: u64,
    pub connect_timeout_secs: u64,
    pub read_timeout_secs: u64,
    pub duplicate_url_policy: DuplicateUrlPolicy,
    pub default_user_agent: Option<String>,
    pub allow_insecure_tls: bool,
    pub custom_ca_cert_path: Option<String>,
    pub notifications_enabled: bool,
    pub completion_sound_enabled: bool,
    pub bandwidth_schedule: Option<BandwidthSchedule>,
    pub site_rules: Vec<SiteRule>,
    pub auto_extract_archives: bool,
    pub antivirus_scan_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let base_dl = dirs::download_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Downloads"))
            .join("MinDownloader");
        let base_str = base_dl.to_string_lossy().to_string();

        let rules = vec![
            CategoryRule {
                category: DownloadCategory::Compressed,
                extensions: vec!["zip", "rar", "7z", "tar", "gz", "xz"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                save_dir: base_dl.join("Compressed").to_string_lossy().to_string(),
            },
            CategoryRule {
                category: DownloadCategory::Programs,
                extensions: vec!["exe", "msi", "iso", "img", "apk"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                save_dir: base_dl.join("Programs").to_string_lossy().to_string(),
            },
            CategoryRule {
                category: DownloadCategory::Video,
                extensions: vec!["mp4", "mkv", "webm", "avi", "mov", "ts"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                save_dir: base_dl.join("Video").to_string_lossy().to_string(),
            },
            CategoryRule {
                category: DownloadCategory::Music,
                extensions: vec!["mp3", "flac", "wav", "m4a", "aac", "ogg"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                save_dir: base_dl.join("Music").to_string_lossy().to_string(),
            },
            CategoryRule {
                category: DownloadCategory::Documents,
                extensions: vec!["pdf", "docx", "xlsx", "pptx", "epub", "txt"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                save_dir: base_dl.join("Documents").to_string_lossy().to_string(),
            },
        ];

        Self {
            language: "vi".to_string(),
            theme: "dark".to_string(),
            default_save_dir: base_str,
            default_max_connections: 16,
            min_split_size_bytes: 1_048_576, // 1 MiB
            global_speed_limit_bps: None,
            speed_limiter_enabled: false,
            clipboard_monitor_enabled: true,
            close_to_tray: true,
            launch_at_startup: false,
            start_minimized_to_tray: true,
            show_mini_widget: false,
            rpc_port: 46890,
            rpc_token: generate_rpc_token(),
            ffmpeg_path: None,
            ytdlp_path: None,
            category_rules: rules,
            auto_capture_min_size_bytes: 1_048_576, // 1 MiB
            auto_check_updates: true,
            skipped_update_version: None,
            standalone_capture_window: true,
            skip_capture_dialog: false,
            clipboard_popup_enabled: true,
            auto_open_transfer_window_manual: false,
            auto_close_transfer_on_complete: false,
            proxy: ProxySettings::default(),
            max_retries: 5,
            retry_base_delay_ms: 250,
            connect_timeout_secs: 20,
            read_timeout_secs: 30,
            duplicate_url_policy: DuplicateUrlPolicy::AutoRename,
            default_user_agent: None,
            allow_insecure_tls: false,
            custom_ca_cert_path: None,
            notifications_enabled: true,
            completion_sound_enabled: true,
            bandwidth_schedule: None,
            site_rules: Vec::new(),
            auto_extract_archives: false,
            antivirus_scan_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryFrame {
    pub timestamp_ms: i64,
    pub total_download_speed_bps: u64,
    pub active_task_count: usize,
    pub tasks: Vec<DownloadTaskSnapshot>,
    pub recent_logs: HashMap<String, Vec<ConnectionLogEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInterceptPayload {
    pub url: String,
    #[serde(default)]
    pub page_url: Option<String>,
    pub file_name: Option<String>,
    pub file_size: Option<u64>,
    pub mime_type: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub tab_title: Option<String>,
    pub is_media_stream: Option<bool>,
    #[serde(default)]
    pub sniffed_subtitles: Option<Vec<SniffedSubtitleHint>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSource {
    Extension,
    Clipboard,
    Dropzone,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSessionSnapshot {
    pub capture_id: String,
    pub source: CaptureSource,
    pub payload: ExtensionInterceptPayload,
    pub created_at_ms: i64,
    #[serde(default)]
    pub initial_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumVerifyResult {
    pub task_id: String,
    pub algorithm: ChecksumAlgorithm,
    pub computed_checksum: String,
    pub expected_checksum: Option<String>,
    pub matched: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryToolStatus {
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_version: Option<String>,
    pub ytdlp_available: bool,
    pub ytdlp_path: Option<String>,
    pub ytdlp_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcBridgeStatus {
    pub running: bool,
    pub bound_port: Option<u16>,
    pub configured_port: u16,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMessagingStatus {
    pub registered: bool,
    pub host_name: String,
    pub chromium_manifest_path: Option<String>,
    pub firefox_manifest_path: Option<String>,
    pub allowed_chromium_origins: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionPairRequestEvent {
    pub request_id: String,
    pub extension_origin: String,
    pub extension_id: Option<String>,
    pub browser_name: String,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub checked_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f64,
    pub speed_bps: u64,
    pub message: Option<String>,
}

pub mod events {
    pub const TELEMETRY: &str = "min://telemetry";
    pub const INTERCEPT_DOWNLOAD: &str = "min://intercept-download";
    pub const CLIPBOARD_URL: &str = "min://clipboard-url";
    pub const POWER_COUNTDOWN: &str = "min://power-countdown";
    pub const TASK_COMPLETED: &str = "min://task-completed";
    pub const SETTINGS_CHANGED: &str = "min://settings-changed";
    pub const QUEUE_COMPLETED: &str = "min://queue-completed";
    pub const UPDATE_AVAILABLE: &str = "min://update-available";
    pub const UPDATE_PROGRESS: &str = "min://update-progress";
    pub const CHECK_UPDATE_REQUESTED: &str = "min://check-update-requested";
    pub const FOCUS_TASK: &str = "min://focus-task";
    pub const EXTENSION_PAIR_REQUEST: &str = "min://extension-pair-request";
}
