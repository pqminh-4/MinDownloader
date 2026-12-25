use crate::engine::limiter::SpeedLimiter;
use crate::engine::manager::SlidingSpeedMeter;
use crate::engine::{resolve_unique_filename, sanitize_filename, DownloadManager};
use crate::media::bilingual_srt::{build_ffmpeg_chapters_metadata, merge_bilingual_srt};
use crate::media::page_analyzer::{
    build_media_http_client_from_settings, parse_m3u8_attributes, resolve_media_url_safe,
    safe_media_get, SYNTHETIC_BILINGUAL_PREFIX,
};
use crate::media::{configure_hidden_cmd, CancelReason};
use crate::models::{
    DownloadTaskSnapshot, MediaAudioTrackOption, MediaEpisodeChapter, MediaSubtitleTrackOption,
    TaskStatus,
};
use crate::win_native::{atomic_rename_no_overwrite, ProcessJobGuard};
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, RANGE};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::watch;
use url::Url;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

pub const HLS_SPEC_HEADER_KEY: &str = "__min_hls_spec";
/// Hard per-segment RAM cap (64 MiB) so malformed/hostile HLS playlists cannot OOM across 32 workers.
const MAX_HLS_SEGMENT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeHlsJobSpec {
    pub page_or_master_url: String,
    pub title: String,
    pub standalone_mode: String, // "muxed" | "subtitle_only" | "audio_only"
    pub output_container: String, // "mkv" | "mp4" | "m4a" | "mp3" | "srt"
    pub video_stream_url: Option<String>,
    pub audio_tracks: Vec<MediaAudioTrackOption>,
    pub subtitle_tracks: Vec<MediaSubtitleTrackOption>,
    pub chapters: Vec<MediaEpisodeChapter>,
    pub embed_chapters: bool,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HlsEncryptionKeyInfo {
    pub method: String,
    pub uri: String,
    pub iv: Option<[u8; 16]>,
}

#[derive(Debug, Clone)]
pub struct HlsSegmentEntry {
    pub url: String,
    pub sequence: u64,
    pub byte_range: Option<(u64, u64)>, // (start, end_inclusive)
    pub key: Option<HlsEncryptionKeyInfo>,
}

#[derive(Debug, Clone)]
pub struct MediaPlaylistSegments {
    pub segment_urls: Vec<String>,
    pub entries: Vec<HlsSegmentEntry>,
    pub init_map_url: Option<String>,
    pub key_line_and_url: Option<(String, String)>,
}

fn is_fmp4_box_at_start(buf: &[u8]) -> bool {
    if buf.len() < 12 {
        return false;
    }
    let fourcc = &buf[4..8];
    matches!(fourcc, b"ftyp" | b"styp" | b"moof" | b"moov" | b"sidx" | b"mdat")
}

fn parse_hex_iv_16(raw: &str) -> Option<[u8; 16]> {
    let clean = raw
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    let padded = if clean.len() < 32 {
        format!("{clean:0>32}")
    } else {
        clean[clean.len() - 32..].to_string()
    };
    let bytes = hex::decode(&padded).ok()?;
    if bytes.len() == 16 {
        let mut out = [0u8; 16];
        out.copy_from_slice(&bytes);
        Some(out)
    } else {
        None
    }
}

fn decrypt_aes128_cbc_segment(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Result<Vec<u8>> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        bail!(
            "AES-128 HLS segment length ({}) is not a multiple of 16 bytes",
            data.len()
        );
    }
    let mut buf = data.to_vec();
    let decrypted = Aes128CbcDec::new(key.into(), iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| anyhow!("Giải mã phân đoạn HLS AES-128 thất bại: {e:?}"))?;
    Ok(decrypted.to_vec())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn is_mpegts_sync_at(buf: &[u8], offset: usize) -> bool {
    if offset >= buf.len() || buf[offset] != 0x47 {
        return false;
    }
    // Verify at least 2 or 3 consecutive 188-byte MPEG-TS packets when buffer is large enough
    if offset + 376 < buf.len() {
        buf[offset + 188] == 0x47 && buf[offset + 376] == 0x47
    } else if offset + 188 < buf.len() {
        buf[offset + 188] == 0x47
    } else {
        true
    }
}

/// Strips disguised image headers (such as 95-byte `1x1` PNG wrappers on Shopee/TikTok CDNs,
/// GIF/JPEG/BMP headers, or arbitrary padding) to expose the clean underlying MPEG-TS / fMP4 stream.
pub fn strip_disguised_segment_header(buf: &[u8]) -> &[u8] {
    if buf.len() < 8 {
        return buf;
    }

    // Fast path 1: Already starts with clean MPEG-TS sync or fMP4 ISO-BMFF box (fixes H-09!)
    if is_mpegts_sync_at(buf, 0) || is_fmp4_box_at_start(buf) {
        return buf;
    }

    // Fast path 2: Disguised PNG wrapper (`89 50 4E 47 0D 0A 1A 0A ... IEND + 4B CRC`)
    if buf.starts_with(b"\x89PNG\r\n\x1a\n") {
        let search_cap = buf.len().min(8192);
        if let Some(iend_pos) = find_subslice(&buf[..search_cap], b"IEND") {
            let after_png = iend_pos + 8; // 4 bytes "IEND" + 4 bytes CRC32
            if after_png < buf.len() {
                return &buf[after_png..];
            }
        }
    }

    // Fast path 3: Disguised JPEG (`FF D8 ... FF D9`)
    if buf.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let search_cap = buf.len().min(8192);
        if let Some(eoi) = find_subslice(&buf[..search_cap], &[0xFF, 0xD9]) {
            let after_jpg = eoi + 2;
            if after_jpg < buf.len() && is_mpegts_sync_at(buf, after_jpg) {
                return &buf[after_jpg..];
            }
        }
    }

    // General scan: Locate verified 188-byte MPEG-TS packet sync within first 4 KiB
    let scan_limit = buf.len().min(4096);
    for offset in 1..scan_limit {
        if is_mpegts_sync_at(buf, offset) {
            return &buf[offset..];
        }
    }

    buf
}

pub fn parse_media_playlist_segments(text: &str, base_url: &Url) -> Result<MediaPlaylistSegments> {
    let mut segment_urls = Vec::new();
    let mut entries = Vec::new();
    let mut init_map_url = None;
    let mut key_line_and_url = None;
    let mut media_sequence: u64 = 0;
    let mut active_key: Option<HlsEncryptionKeyInfo> = None;
    let mut next_byte_range: Option<(u64, u64)> = None;
    let mut prev_range_end_exclusive: u64 = 0;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            if let Ok(seq) = rest.trim().parse::<u64>() {
                media_sequence = seq;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_m3u8_attributes(rest);
            if let Some(uri) = attrs.get("URI") {
                if let Some(u) = resolve_media_url_safe(base_url, uri) {
                    init_map_url = Some(u);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_m3u8_attributes(rest);
            if let Some(method) = attrs.get("METHOD") {
                if method.eq_ignore_ascii_case("NONE") {
                    active_key = None;
                } else if let Some(uri) = attrs.get("URI") {
                    if let Some(u) = resolve_media_url_safe(base_url, uri) {
                        let iv = attrs.get("IV").and_then(|s| parse_hex_iv_16(s));
                        key_line_and_url = Some((line.to_string(), u.clone()));
                        active_key = Some(HlsEncryptionKeyInfo {
                            method: method.to_ascii_uppercase(),
                            uri: u,
                            iv,
                        });
                    }
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            let spec = rest.trim();
            let (len_s, off_opt) = match spec.split_once('@') {
                Some((l, o)) => (l, Some(o)),
                None => (spec, None),
            };
            if let Ok(len) = len_s.trim().parse::<u64>() {
                if len > 0 {
                    let start = off_opt
                        .and_then(|o| o.trim().parse::<u64>().ok())
                        .unwrap_or(prev_range_end_exclusive);
                    let end_incl = start + len - 1;
                    prev_range_end_exclusive = start + len;
                    next_byte_range = Some((start, end_incl));
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(url_str) = resolve_media_url_safe(base_url, line) {
            let seq = media_sequence + entries.len() as u64;
            segment_urls.push(url_str.clone());
            entries.push(HlsSegmentEntry {
                url: url_str,
                sequence: seq,
                byte_range: next_byte_range.take(),
                key: active_key.clone(),
            });
        }
    }

    if segment_urls.is_empty() {
        bail!("HLS media playlist contains 0 downloadable segments");
    }

    Ok(MediaPlaylistSegments {
        segment_urls,
        entries,
        init_map_url,
        key_line_and_url,
    })
}

async fn fetch_bytes_with_retry(
    client: &reqwest::Client,
    url: &str,
    origin_url: &str,
    cookies: Option<&str>,
    referer: Option<&str>,
    user_agent: &str,
    byte_range: Option<(u64, u64)>,
) -> Result<Vec<u8>> {
    fetch_bytes_with_retry_live(
        client,
        url,
        origin_url,
        cookies,
        referer,
        user_agent,
        byte_range,
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn fetch_bytes_with_retry_live(
    client: &reqwest::Client,
    url: &str,
    origin_url: &str,
    cookies: Option<&str>,
    referer: Option<&str>,
    user_agent: &str,
    byte_range: Option<(u64, u64)>,
    live_rx_bytes: Option<&AtomicU64>,
    rate_limit_hits: Option<&AtomicUsize>,
) -> Result<Vec<u8>> {
    let parsed_url = Url::parse(url).with_context(|| format!("Invalid HLS segment URL: {url}"))?;
    let mut extra_headers = HeaderMap::new();
    if let Some((start, end)) = byte_range {
        if let Ok(hv) = HeaderValue::from_str(&format!("bytes={start}-{end}")) {
            extra_headers.insert(RANGE, hv);
        }
    }
    let extra_opt = if extra_headers.is_empty() {
        None
    } else {
        Some(&extra_headers)
    };

    let mut last_err = None;
    for attempt in 0..4u32 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
        }

        match safe_media_get(
            client,
            &parsed_url,
            origin_url,
            cookies,
            referer,
            user_agent,
            extra_opt,
            10,
        )
        .await
        {
            Ok((mut resp, _final_u)) if resp.status().is_success() => {
                if let Some(cl) = resp.content_length() {
                    if cl > MAX_HLS_SEGMENT_BYTES as u64 {
                        bail!(
                            "Phân đoạn HLS vượt quá giới hạn bộ nhớ an toàn ({} MiB)",
                            MAX_HLS_SEGMENT_BYTES / (1024 * 1024)
                        );
                    }
                }
                let mut out = Vec::with_capacity(
                    resp.content_length()
                        .map(|n| n.min(8 * 1024 * 1024) as usize)
                        .unwrap_or(64 * 1024),
                );
                let mut stream_ok = true;
                while let Some(chunk_res) = resp.chunk().await.transpose() {
                    match chunk_res {
                        Ok(chunk) => {
                            if !chunk.is_empty() {
                                if out.len().saturating_add(chunk.len()) > MAX_HLS_SEGMENT_BYTES {
                                    bail!(
                                        "Phân đoạn HLS vượt quá giới hạn bộ nhớ an toàn ({} MiB)",
                                        MAX_HLS_SEGMENT_BYTES / (1024 * 1024)
                                    );
                                }
                                if let Some(counter) = live_rx_bytes {
                                    counter.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                                }
                                out.extend_from_slice(&chunk);
                            }
                        }
                        Err(e) => {
                            last_err = Some(anyhow!(e));
                            stream_ok = false;
                            break;
                        }
                    }
                }
                if stream_ok {
                    return Ok(out);
                }
            }
            Ok((resp, _)) => {
                let st = resp.status();
                if matches!(
                    st,
                    reqwest::StatusCode::TOO_MANY_REQUESTS | reqwest::StatusCode::SERVICE_UNAVAILABLE
                ) {
                    if let Some(rl) = rate_limit_hits {
                        rl.fetch_add(1, Ordering::Relaxed);
                    }
                }
                last_err = Some(anyhow!("HTTP {} while fetching {}", st, url));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow!("Failed to fetch segment {url}")))
}

struct ActiveWorkerGuard(Arc<AtomicUsize>);
impl ActiveWorkerGuard {
    fn enter(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(counter))
    }
}
impl Drop for ActiveWorkerGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn resolve_subtitle_content(
    client: &reqwest::Client,
    sub: &MediaSubtitleTrackOption,
    origin_url: &str,
    cookies: Option<&str>,
    referer: Option<&str>,
    user_agent: &str,
) -> Result<String> {
    if let Some(pair) = sub.url.strip_prefix(SYNTHETIC_BILINGUAL_PREFIX) {
        let (vi_url, zh_url) = pair
            .split_once('|')
            .ok_or_else(|| anyhow!("Invalid synthetic bilingual subtitle descriptor"))?;
        let (vi_bytes, zh_bytes) = tokio::try_join!(
            fetch_bytes_with_retry(client, vi_url, origin_url, cookies, referer, user_agent, None),
            fetch_bytes_with_retry(client, zh_url, origin_url, cookies, referer, user_agent, None)
        )?;
        let vi_txt = String::from_utf8_lossy(&vi_bytes);
        let zh_txt = String::from_utf8_lossy(&zh_bytes);
        return Ok(merge_bilingual_srt(&vi_txt, &zh_txt));
    }

    let raw =
        fetch_bytes_with_retry(client, &sub.url, origin_url, cookies, referer, user_agent, None)
            .await?;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

pub fn temp_hls_work_dir(save_dir: &Path, task_id: &str) -> PathBuf {
    let safe_id: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(36)
        .collect();
    save_dir.join(format!(".min_hls_{safe_id}"))
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_native_hls_job(
    task_id: String,
    mut snapshot: DownloadTaskSnapshot,
    spec: NativeHlsJobSpec,
    cookies: Option<String>,
    ffmpeg_path: Option<String>,
    concurrency: usize,
    manager: Arc<DownloadManager>,
    mut cancel_rx: watch::Receiver<CancelReason>,
) -> Result<DownloadTaskSnapshot> {
    let settings = manager.get_settings();
    let client = build_media_http_client_from_settings(&settings)?;
    let ua = spec
        .user_agent
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(crate::engine::probe::DEFAULT_USER_AGENT);
    let referer = spec.referer.as_deref().or(Some(&spec.page_or_master_url));
    let cookies_ref = cookies.as_deref();
    let save_dir_path = PathBuf::from(&snapshot.save_dir);
    tokio::fs::create_dir_all(&save_dir_path).await?;

    // =========================================================================
    // MODE 1: Standalone Subtitle-Only Export (.SRT / .VTT)
    // =========================================================================
    if spec.standalone_mode == "subtitle_only" {
        if spec.subtitle_tracks.is_empty() {
            bail!("Không có phụ đề nào được chọn để tải xuống.");
        }
        let multi = spec.subtitle_tracks.len() > 1;
        let stem = snapshot
            .file_name
            .rsplit_once('.')
            .map(|(s, _)| s.to_string())
            .unwrap_or_else(|| sanitize_filename(&spec.title));

        let mut total_written = 0u64;
        let mut first_saved_name = None;

        for sub in &spec.subtitle_tracks {
            let reason = *cancel_rx.borrow();
            if reason != CancelReason::None {
                if reason == CancelReason::Pause {
                    snapshot.status = TaskStatus::Paused;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    let _ = manager.update_external_task(snapshot.clone(), true);
                }
                return Ok(snapshot);
            }
            let content = resolve_subtitle_content(
                &client,
                sub,
                &spec.page_or_master_url,
                cookies_ref,
                referer,
                ua,
            )
            .await?;
            let ext = if sub.format.is_empty() { "srt" } else { &sub.format };
            let candidate_name = if multi {
                let lang_tag = sub
                    .language
                    .as_deref()
                    .unwrap_or(&sub.id)
                    .replace(['/', '\\', ' '], "_");
                sanitize_filename(&format!("{stem}.{lang_tag}.{ext}"))
            } else {
                sanitize_filename(&format!("{stem}.{ext}"))
            };
            let unique_name = resolve_unique_filename(&save_dir_path, &candidate_name, false);
            let out_path = save_dir_path.join(&unique_name);
            tokio::fs::write(&out_path, content.as_bytes()).await?;
            total_written += content.len() as u64;
            if first_saved_name.is_none() {
                first_saved_name = Some(unique_name);
            }
        }

        if let Some(fname) = first_saved_name {
            snapshot.file_name = fname;
        }
        snapshot.downloaded_bytes = total_written;
        snapshot.total_bytes = Some(total_written);
        snapshot.speed_bps = 0;
        snapshot.eta_seconds = Some(0);
        snapshot.active_connections = 0;
        snapshot.status = TaskStatus::Completed;
        snapshot.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
        let _ = manager.update_external_task(snapshot.clone(), true);
        let st_done = manager.get_settings();
        if st_done.notifications_enabled {
            crate::win_native::show_windows_toast(
                "Min Downloader — Tải phụ đề hoàn tất",
                &snapshot.file_name,
            );
        }
        if st_done.completion_sound_enabled {
            crate::win_native::play_completion_sound();
        }
        return Ok(snapshot);
    }

    // Ensure FFmpeg is available for HLS stream remuxing
    let ffmpeg_exe = ffmpeg_path.ok_or_else(|| {
        anyhow!("Cần cài đặt FFmpeg để ghép luồng HLS / Thuyết minh / Phụ đề thành tệp hoàn chỉnh.")
    })?;

    let work_dir = temp_hls_work_dir(&save_dir_path, &task_id);
    tokio::fs::create_dir_all(&work_dir).await?;

    // =========================================================================
    // Resolve all HLS stream playlists (Video + Selected Voiceover Audio Tracks)
    // =========================================================================
    struct StreamPlan {
        prefix: String,
        playlist: MediaPlaylistSegments,
        assembled_path: PathBuf,
    }

    let mut plans: Vec<StreamPlan> = Vec::new();
    let is_audio_only = spec.standalone_mode == "audio_only";

    if !is_audio_only {
        let vid_url = spec
            .video_stream_url
            .as_deref()
            .ok_or_else(|| anyhow!("Thiếu URL luồng hình ảnh HLS."))?;
        let vid_base = Url::parse(vid_url)?;
        let vid_m3u8_bytes = fetch_bytes_with_retry(
            &client,
            vid_url,
            &spec.page_or_master_url,
            cookies_ref,
            referer,
            ua,
            None,
        )
        .await?;
        let vid_m3u8_txt = String::from_utf8_lossy(&vid_m3u8_bytes);
        let playlist = parse_media_playlist_segments(&vid_m3u8_txt, &vid_base)?;
        plans.push(StreamPlan {
            prefix: "v0".to_string(),
            playlist,
            assembled_path: work_dir.join("assembled_video.ts"),
        });
    }

    for (idx, aud) in spec.audio_tracks.iter().enumerate() {
        let aud_base = Url::parse(&aud.stream_url)?;
        let aud_bytes = fetch_bytes_with_retry(
            &client,
            &aud.stream_url,
            &spec.page_or_master_url,
            cookies_ref,
            referer,
            ua,
            None,
        )
        .await?;
        let aud_txt = String::from_utf8_lossy(&aud_bytes);
        let playlist = parse_media_playlist_segments(&aud_txt, &aud_base)?;
        plans.push(StreamPlan {
            prefix: format!("a{idx}"),
            playlist,
            assembled_path: work_dir.join(format!("assembled_audio_{idx}.ts")),
        });
    }

    if plans.is_empty() {
        bail!("Không có luồng Video hoặc Thuyết minh nào để tải xuống.");
    }

    // Pre-fetch AES-128 decryption keys (fixes C-06); reject unsupported DRM schemes cleanly
    let mut aes_key_cache: std::collections::HashMap<String, [u8; 16]> = std::collections::HashMap::new();
    for plan in &plans {
        for entry in &plan.playlist.entries {
            if let Some(ref k) = entry.key {
                if k.method != "AES-128" {
                    bail!(
                        "Luồng HLS được bảo vệ DRM ({}) chưa hỗ trợ giải mã trực tiếp.",
                        k.method
                    );
                }
                if !aes_key_cache.contains_key(&k.uri) {
                    let key_bytes = fetch_bytes_with_retry(
                        &client,
                        &k.uri,
                        &spec.page_or_master_url,
                        cookies_ref,
                        referer,
                        ua,
                        None,
                    )
                    .await
                    .with_context(|| format!("Không thể tải khóa giải mã AES-128 từ {}", k.uri))?;
                    if key_bytes.len() != 16 {
                        bail!(
                            "Khóa AES-128 không hợp lệ ({} bytes, cần đúng 16 bytes).",
                            key_bytes.len()
                        );
                    }
                    let mut arr = [0u8; 16];
                    arr.copy_from_slice(&key_bytes);
                    aes_key_cache.insert(k.uri.clone(), arr);
                }
            }
        }
    }

    // Build flat segment queue across all active streams (preserving cached segments on Resume!)
    #[derive(Clone)]
    struct SegmentJob {
        url: String,
        seg_file: PathBuf,
        byte_range: Option<(u64, u64)>,
        aes_key_iv: Option<([u8; 16], [u8; 16])>,
    }

    let mut pending_jobs: Vec<SegmentJob> = Vec::new();
    let mut total_segment_count: usize = 0;
    let mut completed_segments_initial: usize = 0;
    let mut initial_cached_bytes: u64 = 0;

    for plan in &plans {
        total_segment_count += plan.playlist.entries.len();
        for (s_idx, entry) in plan.playlist.entries.iter().enumerate() {
            let seg_file = work_dir.join(format!("{}_{:06}.seg", plan.prefix, s_idx));
            if let Ok(meta) = std::fs::metadata(&seg_file) {
                if meta.len() > 0 {
                    completed_segments_initial += 1;
                    initial_cached_bytes += meta.len();
                    continue;
                }
            }
            let aes_key_iv = entry.key.as_ref().and_then(|k| {
                let key = *aes_key_cache.get(&k.uri)?;
                let iv = k.iv.unwrap_or_else(|| {
                    let mut seq_iv = [0u8; 16];
                    seq_iv[8..16].copy_from_slice(&entry.sequence.to_be_bytes());
                    seq_iv
                });
                Some((key, iv))
            });
            pending_jobs.push(SegmentJob {
                url: entry.url.clone(),
                seg_file,
                byte_range: entry.byte_range,
                aes_key_iv,
            });
        }
    }

    let worker_count = concurrency.clamp(1, 32).min(pending_jobs.len().max(1));
    snapshot.max_connections = worker_count as u16;
    snapshot.active_connections = worker_count as u16;
    // HLS downloads sequential stream chunks rather than byte-range slices; keep segments empty so UI
    // renders a clean unified stream progress bar instead of fake 16 sequential Range blocks.
    snapshot.segments.clear();
    let _ = manager.update_external_task(snapshot.clone(), false);
    manager.append_task_log(
        &task_id,
        0,
        "info",
        format!(
            "Bắt đầu tải {} phân đoạn HLS ({} phân đoạn đã có trong bộ nhớ đệm, {} luồng song song)",
            total_segment_count, completed_segments_initial, worker_count
        ),
    );

    // CRITICAL FIX (C-08): Wire hierarchical Global + Queue + Per-Task SpeedLimiter into Native HLS workers!
    let global_limiter = manager.global_limiter();
    let queue_limiter = snapshot
        .queue_id
        .as_deref()
        .map(|qid| manager.queue_limiter(qid));
    let task_limiter = manager
        .task_limiter(&task_id)
        .unwrap_or_else(|| Arc::new(SpeedLimiter::new(snapshot.speed_limit_bps)));

    // Concurrent segment downloader with live streaming byte counter, AES-128 decryption,
    // PNG-header stripping, rate limiting & adaptive concurrency downshift on 429/503.
    let completed_segs = Arc::new(AtomicUsize::new(completed_segments_initial));
    let downloaded_bytes_atomic = Arc::new(AtomicU64::new(initial_cached_bytes));
    let live_rx_bytes = Arc::new(AtomicU64::new(0));
    let in_flight_workers = Arc::new(AtomicUsize::new(0));
    let rate_limit_hits = Arc::new(AtomicUsize::new(0));
    let concurrency_sem = Arc::new(tokio::sync::Semaphore::new(worker_count));
    let mut downshifted_single_stream = false;

    let origin_owned = spec.page_or_master_url.clone();
    let referer_owned = referer.map(String::from);
    let cookies_owned = cookies.clone();
    let ua_owned = ua.to_string();

    let mut stream = futures_util::stream::iter(pending_jobs.into_iter().map(|job| {
        let client_c = client.clone();
        let origin_c = origin_owned.clone();
        let ref_c = referer_owned.clone();
        let cook_c = cookies_owned.clone();
        let ua_c = ua_owned.clone();
        let comp_c = Arc::clone(&completed_segs);
        let dl_c = Arc::clone(&downloaded_bytes_atomic);
        let rx_c = Arc::clone(&live_rx_bytes);
        let inflight_c = Arc::clone(&in_flight_workers);
        let rl_c = Arc::clone(&rate_limit_hits);
        let sem_c = Arc::clone(&concurrency_sem);
        let g_lim = Arc::clone(&global_limiter);
        let q_lim = queue_limiter.clone();
        let t_lim = Arc::clone(&task_limiter);

        async move {
            let _permit = sem_c
                .acquire_owned()
                .await
                .map_err(|_| anyhow!("HLS semaphore closed"))?;
            let _active_guard = ActiveWorkerGuard::enter(&inflight_c);

            let mut raw = fetch_bytes_with_retry_live(
                &client_c,
                &job.url,
                &origin_c,
                cook_c.as_deref(),
                ref_c.as_deref(),
                &ua_c,
                job.byte_range,
                Some(rx_c.as_ref()),
                Some(rl_c.as_ref()),
            )
            .await?;

            // Enforce hierarchical speed ceiling across Global + Queue + Per-Task limiters
            SpeedLimiter::acquire_hierarchical_all(&g_lim, q_lim.as_deref(), &t_lim, raw.len())
                .await;

            // Decrypt AES-128-CBC HLS segment if encrypted (fixes C-06)
            if let Some((key, iv)) = job.aes_key_iv {
                raw = decrypt_aes128_cbc_segment(&raw, &key, &iv)?;
            }

            // Strip disguised 95-byte PNG / JPEG / GIF wrapper in RAM before writing!
            let clean = strip_disguised_segment_header(&raw);
            let tmp_seg = job.seg_file.with_extension("part");
            tokio::fs::write(&tmp_seg, clean).await?;
            tokio::fs::rename(&tmp_seg, &job.seg_file).await?;

            let len = clean.len() as u64;
            comp_c.fetch_add(1, Ordering::Relaxed);
            dl_c.fetch_add(len, Ordering::Relaxed);
            Ok::<(), anyhow::Error>(())
        }
    }))
    .buffer_unordered(worker_count);

    let mut speed_meter = SlidingSpeedMeter::new(Duration::from_millis(1500), 0, Instant::now());
    let mut telemetry_tick = tokio::time::interval(Duration::from_millis(200));
    telemetry_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_persist = Instant::now();
    let mut smoothed_speed_bps: u64 = 0;

    loop {
        tokio::select! {
            biased;
            _ = cancel_rx.changed() => {
                let reason = *cancel_rx.borrow();
                if reason != CancelReason::None {
                    if reason == CancelReason::Pause {
                        snapshot.status = TaskStatus::Paused;
                        snapshot.speed_bps = 0;
                        snapshot.active_connections = 0;
                        let _ = manager.update_external_task(snapshot.clone(), true);
                    } else if reason == CancelReason::Delete {
                        let _ = tokio::fs::remove_dir_all(&work_dir).await;
                    }
                    return Ok(snapshot);
                }
            }
            _ = telemetry_tick.tick() => {
                // Auto-downshift to 1 connection if HLS server enforces 1-connection/IP via 429/503
                if !downshifted_single_stream && worker_count > 1 && rate_limit_hits.load(Ordering::Relaxed) >= 2 {
                    downshifted_single_stream = true;
                    let to_forget = worker_count.saturating_sub(1);
                    let sem_down = Arc::clone(&concurrency_sem);
                    tokio::spawn(async move {
                        for _ in 0..to_forget {
                            if let Ok(p) = Arc::clone(&sem_down).acquire_owned().await {
                                p.forget();
                            }
                        }
                    });
                    snapshot.max_connections = 1;
                    manager.append_task_log(
                        &task_id,
                        0,
                        "warn",
                        "Máy chủ HLS giới hạn số kết nối song song (429/503) — tự động hạ về chế độ 1 luồng ổn định.",
                    );
                }

                let now = Instant::now();
                let rx_now = live_rx_bytes.load(Ordering::Acquire);
                smoothed_speed_bps = speed_meter.record_and_compute(now, rx_now);

                let done = completed_segs.load(Ordering::Relaxed);
                let committed_dl = downloaded_bytes_atomic.load(Ordering::Relaxed);
                let live_dl = committed_dl.max(initial_cached_bytes.saturating_add(rx_now));
                let est_total = if done > 0 {
                    let avg_seg = (committed_dl as f64) / (done as f64);
                    Some((avg_seg * total_segment_count as f64).max(live_dl as f64) as u64)
                } else {
                    None
                };

                let live_conns = (in_flight_workers.load(Ordering::Acquire) as u16)
                    .clamp(1, snapshot.max_connections.max(1));

                snapshot.downloaded_bytes = live_dl;
                snapshot.total_bytes = est_total;
                snapshot.speed_bps = smoothed_speed_bps;
                snapshot.active_connections = live_conns;
                snapshot.eta_seconds = match (est_total, smoothed_speed_bps) {
                    (Some(tot), spd) if spd > 0 && tot > live_dl => Some((tot - live_dl) / spd),
                    _ => None,
                };
                snapshot.segments.clear();

                let persist = last_persist.elapsed() >= Duration::from_millis(1200);
                if persist {
                    last_persist = Instant::now();
                }
                let _ = manager.update_external_task(snapshot.clone(), persist);
            }
            next_item = stream.next() => {
                match next_item {
                    Some(Ok(())) => {
                        let done = completed_segs.load(Ordering::Relaxed);
                        let committed_dl = downloaded_bytes_atomic.load(Ordering::Relaxed);
                        let rx_now = live_rx_bytes.load(Ordering::Acquire);
                        let live_dl = committed_dl.max(initial_cached_bytes.saturating_add(rx_now));
                        let est_total = if done > 0 {
                            let avg_seg = (committed_dl as f64) / (done as f64);
                            Some((avg_seg * total_segment_count as f64).max(live_dl as f64) as u64)
                        } else {
                            None
                        };
                        snapshot.downloaded_bytes = live_dl;
                        snapshot.total_bytes = est_total;
                        snapshot.speed_bps = smoothed_speed_bps;
                        snapshot.active_connections = (in_flight_workers.load(Ordering::Acquire) as u16)
                            .clamp(1, snapshot.max_connections.max(1));
                        snapshot.eta_seconds = match (est_total, smoothed_speed_bps) {
                            (Some(tot), spd) if spd > 0 && tot > live_dl => Some((tot - live_dl) / spd),
                            _ => None,
                        };
                        snapshot.segments.clear();

                        let persist = last_persist.elapsed() >= Duration::from_millis(1200);
                        if persist {
                            last_persist = Instant::now();
                        }
                        let _ = manager.update_external_task(snapshot.clone(), persist);
                    }
                    Some(Err(err)) => {
                        bail!("Lỗi khi tải phân đoạn HLS: {err:#}");
                    }
                    None => break,
                }
            }
        }
    }

    // =========================================================================
    // Assemble stripped segments & download selected .SRT subtitles + chapters
    // =========================================================================
    snapshot.status = TaskStatus::MergingMedia;
    snapshot.speed_bps = 0;
    snapshot.active_connections = 1;
    let _ = manager.update_external_task(snapshot.clone(), true);
    manager.append_task_log(
        &task_id,
        0,
        "info",
        "Đã tải xong toàn bộ phân đoạn HLS, đang chuẩn bị phụ đề & ghép luồng qua FFmpeg...",
    );

    for plan in &plans {
        if *cancel_rx.borrow() != CancelReason::None {
            let reason = *cancel_rx.borrow();
            if reason == CancelReason::Pause {
                snapshot.status = TaskStatus::Paused;
                snapshot.speed_bps = 0;
                snapshot.active_connections = 0;
                let _ = manager.update_external_task(snapshot.clone(), true);
            } else if reason == CancelReason::Delete {
                let _ = tokio::fs::remove_dir_all(&work_dir).await;
            }
            return Ok(snapshot);
        }
        let mut out_file = tokio::fs::File::create(&plan.assembled_path).await?;
        if let Some(ref init_u) = plan.playlist.init_map_url {
            let init_bytes = fetch_bytes_with_retry(
                &client,
                init_u,
                &spec.page_or_master_url,
                cookies_ref,
                referer,
                ua,
                None,
            )
            .await?;
            out_file
                .write_all(strip_disguised_segment_header(&init_bytes))
                .await?;
        }
        for s_idx in 0..plan.playlist.segment_urls.len() {
            let reason = *cancel_rx.borrow();
            if reason != CancelReason::None {
                drop(out_file);
                if reason == CancelReason::Pause {
                    snapshot.status = TaskStatus::Paused;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    let _ = manager.update_external_task(snapshot.clone(), true);
                } else if reason == CancelReason::Delete {
                    let _ = tokio::fs::remove_dir_all(&work_dir).await;
                }
                return Ok(snapshot);
            }
            let seg_file = work_dir.join(format!("{}_{:06}.seg", plan.prefix, s_idx));
            let bytes = tokio::fs::read(&seg_file).await?;
            out_file.write_all(&bytes).await?;
        }
        out_file.flush().await?;
    }

    // Download / synthesize selected subtitle tracks (only for muxed video mode)
    let mut local_sub_files: Vec<(PathBuf, MediaSubtitleTrackOption)> = Vec::new();
    if !is_audio_only {
        for (s_idx, sub) in spec.subtitle_tracks.iter().enumerate() {
            let content = tokio::select! {
                biased;
                _ = cancel_rx.changed() => {
                    let reason = *cancel_rx.borrow();
                    if reason == CancelReason::Pause {
                        snapshot.status = TaskStatus::Paused;
                        snapshot.speed_bps = 0;
                        snapshot.active_connections = 0;
                        let _ = manager.update_external_task(snapshot.clone(), true);
                    } else if reason == CancelReason::Delete {
                        let _ = tokio::fs::remove_dir_all(&work_dir).await;
                    }
                    return Ok(snapshot);
                }
                res = resolve_subtitle_content(
                    &client,
                    sub,
                    &spec.page_or_master_url,
                    cookies_ref,
                    referer,
                    ua,
                ) => res?,
            };
            let ext = if sub.format.is_empty() { "srt" } else { &sub.format };
            let sub_path = work_dir.join(format!("sub_{s_idx}.{ext}"));
            tokio::fs::write(&sub_path, content.as_bytes()).await?;
            local_sub_files.push((sub_path, sub.clone()));
        }
    }

    let chapters_meta_path = if !is_audio_only && spec.embed_chapters && !spec.chapters.is_empty() {
        let meta_txt = build_ffmpeg_chapters_metadata(&spec.title, &spec.chapters);
        let p = work_dir.join("chapters.ffmeta");
        tokio::fs::write(&p, meta_txt.as_bytes()).await?;
        Some(p)
    } else {
        None
    };

    // =========================================================================
    // Run FFmpeg Multi-Track Remuxing (-c:v copy -c:a copy)
    // =========================================================================
    let final_output_path = save_dir_path.join(&snapshot.file_name);
    let temp_mux_output = work_dir.join(format!("mux_out.{}", spec.output_container));

    let mut cmd = Command::new(&ffmpeg_exe);
    configure_hidden_cmd(&mut cmd);
    cmd.arg("-y").arg("-hide_banner").arg("-loglevel").arg("error");

    for plan in &plans {
        cmd.arg("-i").arg(&plan.assembled_path);
    }
    for (sub_path, _) in &local_sub_files {
        cmd.arg("-i").arg(sub_path);
    }
    let meta_input_idx = if let Some(ref cp) = chapters_meta_path {
        let idx = plans.len() + local_sub_files.len();
        cmd.arg("-i").arg(cp);
        Some(idx)
    } else {
        None
    };

    if is_audio_only {
        cmd.arg("-map").arg("0:a:0").arg("-vn");
        if spec.output_container == "mp3" {
            cmd.arg("-c:a").arg("libmp3lame").arg("-q:a").arg("2");
        } else {
            cmd.arg("-c:a").arg("copy");
        }
    } else {
        // Map video from input 0
        cmd.arg("-map").arg("0:v:0");

        if spec.audio_tracks.is_empty() {
            // Map embedded audio from input 0 if present (`0:a?`)
            cmd.arg("-map").arg("0:a?");
        } else {
            // Map each selected voiceover/audio stream (inputs 1..=N)
            for a_idx in 0..spec.audio_tracks.len() {
                cmd.arg("-map").arg(format!("{}:a:0", a_idx + 1));
            }
        }

        // Map each selected subtitle file
        let sub_base_input = plans.len();
        for s_idx in 0..local_sub_files.len() {
            cmd.arg("-map").arg(format!("{}:0", sub_base_input + s_idx));
        }

        if let Some(m_idx) = meta_input_idx {
            cmd.arg("-map_metadata").arg(m_idx.to_string());
            cmd.arg("-map_chapters").arg(m_idx.to_string());
        }

        cmd.arg("-c:v").arg("copy").arg("-c:a").arg("copy");
        if !local_sub_files.is_empty() {
            if spec.output_container == "mp4" {
                cmd.arg("-c:s").arg("mov_text");
            } else {
                cmd.arg("-c:s").arg("srt");
            }
        }

        // Attach human-readable track titles & ISO language codes for VLC / PotPlayer / MPC-HC
        for (a_idx, aud) in spec.audio_tracks.iter().enumerate() {
            cmd.arg(format!("-metadata:s:a:{a_idx}"))
                .arg(format!("title={}", aud.label));
            if let Some(ref lang) = aud.language {
                cmd.arg(format!("-metadata:s:a:{a_idx}"))
                    .arg(format!("language={}", map_iso639_2(lang)));
            }
            cmd.arg(format!("-disposition:a:{a_idx}"))
                .arg(if a_idx == 0 { "default" } else { "0" });
        }

        for (s_idx, (_, sub)) in local_sub_files.iter().enumerate() {
            cmd.arg(format!("-metadata:s:s:{s_idx}"))
                .arg(format!("title={}", sub.label));
            if let Some(ref lang) = sub.language {
                cmd.arg(format!("-metadata:s:s:{s_idx}"))
                    .arg(format!("language={}", map_iso639_2(lang)));
            }
            cmd.arg(format!("-disposition:s:{s_idx}"))
                .arg(if s_idx == 0 { "default" } else { "0" });
        }

        if spec.output_container == "mp4" {
            cmd.arg("-movflags").arg("+faststart");
        }
    }

    cmd.arg(&temp_mux_output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut ff_child = cmd.spawn().context("Không thể khởi chạy FFmpeg để ghép luồng")?;
    let job_guard = ProcessJobGuard::new_kill_on_close().ok();
    if let (Some(ref g), Some(pid)) = (&job_guard, ff_child.id()) {
        let _ = g.assign_pid(pid);
    }

    // Drain FFmpeg stderr concurrently so pipe buffer can never deadlock, AND select on cancel_rx (fixes C-07!)
    let stderr_handle = ff_child.stderr.take().map(|mut err_pipe| {
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = Vec::new();
            let _ = err_pipe.read_to_end(&mut buf).await;
            buf
        })
    });

    let ff_status = tokio::select! {
        biased;
        _ = cancel_rx.changed() => {
            let reason = *cancel_rx.borrow();
            if reason != CancelReason::None {
                if let Some(ref g) = job_guard {
                    g.terminate();
                }
                let _ = ff_child.kill().await;
                let _ = ff_child.wait().await;
                drop(job_guard);
                if reason == CancelReason::Pause {
                    snapshot.status = TaskStatus::Paused;
                    snapshot.speed_bps = 0;
                    snapshot.active_connections = 0;
                    let _ = manager.update_external_task(snapshot.clone(), true);
                } else if reason == CancelReason::Delete {
                    let _ = tokio::fs::remove_dir_all(&work_dir).await;
                }
                return Ok(snapshot);
            }
            ff_child.wait().await?
        }
        status = ff_child.wait() => status?,
    };

    drop(job_guard);
    let stderr_bytes = match stderr_handle {
        Some(h) => h.await.unwrap_or_default(),
        None => Vec::new(),
    };
    if !ff_status.success() {
        let err_msg = String::from_utf8_lossy(&stderr_bytes);
        bail!("FFmpeg ghép luồng thất bại: {}", err_msg.trim());
    }

    // Atomic non-overwriting rename so an existing file with the same name is NEVER clobbered!
    let mut moved_name = snapshot.file_name.clone();
    let mut final_dest = final_output_path.clone();
    let mut renamed_ok = false;
    for _ in 0..32 {
        match atomic_rename_no_overwrite(&temp_mux_output, &final_dest) {
            Ok(()) => {
                renamed_ok = true;
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                moved_name = resolve_unique_filename(&save_dir_path, &snapshot.file_name, false);
                final_dest = save_dir_path.join(&moved_name);
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!(
                        "Không thể di chuyển tệp video hoàn tất tới {}",
                        final_dest.display()
                    )
                });
            }
        }
    }
    if !renamed_ok {
        bail!(
            "Không thể chọn tên tệp đầu ra không trùng sau 32 lần thử tại {}",
            save_dir_path.display()
        );
    }
    snapshot.file_name = moved_name;
    let _ = tokio::fs::remove_dir_all(&work_dir).await;

    if let Ok(meta) = tokio::fs::metadata(&final_dest).await {
        snapshot.total_bytes = Some(meta.len());
        snapshot.downloaded_bytes = meta.len();
    }
    // Clear 16 visual segments so ManagedTask::snapshot() reports exact 100% file size (fixes H-09!)
    snapshot.segments.clear();
    snapshot.status = TaskStatus::Completed;
    snapshot.speed_bps = 0;
    snapshot.eta_seconds = Some(0);
    snapshot.active_connections = 0;
    snapshot.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
    let _ = manager.update_external_task(snapshot.clone(), true);
    manager.append_task_log(
        &task_id,
        0,
        "info",
        format!("Hoàn tất ghép đa luồng: {}", snapshot.file_name),
    );

    let settings = manager.get_settings();
    let should_scan = settings.antivirus_scan_enabled
        || matches!(
            snapshot.post_action,
            Some(crate::models::TaskPostAction::DefenderScan)
                | Some(crate::models::TaskPostAction::AutoExtractAndScan)
        );
    if should_scan && final_dest.is_file() {
        let scan_p = final_dest.clone();
        if let Ok(Ok((_, detail))) =
            tokio::task::spawn_blocking(move || crate::win_native::scan_file_with_defender(&scan_p))
                .await
        {
            snapshot.av_scan_status = Some(detail);
            let _ = manager.update_external_task(snapshot.clone(), true);
        }
    }
    if settings.notifications_enabled {
        crate::win_native::show_windows_toast("Min Downloader — Tải hoàn tất", &snapshot.file_name);
    }
    if settings.completion_sound_enabled {
        crate::win_native::play_completion_sound();
    }

    Ok(snapshot)
}

fn map_iso639_2(code: &str) -> &'static str {
    let lower = code.to_ascii_lowercase();
    if lower.starts_with("vi") {
        "vie"
    } else if lower.starts_with("zh") || lower.starts_with("cn") {
        "zho"
    } else if lower.starts_with("en") {
        "eng"
    } else if lower.starts_with("ja") {
        "jpn"
    } else if lower.starts_with("ko") {
        "kor"
    } else {
        "und"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_disguised_95_byte_png_header_from_mpegts_segment() {
        // Exact 95-byte 1x1 PNG header observed on tutienhoi.com / susercontent.com CDN
        let png_95: [u8; 95] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x03, 0x00, 0x00,
            0x00, 0x25, 0xdb, 0x56, 0xca, 0x00, 0x00, 0x00, 0x03, 0x50, 0x4c, 0x54, 0x45, 0x00,
            0x00, 0x00, 0xa7, 0x7a, 0x3d, 0xda, 0x00, 0x00, 0x00, 0x01, 0x74, 0x52, 0x4e, 0x53,
            0x00, 0x40, 0xe6, 0xd8, 0x66, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xd7, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xe2, 0x21, 0xbc, 0x33, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];

        let mut disguised = Vec::from(png_95);
        for pkt in 0..3 {
            let mut ts_pkt = [0xAAu8; 188];
            ts_pkt[0] = 0x47;
            ts_pkt[1] = pkt;
            disguised.extend_from_slice(&ts_pkt);
        }

        let stripped = strip_disguised_segment_header(&disguised);
        assert_eq!(stripped.len(), 3 * 188);
        assert_eq!(stripped[0], 0x47);
        assert_eq!(stripped[188], 0x47);
        assert_eq!(stripped[376], 0x47);
    }

    #[tokio::test]
    async fn test_end_to_end_png_wrapped_multitrack_hls_and_bilingual_srt_muxing() {
        use crate::media::{discover_ffmpeg_path, MediaEngine};
        use crate::models::AddDownloadRequest;
        use crate::storage::Database;
        use axum::http::{header, StatusCode};
        use axum::routing::get;
        use axum::Router;
        use tempfile::tempdir;
        use tokio::net::TcpListener;

        let Some(ffmpeg_bin) = discover_ffmpeg_path(None) else {
            return;
        };

        let tmp = tempdir().unwrap();

        // Generate real 1-second MPEG-TS video + 2 MPEG-TS audio fixtures via FFmpeg
        let raw_vid_ts = tmp.path().join("raw_vid.ts");
        let raw_aud1_ts = tmp.path().join("raw_aud1.ts");
        let raw_aud2_ts = tmp.path().join("raw_aud2.ts");

        let st_v = Command::new(&ffmpeg_bin)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1:size=320x180:rate=15",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mpegts",
            ])
            .arg(&raw_vid_ts)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap();
        assert!(st_v.success());

        for (freq, dest) in [("440", &raw_aud1_ts), ("660", &raw_aud2_ts)] {
            let st_a = Command::new(&ffmpeg_bin)
                .args([
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={freq}:duration=1"),
                    "-c:a",
                    "aac",
                    "-b:a",
                    "96k",
                    "-f",
                    "mpegts",
                ])
                .arg(dest)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await
                .unwrap();
            assert!(st_a.success());
        }

        // Prepend exact 95-byte 1x1 PNG header onto every segment!
        let png_95: [u8; 95] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x03, 0x00, 0x00,
            0x00, 0x25, 0xdb, 0x56, 0xca, 0x00, 0x00, 0x00, 0x03, 0x50, 0x4c, 0x54, 0x45, 0x00,
            0x00, 0x00, 0xa7, 0x7a, 0x3d, 0xda, 0x00, 0x00, 0x00, 0x01, 0x74, 0x52, 0x4e, 0x53,
            0x00, 0x40, 0xe6, 0xd8, 0x66, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xd7, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xe2, 0x21, 0xbc, 0x33, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];

        let wrap_png = |ts_bytes: Vec<u8>| -> Arc<Vec<u8>> {
            let mut v = Vec::from(png_95);
            v.extend_from_slice(&ts_bytes);
            Arc::new(v)
        };

        let png_vid = wrap_png(std::fs::read(&raw_vid_ts).unwrap());
        let png_aud1 = wrap_png(std::fs::read(&raw_aud1_ts).unwrap());
        let png_aud2 = wrap_png(std::fs::read(&raw_aud2_ts).unwrap());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let base_c = base.clone();
        let pv = Arc::clone(&png_vid);
        let pa1 = Arc::clone(&png_aud1);
        let pa2 = Arc::clone(&png_aud2);

        let app = Router::new()
            .route(
                "/xem-phim/tu-tien-test/",
                get(move || {
                    let html = r#"<html><head><title>Tu Tiên Test Phần 4</title></head><body><script>self.__next_f.push([1,"x:{\"playback\":{\"direct_hls_url\":\"/hls/master/i.m3u8\",\"audio_tracks\":[{\"id\":\"14386\",\"label\":\"Nam - Huyền Kiếm\",\"lang\":\"vi\",\"is_default\":true},{\"id\":\"14177\",\"label\":\"Nữ - Vân Mộng\",\"lang\":\"vi\",\"is_default\":false}],\"subtitles\":[{\"id\":\"12244\",\"label\":\"Việt Nam\",\"lang\":\"vi\",\"url\":\"/subs/vi.srt\",\"format\":\"srt\"},{\"id\":\"12225\",\"label\":\"Trung Quốc\",\"lang\":\"zh-Hans\",\"url\":\"/subs/zh.srt\",\"format\":\"srt\"}],\"episodes\":[{\"no\":1,\"start\":0,\"duration\":0.5},{\"no\":2,\"start\":0.5,\"duration\":0.5}]}}"])</script></body></html>"#.to_string();
                    async move { ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html) }
                }),
            )
            .route(
                "/hls/master/i.m3u8",
                get(|| async {
                    let m = "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"Huyền Kiếm\",LANGUAGE=\"vi\",DEFAULT=YES,STABLE-RENDITION-ID=\"14386\",URI=\"/hls/a1/i.m3u8\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"Vân Mộng\",LANGUAGE=\"vi\",DEFAULT=NO,STABLE-RENDITION-ID=\"14177\",URI=\"/hls/a2/i.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO=\"audio\"\n/hls/v1080/i.m3u8\n";
                    ([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")], m)
                }),
            )
            .route(
                "/hls/v1080/i.m3u8",
                get({
                    let b = base_c.clone();
                    move || {
                        let body = format!("#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.0,\n{b}/cdn/vseg0\n#EXT-X-ENDLIST\n");
                        async move { ([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")], body) }
                    }
                }),
            )
            .route(
                "/hls/a1/i.m3u8",
                get({
                    let b = base_c.clone();
                    move || {
                        let body = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.0,\n{b}/cdn/aseg1\n#EXT-X-ENDLIST\n");
                        async move { ([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")], body) }
                    }
                }),
            )
            .route(
                "/hls/a2/i.m3u8",
                get({
                    let b = base_c.clone();
                    move || {
                        let body = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.0,\n{b}/cdn/aseg2\n#EXT-X-ENDLIST\n");
                        async move { ([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")], body) }
                    }
                }),
            )
            .route(
                "/cdn/vseg0",
                get(move || {
                    let data = (*pv).clone();
                    async move { (StatusCode::OK, [(header::CONTENT_TYPE, "image/png")], data) }
                }),
            )
            .route(
                "/cdn/aseg1",
                get(move || {
                    let data = (*pa1).clone();
                    async move { (StatusCode::OK, [(header::CONTENT_TYPE, "image/png")], data) }
                }),
            )
            .route(
                "/cdn/aseg2",
                get(move || {
                    let data = (*pa2).clone();
                    async move { (StatusCode::OK, [(header::CONTENT_TYPE, "image/png")], data) }
                }),
            )
            .route(
                "/subs/vi.srt",
                get(|| async {
                    "1\n00:00:00,100 --> 00:00:00,900\nTa muốn tu tiên!\n"
                }),
            )
            .route(
                "/subs/zh.srt",
                get(|| async {
                    "1\n00:00:00,120 --> 00:00:00,880\n我要修仙！\n"
                }),
            );

        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let db = Database::open(&tmp.path().join("test.db")).unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let settings = manager.get_settings();

        let watch_url = format!("{base}/xem-phim/tu-tien-test/");
        let probe = media
            .probe_media_url(&watch_url, None, None, None, &settings)
            .await
            .unwrap();

        assert_eq!(probe.engine_type.as_deref(), Some("native_hls"));
        assert_eq!(probe.audio_tracks.len(), 2);
        assert_eq!(probe.subtitle_tracks.len(), 3); // vi + zh + synthesized bilingual!
        assert_eq!(probe.chapters.len(), 2);

        let out_dir = tmp.path().join("out");
        let task = media
            .start_media_download(
                Arc::clone(&manager),
                AddDownloadRequest {
                    url: watch_url,
                    file_name: Some("tu_tien_multitrack.mkv".to_string()),
                    save_dir: Some(out_dir.to_string_lossy().to_string()),
                    is_media_stream: Some(true),
                    media_format_id: Some("hls_v_0".to_string()),
                    selected_audio_track_ids: Some(vec![
                        "14386".to_string(),
                        "14177".to_string(),
                    ]),
                    selected_subtitle_ids: Some(vec![
                        "12244".to_string(),
                        "12225".to_string(),
                        "12244+12225".to_string(),
                    ]),
                    standalone_track_mode: Some("muxed".to_string()),
                    output_container: Some("mkv".to_string()),
                    embed_chapters: Some(true),
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        let finished = tokio::time::timeout(
            Duration::from_secs(20),
            manager.wait_for_completion(&task.id),
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(finished.status, TaskStatus::Completed, "err={:?}", finished.error_message);
        let mkv_path = out_dir.join(&finished.file_name);
        assert!(mkv_path.is_file());

        // Inspect muxed MKV streams via `ffmpeg -i`
        let inspect = Command::new(&ffmpeg_bin)
            .arg("-i")
            .arg(&mkv_path)
            .output()
            .await
            .unwrap();
        let info = String::from_utf8_lossy(&inspect.stderr);
        assert!(info.contains("Video: h264"), "info={info}");
        assert_eq!(info.matches("Audio: aac").count(), 2, "info={info}");
        assert_eq!(info.matches("Subtitle: subrip").count(), 3, "info={info}");
        assert!(info.contains("Chapter #0:0"), "info={info}");

        srv.abort();
    }
}
