use crate::engine::{resolve_category_and_save_dir, resolve_unique_filename, sanitize_filename, DownloadManager};
use crate::models::{
    AddDownloadRequest, AppSettings, BinaryToolStatus, DownloadCategory, DownloadTaskSnapshot,
    MediaFormatOption, MediaProbeResult, TaskStatus,
};
use anyhow::{anyhow, bail, Context, Result};
use dashmap::DashMap;
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn configure_hidden_cmd(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.as_std_mut().creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

fn app_bin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader")
        .join("bin")
}

pub fn discover_ffmpeg_path(custom: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }

    // Check PATH via `where ffmpeg` on Windows or `which`
    if let Some(found) = find_in_path("ffmpeg") {
        return Some(found);
    }

    // Check WinGet installation folders on Windows
    if let Some(local_app_data) = dirs::data_local_dir() {
        let winget_pkgs = local_app_data.join("Microsoft").join("WinGet").join("Packages");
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
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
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
    let out = cmd
        .arg(arg)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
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
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub is_merging: bool,
    pub destination_file: Option<String>,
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
        [hh, mm, ss] => {
            Some(hh.parse::<u64>().ok()? * 3600 + mm.parse::<u64>().ok()? * 60 + ss.parse::<u64>().ok()?)
        }
        _ => None,
    }
}

/// Parses real-time `yt-dlp --newline` stdout lines into structured telemetry.
pub fn parse_ytdlp_progress_line(line: &str) -> Option<ParsedYtdlpProgress> {
    static RE_DL: OnceLock<Regex> = OnceLock::new();
    static RE_DEST: OnceLock<Regex> = OnceLock::new();
    static RE_MERGE_DEST: OnceLock<Regex> = OnceLock::new();

    let trimmed = line.trim();
    if trimmed.starts_with("[Merger]") || trimmed.starts_with("[ExtractAudio]") {
        let re_merge = RE_MERGE_DEST.get_or_init(|| {
            Regex::new(r#"into\s+"([^"]+)""#).expect("valid merge regex")
        });
        let dest = re_merge
            .captures(trimmed)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string());
        return Some(ParsedYtdlpProgress {
            percent: 99.5,
            total_bytes: None,
            speed_bps: 0,
            eta_seconds: Some(1),
            is_merging: true,
            destination_file: dest,
        });
    }

    if let Some(rest) = trimmed.strip_prefix("[download] Destination:") {
        let dest = rest.trim().to_string();
        if !dest.is_empty() {
            return Some(ParsedYtdlpProgress {
                percent: 0.0,
                total_bytes: None,
                speed_bps: 0,
                eta_seconds: None,
                is_merging: false,
                destination_file: Some(dest),
            });
        }
    }

    let re_dest = RE_DEST.get_or_init(|| {
        Regex::new(r#"^\[download\]\s+(.+)\s+has already been downloaded"#).expect("valid dest regex")
    });
    if let Some(cap) = re_dest.captures(trimmed) {
        return Some(ParsedYtdlpProgress {
            percent: 100.0,
            total_bytes: None,
            speed_bps: 0,
            eta_seconds: Some(0),
            is_merging: false,
            destination_file: cap.get(1).map(|m| m.as_str().to_string()),
        });
    }

    let re = RE_DL.get_or_init(|| {
        Regex::new(
            r"^\[download\]\s+([0-9.]+)%\s+of\s+~?\s*([0-9.]+)([A-Za-z]+)(?:\s+at\s+([0-9.]+)([A-Za-z]+)/s)?(?:\s+ETA\s+([0-9:]+))?",
        )
        .expect("valid yt-dlp progress regex")
    });

    let caps = re.captures(trimmed)?;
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

    Some(ParsedYtdlpProgress {
        percent,
        total_bytes,
        speed_bps,
        eta_seconds,
        is_merging: false,
        destination_file: None,
    })
}

pub struct MediaEngine {
    active_cancellers: DashMap<String, watch::Sender<bool>>,
}

impl MediaEngine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            active_cancellers: DashMap::new(),
        })
    }

    pub async fn get_binary_status(&self, settings: &AppSettings) -> BinaryToolStatus {
        let ffmpeg_path = discover_ffmpeg_path(settings.ffmpeg_path.as_deref());
        let ytdlp_path = discover_ytdlp_path(settings.ytdlp_path.as_deref());

        let ffmpeg_version = match ffmpeg_path.as_deref() {
            Some(p) => read_binary_version(p, "-version").await,
            None => None,
        };
        let ytdlp_version = match ytdlp_path.as_deref() {
            Some(p) => read_binary_version(p, "--version").await,
            None => None,
        };

        BinaryToolStatus {
            ffmpeg_available: ffmpeg_path.is_some(),
            ffmpeg_path: ffmpeg_path.map(|p| p.to_string_lossy().to_string()),
            ffmpeg_version,
            ytdlp_available: ytdlp_path.is_some(),
            ytdlp_path: ytdlp_path.map(|p| p.to_string_lossy().to_string()),
            ytdlp_version,
        }
    }

    pub async fn install_ytdlp(&self, settings: &AppSettings) -> Result<BinaryToolStatus> {
        let bin_dir = app_bin_dir();
        tokio::fs::create_dir_all(&bin_dir)
            .await
            .context("Failed to create MinDownloader bin directory")?;

        let target_name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
        let download_url = if cfg!(windows) {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
        } else {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
        };
        let dest = bin_dir.join(target_name);
        let tmp_dest = bin_dir.join(format!("{target_name}.tmp"));

        let client = reqwest::Client::builder()
            .user_agent("MinDownloader/1.0")
            .build()?;
        let resp = client
            .get(download_url)
            .send()
            .await
            .context("Failed to reach GitHub Releases for yt-dlp")?;

        if !resp.status().is_success() {
            bail!("GitHub returned HTTP {} when downloading yt-dlp", resp.status());
        }

        let bytes = resp.bytes().await?;
        tokio::fs::write(&tmp_dest, &bytes).await?;
        tokio::fs::rename(&tmp_dest, &dest).await?;

        Ok(self.get_binary_status(settings).await)
    }

    pub async fn probe_media_url(
        &self,
        url: &str,
        cookies: Option<&str>,
        settings: &AppSettings,
    ) -> Result<MediaProbeResult> {
        let clean_url = url.trim();
        if clean_url.is_empty() {
            bail!("Media URL must not be empty");
        }

        let status = self.get_binary_status(settings).await;
        let Some(ref ytdlp_str) = status.ytdlp_path else {
            // Fallback direct stream descriptor when yt-dlp is not installed yet
            let fallback_title = clean_url
                .rsplit('/')
                .next()
                .unwrap_or("stream_video")
                .split('?')
                .next()
                .unwrap_or("stream_video")
                .to_string();
            return Ok(MediaProbeResult {
                url: clean_url.to_string(),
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
                }],
                ytdlp_available: false,
                ffmpeg_available: status.ffmpeg_available,
            });
        };

        let mut cmd = Command::new(ytdlp_str);
        configure_hidden_cmd(&mut cmd);
        cmd.arg("--dump-single-json")
            .arg("--no-warnings")
            .arg("--no-playlist");

        if let Some(c) = cookies.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.arg("--add-header").arg(format!("Cookie:{c}"));
        }

        let out = cmd
            .arg(clean_url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to execute yt-dlp media probe")?;

        if !out.status.success() {
            let err_txt = String::from_utf8_lossy(&out.stderr);
            bail!("yt-dlp probe failed: {}", err_txt.trim());
        }

        let json: Value = serde_json::from_slice(&out.stdout)
            .context("Failed to parse yt-dlp JSON metadata")?;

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
        let duration_seconds = json.get("duration").and_then(Value::as_f64).map(|d| d as u64);
        let thumbnail_url = json
            .get("thumbnail")
            .and_then(Value::as_str)
            .map(String::from);

        let mut formats = Vec::new();
        formats.push(MediaFormatOption {
            format_id: "bestvideo+bestaudio/best".to_string(),
            ext: "mp4".to_string(),
            resolution: "Auto Best (4K/1080p)".to_string(),
            fps: None,
            vcodec: Some("auto".to_string()),
            acodec: Some("auto".to_string()),
            filesize_approx: json
                .get("filesize_approx")
                .and_then(Value::as_u64),
            is_audio_only: false,
            has_audio: true,
            has_video: true,
            label: "Tốt nhất tự động (Ghép Video + Audio qua FFmpeg)".to_string(),
        });

        if let Some(arr) = json.get("formats").and_then(Value::as_array) {
            for item in arr.iter().rev() {
                let fid = item.get("format_id").and_then(Value::as_str).unwrap_or("");
                if fid.is_empty() {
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

                let effective_id = if has_video && !has_audio && status.ffmpeg_available {
                    format!("{fid}+bestaudio/best")
                } else {
                    fid.to_string()
                };

                formats.push(MediaFormatOption {
                    format_id: effective_id,
                    ext: ext.to_string(),
                    resolution: resolution.clone(),
                    fps,
                    vcodec: if has_video { Some(vcodec.to_string()) } else { None },
                    acodec: if has_audio { Some(acodec.to_string()) } else { Some("bestaudio".to_string()) },
                    filesize_approx: size,
                    is_audio_only: !has_video && has_audio,
                    has_audio: true,
                    has_video,
                    label: format!("{resolution} · .{ext} ({vcodec})"),
                });

                if formats.len() >= 18 {
                    break;
                }
            }
        }

        Ok(MediaProbeResult {
            url: clean_url.to_string(),
            title,
            uploader,
            duration_seconds,
            thumbnail_url,
            is_playlist: false,
            playlist_count: None,
            formats,
            ytdlp_available: true,
            ffmpeg_available: status.ffmpeg_available,
        })
    }

    pub fn cancel_media_task(&self, task_id: &str) -> bool {
        if let Some((_, tx)) = self.active_cancellers.remove(task_id) {
            let _ = tx.send(true);
            true
        } else {
            false
        }
    }

    pub async fn start_media_download(
        self: &Arc<Self>,
        manager: Arc<DownloadManager>,
        req: AddDownloadRequest,
    ) -> Result<DownloadTaskSnapshot> {
        let settings = manager.get_settings();
        let bin_status = self.get_binary_status(&settings).await;

        let Some(ytdlp_exe) = bin_status.ytdlp_path else {
            // If yt-dlp is missing, fall back to direct HTTP multi-segment engine
            let mut fallback_req = req;
            fallback_req.is_media_stream = Some(false);
            return manager.add_download(fallback_req).await;
        };

        let task_id = uuid::Uuid::new_v4().to_string();
        let audio_only = req.audio_only.unwrap_or(false);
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

        let mut snapshot = DownloadTaskSnapshot {
            id: task_id.clone(),
            url: req.url.trim().to_string(),
            final_url: None,
            file_name: file_name.clone(),
            save_dir: save_dir.clone(),
            category,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            eta_seconds: None,
            resumable: true,
            status: if req.start_immediately.unwrap_or(true) {
                TaskStatus::Downloading
            } else {
                TaskStatus::Queued
            },
            queue_id: req.queue_id.clone(),
            active_connections: 16,
            max_connections: 16,
            segments: Vec::new(),
            speed_limit_bps: req.speed_limit_bps,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: true,
            media_format_id: req.media_format_id.clone(),
            etag: None,
            last_modified: None,
            referer: req.referer.clone(),
            user_agent: req.user_agent.clone(),
            error_message: None,
            created_at_ms: chrono::Utc::now().timestamp_millis(),
            completed_at_ms: None,
        };

        manager.upsert_external_task(snapshot.clone())?;

        if !req.start_immediately.unwrap_or(true) {
            return Ok(snapshot);
        }

        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        self.active_cancellers.insert(task_id.clone(), cancel_tx);

        let initial_return = snapshot.clone();
        let engine_ref = Arc::clone(self);
        let ffmpeg_loc = bin_status.ffmpeg_path.clone();

        tokio::spawn(async move {
            let output_template = Path::new(&save_dir)
                .join("%(title).150B.%(ext)s")
                .to_string_lossy()
                .to_string();

            let mut cmd = Command::new(&ytdlp_exe);
            configure_hidden_cmd(&mut cmd);
            cmd.arg("--newline")
                .arg("--no-warnings")
                .arg("--concurrent-fragments")
                .arg("16")
                .arg("-o")
                .arg(&output_template);

            if let Some(ref ff) = ffmpeg_loc {
                cmd.arg("--ffmpeg-location").arg(ff);
            }

            if audio_only {
                cmd.arg("-x").arg("--audio-format").arg("mp3");
            } else if let Some(ref fmt) = req.media_format_id {
                if !fmt.trim().is_empty() {
                    cmd.arg("-f").arg(fmt);
                }
                cmd.arg("--merge-output-format").arg("mp4");
            }

            if req.embed_subtitles.unwrap_or(false) {
                cmd.arg("--embed-subs").arg("--sub-langs").arg("vi,en,all");
            }
            if let Some(ref c) = req.cookies {
                if !c.trim().is_empty() {
                    cmd.arg("--add-header").arg(format!("Cookie:{}", c.trim()));
                }
            }
            if let Some(ref r) = req.referer {
                if !r.trim().is_empty() {
                    cmd.arg("--referer").arg(r.trim());
                }
            }

            cmd.arg(&snapshot.url)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    snapshot.status = TaskStatus::Failed;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(format!("Không thể chạy yt-dlp: {err}"));
                    let _ = manager.upsert_external_task(snapshot);
                    engine_ref.active_cancellers.remove(&task_id);
                    return;
                }
            };

            let stdout = child.stdout.take();
            let mut lines = stdout.map(|s| BufReader::new(s).lines());

            loop {
                tokio::select! {
                    _ = cancel_rx.changed() => {
                        if *cancel_rx.borrow() {
                            let _ = child.kill().await;
                            snapshot.status = TaskStatus::Paused;
                            snapshot.speed_bps = 0;
                            snapshot.active_connections = 0;
                            let _ = manager.upsert_external_task(snapshot);
                            engine_ref.active_cancellers.remove(&task_id);
                            return;
                        }
                    }
                    line_res = async {
                        match lines.as_mut() {
                            Some(reader) => reader.next_line().await,
                            None => Ok(None),
                        }
                    } => {
                        match line_res {
                            Ok(Some(line)) => {
                                if let Some(prog) = parse_ytdlp_progress_line(&line) {
                                    if let Some(dest) = prog.destination_file {
                                        if let Some(fname) = Path::new(&dest).file_name() {
                                            snapshot.file_name = fname.to_string_lossy().to_string();
                                        }
                                    }
                                    if let Some(tot) = prog.total_bytes {
                                        snapshot.total_bytes = Some(tot);
                                    }
                                    if let Some(tot) = snapshot.total_bytes {
                                        snapshot.downloaded_bytes = ((tot as f64) * (prog.percent / 100.0)) as u64;
                                    }
                                    snapshot.speed_bps = prog.speed_bps;
                                    snapshot.eta_seconds = prog.eta_seconds;
                                    if prog.is_merging {
                                        snapshot.status = TaskStatus::MergingMedia;
                                    }
                                    let _ = manager.upsert_external_task(snapshot.clone());
                                }
                            }
                            _ => break,
                        }
                    }
                }
            }

            match child.wait().await {
                Ok(exit) if exit.success() => {
                    snapshot.status = TaskStatus::Completed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.eta_seconds = Some(0);
                    if let Some(tot) = snapshot.total_bytes {
                        snapshot.downloaded_bytes = tot;
                    }
                    snapshot.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
                }
                Ok(exit) => {
                    snapshot.status = TaskStatus::Failed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(format!("yt-dlp dừng với mã lỗi {}", exit));
                }
                Err(err) => {
                    snapshot.status = TaskStatus::Failed;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    snapshot.error_message = Some(anyhow!(err).to_string());
                }
            }

            let _ = manager.upsert_external_task(snapshot);
            engine_ref.active_cancellers.remove(&task_id);
        });

        Ok(initial_return)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ytdlp_progress_and_merger_lines() {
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
    }

    #[test]
    fn test_discover_ffmpeg_finds_installed_binary() {
        let found = discover_ffmpeg_path(None);
        // Verified earlier on this Windows host: WinGet FFmpeg 9.0.2 is installed
        assert!(found.is_some());
    }
}
