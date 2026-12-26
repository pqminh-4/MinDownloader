use crate::engine::DownloadManager;
use crate::models::ExtensionInterceptPayload;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardUrlMatch {
    pub url: String,
    pub is_media_stream: bool,
}

/// Checks if a parsed HTTP(S) URL points to a well-known streaming video watch page.
pub fn is_streaming_video_page_url(parsed: &Url) -> bool {
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    let path = parsed.path().trim_end_matches('/').to_ascii_lowercase();
    let query = parsed.query().unwrap_or("").to_ascii_lowercase();

    if host == "youtube.com" || host.ends_with(".youtube.com") {
        return (path == "/watch" && query.contains("v="))
            || path.starts_with("/shorts/")
            || path.starts_with("/live/")
            || (path == "/playlist" && query.contains("list="));
    }
    if host == "youtu.be" {
        return path.len() > 1;
    }
    if host == "vimeo.com" || host.ends_with(".vimeo.com") {
        let seg = path.trim_start_matches('/');
        return !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit());
    }
    if host == "tiktok.com" || host.ends_with(".tiktok.com") {
        return path.contains("/video/") || path.starts_with("/t/");
    }
    if host == "bilibili.com" || host.ends_with(".bilibili.com") {
        return path.starts_with("/video/");
    }
    if host == "twitch.tv" || host.ends_with(".twitch.tv") {
        return path.starts_with("/videos/") || host.starts_with("clips.");
    }
    if host == "fb.watch" {
        return path.len() > 1;
    }
    if host == "facebook.com" || host.ends_with(".facebook.com") {
        return path.starts_with("/watch")
            || path.starts_with("/reel/")
            || path.contains("/videos/");
    }
    if host == "dailymotion.com" || host.ends_with(".dailymotion.com") {
        return path.starts_with("/video/");
    }
    false
}

/// Classifies clipboard text as either a downloadable direct file URL or a streaming media URL.
pub fn classify_clipboard_url(raw: &str, allowed_exts: &[String]) -> Option<ClipboardUrlMatch> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.contains(char::is_whitespace) {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }

    if is_streaming_video_page_url(&parsed) {
        return Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: true,
        });
    }

    let path_lower = parsed.path().trim_end_matches('/').to_ascii_lowercase();
    let ext = path_lower.rsplit_once('.').map(|(_, e)| e)?;

    if matches!(ext, "m3u8" | "mpd") {
        return Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: true,
        });
    }

    let builtin = [
        "zip", "rar", "7z", "tar", "gz", "xz", "zst", "iso", "exe", "msi", "dmg", "apk", "mp4",
        "mkv", "webm", "mov", "avi", "mp3", "flac", "wav", "m4a", "pdf", "epub",
    ];

    let matches_ext = builtin.contains(&ext)
        || allowed_exts
            .iter()
            .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(ext));

    if matches_ext {
        Some(ClipboardUrlMatch {
            url: trimmed.to_string(),
            is_media_stream: false,
        })
    } else {
        None
    }
}

pub fn extract_downloadable_clipboard_url(raw: &str, allowed_exts: &[String]) -> Option<String> {
    classify_clipboard_url(raw, allowed_exts).map(|m| m.url)
}

fn wait_interruptible(
    shutdown: &AtomicBool,
    wake: &(Mutex<bool>, Condvar),
    dur: Duration,
) -> bool {
    if shutdown.load(Ordering::Acquire) {
        return true;
    }
    let (lock, cvar) = wake;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if *guard || shutdown.load(Ordering::Acquire) {
        return true;
    }
    let (guard, _) = cvar
        .wait_timeout(guard, dur)
        .unwrap_or_else(|e| e.into_inner());
    *guard || shutdown.load(Ordering::Acquire)
}

/// Pure-Rust OS clipboard watcher that invokes `on_detected` whenever a new downloadable or media URL is copied.
/// Retries `arboard::Clipboard::new()` with backoff on transient OS/RDP errors and exits immediately on shutdown signal.
pub fn spawn_clipboard_watcher(
    manager: Arc<DownloadManager>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<(Mutex<bool>, Condvar)>,
    on_detected: Arc<dyn Fn(ExtensionInterceptPayload) + Send + Sync + 'static>,
) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("min-clipboard-watcher".to_string())
        .spawn(move || {
            let mut backoff_ms = 1000u64;
            let mut clipboard = loop {
                if shutdown.load(Ordering::Acquire) {
                    return;
                }
                match arboard::Clipboard::new() {
                    Ok(cb) => break cb,
                    Err(err) => {
                        tracing::debug!(
                            "Clipboard init failed ({err}), retrying in {backoff_ms}ms"
                        );
                        if wait_interruptible(&shutdown, &wake, Duration::from_millis(backoff_ms)) {
                            return;
                        }
                        backoff_ms = (backoff_ms * 2).min(10_000);
                    }
                }
            };

            let mut last_seq = crate::win_native::clipboard_sequence_number();
            let mut last_hash: Option<[u8; 32]> = clipboard
                .get_text()
                .ok()
                .map(|t| *blake3::hash(t.trim().as_bytes()).as_bytes());

            while !shutdown.load(Ordering::Acquire) {
                if wait_interruptible(&shutdown, &wake, Duration::from_millis(800)) {
                    break;
                }

                #[cfg(windows)]
                {
                    let cur_seq = crate::win_native::clipboard_sequence_number();
                    if cur_seq == last_seq {
                        continue;
                    }
                    last_seq = cur_seq;
                }

                let settings = manager.get_settings();
                if !settings.clipboard_monitor_enabled {
                    #[cfg(not(windows))]
                    if let Ok(text) = clipboard.get_text() {
                        last_hash = Some(*blake3::hash(text.trim().as_bytes()).as_bytes());
                    }
                    continue;
                }

                match clipboard.get_text() {
                    Ok(text) => {
                        let trimmed = text.trim();
                        let cur_hash = *blake3::hash(trimmed.as_bytes()).as_bytes();
                        if last_hash == Some(cur_hash) {
                            continue;
                        }
                        last_hash = Some(cur_hash);

                        if trimmed.is_empty() || trimmed.len() > 2048 {
                            continue;
                        }

                        let custom_exts: Vec<String> = settings
                            .category_rules
                            .iter()
                            .flat_map(|r| r.extensions.iter().cloned())
                            .collect();

                        if let Some(matched) = classify_clipboard_url(trimmed, &custom_exts) {
                            let payload = ExtensionInterceptPayload {
                                url: matched.url.clone(),
                                page_url: if matched.is_media_stream {
                                    Some(matched.url)
                                } else {
                                    None
                                },
                                file_name: None,
                                file_size: None,
                                mime_type: None,
                                referer: None,
                                user_agent: None,
                                cookies: None,
                                tab_title: None,
                                is_media_stream: Some(matched.is_media_stream),
                                sniffed_subtitles: None,
                            };
                            (on_detected)(payload);
                        }
                    }
                    Err(_) => {
                        // Re-acquire clipboard handle on transient lock/RDP session switch
                        if let Ok(fresh) = arboard::Clipboard::new() {
                            clipboard = fresh;
                        }
                    }
                }
            }
        })
        .ok()
}
