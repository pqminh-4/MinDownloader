pub mod bilingual_srt;
pub mod hls_downloader;
pub mod page_analyzer;

use crate::engine::probe::format_cli_proxy_url;
use crate::engine::{
    resolve_category_and_save_dir, resolve_unique_filename, sanitize_filename, DownloadManager,
};
use crate::models::{
    AddDownloadRequest, AppSettings, BinaryToolStatus, DownloadCategory, DownloadTaskSnapshot,
    MediaFormatOption, MediaProbeResult, PlaylistEntry, SniffedSubtitleHint, TaskStatus,
};
use crate::win_native::{validate_custom_binary_path, ProcessJobGuard};
use anyhow::{anyhow, bail, Context, Result};
use dashmap::DashMap;
use futures_util::StreamExt;
use hls_downloader::{execute_native_hls_job, NativeHlsJobSpec, HLS_SPEC_HEADER_KEY};
use regex::Regex;
use serde_json::Value;
use sha2::Digest as _;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{watch, Notify, RwLock};
use url::Url;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const FINAL_PATH_PREFIX: &str = "MIN_FINAL_PATH:";
const MAX_YTDLP_BINARY_BYTES: u64 = 150 * 1024 * 1024; // 150 MiB cap
const MAX_FFMPEG_ARCHIVE_BYTES: u64 = 250 * 1024 * 1024; // 250 MiB cap
const MAX_FFMPEG_EXTRACTED_BINARY_BYTES: u64 = 250 * 1024 * 1024; // 250 MiB cap per extracted .exe
const BINARY_CACHE_TTL: Duration = Duration::from_secs(60);

fn app_private_tmp_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader")
        .join("tmp")
}

/// Scans and deletes stale temporary media cookie & yt-dlp config files left behind by
/// hard process termination (power loss, crash, or `taskkill /F`) in both private app tmp
/// and legacy `%TEMP%` directories (P1-11).
pub fn cleanup_stale_media_temp_files() -> usize {
    let mut removed = 0usize;
    let dirs_to_check = [app_private_tmp_dir(), std::env::temp_dir()];
    for dir in dirs_to_check {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                let is_min_secret_tmp = (s.starts_with("min_cookies_") && s.ends_with(".txt"))
                    || (s.starts_with("min_ytdlp_") && s.ends_with(".conf"));
                if is_min_secret_tmp && std::fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// RAII temporary Netscape cookie file placed inside user-private `%APPDATA%\MinDownloader\tmp\`
/// for passing browser cookies to `yt-dlp` securely without exposing secrets in CLI arguments.
struct TempCookieFileGuard {
    path: PathBuf,
}

impl TempCookieFileGuard {
    fn create_from_header(url_str: &str, cookie_header: &str) -> Option<Self> {
        let parsed = Url::parse(url_str).ok()?;
        let host = parsed.host_str()?.trim();
        if host.is_empty() {
            return None;
        }
        let secure = if parsed.scheme().eq_ignore_ascii_case("https") {
            "TRUE"
        } else {
            "FALSE"
        };
        let mut netscape = String::from("# Netscape HTTP Cookie File\n");
        let mut count = 0usize;
        for part in cookie_header.split(';') {
            let trimmed = part.trim();
            if let Some((name, val)) = trimmed.split_once('=') {
                let n = name.trim();
                let v = val.trim();
                if !n.is_empty() && !n.contains('\t') && !v.contains('\n') {
                    // domain, include_subdomains, path, secure, expires, name, value
                    netscape.push_str(&format!(".{host}\tTRUE\t/\t{secure}\t0\t{n}\t{v}\n"));
                    count += 1;
                }
            }
        }
        if count == 0 {
            return None;
        }
        let tmp_dir = app_private_tmp_dir();
        let _ = std::fs::create_dir_all(&tmp_dir);
        let path = tmp_dir.join(format!(
            "min_cookies_{}.txt",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&path, netscape.as_bytes()).ok()?;
        Some(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempCookieFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// RAII temporary `yt-dlp` config file for passing `--proxy <url>` (which may contain credentials)
/// via `--config-location` instead of leaking plaintext proxy passwords in process CLI args (P1-10).
struct TempYtdlpConfigGuard {
    path: PathBuf,
}

impl TempYtdlpConfigGuard {
    fn create_for_proxy(proxy_url: &str) -> Option<Self> {
        let clean = sanitize_header_value(proxy_url);
        if clean.is_empty() {
            return None;
        }
        let tmp_dir = app_private_tmp_dir();
        let _ = std::fs::create_dir_all(&tmp_dir);
        let path = tmp_dir.join(format!(
            "min_ytdlp_{}.conf",
            uuid::Uuid::new_v4().simple()
        ));
        let escaped = clean.replace('\\', "\\\\").replace('"', "\\\"");
        let content = format!("--proxy \"{escaped}\"\n");
        std::fs::write(&path, content.as_bytes()).ok()?;
        Some(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempYtdlpConfigGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelReason {
    None,
    Pause,
    Delete,
}

struct ActiveMediaHandle {
    cancel_tx: watch::Sender<CancelReason>,
    done_notify: Arc<Notify>,
}

struct CachedBinaryStatus {
    custom_ffmpeg: Option<String>,
    custom_ytdlp: Option<String>,
    fetched_at: Instant,
    status: BinaryToolStatus,
}

pub(crate) fn configure_hidden_cmd(cmd: &mut Command) {
    cmd.kill_on_drop(true);
    cmd.env("PYTHONUTF8", "1");
    cmd.env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.as_std_mut().creation_flags(CREATE_NO_WINDOW);
    }
}

fn app_bin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader")
        .join("bin")
}

fn sanitize_header_value(raw: &str) -> String {
    raw.chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn validate_media_url(raw: &str) -> Result<String> {
    let clean = raw.trim();
    if clean.is_empty() {
        bail!("Media URL must not be empty");
    }
    if clean.starts_with('-') {
        bail!("Invalid media URL: must not begin with '-'");
    }
    let parsed = Url::parse(clean).with_context(|| format!("Invalid media URL: {clean}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!(
            "Unsupported media URL scheme '{}'; only http and https are allowed",
            parsed.scheme()
        );
    }
    Ok(clean.to_string())
}

pub fn validate_media_format_id(raw: &str) -> Result<String> {
    let clean = raw.trim();
    if clean.is_empty() || clean.starts_with('-') || clean.len() > 128 {
        bail!("Invalid media format selector");
    }
    let valid = clean
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '.' | '/' | ',' | '-'));
    if !valid {
        bail!("Unsupported characters in media format selector: {clean}");
    }
    Ok(clean.to_string())
}

pub fn discover_ffmpeg_path(custom: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(validated) = validate_custom_binary_path(p, &["ffmpeg"]) {
            return Some(validated);
        }
        tracing::warn!("Ignoring invalid custom ffmpeg_path: {}", p);
    }

    // Check managed MinDownloader bin folder first (installed via 1-Click FFmpeg installer)
    let managed = app_bin_dir().join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if managed.is_file() {
        return Some(managed);
    }

    if let Some(found) = find_in_path("ffmpeg") {
        return Some(found);
    }

    if let Some(local_app_data) = dirs::data_local_dir() {
        let winget_pkgs = local_app_data
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(winget_pkgs) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("ffmpeg") {
                    if let Some(exe) = walk_for_exe(&entry.path(), "ffmpeg.exe", 3) {
                        return Some(exe);
                    }
                }
            }
        }
    }

    None
}

pub fn discover_ytdlp_path(custom: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(validated) = validate_custom_binary_path(p, &["yt-dlp", "yt-dlp_x86"]) {
            return Some(validated);
        }
        tracing::warn!("Ignoring invalid custom ytdlp_path: {}", p);
    }

    let managed = app_bin_dir().join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" });
    if managed.is_file() {
        return Some(managed);
    }

    find_in_path("yt-dlp")
}

fn find_in_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let candidates = if cfg!(windows) {
        vec![format!("{bin_name}.exe"), bin_name.to_string()]
    } else {
        vec![bin_name.to_string()]
    };

    for dir in std::env::split_paths(&path_var) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn walk_for_exe(dir: &Path, target_name: &str, max_depth: usize) -> Option<PathBuf> {
    if max_depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .map(|n| n.to_string_lossy().eq_ignore_ascii_case(target_name))
                .unwrap_or(false)
        {
            return Some(path);
        } else if path.is_dir() {
            if let Some(found) = walk_for_exe(&path, target_name, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

async fn read_binary_version(exe: &Path, arg: &str) -> Option<String> {
    let mut cmd = Command::new(exe);
    configure_hidden_cmd(&mut cmd);
    let out = tokio::time::timeout(
        Duration::from_secs(5),
        cmd.arg(arg)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let first_line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    Some(first_line)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedYtdlpProgress {
    pub percent: f64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub is_merging: bool,
    pub destination_file: Option<String>,
    pub is_final_path: bool,
}

pub fn parse_size_unit_bytes(num_str: &str, unit_str: &str) -> Option<u64> {
    let val: f64 = num_str.trim().parse().ok()?;
    let mult: f64 = match unit_str.trim() {
        "B" => 1.0,
        "KiB" | "KB" => 1024.0,
        "MiB" | "MB" => 1024.0 * 1024.0,
        "GiB" | "GB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" | "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((val * mult) as u64)
}

fn parse_eta_str(raw: &str) -> Option<u64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    match parts.as_slice() {
        [mm, ss] => Some(mm.parse::<u64>().ok()? * 60 + ss.parse::<u64>().ok()?),
        [hh, mm, ss] => Some(
            hh.parse::<u64>().ok()? * 3600
                + mm.parse::<u64>().ok()? * 60
                + ss.parse::<u64>().ok()?,
        ),
        _ => None,
    }
}

fn is_subtitle_file(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    lower.ends_with(".vtt")
        || lower.ends_with(".srt")
        || lower.ends_with(".ass")
        || lower.ends_with(".ssa")
        || lower.ends_with(".lrc")
        || lower.ends_with(".ttml")
        || lower.ends_with(".srv1")
        || lower.ends_with(".srv2")
        || lower.ends_with(".srv3")
        || lower.ends_with(".json3")
}

/// Parses real-time `yt-dlp --newline` stdout lines into structured telemetry.
pub fn parse_ytdlp_progress_line(line: &str) -> Option<ParsedYtdlpProgress> {
    static RE_DL: OnceLock<Regex> = OnceLock::new();
    static RE_DL_UNKNOWN: OnceLock<Regex> = OnceLock::new();
    static RE_DEST: OnceLock<Regex> = OnceLock::new();
    static RE_MERGE_DEST: OnceLock<Regex> = OnceLock::new();

    let trimmed = line.trim();

    if let Some(final_p) = trimmed.strip_prefix(FINAL_PATH_PREFIX) {
        let dest = final_p.trim().to_string();
        if !dest.is_empty() && !is_subtitle_file(&dest) {
            return Some(ParsedYtdlpProgress {
                percent: 100.0,
                downloaded_bytes: None,
                total_bytes: None,
                speed_bps: 0,
                eta_seconds: Some(0),
                is_merging: false,
                destination_file: Some(dest),
                is_final_path: true,
            });
        }
    }

    if trimmed.starts_with("[Merger]") {
        let re_merge = RE_MERGE_DEST
            .get_or_init(|| Regex::new(r#"into\s+"([^"]+)""#).expect("valid merge regex"));
        let dest = re_merge
            .captures(trimmed)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string());
        return Some(ParsedYtdlpProgress {
            percent: 99.5,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: 0,
            eta_seconds: Some(1),
            is_merging: true,
            destination_file: dest,
            is_final_path: false,
        });
    }

    if let Some(rest) = trimmed.strip_prefix("[ExtractAudio]") {
        let dest = rest
            .trim()
            .strip_prefix("Destination:")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        return Some(ParsedYtdlpProgress {
            percent: 99.5,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: 0,
            eta_seconds: Some(1),
            is_merging: true,
            destination_file: dest,
            is_final_path: false,
        });
    }

    if let Some(rest) = trimmed.strip_prefix("[download] Destination:") {
        let dest = rest.trim().to_string();
        if !dest.is_empty() && !is_subtitle_file(&dest) {
            return Some(ParsedYtdlpProgress {
                percent: 0.0,
                downloaded_bytes: None,
                total_bytes: None,
                speed_bps: 0,
                eta_seconds: None,
                is_merging: false,
                destination_file: Some(dest),
                is_final_path: false,
            });
        }
        return None;
    }

    let re_dest = RE_DEST.get_or_init(|| {
        Regex::new(r#"^\[download\]\s+(.+)\s+has already been downloaded"#)
            .expect("valid dest regex")
    });
    if let Some(cap) = re_dest.captures(trimmed) {
        let dest = cap.get(1).map(|m| m.as_str().to_string());
        if dest.as_deref().map(is_subtitle_file).unwrap_or(false) {
            return None;
        }
        return Some(ParsedYtdlpProgress {
            percent: 100.0,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: 0,
            eta_seconds: Some(0),
            is_merging: false,
            destination_file: dest,
            is_final_path: false,
        });
    }

    let re = RE_DL.get_or_init(|| {
        Regex::new(
            r"^\[download\]\s+([0-9.]+)%\s+of\s+~?\s*([0-9.]+)([A-Za-z]+)(?:\s+at\s+([0-9.]+)([A-Za-z]+)/s)?(?:\s+ETA\s+([0-9:]+))?",
        )
        .expect("valid yt-dlp progress regex")
    });

    if let Some(caps) = re.captures(trimmed) {
        let percent: f64 = caps.get(1)?.as_str().parse().ok()?;
        let total_bytes = match (caps.get(2), caps.get(3)) {
            (Some(n), Some(u)) => parse_size_unit_bytes(n.as_str(), u.as_str()),
            _ => None,
        };
        let speed_bps = match (caps.get(4), caps.get(5)) {
            (Some(n), Some(u)) => parse_size_unit_bytes(n.as_str(), u.as_str()).unwrap_or(0),
            _ => 0,
        };
        let eta_seconds = caps.get(6).and_then(|m| parse_eta_str(m.as_str()));

        return Some(ParsedYtdlpProgress {
            percent,
            downloaded_bytes: total_bytes.map(|t| ((t as f64) * (percent / 100.0)) as u64),
            total_bytes,
            speed_bps,
            eta_seconds,
            is_merging: false,
            destination_file: None,
            is_final_path: false,
        });
    }

    // Fallback for unknown-size HLS / live streams: "[download]   12.34MiB at  2.50MiB/s (00:05)"
    let re_unknown = RE_DL_UNKNOWN.get_or_init(|| {
        Regex::new(r"^\[download\]\s+([0-9.]+)([A-Za-z]+)\s+at\s+([0-9.]+)([A-Za-z]+)/s")
            .expect("valid yt-dlp unknown-total regex")
    });
    if let Some(caps) = re_unknown.captures(trimmed) {
        let downloaded_bytes = parse_size_unit_bytes(caps.get(1)?.as_str(), caps.get(2)?.as_str());
        let speed_bps =
            parse_size_unit_bytes(caps.get(3)?.as_str(), caps.get(4)?.as_str()).unwrap_or(0);
        return Some(ParsedYtdlpProgress {
            percent: 0.0,
            downloaded_bytes,
            total_bytes: None,
            speed_bps,
            eta_seconds: None,
            is_merging: false,
            destination_file: None,
            is_final_path: false,
        });
    }

    None
}

fn parse_sha256sums_entry(body: &str, target_file: &str) -> Option<String> {
    for line in body.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let clean_name = name.trim_start_matches('*');
        if clean_name.eq_ignore_ascii_case(target_file)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Parses either a multi-entry `checksums.sha256` manifest (matching `target_file`)
/// or a single-hash `.sha256` file (e.g. `gyan.dev` bare 64-hex digest).
fn parse_single_or_manifest_sha256(body: &str, target_file: &str) -> Option<String> {
    if let Some(matched) = parse_sha256sums_entry(body, target_file) {
        return Some(matched);
    }
    let trimmed = body.trim();
    let first_token = trimmed.split_whitespace().next()?;
    if first_token.len() == 64 && first_token.chars().all(|c| c.is_ascii_hexdigit()) {
        // Only accept bare single-hash format when there is a single line with no conflicting filename
        let non_empty_lines = trimmed.lines().filter(|l| !l.trim().is_empty()).count();
        if non_empty_lines == 1 {
            return Some(first_token.to_ascii_lowercase());
        }
    }
    None
}

pub struct MediaEngine {
    active_tasks: DashMap<String, ActiveMediaHandle>,
    binary_cache: RwLock<Option<CachedBinaryStatus>>,
}

impl MediaEngine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            active_tasks: DashMap::new(),
            binary_cache: RwLock::new(None),
        })
    }

    pub async fn invalidate_binary_cache(&self) {
        *self.binary_cache.write().await = None;
    }

    pub async fn get_binary_status(&self, settings: &AppSettings) -> BinaryToolStatus {
        {
            let guard = self.binary_cache.read().await;
            if let Some(ref cached) = *guard {
                if cached.fetched_at.elapsed() < BINARY_CACHE_TTL
                    && cached.custom_ffmpeg == settings.ffmpeg_path
                    && cached.custom_ytdlp == settings.ytdlp_path
                {
                    return cached.status.clone();
                }
            }
        }

        let custom_ff = settings.ffmpeg_path.clone();
        let custom_yt = settings.ytdlp_path.clone();
        let (ffmpeg_path, ytdlp_path) = tokio::task::spawn_blocking(move || {
            (
                discover_ffmpeg_path(custom_ff.as_deref()),
                discover_ytdlp_path(custom_yt.as_deref()),
            )
        })
        .await
        .unwrap_or((None, None));

        let (ffmpeg_version, ytdlp_version) = tokio::join!(
            async {
                match ffmpeg_path.as_deref() {
                    Some(p) => read_binary_version(p, "-version").await,
                    None => None,
                }
            },
            async {
                match ytdlp_path.as_deref() {
                    Some(p) => read_binary_version(p, "--version").await,
                    None => None,
                }
            }
        );

        let status = BinaryToolStatus {
            ffmpeg_available: ffmpeg_path.is_some(),
            ffmpeg_path: ffmpeg_path.map(|p| p.to_string_lossy().to_string()),
            ffmpeg_version,
            ytdlp_available: ytdlp_path.is_some(),
            ytdlp_path: ytdlp_path.map(|p| p.to_string_lossy().to_string()),
            ytdlp_version,
        };

        *self.binary_cache.write().await = Some(CachedBinaryStatus {
            custom_ffmpeg: settings.ffmpeg_path.clone(),
            custom_ytdlp: settings.ytdlp_path.clone(),
            fetched_at: Instant::now(),
            status: status.clone(),
        });

        status
    }

    /// Downloads `yt-dlp` over HTTPS, fetches `SHA2-256SUMS` from the SAME resolved release,
    /// streams with a size ceiling, verifies SHA-256 BEFORE replacing the binary, and sets `+x` on Unix.
    pub async fn install_ytdlp(&self, settings: &AppSettings) -> Result<BinaryToolStatus> {
        let bin_dir = app_bin_dir();
        tokio::fs::create_dir_all(&bin_dir)
            .await
            .context("Failed to create MinDownloader bin directory")?;

        let target_name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
        let sums_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
        let dest = bin_dir.join(target_name);
        let tmp_dest = bin_dir.join(format!("{target_name}.{}.tmp", uuid::Uuid::new_v4().simple()));

        let https_only_redirect = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                attempt.error("Too many redirects")
            } else if attempt.url().scheme() != "https" {
                attempt.error("Refusing insecure non-HTTPS redirect during yt-dlp install")
            } else {
                attempt.follow()
            }
        });

        let client = reqwest::Client::builder()
            .user_agent("MinDownloader/1.0")
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(180))
            .redirect(https_only_redirect)
            .build()?;

        // 1. Fetch official SHA2-256SUMS and resolve the exact release URL
        let sums_resp = client
            .get(sums_url)
            .send()
            .await
            .context("Failed to fetch yt-dlp SHA2-256SUMS from GitHub Releases")?;
        if !sums_resp.status().is_success() {
            bail!(
                "GitHub returned HTTP {} when fetching yt-dlp SHA2-256SUMS",
                sums_resp.status()
            );
        }
        let resolved_sums_url = sums_resp.url().clone();
        let sums_text = sums_resp
            .text()
            .await
            .context("Failed to read yt-dlp SHA2-256SUMS")?;
        let expected_sha256 = parse_sha256sums_entry(&sums_text, target_name).ok_or_else(|| {
            anyhow!("Could not find SHA-256 checksum for '{target_name}' in GitHub release manifest")
        })?;

        // Derive binary download URL from the same release base (or fallback to latest/download)
        let download_url = if let Some(base) = resolved_sums_url
            .as_str()
            .strip_suffix("/SHA2-256SUMS")
        {
            format!("{base}/{target_name}")
        } else {
            format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{target_name}")
        };

        // 2. Stream binary to temporary file while computing SHA-256 and enforcing size cap
        let resp = client
            .get(&download_url)
            .send()
            .await
            .context("Failed to download yt-dlp from GitHub Releases")?;
        if !resp.status().is_success() {
            bail!("GitHub returned HTTP {} when downloading yt-dlp", resp.status());
        }

        let write_result: Result<String> = async {
            let mut file = tokio::fs::File::create(&tmp_dest)
                .await
                .context("Failed to create temporary yt-dlp file")?;
            let mut hasher = sha2::Sha256::new();
            let mut total_written: u64 = 0;
            let mut stream = resp.bytes_stream();

            while let Some(chunk_res) = stream.next().await {
                let chunk = chunk_res.context("Network error while streaming yt-dlp")?;
                total_written = total_written.saturating_add(chunk.len() as u64);
                if total_written > MAX_YTDLP_BINARY_BYTES {
                    bail!("Downloaded yt-dlp binary exceeded maximum allowed size (150 MiB)");
                }
                hasher.update(&chunk);
                file.write_all(&chunk)
                    .await
                    .context("Failed writing temporary yt-dlp binary")?;
            }
            file.flush().await?;
            Ok(hex::encode(hasher.finalize()))
        }
        .await;

        let computed_sha256 = match write_result {
            Ok(h) => h,
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp_dest).await;
                return Err(e);
            }
        };

        if !computed_sha256.eq_ignore_ascii_case(&expected_sha256) {
            let _ = tokio::fs::remove_file(&tmp_dest).await;
            bail!(
                "SHA-256 verification failed for yt-dlp! Expected {expected_sha256}, got {computed_sha256}"
            );
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp_dest, std::fs::Permissions::from_mode(0o755));
        }

        if let Err(err) = tokio::fs::rename(&tmp_dest, &dest).await {
            let _ = tokio::fs::remove_file(&tmp_dest).await;
            return Err(err).context("Failed to install verified yt-dlp binary (file may be in use)");
        }

        self.invalidate_binary_cache().await;
        Ok(self.get_binary_status(settings).await)
    }

    /// Updates `yt-dlp` in place (runs `yt-dlp -U` or falls back to SHA-256 verified fresh install).
    pub async fn update_ytdlp(&self, settings: &AppSettings) -> Result<BinaryToolStatus> {
        let status = self.get_binary_status(settings).await;
        if let Some(ref exe) = status.ytdlp_path {
            let mut cmd = Command::new(exe);
            configure_hidden_cmd(&mut cmd);
            let out = tokio::time::timeout(
                Duration::from_secs(90),
                cmd.arg("-U")
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output(),
            )
            .await;
            if let Ok(Ok(o)) = out {
                if o.status.success() {
                    self.invalidate_binary_cache().await;
                    return Ok(self.get_binary_status(settings).await);
                }
            }
        }
        // Fallback: clean verified download of latest release
        self.install_ytdlp(settings).await
    }

    /// 1-Click FFmpeg auto-installer for Windows: downloads official BtbN GPL static zip over HTTPS-only,
    /// extracts `ffmpeg.exe` & `ffprobe.exe` into `%APPDATA%\MinDownloader\bin\`, and verifies execution.
    pub async fn install_ffmpeg(&self, settings: &AppSettings) -> Result<BinaryToolStatus> {
        #[cfg(not(windows))]
        {
            bail!("1-Click FFmpeg auto-installer currently supports Windows x64; please install ffmpeg via your OS package manager.");
        }

        #[cfg(windows)]
        {
            let bin_dir = app_bin_dir();
            tokio::fs::create_dir_all(&bin_dir)
                .await
                .context("Failed to create MinDownloader bin directory")?;

            let https_only_redirect = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 10 {
                    attempt.error("Too many redirects")
                } else if attempt.url().scheme() != "https" {
                    attempt.error("Refusing insecure non-HTTPS redirect during FFmpeg install")
                } else {
                    attempt.follow()
                }
            });

            let mut client_builder = reqwest::Client::builder()
                .user_agent("MinDownloader/4.1")
                .connect_timeout(Duration::from_secs(settings.connect_timeout_secs.clamp(5, 120)))
                .timeout(Duration::from_secs(300))
                .redirect(https_only_redirect);
            if let Some(proxy_url) = format_cli_proxy_url(settings) {
                if let Ok(p) = reqwest::Proxy::all(&proxy_url) {
                    client_builder = client_builder.proxy(p);
                }
            }
            let client = client_builder.build()?;

            // Official verified Windows x64 FFmpeg builds paired with HTTPS SHA-256 checksums (P0-02).
            let sources = [
                (
                    "ffmpeg-master-latest-win64-gpl.zip",
                    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
                    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256",
                ),
                (
                    "ffmpeg-release-essentials.zip",
                    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
                    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256",
                ),
            ];

            let tmp_zip = bin_dir.join(format!("ffmpeg-{}.zip.tmp", uuid::Uuid::new_v4().simple()));
            let mut downloaded_ok = false;
            let mut last_err = None;

            for (archive_name, url, sha_url) in sources {
                // 1. Fetch official SHA-256 manifest first (fail-closed: never extract unverified binaries)
                let expected_sha256 = match client.get(sha_url).send().await {
                    Ok(resp) if resp.status().is_success() => match resp.text().await {
                        Ok(body) => match parse_single_or_manifest_sha256(&body, archive_name) {
                            Some(h) => h,
                            None => {
                                last_err = Some(anyhow!(
                                    "Không tìm thấy mã SHA-256 hợp lệ cho '{archive_name}' từ {sha_url}"
                                ));
                                continue;
                            }
                        },
                        Err(e) => {
                            last_err = Some(anyhow!(e));
                            continue;
                        }
                    },
                    Ok(resp) => {
                        last_err = Some(anyhow!("HTTP {} khi tải SHA-256 từ {sha_url}", resp.status()));
                        continue;
                    }
                    Err(e) => {
                        last_err = Some(anyhow!(e));
                        continue;
                    }
                };

                // 2. Stream archive to temp file while computing SHA-256 and enforcing size cap
                match client.get(url).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        let stream_res: Result<String> = async {
                            let mut f = tokio::fs::File::create(&tmp_zip).await?;
                            let mut hasher = sha2::Sha256::new();
                            let mut total = 0u64;
                            let mut s = resp.bytes_stream();
                            while let Some(chunk) = s.next().await {
                                let b = chunk?;
                                total = total.saturating_add(b.len() as u64);
                                if total > MAX_FFMPEG_ARCHIVE_BYTES {
                                    bail!("FFmpeg archive exceeded 250 MiB safety cap");
                                }
                                hasher.update(&b);
                                f.write_all(&b).await?;
                            }
                            f.flush().await?;
                            Ok(hex::encode(hasher.finalize()))
                        }
                        .await;

                        match stream_res {
                            Ok(computed) if computed.eq_ignore_ascii_case(&expected_sha256) => {
                                downloaded_ok = true;
                                break;
                            }
                            Ok(computed) => {
                                let _ = tokio::fs::remove_file(&tmp_zip).await;
                                last_err = Some(anyhow!(
                                    "Xác thực SHA-256 cho FFmpeg thất bại! Kỳ vọng {expected_sha256}, thực tế {computed}"
                                ));
                            }
                            Err(e) => {
                                let _ = tokio::fs::remove_file(&tmp_zip).await;
                                last_err = Some(e);
                            }
                        }
                    }
                    Ok(resp) => {
                        last_err = Some(anyhow!("HTTP {} from {url}", resp.status()));
                    }
                    Err(e) => {
                        last_err = Some(anyhow!(e));
                    }
                }
            }

            if !downloaded_ok {
                return Err(last_err.unwrap_or_else(|| anyhow!("Không thể tải hoặc xác thực SHA-256 cho gói FFmpeg.")));
            }

            // 3. Extract ONLY `ffmpeg.exe` and `ffprobe.exe` with strict streaming byte cap (zip-bomb safe)
            let zip_path = tmp_zip.clone();
            let target_dir = bin_dir.clone();
            let extract_res = tokio::task::spawn_blocking(move || -> Result<()> {
                use std::io::Read as _;
                let f = std::fs::File::open(&zip_path)?;
                let mut archive = zip::ZipArchive::new(f)?;
                let mut found_ffmpeg = false;
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i)?;
                    let Some(enclosed) = entry.enclosed_name() else {
                        continue;
                    };
                    let fname = enclosed
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if fname == "ffmpeg.exe" || fname == "ffprobe.exe" {
                        let tmp_exe = target_dir.join(format!("{fname}.new"));
                        let final_exe = target_dir.join(&fname);
                        let mut out = std::fs::File::create(&tmp_exe)?;
                        let mut limited =
                            entry.by_ref().take(MAX_FFMPEG_EXTRACTED_BINARY_BYTES + 1);
                        let written = std::io::copy(&mut limited, &mut out)?;
                        drop(out);
                        if written > MAX_FFMPEG_EXTRACTED_BINARY_BYTES {
                            let _ = std::fs::remove_file(&tmp_exe);
                            bail!("Tệp giải nén {fname} vượt quá giới hạn an toàn 250 MiB.");
                        }
                        if final_exe.exists() {
                            let _ = std::fs::remove_file(&final_exe);
                        }
                        std::fs::rename(&tmp_exe, &final_exe)?;
                        if fname == "ffmpeg.exe" {
                            found_ffmpeg = true;
                        }
                    }
                }
                if !found_ffmpeg {
                    bail!("Không tìm thấy ffmpeg.exe bên trong gói tải về.");
                }
                Ok(())
            })
            .await;

            let _ = tokio::fs::remove_file(&tmp_zip).await;
            extract_res.context("FFmpeg extraction worker panicked")??;

            self.invalidate_binary_cache().await;
            Ok(self.get_binary_status(settings).await)
        }
    }

    pub async fn probe_media_url(
        &self,
        url: &str,
        cookies: Option<&str>,
        referer: Option<&str>,
        sniffed_subs: Option<&[SniffedSubtitleHint]>,
        settings: &AppSettings,
    ) -> Result<MediaProbeResult> {
        let clean_url = validate_media_url(url)?;
        let status = self.get_binary_status(settings).await;

        // First try Native Multi-Track HLS / Watch-Page Analyzer (handles PNG-disguised HLS,
        // #EXT-X-MEDIA multi-voiceover streams, and external RSC/.srt subtitles like tutienhoi.com!)
        if let Ok(Some(native_probe)) = page_analyzer::try_probe_native_hls_or_page(
            &clean_url,
            cookies,
            referer,
            sniffed_subs,
            status.ytdlp_available,
            status.ffmpeg_available,
            settings,
        )
        .await
        {
            return Ok(native_probe);
        }

        let Some(ref ytdlp_str) = status.ytdlp_path else {
            let fallback_title = clean_url
                .rsplit('/')
                .next()
                .unwrap_or("stream_video")
                .split('?')
                .next()
                .unwrap_or("stream_video")
                .to_string();
            return Ok(MediaProbeResult {
                url: clean_url,
                title: fallback_title,
                uploader: None,
                duration_seconds: None,
                thumbnail_url: None,
                is_playlist: false,
                playlist_count: None,
                formats: vec![MediaFormatOption {
                    format_id: "best".to_string(),
                    ext: "mp4".to_string(),
                    resolution: "Best Direct Stream".to_string(),
                    fps: None,
                    vcodec: None,
                    acodec: None,
                    filesize_approx: None,
                    is_audio_only: false,
                    has_audio: true,
                    has_video: true,
                    label: "Luồng trực tiếp chất lượng cao nhất (Cài đặt yt-dlp để mở khóa 4K/YouTube)".to_string(),
                    stream_url: None,
                }],
                ytdlp_available: false,
                ffmpeg_available: status.ffmpeg_available,
                engine_type: Some("ytdlp".to_string()),
                master_url: None,
                audio_tracks: Vec::new(),
                subtitle_tracks: Vec::new(),
                chapters: Vec::new(),
                playlist_entries: Vec::new(),
                stream_warning: None,
                stream_downloadable: None,
            });
        };

        let parsed_url = Url::parse(&clean_url).ok();
        let looks_like_playlist = parsed_url
            .as_ref()
            .map(|u| {
                let p = u.path().to_ascii_lowercase();
                let q = u.query().unwrap_or("").to_ascii_lowercase();
                p.contains("/playlist") || q.contains("list=")
            })
            .unwrap_or(false);

        let cookie_file_guard = cookies
            .map(sanitize_header_value)
            .filter(|s| !s.is_empty())
            .and_then(|c| TempCookieFileGuard::create_from_header(&clean_url, &c));

        let proxy_cfg_guard = format_cli_proxy_url(settings)
            .as_deref()
            .and_then(TempYtdlpConfigGuard::create_for_proxy);

        let mut cmd = Command::new(ytdlp_str);
        configure_hidden_cmd(&mut cmd);
        cmd.arg("--no-config")
            .arg("--dump-single-json")
            .arg("--no-warnings");

        if looks_like_playlist {
            cmd.arg("--flat-playlist").arg("--playlist-end").arg("100");
        } else {
            cmd.arg("--no-playlist");
        }

        if let Some(ref cf) = cookie_file_guard {
            cmd.arg("--cookies").arg(cf.path());
        }
        if let Some(r) = referer.map(sanitize_header_value).filter(|s| !s.is_empty()) {
            cmd.arg("--referer").arg(r);
        }
        if let Some(ref pcfg) = proxy_cfg_guard {
            cmd.arg("--config-location").arg(pcfg.path());
        }

        // CRITICAL SECURITY FIX (C-01): Always separate options from URL with `--`!
        let out = tokio::time::timeout(
            Duration::from_secs(45),
            cmd.arg("--")
                .arg(&clean_url)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output(),
        )
        .await
        .context("yt-dlp media probe timed out after 45s")?
        .context("Failed to execute yt-dlp media probe")?;
        drop(cookie_file_guard);
        drop(proxy_cfg_guard);

        if !out.status.success() {
            let err_txt = String::from_utf8_lossy(&out.stderr);
            bail!("yt-dlp probe failed: {}", err_txt.trim());
        }

        let json: Value = serde_json::from_slice(&out.stdout)
            .context("Failed to parse yt-dlp JSON metadata")?;

        let is_playlist_json = json.get("_type").and_then(Value::as_str) == Some("playlist")
            && json
                .get("entries")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);

        let mut playlist_entries = Vec::new();
        if is_playlist_json {
            if let Some(entries) = json.get("entries").and_then(Value::as_array) {
                for (idx, ent) in entries.iter().take(100).enumerate() {
                    let ent_id = ent
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let ent_url = ent
                        .get("url")
                        .or_else(|| ent.get("webpage_url"))
                        .and_then(Value::as_str)
                        .map(|u| {
                            if u.starts_with("http://") || u.starts_with("https://") {
                                u.to_string()
                            } else if !ent_id.is_empty() {
                                format!("https://www.youtube.com/watch?v={ent_id}")
                            } else {
                                u.to_string()
                            }
                        })
                        .unwrap_or_default();
                    if ent_url.is_empty() {
                        continue;
                    }
                    let ent_title = ent
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("Playlist Item")
                        .to_string();
                    let ent_dur = ent
                        .get("duration")
                        .and_then(Value::as_f64)
                        .map(|d| d as u64);
                    let ent_thumb = ent
                        .get("thumbnails")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.last())
                        .and_then(|t| t.get("url"))
                        .and_then(Value::as_str)
                        .map(String::from);
                    playlist_entries.push(PlaylistEntry {
                        index: (idx + 1) as u32,
                        id: if ent_id.is_empty() {
                            format!("item_{}", idx + 1)
                        } else {
                            ent_id
                        },
                        title: ent_title,
                        url: ent_url,
                        duration_seconds: ent_dur,
                        thumbnail_url: ent_thumb,
                    });
                }
            }
        }

        let title = json
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Media Stream")
            .to_string();
        let uploader = json
            .get("uploader")
            .or_else(|| json.get("channel"))
            .and_then(Value::as_str)
            .map(String::from);
        let duration_seconds = json
            .get("duration")
            .and_then(Value::as_f64)
            .map(|d| d as u64);
        let thumbnail_url = json
            .get("thumbnail")
            .and_then(Value::as_str)
            .map(String::from);

        let mut formats = Vec::new();
        formats.push(MediaFormatOption {
            format_id: if status.ffmpeg_available {
                "bestvideo+bestaudio/best".to_string()
            } else {
                "best".to_string()
            },
            ext: "mp4".to_string(),
            resolution: "Auto Best (4K/1080p)".to_string(),
            fps: None,
            vcodec: Some("auto".to_string()),
            acodec: Some("auto".to_string()),
            filesize_approx: json.get("filesize_approx").and_then(Value::as_u64),
            is_audio_only: false,
            has_audio: true,
            has_video: true,
            label: if status.ffmpeg_available {
                "Tốt nhất tự động (Ghép Video + Audio qua FFmpeg)".to_string()
            } else {
                "Tốt nhất tự động (Muxed Video + Audio)".to_string()
            },
            stream_url: None,
        });

        if let Some(arr) = json.get("formats").and_then(Value::as_array) {
            for item in arr.iter().rev() {
                let fid = item.get("format_id").and_then(Value::as_str).unwrap_or("");
                if fid.is_empty() || validate_media_format_id(fid).is_err() {
                    continue;
                }
                let ext = item.get("ext").and_then(Value::as_str).unwrap_or("mp4");
                let vcodec = item.get("vcodec").and_then(Value::as_str).unwrap_or("none");
                let acodec = item.get("acodec").and_then(Value::as_str).unwrap_or("none");
                let has_video = vcodec != "none";
                let has_audio = acodec != "none";
                if !has_video && !has_audio {
                    continue;
                }
                let height = item.get("height").and_then(Value::as_u64);
                let fps = item.get("fps").and_then(Value::as_f64).map(|v| v as f32);
                let size = item
                    .get("filesize")
                    .or_else(|| item.get("filesize_approx"))
                    .and_then(Value::as_u64);

                let resolution = if has_video {
                    height
                        .map(|h| format!("{h}p"))
                        .unwrap_or_else(|| "Video".to_string())
                } else {
                    "Audio Only".to_string()
                };

                let will_merge_audio = has_video && !has_audio && status.ffmpeg_available;
                let effective_id = if will_merge_audio {
                    format!("{fid}+bestaudio/best")
                } else {
                    fid.to_string()
                };
                let effective_has_audio = has_audio || will_merge_audio;

                formats.push(MediaFormatOption {
                    format_id: effective_id,
                    ext: ext.to_string(),
                    resolution: resolution.clone(),
                    fps,
                    vcodec: if has_video {
                        Some(vcodec.to_string())
                    } else {
                        None
                    },
                    acodec: if has_audio {
                        Some(acodec.to_string())
                    } else if will_merge_audio {
                        Some("bestaudio".to_string())
                    } else {
                        None
                    },
                    filesize_approx: size,
                    is_audio_only: !has_video && has_audio,
                    has_audio: effective_has_audio,
                    has_video,
                    label: format!("{resolution} · .{ext} ({vcodec})"),
                    stream_url: None,
                });

                if formats.len() >= 18 {
                    break;
                }
            }
        }

        let playlist_count = if !playlist_entries.is_empty() {
            Some(playlist_entries.len() as u32)
        } else {
            None
        };

        Ok(MediaProbeResult {
            url: clean_url,
            title,
            uploader,
            duration_seconds,
            thumbnail_url,
            is_playlist: !playlist_entries.is_empty(),
            playlist_count,
            formats,
            ytdlp_available: true,
            ffmpeg_available: status.ffmpeg_available,
            engine_type: Some("ytdlp".to_string()),
            master_url: None,
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            chapters: Vec::new(),
            playlist_entries,
            stream_warning: None,
            stream_downloadable: None,
        })
    }

    /// Signals a running media task to pause without awaiting child termination.
    pub fn cancel_media_task(&self, task_id: &str) -> bool {
        if let Some(entry) = self.active_tasks.get(task_id) {
            let _ = entry.value().cancel_tx.send(CancelReason::Pause);
            true
        } else {
            false
        }
    }

    /// Signals a running media task with `reason` (`Pause` or `Delete`) and awaits clean process-tree
    /// termination (bounded by 5s timeout) so file locks are released before deletion.
    pub async fn cancel_media_task_and_wait(&self, task_id: &str, reason: CancelReason) {
        let notify = if let Some(entry) = self.active_tasks.get(task_id) {
            let _ = entry.value().cancel_tx.send(reason);
            Some(Arc::clone(&entry.value().done_notify))
        } else {
            None
        };
        if let Some(n) = notify {
            let _ = tokio::time::timeout(Duration::from_secs(5), n.notified()).await;
        }
    }

    /// Cancels and awaits termination of ALL active `yt-dlp`/`ffmpeg` process trees.
    pub async fn cancel_all_media_tasks(&self, reason: CancelReason) {
        let ids: Vec<String> = self.active_tasks.iter().map(|e| e.key().clone()).collect();
        let mut futs = Vec::with_capacity(ids.len());
        for id in &ids {
            futs.push(self.cancel_media_task_and_wait(id, reason));
        }
        futures_util::future::join_all(futs).await;
    }

    /// Resumes an existing paused/queued/failed media task IN PLACE (preserving UUID, queue_id,
    /// `audio_only`, `embed_subtitles`, and stored `cookies`).
    pub async fn resume_existing_media_task(
        self: &Arc<Self>,
        manager: Arc<DownloadManager>,
        task_id: &str,
    ) -> Result<DownloadTaskSnapshot> {
        let Some(existing) = manager.get_task(task_id) else {
            bail!("Task not found: {task_id}");
        };
        if matches!(
            existing.status,
            TaskStatus::Completed
                | TaskStatus::Downloading
                | TaskStatus::MergingMedia
                | TaskStatus::VerifyingChecksum
        ) {
            return Ok(existing);
        }
        if self.active_tasks.contains_key(task_id) {
            return Ok(existing);
        }

        let (cookies, custom_headers) = manager
            .database()
            .load_task_credentials(task_id)
            .unwrap_or((None, None));

        let req = AddDownloadRequest {
            url: existing.url.clone(),
            file_name: Some(existing.file_name.clone()),
            save_dir: Some(existing.save_dir.clone()),
            category: Some(existing.category),
            start_immediately: Some(true),
            queue_id: existing.queue_id.clone(),
            speed_limit_bps: existing.speed_limit_bps,
            referer: existing.referer.clone(),
            user_agent: existing.user_agent.clone(),
            cookies,
            custom_headers,
            is_media_stream: Some(true),
            media_format_id: existing.media_format_id.clone(),
            audio_only: Some(existing.audio_only),
            embed_subtitles: Some(existing.embed_subtitles),
            ..Default::default()
        };

        self.spawn_or_enqueue_media_task(manager, req, Some(existing))
            .await
    }

    pub async fn resume_all_paused_media(self: &Arc<Self>, manager: Arc<DownloadManager>) {
        let ids: Vec<String> = manager
            .list_downloads()
            .into_iter()
            .filter(|t| {
                t.is_media_stream
                    && matches!(
                        t.status,
                        TaskStatus::Paused | TaskStatus::Failed | TaskStatus::Queued
                    )
            })
            .map(|t| t.id)
            .collect();
        for id in ids {
            let _ = self.resume_existing_media_task(Arc::clone(&manager), &id).await;
        }
    }

    pub async fn start_media_download(
        self: &Arc<Self>,
        manager: Arc<DownloadManager>,
        req: AddDownloadRequest,
    ) -> Result<DownloadTaskSnapshot> {
        self.spawn_or_enqueue_media_task(manager, req, None).await
    }

    async fn spawn_or_enqueue_media_task(
        self: &Arc<Self>,
        manager: Arc<DownloadManager>,
        req: AddDownloadRequest,
        existing_snapshot: Option<DownloadTaskSnapshot>,
    ) -> Result<DownloadTaskSnapshot> {
        let clean_url = validate_media_url(&req.url)?;
        let validated_format = match req.media_format_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(fmt) => Some(validate_media_format_id(fmt)?),
            None => None,
        };

        let settings = manager.get_settings();
        let bin_status = self.get_binary_status(&settings).await;

        // ---------------------------------------------------------------------
        // Native Multi-Track HLS / Subtitle / Voiceover Pipeline Check
        // ---------------------------------------------------------------------
        let persisted_hls_spec: Option<NativeHlsJobSpec> = req
            .custom_headers
            .as_ref()
            .and_then(|m| m.get(HLS_SPEC_HEADER_KEY))
            .and_then(|raw| serde_json::from_str::<NativeHlsJobSpec>(raw).ok());

        let resolved_hls_spec: Option<NativeHlsJobSpec> = if let Some(spec) = persisted_hls_spec {
            Some(spec)
        } else if let Ok(Some(native_probe)) = page_analyzer::try_probe_native_hls_or_page(
            &clean_url,
            req.cookies.as_deref(),
            req.referer.as_deref(),
            req.sniffed_subtitles.as_deref(),
            bin_status.ytdlp_available,
            bin_status.ffmpeg_available,
            &settings,
        )
        .await
        {
            Some(build_native_hls_spec_from_probe(&native_probe, &req))
        } else {
            None
        };

        if let Some(hls_spec) = resolved_hls_spec {
            return self
                .spawn_native_hls_task(
                    manager,
                    req,
                    existing_snapshot,
                    clean_url,
                    hls_spec,
                    bin_status.ffmpeg_path,
                    settings.default_max_connections as usize,
                )
                .await;
        }

        let Some(ytdlp_exe) = bin_status.ytdlp_path else {
            if existing_snapshot.is_some() {
                bail!("yt-dlp chưa được cài đặt — hãy cài yt-dlp trong Media Grabber trước khi tiếp tục");
            }
            let mut fallback_req = req;
            fallback_req.url = clean_url;
            fallback_req.is_media_stream = Some(false);
            return manager.add_download(fallback_req).await;
        };

        let start_immediately = req.start_immediately.unwrap_or(true);
        let audio_only = req.audio_only.unwrap_or(false);
        let embed_subtitles = req.embed_subtitles.unwrap_or(false) && !audio_only;

        let (task_id, save_dir, mut snapshot) = if let Some(mut snap) = existing_snapshot {
            snap.url = clean_url.clone();
            snap.status = if start_immediately {
                TaskStatus::Downloading
            } else if snap.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };
            snap.active_connections = if start_immediately { 16 } else { 0 };
            snap.speed_bps = 0;
            snap.error_message = None;
            snap.audio_only = audio_only;
            snap.embed_subtitles = embed_subtitles;
            snap.media_format_id = validated_format.clone().or(snap.media_format_id);
            let sd = snap.save_dir.clone();
            let id = snap.id.clone();
            std::fs::create_dir_all(&sd)?;
            let _ = manager.update_external_task(snap.clone(), true)?;
            (id, sd, snap)
        } else {
            let task_id = uuid::Uuid::new_v4().to_string();
            let default_ext = if audio_only { "mp3" } else { "mp4" };
            let base_name = req
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(sanitize_filename)
                .unwrap_or_else(|| format!("media_{}.{}", &task_id[..8], default_ext));

            let (_, auto_dir) = resolve_category_and_save_dir(&base_name, &settings);
            let save_dir = req
                .save_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(auto_dir);
            std::fs::create_dir_all(&save_dir)?;

            let file_name = resolve_unique_filename(Path::new(&save_dir), &base_name, false);
            let category = if audio_only {
                DownloadCategory::Music
            } else {
                DownloadCategory::Video
            };

            let status = if start_immediately {
                TaskStatus::Downloading
            } else if req.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };

            let snap = DownloadTaskSnapshot {
                id: task_id.clone(),
                url: clean_url.clone(),
                final_url: None,
                file_name,
                save_dir: save_dir.clone(),
                category,
                total_bytes: None,
                downloaded_bytes: 0,
                speed_bps: 0,
                eta_seconds: None,
                resumable: true,
                status,
                queue_id: req.queue_id.clone(),
                active_connections: if start_immediately { 16 } else { 0 },
                max_connections: 16,
                segments: Vec::new(),
                speed_limit_bps: req.speed_limit_bps.filter(|&v| v > 0),
                checksum_algo: None,
                expected_checksum: None,
                computed_checksum: None,
                checksum_verified: None,
                is_media_stream: true,
                media_format_id: validated_format.clone(),
                audio_only,
                embed_subtitles,
                etag: None,
                last_modified: None,
                referer: req.referer.clone(),
                user_agent: req.user_agent.clone(),
                error_message: None,
                created_at_ms: chrono::Utc::now().timestamp_millis(),
                completed_at_ms: None,
                post_action: req.post_action,
                av_scan_status: None,
                extracted_dir: None,
                allow_insecure_tls: req.allow_insecure_tls.unwrap_or(false),
            };

            manager.insert_external_task(snap.clone(), req.cookies.as_deref(), None)?;
            (task_id, save_dir, snap)
        };

        if !start_immediately {
            return Ok(snapshot);
        }

        // Compute effective rate limit across global, queue, and per-task limits for `--limit-rate`
        let effective_rate_limit = compute_effective_media_rate_limit(
            &settings,
            snapshot.speed_limit_bps,
            snapshot.queue_id.as_deref(),
            &manager,
        );

        let (cancel_tx, mut cancel_rx) = watch::channel(CancelReason::None);
        let done_notify = Arc::new(Notify::new());
        self.active_tasks.insert(
            task_id.clone(),
            ActiveMediaHandle {
                cancel_tx,
                done_notify: Arc::clone(&done_notify),
            },
        );

        let initial_return = snapshot.clone();
        let engine_ref = Arc::clone(self);
        let ffmpeg_loc = bin_status.ffmpeg_path.clone();
        let clean_cookies = req.cookies.as_deref().map(sanitize_header_value).filter(|s| !s.is_empty());
        let clean_referer = req.referer.as_deref().map(sanitize_header_value).filter(|s| !s.is_empty());
        let clean_ua = req.user_agent.as_deref().map(sanitize_header_value).filter(|s| !s.is_empty());
        let cli_proxy = format_cli_proxy_url(&settings);
        // Derive custom output stem from collision-free `snapshot.file_name` (NOT raw `req.file_name`)
        // so deduplicated names like `video (1).mp4` never collide on disk (P1-11).
        let has_user_file_name = req
            .file_name
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty() && !s.starts_with("media_"));
        let custom_output_stem: Option<String> = if has_user_file_name {
            let n = snapshot.file_name.as_str();
            let stem = n.rsplit_once('.').map(|(st, _)| st).unwrap_or(n);
            let safe = sanitize_filename(stem).replace('%', "%%");
            if safe.is_empty() { None } else { Some(safe) }
        } else {
            None
        };

        tokio::spawn(async move {
            let cookie_guard = clean_cookies
                .as_deref()
                .and_then(|c| TempCookieFileGuard::create_from_header(&snapshot.url, c));
            let proxy_cfg_guard = cli_proxy
                .as_deref()
                .and_then(TempYtdlpConfigGuard::create_for_proxy);

            let output_template = custom_output_stem
                .as_deref()
                .map(|st| format!("{st}.%(ext)s"))
                .unwrap_or_else(|| "%(title).150B.%(ext)s".to_string());

            let mut cmd = Command::new(&ytdlp_exe);
            configure_hidden_cmd(&mut cmd);
            cmd.arg("--no-config")
                .arg("--no-playlist")
                .arg("--newline")
                .arg("--no-warnings")
                .arg("--concurrent-fragments")
                .arg("16")
                .arg("--paths")
                .arg(&save_dir)
                .arg("-o")
                .arg(&output_template)
                .arg("--print")
                .arg(format!("after_move:{FINAL_PATH_PREFIX}%(filepath)s"));

            if let Some(ref ff) = ffmpeg_loc {
                cmd.arg("--ffmpeg-location").arg(ff);
            }

            if audio_only {
                if let Some(ref fmt) = validated_format {
                    cmd.arg("-f").arg(fmt);
                } else {
                    cmd.arg("-f").arg("bestaudio/best");
                }
                if ffmpeg_loc.is_some() {
                    cmd.arg("-x").arg("--audio-format").arg("mp3");
                }
            } else {
                if let Some(ref fmt) = validated_format {
                    cmd.arg("-f").arg(fmt);
                }
                if ffmpeg_loc.is_some() {
                    cmd.arg("--merge-output-format").arg("mp4");
                }
            }

            if embed_subtitles && ffmpeg_loc.is_some() {
                cmd.arg("--embed-subs").arg("--sub-langs").arg("vi,en");
            }
            if let Some(ref cf) = cookie_guard {
                cmd.arg("--cookies").arg(cf.path());
            }
            if let Some(ref r) = clean_referer {
                cmd.arg("--referer").arg(r);
            }
            if let Some(ref ua) = clean_ua {
                cmd.arg("--user-agent").arg(ua);
            }
            if let Some(ref pcfg) = proxy_cfg_guard {
                cmd.arg("--config-location").arg(pcfg.path());
            }
            if let Some(limit) = effective_rate_limit {
                cmd.arg("--limit-rate").arg(limit.to_string());
            }

            // CRITICAL SECURITY FIX (C-01): Always pass `--` before URL
            cmd.arg("--")
                .arg(&snapshot.url)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    snapshot.status = TaskStatus::Failed;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(format!("Không thể chạy yt-dlp: {err}"));
                    let _ = manager.update_external_task(snapshot, true);
                    engine_ref.active_tasks.remove(&task_id);
                    done_notify.notify_waiters();
                    return;
                }
            };

            // Attach child process to a Win32 Job Object so cancelling/dropping terminates
            // both the PyInstaller wrapper, inner yt-dlp worker, AND spawned ffmpeg.exe!
            let job_guard = ProcessJobGuard::new_kill_on_close().ok();
            if let (Some(ref guard), Some(pid)) = (&job_guard, child.id()) {
                let _ = guard.assign_pid(pid);
            }

            // CRITICAL FIX (H-11): Drain stderr concurrently in a background task so pipe never deadlocks!
            let stderr_tail: Arc<parking_lot::Mutex<VecDeque<String>>> =
                Arc::new(parking_lot::Mutex::new(VecDeque::with_capacity(24)));
            let stderr_task = child.stderr.take().map(|stderr| {
                let tail_ref = Arc::clone(&stderr_tail);
                let mgr_log = Arc::clone(&manager);
                let tid_log = task_id.clone();
                tokio::spawn(async move {
                    let mut reader = BufReader::new(stderr);
                    let mut buf = Vec::with_capacity(512);
                    loop {
                        buf.clear();
                        match reader.read_until(b'\n', &mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                let line = String::from_utf8_lossy(&buf).trim().to_string();
                                if !line.is_empty() {
                                    mgr_log.append_task_log(&tid_log, 0, "warn", &line);
                                    let mut guard = tail_ref.lock();
                                    if guard.len() >= 20 {
                                        guard.pop_front();
                                    }
                                    guard.push_back(line);
                                }
                            }
                        }
                    }
                })
            });

            // Read stdout as raw bytes (lossy UTF-8) so non-UTF-8 Windows paths/titles never break the loop!
            let mut stdout_reader = child.stdout.take().map(BufReader::new);
            let mut stdout_buf = Vec::with_capacity(512);
            let mut last_db_persist = Instant::now();
            let mut cancelled_reason = CancelReason::None;

            loop {
                tokio::select! {
                    biased;
                    _ = cancel_rx.changed() => {
                        let reason = *cancel_rx.borrow();
                        if reason != CancelReason::None {
                            cancelled_reason = reason;
                            if let Some(ref guard) = job_guard {
                                guard.terminate();
                            }
                            let _ = child.kill().await;
                            let _ = child.wait().await;
                            break;
                        }
                    }
                    read_res = async {
                        match stdout_reader.as_mut() {
                            Some(reader) => {
                                stdout_buf.clear();
                                reader.read_until(b'\n', &mut stdout_buf).await
                            }
                            None => Ok(0),
                        }
                    } => {
                        match read_res {
                            Ok(0) => break,
                            Ok(_) => {
                                let line = String::from_utf8_lossy(&stdout_buf);
                                if let Some(prog) = parse_ytdlp_progress_line(&line) {
                                    if let Some(dest) = prog.destination_file {
                                        if let Some(fname) = Path::new(&dest).file_name() {
                                            snapshot.file_name = fname.to_string_lossy().to_string();
                                        }
                                    }
                                    if let Some(tot) = prog.total_bytes {
                                        snapshot.total_bytes = Some(tot);
                                    }
                                    if let Some(dl) = prog.downloaded_bytes {
                                        snapshot.downloaded_bytes = dl;
                                    } else if let Some(tot) = snapshot.total_bytes {
                                        if prog.percent > 0.0 {
                                            snapshot.downloaded_bytes =
                                                ((tot as f64) * (prog.percent / 100.0)) as u64;
                                        }
                                    }
                                    snapshot.speed_bps = prog.speed_bps;
                                    snapshot.eta_seconds = prog.eta_seconds;
                                    if prog.is_merging {
                                        snapshot.status = TaskStatus::MergingMedia;
                                    }

                                    let should_persist = prog.is_merging
                                        || prog.is_final_path
                                        || last_db_persist.elapsed() >= Duration::from_millis(500);
                                    if should_persist {
                                        last_db_persist = Instant::now();
                                    }
                                    let _ = manager.update_external_task(snapshot.clone(), should_persist);
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
            }

            // Drop stdout reader BEFORE awaiting child exit so child can never stall on closed/full pipe
            drop(stdout_reader);
            if let Some(st) = stderr_task {
                let _ = tokio::time::timeout(Duration::from_secs(2), st).await;
            }

            if cancelled_reason != CancelReason::None {
                drop(job_guard);
                if cancelled_reason == CancelReason::Pause {
                    snapshot.status = TaskStatus::Paused;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    let _ = manager.update_external_task(snapshot, true);
                }
                // On CancelReason::Delete we MUST NOT call update/upsert so deleted task never resurrects
                engine_ref.active_tasks.remove(&task_id);
                done_notify.notify_waiters();
                return;
            }

            match child.wait().await {
                Ok(exit) if exit.success() => {
                    snapshot.status = TaskStatus::Completed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.eta_seconds = Some(0);
                    let final_disk_path = Path::new(&snapshot.save_dir).join(&snapshot.file_name);
                    if let Ok(meta) = std::fs::metadata(&final_disk_path) {
                        snapshot.total_bytes = Some(meta.len());
                        snapshot.downloaded_bytes = meta.len();
                    } else if let Some(tot) = snapshot.total_bytes {
                        snapshot.downloaded_bytes = tot;
                    }
                    snapshot.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
                }
                Ok(exit) => {
                    let diag = stderr_tail
                        .lock()
                        .back()
                        .cloned()
                        .unwrap_or_else(|| format!("yt-dlp dừng với mã lỗi {exit}"));
                    snapshot.status = TaskStatus::Failed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(diag);
                }
                Err(err) => {
                    snapshot.status = TaskStatus::Failed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(anyhow!(err).to_string());
                }
            }

            drop(job_guard);
            drop(cookie_guard);
            let done_ok = snapshot.status == TaskStatus::Completed;
            let done_name = snapshot.file_name.clone();
            let _ = manager.update_external_task(snapshot, true);
            if done_ok {
                let st = manager.get_settings();
                if st.notifications_enabled {
                    crate::win_native::show_windows_toast("Min Downloader — Tải hoàn tất", &done_name);
                }
                if st.completion_sound_enabled {
                    crate::win_native::play_completion_sound();
                }
            }
            engine_ref.active_tasks.remove(&task_id);
            done_notify.notify_waiters();
        });

        Ok(initial_return)
    }

    #[allow(clippy::too_many_arguments)]
    async fn spawn_native_hls_task(
        self: &Arc<Self>,
        manager: Arc<DownloadManager>,
        req: AddDownloadRequest,
        existing_snapshot: Option<DownloadTaskSnapshot>,
        clean_url: String,
        hls_spec: NativeHlsJobSpec,
        ffmpeg_path: Option<String>,
        concurrency: usize,
    ) -> Result<DownloadTaskSnapshot> {
        let settings = manager.get_settings();
        let start_immediately = req.start_immediately.unwrap_or(true);
        let is_audio_only = hls_spec.standalone_mode == "audio_only";
        let is_sub_only = hls_spec.standalone_mode == "subtitle_only";

        let mut stored_headers = req.custom_headers.clone().unwrap_or_default();
        stored_headers.insert(
            HLS_SPEC_HEADER_KEY.to_string(),
            serde_json::to_string(&hls_spec)?,
        );

        let (task_id, snapshot) = if let Some(mut snap) = existing_snapshot {
            snap.url = clean_url;
            snap.status = if start_immediately {
                TaskStatus::Downloading
            } else if snap.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };
            snap.active_connections = if start_immediately {
                concurrency.clamp(1, 32) as u16
            } else {
                0
            };
            snap.speed_bps = 0;
            snap.error_message = None;
            std::fs::create_dir_all(&snap.save_dir)?;
            let _ = manager.update_external_task(snap.clone(), true)?;
            (snap.id.clone(), snap)
        } else {
            let task_id = uuid::Uuid::new_v4().to_string();
            let ext = &hls_spec.output_container;
            let raw_name = req
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|n| {
                    // Ensure extension matches selected output container
                    let stem = n.rsplit_once('.').map(|(st, _)| st).unwrap_or(n);
                    sanitize_filename(&format!("{stem}.{ext}"))
                })
                .unwrap_or_else(|| {
                    let clean_title = sanitize_filename(&hls_spec.title);
                    format!("{clean_title}.{ext}")
                });

            let (_, auto_dir) = resolve_category_and_save_dir(&raw_name, &settings);
            let save_dir = req
                .save_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(auto_dir);
            std::fs::create_dir_all(&save_dir)?;

            let file_name = resolve_unique_filename(Path::new(&save_dir), &raw_name, false);
            let category = if is_audio_only {
                DownloadCategory::Music
            } else if is_sub_only {
                DownloadCategory::Documents
            } else {
                DownloadCategory::Video
            };

            let status = if start_immediately {
                TaskStatus::Downloading
            } else if req.queue_id.is_some() {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            };

            let snap = DownloadTaskSnapshot {
                id: task_id.clone(),
                url: clean_url,
                final_url: None,
                file_name,
                save_dir,
                category,
                total_bytes: None,
                downloaded_bytes: 0,
                speed_bps: 0,
                eta_seconds: None,
                resumable: true,
                status,
                queue_id: req.queue_id.clone(),
                active_connections: if start_immediately {
                    concurrency.clamp(1, 32) as u16
                } else {
                    0
                },
                max_connections: concurrency.clamp(1, 32) as u16,
                segments: Vec::new(),
                speed_limit_bps: req.speed_limit_bps.filter(|&v| v > 0),
                checksum_algo: None,
                expected_checksum: None,
                computed_checksum: None,
                checksum_verified: None,
                is_media_stream: true,
                media_format_id: req.media_format_id.clone(),
                audio_only: is_audio_only,
                embed_subtitles: !hls_spec.subtitle_tracks.is_empty(),
                etag: None,
                last_modified: None,
                referer: req.referer.clone(),
                user_agent: req.user_agent.clone(),
                error_message: None,
                created_at_ms: chrono::Utc::now().timestamp_millis(),
                completed_at_ms: None,
                post_action: req.post_action,
                av_scan_status: None,
                extracted_dir: None,
                allow_insecure_tls: req.allow_insecure_tls.unwrap_or(false),
            };

            manager.insert_external_task(
                snap.clone(),
                req.cookies.as_deref(),
                Some(&stored_headers),
            )?;
            (task_id, snap)
        };

        if !start_immediately {
            return Ok(snapshot);
        }

        let (cancel_tx, cancel_rx) = watch::channel(CancelReason::None);
        let done_notify = Arc::new(Notify::new());
        self.active_tasks.insert(
            task_id.clone(),
            ActiveMediaHandle {
                cancel_tx,
                done_notify: Arc::clone(&done_notify),
            },
        );

        let initial_return = snapshot.clone();
        let engine_ref = Arc::clone(self);
        let cookies = req.cookies.clone();

        tokio::spawn(async move {
            let tid_c = task_id.clone();
            let mgr_c = Arc::clone(&manager);
            let fail_snap = snapshot.clone();

            match execute_native_hls_job(
                tid_c.clone(),
                snapshot,
                hls_spec,
                cookies,
                ffmpeg_path,
                concurrency,
                Arc::clone(&mgr_c),
                cancel_rx,
            )
            .await
            {
                Ok(_) => {}
                Err(err) => {
                    let mut failed = mgr_c.get_task(&tid_c).unwrap_or(fail_snap);
                    failed.status = TaskStatus::Failed;
                    failed.speed_bps = 0;
                    failed.active_connections = 0;
                    failed.error_message = Some(format!("{err:#}"));
                    let _ = mgr_c.update_external_task(failed, true);
                }
            }

            engine_ref.active_tasks.remove(&task_id);
            done_notify.notify_waiters();
        });

        Ok(initial_return)
    }
}

fn build_native_hls_spec_from_probe(
    probe: &MediaProbeResult,
    req: &AddDownloadRequest,
) -> NativeHlsJobSpec {
    let requested_fmt_id = req
        .media_format_id
        .as_deref()
        .map(str::trim)
        .unwrap_or("");

    let fmt_aud_suffix = requested_fmt_id.strip_prefix("hls_aud_");
    let standalone_mode = if let Some(ref m) = req.standalone_track_mode {
        match m.as_str() {
            "subtitle_only" => "subtitle_only",
            "audio_only" => "audio_only",
            _ => "muxed",
        }
    } else if req.audio_only.unwrap_or(false) || fmt_aud_suffix.is_some() {
        "audio_only"
    } else {
        "muxed"
    };

    // Resolve selected video stream URL
    let video_stream_url = if standalone_mode == "muxed" {
        probe
            .formats
            .iter()
            .find(|f| !f.is_audio_only && f.format_id == requested_fmt_id)
            .or_else(|| probe.formats.iter().find(|f| !f.is_audio_only))
            .and_then(|f| f.stream_url.clone())
            .or_else(|| probe.master_url.clone())
    } else {
        None
    };

    // Resolve selected audio/voiceover tracks
    let mut selected_audios = Vec::new();
    if let Some(aud_id) = fmt_aud_suffix {
        if let Some(found) = probe.audio_tracks.iter().find(|a| a.id == aud_id) {
            selected_audios.push(found.clone());
        }
    } else if let Some(ref ids) = req.selected_audio_track_ids {
        for id in ids {
            if let Some(found) = probe.audio_tracks.iter().find(|a| &a.id == id) {
                selected_audios.push(found.clone());
            }
        }
    } else if !probe.audio_tracks.is_empty() {
        if let Some(def) = probe.audio_tracks.iter().find(|a| a.is_default) {
            selected_audios.push(def.clone());
        } else {
            selected_audios.push(probe.audio_tracks[0].clone());
        }
    }

    // Resolve selected subtitle tracks
    let mut selected_subs = Vec::new();
    if let Some(ref sub_ids) = req.selected_subtitle_ids {
        for sid in sub_ids {
            if let Some(found) = probe.subtitle_tracks.iter().find(|s| &s.id == sid) {
                selected_subs.push(found.clone());
            }
        }
    } else if standalone_mode == "subtitle_only"
        || (standalone_mode == "muxed" && req.embed_subtitles.unwrap_or(true))
    {
        if let Some(vi_or_first) = probe
            .subtitle_tracks
            .iter()
            .find(|s| {
                !s.is_generated_bilingual
                    && s.language
                        .as_deref()
                        .map(|l| l.starts_with("vi"))
                        .unwrap_or(false)
            })
            .or_else(|| probe.subtitle_tracks.first())
        {
            selected_subs.push(vi_or_first.clone());
        }
    }

    let output_container = match standalone_mode {
        "subtitle_only" => "srt".to_string(),
        "audio_only" => match req.output_container.as_deref() {
            Some("mp3") => "mp3".to_string(),
            _ => "m4a".to_string(),
        },
        _ => match req.output_container.as_deref() {
            Some("mp4") => "mp4".to_string(),
            Some("mkv") => "mkv".to_string(),
            _ => {
                if selected_audios.len() > 1 || !selected_subs.is_empty() {
                    "mkv".to_string()
                } else {
                    "mp4".to_string()
                }
            }
        },
    };

    NativeHlsJobSpec {
        page_or_master_url: probe.url.clone(),
        title: probe.title.clone(),
        standalone_mode: standalone_mode.to_string(),
        output_container,
        video_stream_url,
        audio_tracks: selected_audios,
        subtitle_tracks: selected_subs,
        chapters: probe.chapters.clone(),
        embed_chapters: req.embed_chapters.unwrap_or(true),
        referer: req.referer.clone().or_else(|| Some(probe.url.clone())),
        user_agent: req.user_agent.clone(),
    }
}

fn compute_effective_media_rate_limit(
    settings: &AppSettings,
    task_limit: Option<u64>,
    queue_id: Option<&str>,
    manager: &DownloadManager,
) -> Option<u64> {
    let global_lim = if settings.speed_limiter_enabled {
        settings.global_speed_limit_bps.filter(|&v| v > 0)
    } else {
        None
    };
    let queue_lim = queue_id.and_then(|qid| {
        manager
            .database()
            .get_queue(qid)
            .ok()
            .flatten()
            .and_then(|q| q.speed_limit_bps)
            .filter(|&v| v > 0)
    });
    let task_lim = task_limit.filter(|&v| v > 0);
    [global_lim, queue_lim, task_lim]
        .into_iter()
        .flatten()
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ytdlp_progress_merger_extract_audio_and_subtitles() {
        let p = parse_ytdlp_progress_line(
            "[download]  45.2% of  128.00MiB at  16.50MiB/s ETA 00:04",
        )
        .expect("should parse download line");
        assert!((p.percent - 45.2).abs() < 0.01);
        assert_eq!(p.total_bytes, Some(128 * 1024 * 1024));
        assert_eq!(p.speed_bps, (16.5 * 1024.0 * 1024.0) as u64);
        assert_eq!(p.eta_seconds, Some(4));
        assert!(!p.is_merging);

        let m = parse_ytdlp_progress_line(r#"[Merger] Merging formats into "D:\Video\Demo 4K.mp4""#)
            .expect("should parse merger line");
        assert!(m.is_merging);
        assert_eq!(m.destination_file.as_deref(), Some(r"D:\Video\Demo 4K.mp4"));

        // [ExtractAudio] Destination must be parsed properly for MP3 audio downloads
        let a = parse_ytdlp_progress_line(r"[ExtractAudio] Destination: D:\Music\Song.mp3")
            .expect("should parse ExtractAudio destination");
        assert!(a.is_merging);
        assert_eq!(a.destination_file.as_deref(), Some(r"D:\Music\Song.mp3"));

        // Subtitle .vtt destinations must NOT overwrite media filename
        assert!(
            parse_ytdlp_progress_line(r"[download] Destination: D:\Video\Demo.vi.vtt").is_none()
        );

        // Unknown-size HLS progress line
        let hls = parse_ytdlp_progress_line("[download]   12.00MiB at  2.00MiB/s (00:06)")
            .expect("should parse unknown-size HLS progress");
        assert_eq!(hls.downloaded_bytes, Some(12 * 1024 * 1024));
        assert_eq!(hls.speed_bps, 2 * 1024 * 1024);

        // Final path print marker
        let fp = parse_ytdlp_progress_line(r"MIN_FINAL_PATH:D:\Video\Tài liệu 4K.mp4")
            .expect("should parse final path marker");
        assert!(fp.is_final_path);
        assert_eq!(fp.destination_file.as_deref(), Some(r"D:\Video\Tài liệu 4K.mp4"));
    }

    #[test]
    fn test_media_url_and_format_argument_injection_validation() {
        assert!(validate_media_url("--config-locations=evil.conf").is_err());
        assert!(validate_media_url("file:///etc/passwd").is_err());
        assert!(validate_media_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_ok());

        assert!(validate_media_format_id("--exec=calc").is_err());
        assert!(validate_media_format_id("bestvideo+bestaudio/best").is_ok());
        assert!(validate_media_format_id("137+140").is_ok());
    }
}
