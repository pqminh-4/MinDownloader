//! Structured state models for MinDownloader Iced v2.0 Pro Workstation (3 Tiers + Multi-Window Daemon).

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use min_core::models::{
    AppSettings, BatchPreviewItem, ChecksumAlgorithm, ChecksumVerifyResult, DownloadCategory,
    DownloadQueue, MediaProbeResult, PostQueueAction, ProbeUrlResult, TaskPostAction,
};
use min_core::runtime::CapturedEventEnvelope;

use crate::messages::{CaptureMode, MediaFormatFilter};
use crate::telemetry_widgets::SpeedHistorySampler;

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct AddDownloadForm {
    pub editing_task_id: Option<String>,
    pub url: String,
    pub probing: bool,
    pub probe_result: Option<ProbeUrlResult>,
    pub file_name: String,
    pub save_dir: String,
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
}

#[derive(Debug, Clone)]
pub struct CaptureWindowState {
    pub capture_id: String,
    pub envelope: CapturedEventEnvelope,
    pub mode: CaptureMode,
    pub probing: bool,
    pub probe_result: Option<ProbeUrlResult>,
    pub media_probe: Option<MediaProbeResult>,
    pub file_name: String,
    pub save_dir: String,
    pub max_connections: u16,
    pub selected_format_id: String,
}

impl CaptureWindowState {
    pub fn from_envelope(env: CapturedEventEnvelope, settings: &AppSettings) -> Self {
        let is_media = env.payload.is_media_stream.unwrap_or(false);
        let suggested = env
            .payload
            .file_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_default();
        Self {
            capture_id: env.capture_id.clone(),
            envelope: env,
            mode: if is_media {
                CaptureMode::Media
            } else {
                CaptureMode::Direct
            },
            probing: false,
            probe_result: None,
            media_probe: None,
            file_name: suggested,
            save_dir: settings.default_save_dir.clone(),
            max_connections: settings.default_max_connections,
            selected_format_id: "best".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferWindowState {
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

impl TransferWindowState {
    pub fn new(task_id: String, auto_close: bool) -> Self {
        Self {
            task_id,
            pinned_on_top: false,
            show_logs: false,
            speed_sampler: SpeedHistorySampler::new(60),
            peak_bps: 0,
            auto_open_file: false,
            auto_open_folder: false,
            auto_close_on_complete: auto_close,
            completion_handled: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaGrabberState {
    pub url: String,
    pub referer: String,
    pub cookies: String,
    pub show_auth_drawer: bool,
    pub probing: bool,
    pub probe_result: Option<MediaProbeResult>,
    pub format_filter: MediaFormatFilter,
    pub selected_format_id: String,
    pub selected_playlist_indices: HashSet<usize>,
    pub selected_audio_ids: HashSet<String>,
    pub selected_subtitle_ids: HashSet<String>,
    pub standalone_mode: String, // "muxed" | "audio_only" | "subtitle_only"
    pub output_container: String, // "mkv" | "mp4" | "m4a" | "mp3" | "srt"
    pub embed_chapters: bool,
    pub save_dir: String,
    pub installing_ytdlp: bool,
    pub installing_ffmpeg: bool,
}

impl MediaGrabberState {
    pub fn new(default_dir: &str) -> Self {
        Self {
            url: String::new(),
            referer: String::new(),
            cookies: String::new(),
            show_auth_drawer: false,
            probing: false,
            probe_result: None,
            format_filter: MediaFormatFilter::All,
            selected_format_id: "best".to_string(),
            selected_playlist_indices: HashSet::new(),
            selected_audio_ids: HashSet::new(),
            selected_subtitle_ids: HashSet::new(),
            standalone_mode: "muxed".to_string(),
            output_container: "mkv".to_string(),
            embed_chapters: true,
            save_dir: default_dir.to_string(),
            installing_ytdlp: false,
            installing_ffmpeg: false,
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
            start_immediately: false,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueFormState {
    pub id: String,
    pub name: String,
    pub max_concurrent: u16,
    pub speed_limit_mb_s: String,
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
            speed_limit_mb_s: q
                .speed_limit_bps
                .map(|b| format!("{:.1}", b as f64 / (1024.0 * 1024.0)))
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
            .speed_limit_mb_s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(|mb| (mb * 1024.0 * 1024.0) as u64);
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

#[derive(Debug, Clone, Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub highlighted: usize,
}

/// Editable text mirrors for numeric/nested settings fields so Iced text_inputs stay responsive.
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
    pub new_site_domain: String,
    pub new_site_user: String,
    pub new_site_pass: String,
}

impl SettingsInputs {
    pub fn from_settings(s: &AppSettings) -> Self {
        let mut bw_days = [true; 7];
        let (bw_enabled, bw_start, bw_stop, bw_limit_mb_s) = if let Some(ref bw) = s.bandwidth_schedule {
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
            (false, "09:00".to_string(), "18:00".to_string(), "5.0".to_string())
        };

        let mut category_exts = HashMap::new();
        for rule in &s.category_rules {
            category_exts.insert(rule.category, rule.extensions.join(", "));
        }

        Self {
            min_split_mb: format!("{:.1}", s.min_split_size_bytes as f64 / (1024.0 * 1024.0)),
            auto_capture_mb: format!("{:.1}", s.auto_capture_min_size_bytes as f64 / (1024.0 * 1024.0)),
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
            new_site_domain: String::new(),
            new_site_user: String::new(),
            new_site_pass: String::new(),
        }
    }
}
