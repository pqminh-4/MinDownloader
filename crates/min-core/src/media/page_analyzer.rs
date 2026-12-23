use crate::engine::probe::{
    build_http_client_from_settings, is_auth_sensitive_header, is_same_origin, DEFAULT_USER_AGENT,
};
use crate::models::{
    AppSettings, MediaAudioTrackOption, MediaEpisodeChapter, MediaFormatOption, MediaProbeResult,
    MediaSubtitleTrackOption, SniffedSubtitleHint,
};
use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, COOKIE, LOCATION, REFERER, USER_AGENT};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;
use url::Url;

pub const SYNTHETIC_BILINGUAL_PREFIX: &str = "synthetic:bilingual:";
const MAX_PAGE_PROBE_BYTES: usize = 8 * 1024 * 1024; // 8 MiB hard cap for HTML/JSON pages
const MAX_PLAYLIST_BYTES: usize = 16 * 1024 * 1024; // 16 MiB hard cap for HLS/DASH manifests

#[derive(Debug, Clone, Default)]
pub struct ParsedMasterHls {
    pub variants: Vec<HlsVariantStream>,
    pub audio_renditions: Vec<HlsMediaRendition>,
    pub subtitle_renditions: Vec<HlsMediaRendition>,
    pub is_media_playlist: bool,
    pub direct_duration_secs: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct HlsVariantStream {
    pub url: String,
    pub bandwidth: Option<u64>,
    pub average_bandwidth: Option<u64>,
    pub resolution: Option<String>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub codecs: Option<String>,
    pub audio_group: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HlsMediaRendition {
    pub group_id: String,
    pub name: String,
    pub language: Option<String>,
    pub stable_id: Option<String>,
    pub uri: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default)]
struct RscPageMetadata {
    title: Option<String>,
    poster_url: Option<String>,
    master_hls_candidates: Vec<String>,
    audio_labels_by_id: HashMap<String, String>,
    audio_direct_tracks: Vec<MediaAudioTrackOption>,
    subtitle_tracks: Vec<MediaSubtitleTrackOption>,
    chapters: Vec<MediaEpisodeChapter>,
}

/// Builds a media HTTP client honoring `AppSettings` (proxy, CA cert, TLS, timeouts) with
/// manual redirect handling so every redirect hop undergoes SSRF & cross-origin header checks.
pub fn build_media_http_client_from_settings(settings: &AppSettings) -> Result<reqwest::Client> {
    build_http_client_from_settings(settings, false)
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        // Shared CGNAT 100.64.0.0/10
        || (ip.octets()[0] == 100 && (ip.octets()[1] & 0b1100_0000) == 64)
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_private_v4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || (seg0 & 0xfe00) == 0xfc00 // ULA fc00::/7
        || (seg0 & 0xffc0) == 0xfe80 // Link-local fe80::/10
}

pub fn is_private_or_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => {
            let lower = d.trim_end_matches('.').to_ascii_lowercase();
            lower == "localhost"
                || lower.ends_with(".localhost")
                || lower == "metadata.google.internal"
                || lower.parse::<IpAddr>().map(|ip| match ip {
                    IpAddr::V4(v4) => is_private_v4(v4),
                    IpAddr::V6(v6) => is_private_v6(v6),
                }).unwrap_or(false)
        }
        Some(url::Host::Ipv4(ip)) => is_private_v4(ip),
        Some(url::Host::Ipv6(ip)) => is_private_v6(ip),
        None => true,
    }
}

pub fn resolve_media_url_safe(base: &Url, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let joined = base.join(trimmed).ok()?;
    if !matches!(joined.scheme(), "http" | "https") {
        return None;
    }
    // Block SSRF from public origins into loopback / RFC1918 / link-local / metadata targets
    if !is_private_or_loopback_host(base) && is_private_or_loopback_host(&joined) {
        return None;
    }
    Some(joined.to_string())
}

fn resolve_url(base: &Url, raw: &str) -> Option<String> {
    resolve_media_url_safe(base, raw)
}

/// Sends a GET request following up to `max_redirects` redirects manually, enforcing SSRF host
/// checks on every hop and stripping auth/cookie headers across origin boundaries.
#[allow(clippy::too_many_arguments)]
pub async fn safe_media_get(
    client: &reqwest::Client,
    start_url: &Url,
    origin_url: &str,
    cookies: Option<&str>,
    referer: Option<&str>,
    user_agent: &str,
    extra_headers: Option<&HeaderMap>,
    max_redirects: usize,
) -> Result<(reqwest::Response, Url)> {
    let origin_parsed = Url::parse(origin_url).unwrap_or_else(|_| start_url.clone());
    let origin_is_private = is_private_or_loopback_host(&origin_parsed);
    if !origin_is_private && is_private_or_loopback_host(start_url) {
        bail!("Blocked SSRF request to private/loopback host: {start_url}");
    }

    let mut cur_url = start_url.clone();
    let mut headers = HeaderMap::new();
    if let Ok(ua) = HeaderValue::from_str(user_agent) {
        headers.insert(USER_AGENT, ua);
    }
    headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
    if let Some(r) = referer.filter(|s| !s.is_empty()) {
        if let Ok(rv) = HeaderValue::from_str(r) {
            headers.insert(REFERER, rv);
        }
    }
    if is_same_origin(origin_url, start_url.as_str()) {
        if let Some(c) = cookies.filter(|s| !s.is_empty()) {
            if let Ok(cv) = HeaderValue::from_str(c) {
                headers.insert(COOKIE, cv);
            }
        }
    }
    if let Some(extra) = extra_headers {
        for (k, v) in extra {
            headers.insert(k.clone(), v.clone());
        }
    }

    for hop in 0..=max_redirects {
        let resp = client
            .get(cur_url.clone())
            .headers(headers.clone())
            .send()
            .await
            .with_context(|| format!("Media HTTP GET failed for {cur_url}"))?;

        if resp.status().is_redirection() {
            if hop >= max_redirects {
                bail!("Too many redirects ({max_redirects}) for media URL {cur_url}");
            }
            let Some(loc_hv) = resp.headers().get(LOCATION) else {
                return Ok((resp, cur_url));
            };
            let loc_str = String::from_utf8_lossy(loc_hv.as_bytes()).trim().to_string();
            let next_url = cur_url
                .join(&loc_str)
                .with_context(|| format!("Invalid redirect Location '{loc_str}'"))?;
            if !matches!(next_url.scheme(), "http" | "https") {
                bail!("Blocked non-HTTP(S) media redirect to {}", next_url.scheme());
            }
            if !origin_is_private && is_private_or_loopback_host(&next_url) {
                bail!("Blocked SSRF redirect to private/loopback host: {next_url}");
            }
            if !is_same_origin(cur_url.as_str(), next_url.as_str()) {
                let to_remove: Vec<HeaderName> = headers
                    .keys()
                    .filter(|n| is_auth_sensitive_header(n.as_str()))
                    .cloned()
                    .collect();
                for name in to_remove {
                    headers.remove(name);
                }
            }
            if cur_url.scheme() == "https" && next_url.scheme() == "http" {
                headers.remove(REFERER);
            }
            drop(resp);
            cur_url = next_url;
            continue;
        }

        return Ok((resp, cur_url));
    }

    bail!("Exceeded maximum redirects for media URL")
}

fn is_probeable_text_content_type(content_type: &str, url: &Url) -> bool {
    let ct = content_type.split(';').next().unwrap_or("").trim();
    if ct.is_empty() {
        // Fallback by URL extension when server omits Content-Type
        let p = url.path().to_ascii_lowercase();
        return !matches!(
            p.rsplit_once('.').map(|(_, e)| e),
            Some("mp4" | "mkv" | "webm" | "avi" | "mov" | "iso" | "zip" | "rar" | "7z" | "exe" | "msi" | "bin" | "dmg" | "tar" | "gz" | "mp3" | "flac" | "wav")
        );
    }
    ct.starts_with("text/")
        || ct.contains("mpegurl")
        || ct.contains("dash+xml")
        || ct.contains("json")
        || ct.contains("xml")
        || ct.contains("xhtml")
        || ct == "application/octet-stream"
            && (url.path().to_ascii_lowercase().ends_with(".m3u8")
                || url.path().to_ascii_lowercase().ends_with(".mpd"))
}

async fn read_bounded_text(mut resp: reqwest::Response, max_bytes: usize) -> Result<String> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            bail!("Media probe response exceeded {} byte safety cap", max_bytes);
        }
    }
    let mut buf = Vec::with_capacity(
        resp.content_length()
            .map(|n| (n as usize).min(max_bytes).min(256 * 1024))
            .unwrap_or(16 * 1024),
    );
    while let Some(chunk) = resp.chunk().await.map_err(|e| anyhow!(e))? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            bail!("Media probe response exceeded {} byte safety cap", max_bytes);
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Parses key=value attributes on `#EXT-X-MEDIA:` or `#EXT-X-STREAM-INF:` lines.
pub fn parse_m3u8_attributes(attr_line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = attr_line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i].is_ascii_whitespace()) {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            continue;
        }
        let key = attr_line[key_start..i].trim().to_ascii_uppercase();
        i += 1; // skip '='

        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let val_start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let v = &attr_line[val_start..i];
            if i < bytes.len() {
                i += 1; // skip closing '"'
            }
            v.to_string()
        } else {
            let val_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            attr_line[val_start..i].trim().to_string()
        };

        if !key.is_empty() {
            map.insert(key, val);
        }
    }
    map
}

pub fn parse_hls_manifest(manifest_text: &str, base_url: &Url) -> ParsedMasterHls {
    let mut parsed = ParsedMasterHls::default();
    let lines: Vec<&str> = manifest_text.lines().map(str::trim).collect();
    let mut total_extinf = 0.0f64;
    let mut has_extinf = false;

    let mut idx = 0;
    while idx < lines.len() {
        let line = lines[idx];
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_m3u8_attributes(rest);
            let media_type = attrs.get("TYPE").map(|s| s.as_str()).unwrap_or("");
            let group_id = attrs.get("GROUP-ID").cloned().unwrap_or_default();
            let name = attrs
                .get("NAME")
                .cloned()
                .unwrap_or_else(|| "Track".to_string());
            let language = attrs.get("LANGUAGE").cloned();
            let stable_id = attrs.get("STABLE-RENDITION-ID").cloned();
            let uri = attrs.get("URI").and_then(|u| resolve_url(base_url, u));
            let is_default = attrs
                .get("DEFAULT")
                .map(|v| v.eq_ignore_ascii_case("YES"))
                .unwrap_or(false);

            let rendition = HlsMediaRendition {
                group_id,
                name,
                language,
                stable_id,
                uri,
                is_default,
            };

            if media_type.eq_ignore_ascii_case("AUDIO") {
                parsed.audio_renditions.push(rendition);
            } else if media_type.eq_ignore_ascii_case("SUBTITLES") {
                parsed.subtitle_renditions.push(rendition);
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let attrs = parse_m3u8_attributes(rest);
            // Next non-empty, non-comment line is the variant URI
            let mut next_idx = idx + 1;
            while next_idx < lines.len()
                && (lines[next_idx].is_empty() || lines[next_idx].starts_with('#'))
            {
                next_idx += 1;
            }
            if next_idx < lines.len() {
                if let Some(resolved_uri) = resolve_url(base_url, lines[next_idx]) {
                    let resolution = attrs.get("RESOLUTION").cloned();
                    let height = resolution
                        .as_deref()
                        .and_then(|r| r.split_once('x'))
                        .and_then(|(_, h)| h.parse::<u32>().ok());
                    let bandwidth = attrs.get("BANDWIDTH").and_then(|v| v.parse::<u64>().ok());
                    let average_bandwidth = attrs
                        .get("AVERAGE-BANDWIDTH")
                        .and_then(|v| v.parse::<u64>().ok());
                    let fps = attrs.get("FRAME-RATE").and_then(|v| v.parse::<f32>().ok());
                    let codecs = attrs.get("CODECS").cloned();
                    let audio_group = attrs.get("AUDIO").cloned();

                    parsed.variants.push(HlsVariantStream {
                        url: resolved_uri,
                        bandwidth,
                        average_bandwidth,
                        resolution,
                        height,
                        fps,
                        codecs,
                        audio_group,
                    });
                }
                idx = next_idx;
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            has_extinf = true;
            if let Some(dur_str) = rest.split(',').next() {
                if let Ok(d) = dur_str.trim().parse::<f64>() {
                    total_extinf += d;
                }
            }
        }
        idx += 1;
    }

    if parsed.variants.is_empty() && has_extinf {
        parsed.is_media_playlist = true;
        parsed.direct_duration_secs = Some(total_extinf);
    }

    parsed
}

/// Extracts balanced JSON object immediately following `"playback":` in Next.js RSC or standard HTML scripts.
fn extract_playback_json_objects(html: &str) -> Vec<Value> {
    let mut results = Vec::new();

    for needle in ["\\\"playback\\\":{", "\"playback\":{"] {
        let is_escaped = needle.starts_with("\\\"");
        let mut search_from = 0;

        while let Some(rel_pos) = html[search_from..].find(needle) {
            let abs_pos = search_from + rel_pos;
            search_from = abs_pos + needle.len();

            let slice_end = html.floor_char_boundary((abs_pos + 160_000).min(html.len()));
            let mut candidate = html[abs_pos..slice_end].to_string();
            if is_escaped {
                // Unescape in strict order using a NUL placeholder so `\\"` does not corrupt quotes
                candidate = candidate
                    .replace("\\\\", "\0")
                    .replace("\\\"", "\"")
                    .replace('\0', "\\");
            }

            let Some(brace_start) = candidate.find('{') else {
                continue;
            };

            if let Some(json_slice) = slice_balanced_json(&candidate[brace_start..]) {
                if let Ok(val) = serde_json::from_str::<Value>(json_slice) {
                    results.push(val);
                    break;
                }
            }
        }
    }

    results
}

fn slice_balanced_json(s: &str) -> Option<&str> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;

    for (idx, ch) in s.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }

        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_html_page_metadata(html: &str, page_url: &Url) -> RscPageMetadata {
    static RE_TITLE: OnceLock<Regex> = OnceLock::new();
    static RE_LD_JSON: OnceLock<Regex> = OnceLock::new();
    static RE_TRACK: OnceLock<Regex> = OnceLock::new();
    static RE_M3U8: OnceLock<Regex> = OnceLock::new();

    let mut meta = RscPageMetadata::default();

    // 1. Parse JSON-LD VideoObject if present
    let re_ld = RE_LD_JSON.get_or_init(|| {
        Regex::new(r#"(?is)<script[^>]+type=["']application/ld\+json["'][^>]*>(.*?)</script>"#)
            .expect("valid ld+json regex")
    });
    for cap in re_ld.captures_iter(html) {
        if let Some(body) = cap.get(1) {
            if let Ok(val) = serde_json::from_str::<Value>(body.as_str().trim()) {
                if val.get("@type").and_then(Value::as_str) == Some("VideoObject") {
                    if meta.title.is_none() {
                        meta.title = val.get("name").and_then(Value::as_str).map(String::from);
                    }
                    if meta.poster_url.is_none() {
                        meta.poster_url = val
                            .get("thumbnailUrl")
                            .and_then(|t| {
                                t.as_str()
                                    .or_else(|| t.as_array()?.first()?.as_str())
                            })
                            .and_then(|u| resolve_url(page_url, u));
                    }
                    if let Some(cu) = val.get("contentUrl").and_then(Value::as_str) {
                        if let Some(full) = resolve_url(page_url, cu) {
                            meta.master_hls_candidates.push(full);
                        }
                    }
                }
            }
        }
    }

    // 2. Parse Next.js RSC `"playback":{...}` payload (e.g. tutienhoi.com & modern streaming portals)
    for pb in extract_playback_json_objects(html) {
        // Prefer direct_hls_url (fastest CDN edge) -> hls_url -> wrapped_hls_url -> native_hls_url
        for key in [
            "direct_hls_url",
            "hls_url",
            "wrapped_hls_url",
            "native_hls_url",
            "original_hls_url",
        ] {
            if let Some(raw_u) = pb.get(key).and_then(Value::as_str) {
                if let Some(full) = resolve_url(page_url, raw_u) {
                    if !meta.master_hls_candidates.contains(&full) {
                        // Insert preferred direct_hls_url at the front
                        if key == "direct_hls_url" {
                            meta.master_hls_candidates.insert(0, full);
                        } else {
                            meta.master_hls_candidates.push(full);
                        }
                    }
                }
            }
        }

        if let Some(aud_arr) = pb.get("audio_tracks").and_then(Value::as_array) {
            for item in aud_arr {
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let label = item
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Audio")
                    .trim()
                    .to_string();
                let lang = item.get("lang").and_then(Value::as_str).map(String::from);
                let is_default = item
                    .get("is_default")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                if !id.is_empty() && !label.is_empty() {
                    meta.audio_labels_by_id.insert(id.clone(), label.clone());
                }
                if let Some(raw_hls) = item.get("hls_url").and_then(Value::as_str) {
                    if let Some(full_hls) = resolve_url(page_url, raw_hls) {
                        meta.audio_direct_tracks.push(MediaAudioTrackOption {
                            id: if id.is_empty() {
                                format!("aud_{}", meta.audio_direct_tracks.len())
                            } else {
                                id
                            },
                            label,
                            language: lang,
                            stream_url: full_hls,
                            is_default,
                        });
                    }
                }
            }
        }

        if let Some(sub_arr) = pb.get("subtitles").and_then(Value::as_array) {
            for item in sub_arr {
                let Some(raw_u) = item.get("url").and_then(Value::as_str) else {
                    continue;
                };
                let Some(full_u) = resolve_url(page_url, raw_u) else {
                    continue;
                };
                if meta.subtitle_tracks.iter().any(|s| s.url == full_u) {
                    continue;
                }
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("sub_{}", meta.subtitle_tracks.len() + 1));
                let label = item
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Phụ đề")
                    .to_string();
                let lang = item.get("lang").and_then(Value::as_str).map(String::from);
                let format = item
                    .get("format")
                    .and_then(Value::as_str)
                    .unwrap_or("srt")
                    .to_ascii_lowercase();

                meta.subtitle_tracks.push(MediaSubtitleTrackOption {
                    id,
                    label,
                    language: lang,
                    url: full_u,
                    format,
                    is_generated_bilingual: false,
                });
            }
        }

        if meta.chapters.is_empty() {
            if let Some(ep_arr) = pb.get("episodes").and_then(Value::as_array) {
                for ep in ep_arr {
                    let no = ep.get("no").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let start = ep.get("start").and_then(Value::as_f64).unwrap_or(0.0);
                    let duration = ep.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
                    if no > 0 && duration > 0.0 {
                        meta.chapters.push(MediaEpisodeChapter {
                            number: no,
                            title: format!("Tập {no}"),
                            start_seconds: start,
                            duration_seconds: duration,
                        });
                    }
                }
            }
        }
    }

    // 3. Fallback `<title>` extraction
    if meta.title.is_none() {
        let re_t = RE_TITLE
            .get_or_init(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("valid title re"));
        if let Some(cap) = re_t.captures(html) {
            if let Some(m) = cap.get(1) {
                let clean = html_unescape_basic(m.as_str().trim());
                if !clean.is_empty() {
                    meta.title = Some(clean);
                }
            }
        }
    }

    // 4. Scan HTML `<track kind="subtitles" ...>` tags
    let re_trk = RE_TRACK.get_or_init(|| {
        Regex::new(r#"(?is)<track\b[^>]*src=["']([^"']+\.(?:srt|vtt|ass)(?:\?[^"']*)?)["'][^>]*>"#)
            .expect("valid track re")
    });
    for cap in re_trk.captures_iter(html) {
        if let Some(src_m) = cap.get(1) {
            if let Some(full_u) = resolve_url(page_url, src_m.as_str()) {
                if !meta.subtitle_tracks.iter().any(|s| s.url == full_u) {
                    let ext = if full_u.to_ascii_lowercase().contains(".vtt") {
                        "vtt"
                    } else if full_u.to_ascii_lowercase().contains(".ass") {
                        "ass"
                    } else {
                        "srt"
                    };
                    meta.subtitle_tracks.push(MediaSubtitleTrackOption {
                        id: format!("dom_sub_{}", meta.subtitle_tracks.len() + 1),
                        label: format!("Subtitle {}", meta.subtitle_tracks.len() + 1),
                        language: None,
                        url: full_u,
                        format: ext.to_string(),
                        is_generated_bilingual: false,
                    });
                }
            }
        }
    }

    // 5. Generic inline `.m3u8` URL fallback if none discovered above
    if meta.master_hls_candidates.is_empty() {
        let re_m3u8 = RE_M3U8.get_or_init(|| {
            Regex::new(r#"https?://[^\s"'<>\\]+\.m3u8(?:\?[^\s"'<>\\]*)?"#)
                .expect("valid m3u8 regex")
        });
        for m in re_m3u8.find_iter(html) {
            let u = m.as_str().to_string();
            if !meta.master_hls_candidates.contains(&u) {
                meta.master_hls_candidates.push(u);
            }
        }
    }

    meta
}

fn html_unescape_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn maybe_synthesize_bilingual_subtitle(subs: &mut Vec<MediaSubtitleTrackOption>) {
    if subs.iter().any(|s| s.is_generated_bilingual) {
        return;
    }
    let is_mergeable = |fmt: &str| matches!(fmt, "srt" | "vtt");
    let vi_sub = subs
        .iter()
        .find(|s| {
            is_mergeable(&s.format)
                && (s
                    .language
                    .as_deref()
                    .map(|l| l.starts_with("vi"))
                    .unwrap_or(false)
                    || s.label.to_lowercase().contains("việt"))
        })
        .cloned();

    let zh_sub = subs
        .iter()
        .find(|s| {
            is_mergeable(&s.format)
                && (s
                    .language
                    .as_deref()
                    .map(|l| l.starts_with("zh") || l.starts_with("cn"))
                    .unwrap_or(false)
                    || s.label.to_lowercase().contains("trung")
                    || s.label.to_lowercase().contains("chinese"))
        })
        .cloned();

    if let (Some(vi), Some(zh)) = (vi_sub, zh_sub) {
        subs.push(MediaSubtitleTrackOption {
            id: format!("{}+{}", vi.id, zh.id),
            label: "Song ngữ Việt – Trung (Tự động ghép .SRT)".to_string(),
            language: Some("vi-zh".to_string()),
            url: format!("{SYNTHETIC_BILINGUAL_PREFIX}{}|{}", vi.url, zh.url),
            format: "srt".to_string(),
            is_generated_bilingual: true,
        });
    }
}

/// Attempts to analyze `url` as either a direct `.m3u8` stream or a watch page embedding
/// multi-audio HLS + external `.srt`/`.vtt` subtitles (such as `tutienhoi.com`).
/// Returns `Ok(None)` when the page is a standard non-HLS site (e.g. YouTube) that should use `yt-dlp`.
pub async fn try_probe_native_hls_or_page(
    url: &str,
    cookies: Option<&str>,
    referer: Option<&str>,
    sniffed_subs: Option<&[SniffedSubtitleHint]>,
    ytdlp_available: bool,
    ffmpeg_available: bool,
    settings: &AppSettings,
) -> Result<Option<MediaProbeResult>> {
    let parsed_url = Url::parse(url.trim()).context("Invalid media URL")?;
    let host_lower = parsed_url.host_str().unwrap_or("").to_ascii_lowercase();

    // Let yt-dlp handle major non-HLS platforms directly
    if [
        "youtube.com",
        "youtu.be",
        "tiktok.com",
        "bilibili.com",
        "facebook.com",
        "fb.watch",
        "twitter.com",
        "x.com",
        "instagram.com",
    ]
    .iter()
    .any(|d| host_lower == *d || host_lower.ends_with(&format!(".{d}")))
    {
        return Ok(None);
    }

    let client = build_media_http_client_from_settings(settings)?;
    let effective_referer = referer
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(url.trim());
    let ua = settings
        .default_user_agent
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_USER_AGENT);

    let (resp, final_url) = match safe_media_get(
        &client,
        &parsed_url,
        parsed_url.as_str(),
        cookies,
        Some(effective_referer),
        ua,
        None,
        10,
    )
    .await
    {
        Ok((r, u)) if r.status().is_success() => (r, u),
        _ => return Ok(None),
    };

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Guard against OOM on direct binary media/archive URLs (e.g., multi-GB .mp4 / .mkv / .iso)
    if !is_probeable_text_content_type(&content_type, &final_url) {
        return Ok(None);
    }

    let body_text = match read_bounded_text(resp, MAX_PAGE_PROBE_BYTES).await {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };

    // Case A: Direct `.m3u8` URL
    if body_text.trim_start().starts_with("#EXTM3U")
        || content_type.contains("mpegurl")
        || final_url.path().to_ascii_lowercase().ends_with(".m3u8")
    {
        let hls = parse_hls_manifest(&body_text, &final_url);
        let fallback_title = final_url
            .path_segments()
            .and_then(|s| s.rev().find(|seg| !seg.is_empty() && *seg != "i.m3u8"))
            .unwrap_or("HLS Stream")
            .to_string();

        return build_probe_from_hls(
            &client,
            url,
            &final_url,
            fallback_title,
            None,
            hls,
            RscPageMetadata::default(),
            cookies,
            Some(effective_referer),
            ua,
            sniffed_subs,
            ytdlp_available,
            ffmpeg_available,
        )
        .await
        .map(Some);
    }

    // Case B: HTML Watch Page containing RSC playback / HLS Master URL
    if content_type.contains("text/html") || body_text.contains("<html") {
        let page_meta = extract_html_page_metadata(&body_text, &final_url);
        if page_meta.master_hls_candidates.is_empty() {
            return Ok(None);
        }

        let page_referer = final_url.to_string();
        for master_candidate in page_meta.master_hls_candidates.clone() {
            let Ok(master_parsed) = Url::parse(&master_candidate) else {
                continue;
            };
            let Ok((m_resp, m_final)) = safe_media_get(
                &client,
                &master_parsed,
                final_url.as_str(),
                cookies,
                Some(&page_referer),
                ua,
                None,
                10,
            )
            .await
            else {
                continue;
            };
            if !m_resp.status().is_success() {
                continue;
            }
            let Ok(m_text) = read_bounded_text(m_resp, MAX_PLAYLIST_BYTES).await else {
                continue;
            };
            if !m_text.trim_start().starts_with("#EXTM3U") {
                continue;
            }

            let hls = parse_hls_manifest(&m_text, &m_final);
            let clean_title = page_meta
                .title
                .clone()
                .unwrap_or_else(|| "HLS Video".to_string());

            return build_probe_from_hls(
                &client,
                url,
                &m_final,
                clean_title,
                page_meta.poster_url.clone(),
                hls,
                page_meta,
                cookies,
                Some(&page_referer),
                ua,
                sniffed_subs,
                ytdlp_available,
                ffmpeg_available,
            )
            .await
            .map(Some);
        }
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
async fn build_probe_from_hls(
    client: &reqwest::Client,
    original_url: &str,
    master_url: &Url,
    title: String,
    thumbnail_url: Option<String>,
    hls: ParsedMasterHls,
    mut page_meta: RscPageMetadata,
    cookies: Option<&str>,
    referer: Option<&str>,
    ua: &str,
    sniffed_subs: Option<&[SniffedSubtitleHint]>,
    ytdlp_available: bool,
    ffmpeg_available: bool,
) -> Result<MediaProbeResult> {
    // 1. Determine total duration (from chapters if present, or from variant media playlist)
    let mut duration_secs: Option<f64> = hls.direct_duration_secs;
    if duration_secs.is_none() && !page_meta.chapters.is_empty() {
        if let Some(last) = page_meta.chapters.last() {
            duration_secs = Some(last.start_seconds + last.duration_seconds);
        }
    }
    if duration_secs.is_none() {
        if let Some(first_var) = hls.variants.first() {
            if let Ok(var_parsed) = Url::parse(&first_var.url) {
                if let Ok((v_resp, v_final)) = safe_media_get(
                    client,
                    &var_parsed,
                    original_url,
                    cookies,
                    referer,
                    ua,
                    None,
                    10,
                )
                .await
                {
                    if v_resp.status().is_success() {
                        if let Ok(v_txt) = read_bounded_text(v_resp, MAX_PLAYLIST_BYTES).await {
                            let sub_parsed = parse_hls_manifest(&v_txt, &v_final);
                            duration_secs = sub_parsed.direct_duration_secs;
                        }
                    }
                }
            }
        }
    }

    // 2. Build Audio / Voiceover tracks (enriching #EXT-X-MEDIA names with RSC labels!)
    let mut audio_tracks: Vec<MediaAudioTrackOption> = Vec::new();
    let mut seen_audio_urls = HashSet::new();

    for (idx, rend) in hls.audio_renditions.iter().enumerate() {
        let Some(ref stream_url) = rend.uri else {
            continue;
        };
        if !seen_audio_urls.insert(stream_url.clone()) {
            continue;
        }

        let enriched_label = rend
            .stable_id
            .as_ref()
            .and_then(|sid| page_meta.audio_labels_by_id.get(sid))
            .cloned()
            .or_else(|| {
                // Match substring (e.g. "Huyền Kiếm" -> "Nam - Huyền Kiếm")
                page_meta
                    .audio_labels_by_id
                    .values()
                    .find(|lbl| lbl.contains(&rend.name))
                    .cloned()
            })
            .unwrap_or_else(|| {
                if rend.name.eq_ignore_ascii_case("Original") {
                    match rend.language.as_deref() {
                        Some(l) => format!("Tiếng gốc (Original · {l})"),
                        None => "Tiếng gốc (Original)".to_string(),
                    }
                } else {
                    rend.name.clone()
                }
            });

        let id = rend
            .stable_id
            .clone()
            .unwrap_or_else(|| format!("aud_{idx}"));

        audio_tracks.push(MediaAudioTrackOption {
            id,
            label: enriched_label,
            language: rend.language.clone(),
            stream_url: stream_url.clone(),
            is_default: rend.is_default,
        });
    }

    for extra_aud in page_meta.audio_direct_tracks {
        if seen_audio_urls.insert(extra_aud.stream_url.clone()) {
            audio_tracks.push(extra_aud);
        }
    }

    // 3. Build Subtitle tracks (#EXT-X-MEDIA:TYPE=SUBTITLES + RSC subtitles + Browser sniffed subtitles + Synthetic Bilingual)
    let mut subtitle_tracks = std::mem::take(&mut page_meta.subtitle_tracks);
    for (idx, s_rend) in hls.subtitle_renditions.iter().enumerate() {
        if let Some(ref u) = s_rend.uri {
            if !subtitle_tracks.iter().any(|s| &s.url == u) {
                subtitle_tracks.push(MediaSubtitleTrackOption {
                    id: format!("hls_sub_{idx}"),
                    label: s_rend.name.clone(),
                    language: s_rend.language.clone(),
                    url: u.clone(),
                    format: if u.ends_with(".srt") { "srt" } else { "vtt" }.to_string(),
                    is_generated_bilingual: false,
                });
            }
        }
    }

    if let Some(hints) = sniffed_subs {
        for (idx, h) in hints.iter().enumerate() {
            if !subtitle_tracks.iter().any(|s| s.url == h.url) {
                let ext = if h.url.to_ascii_lowercase().contains(".vtt") {
                    "vtt"
                } else if h.url.to_ascii_lowercase().contains(".ass") {
                    "ass"
                } else {
                    "srt"
                };
                subtitle_tracks.push(MediaSubtitleTrackOption {
                    id: format!("sniff_sub_{idx}"),
                    label: h
                        .label
                        .clone()
                        .unwrap_or_else(|| format!("Phụ đề bắt từ trình duyệt #{}", idx + 1)),
                    language: h.lang.clone(),
                    url: h.url.clone(),
                    format: ext.to_string(),
                    is_generated_bilingual: false,
                });
            }
        }
    }

    maybe_synthesize_bilingual_subtitle(&mut subtitle_tracks);

    // 4. Build Video Format Options (sorted highest resolution/bandwidth first)
    let mut variants = hls.variants;
    variants.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| b.bandwidth.unwrap_or(0).cmp(&a.bandwidth.unwrap_or(0)))
    });

    let default_container = if audio_tracks.len() > 1 || !subtitle_tracks.is_empty() {
        "mkv"
    } else {
        "mp4"
    };

    let mut formats = Vec::new();
    if variants.is_empty() {
        formats.push(MediaFormatOption {
            format_id: "hls_direct".to_string(),
            ext: default_container.to_string(),
            resolution: "HLS Direct".to_string(),
            fps: None,
            vcodec: Some("h264/mpegts".to_string()),
            acodec: Some("aac".to_string()),
            filesize_approx: None,
            is_audio_only: false,
            has_audio: true,
            has_video: true,
            label: "Luồng HLS gốc (Tự động giải bóc phân đoạn & ghép FFmpeg)".to_string(),
            stream_url: Some(master_url.to_string()),
        });
    } else {
        for (i, v) in variants.iter().enumerate() {
            let res_label = match (v.height, v.resolution.as_deref()) {
                (Some(h), Some(r)) => format!("{h}p ({r})"),
                (Some(h), None) => format!("{h}p"),
                (None, Some(r)) => r.to_string(),
                (None, None) => format!("Variant #{}", i + 1),
            };
            let bps_est = v
                .average_bandwidth
                .or_else(|| v.bandwidth.map(|bw| (bw as f64 * 0.42) as u64));
            let filesize_approx = match (bps_est, duration_secs) {
                (Some(bits_per_sec), Some(sec)) if sec > 0.0 => {
                    Some(((bits_per_sec as f64 / 8.0) * sec) as u64)
                }
                _ => None,
            };

            formats.push(MediaFormatOption {
                format_id: format!("hls_v_{i}"),
                ext: default_container.to_string(),
                resolution: res_label.clone(),
                fps: v.fps,
                vcodec: v.codecs.clone().or_else(|| Some("h264".to_string())),
                acodec: if !audio_tracks.is_empty() {
                    Some(format!("{} luồng âm thanh/thuyết minh", audio_tracks.len()))
                } else {
                    Some("aac".to_string())
                },
                filesize_approx,
                is_audio_only: false,
                has_audio: true,
                has_video: true,
                label: format!(
                    "{res_label}{}",
                    if i == 0 { " · Chất lượng cao nhất" } else { "" }
                ),
                stream_url: Some(v.url.clone()),
            });
        }
    }

    // Also expose each voiceover track in the `Audio Only` format tab for quick 1-click selection
    for aud in &audio_tracks {
        formats.push(MediaFormatOption {
            format_id: format!("hls_aud_{}", aud.id),
            ext: "m4a".to_string(),
            resolution: "Audio Only".to_string(),
            fps: None,
            vcodec: None,
            acodec: Some("aac".to_string()),
            filesize_approx: duration_secs.map(|s| (s * 16_000.0) as u64), // ~128 kbps AAC estimate
            is_audio_only: true,
            has_audio: true,
            has_video: false,
            label: format!("Chỉ âm thanh: {}", aud.label),
            stream_url: Some(aud.stream_url.clone()),
        });
    }

    Ok(MediaProbeResult {
        url: original_url.trim().to_string(),
        title,
        uploader: master_url.host_str().map(String::from),
        duration_seconds: duration_secs.map(|d| d.round() as u64),
        thumbnail_url,
        is_playlist: page_meta.chapters.len() > 1,
        playlist_count: if page_meta.chapters.len() > 1 {
            Some(page_meta.chapters.len() as u32)
        } else {
            None
        },
        formats,
        ytdlp_available,
        ffmpeg_available,
        engine_type: Some("native_hls".to_string()),
        master_url: Some(master_url.to_string()),
        audio_tracks,
        subtitle_tracks,
        chapters: page_meta.chapters,
        playlist_entries: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tutienhoi_rsc_and_master_hls() {
        let sample_html = r#"<html><head><title>Ai Cho Kẻ Mù Chữ Này Tu Tiên Phần 4</title></head><body><script>self.__next_f.push([1,"4f:[\"$\",\"div\",null,{\"playback\":{\"source\":\"hongguo\",\"direct_hls_url\":\"/Gbs5Xkc-OQGB/master_tok/i.m3u8\",\"audio_tracks\":[{\"id\":\"14386\",\"label\":\"Nam - Huyền Kiếm\",\"lang\":\"vi\",\"is_default\":true,\"hls_url\":null},{\"id\":\"14177\",\"label\":\"Nữ - Vân Mộng\",\"lang\":\"vi\",\"is_default\":false,\"hls_url\":null}],\"subtitles\":[{\"id\":\"12244\",\"label\":\"Việt Nam\",\"lang\":\"vi\",\"url\":\"/Gbs5Xkc-OQGB/sub_vi.srt\",\"format\":\"srt\"},{\"id\":\"12225\",\"label\":\"Trung Quốc\",\"lang\":\"zh-Hans\",\"url\":\"/Gbs5Xkc-OQGB/sub_zh.srt\",\"format\":\"srt\"}],\"episodes\":[{\"no\":1,\"start\":0,\"duration\":90.5},{\"no\":2,\"start\":90.5,\"duration\":92.0}]}}]"])</script></body></html>"#;

        let page_url = Url::parse("https://tutienhoi.com/xem-phim/test/").unwrap();
        let mut meta = extract_html_page_metadata(sample_html, &page_url);
        assert_eq!(
            meta.master_hls_candidates.first().map(String::as_str),
            Some("https://tutienhoi.com/Gbs5Xkc-OQGB/master_tok/i.m3u8")
        );
        assert_eq!(
            meta.audio_labels_by_id.get("14386").map(String::as_str),
            Some("Nam - Huyền Kiếm")
        );
        assert_eq!(meta.subtitle_tracks.len(), 2);
        maybe_synthesize_bilingual_subtitle(&mut meta.subtitle_tracks);
        assert_eq!(meta.subtitle_tracks.len(), 3);
        assert!(meta.subtitle_tracks[2].is_generated_bilingual);
        assert_eq!(meta.chapters.len(), 2);

        let sample_m3u8 = r#"#EXTM3U
#EXT-X-VERSION:6
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="audio",NAME="Original",DEFAULT=NO,LANGUAGE="zh",URI="/Gbs5Xkc-OQGB/aud_zh/i.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="audio",NAME="Huyền Kiếm",LANGUAGE="vi",DEFAULT=YES,STABLE-RENDITION-ID="14386",URI="/Gbs5Xkc-OQGB/aud_hk/i.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="audio",NAME="Vân Mộng",LANGUAGE="vi",DEFAULT=NO,STABLE-RENDITION-ID="14177",URI="/Gbs5Xkc-OQGB/aud_vm/i.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=3910400,AVERAGE-BANDWIDTH=1152706,RESOLUTION=854x480,AUDIO="audio"
/Gbs5Xkc-OQGB/v480/i.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=9545872,RESOLUTION=1920x1080,AUDIO="audio"
/Gbs5Xkc-OQGB/v1080/i.m3u8"#;

        let master_u = Url::parse("https://tutienhoi.com/Gbs5Xkc-OQGB/master_tok/i.m3u8").unwrap();
        let hls = parse_hls_manifest(sample_m3u8, &master_u);
        assert_eq!(hls.audio_renditions.len(), 3);
        assert_eq!(hls.variants.len(), 2);
        assert_eq!(hls.variants[1].height, Some(1080));
    }

    #[test]
    fn test_ssrf_blocks_loopback_ipv4_mapped_v6_rfc1918_and_metadata() {
        let public = Url::parse("https://cdn.example.com/watch").unwrap();
        assert!(resolve_media_url_safe(&public, "http://127.0.0.1:46890/api").is_none());
        assert!(resolve_media_url_safe(&public, "http://localhost:8080/secret").is_none());
        assert!(resolve_media_url_safe(&public, "http://[::1]/a.m3u8").is_none());
        assert!(resolve_media_url_safe(&public, "http://[::ffff:127.0.0.1]/a.m3u8").is_none());
        assert!(resolve_media_url_safe(&public, "http://169.254.169.254/latest/meta-data/").is_none());
        assert!(resolve_media_url_safe(&public, "http://10.0.0.1/internal.m3u8").is_none());
        assert!(resolve_media_url_safe(&public, "http://192.168.1.1/admin").is_none());
        assert!(resolve_media_url_safe(&public, "file:///C:/Windows/win.ini").is_none());
        // Public CDN target is allowed
        assert!(resolve_media_url_safe(&public, "https://edge.cdn.example.com/v.m3u8").is_some());
        // Local test server talking to itself is allowed
        let local = Url::parse("http://127.0.0.1:9999/watch").unwrap();
        assert!(resolve_media_url_safe(&local, "/hls/master.m3u8").is_some());
    }

    #[tokio::test]
    async fn test_probe_skips_direct_binary_video_without_buffering_body() {
        use axum::{http::header, routing::get, Router};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/movie.mp4",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "video/mp4")],
                    vec![0u8; 64 * 1024],
                )
            }),
        );
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let res = try_probe_native_hls_or_page(
            &format!("http://{addr}/movie.mp4"),
            None,
            None,
            None,
            false,
            false,
            &AppSettings::default(),
        )
        .await
        .unwrap();
        assert!(res.is_none(), "Direct binary video/mp4 must NOT be buffered as HTML/HLS text");
        srv.abort();
    }

    #[tokio::test]
    #[ignore]
    async fn live_tutienhoi_probe_and_bilingual_srt_smoke() {
        use crate::engine::DownloadManager;
        use crate::media::MediaEngine;
        use crate::models::{AddDownloadRequest, TaskStatus};
        use crate::storage::Database;
        use std::sync::Arc;
        use tempfile::tempdir;

        let url = "https://tutienhoi.com/xem-phim/ai-cho-ke-mu-chu-nay-tu-tien-phan-4-2017/";
        let res = try_probe_native_hls_or_page(
            url,
            None,
            None,
            None,
            true,
            true,
            &AppSettings::default(),
        )
            .await
            .unwrap()
            .expect("should detect native multi-track HLS on tutienhoi.com");

        println!("LIVE TITLE: {}", res.title);
        println!("LIVE DURATION: {:?}s", res.duration_seconds);
        println!("LIVE CHAPTERS: {}", res.chapters.len());
        for f in &res.formats {
            println!("  FORMAT: {} -> {} ({:?} bytes)", f.format_id, f.label, f.filesize_approx);
        }
        for a in &res.audio_tracks {
            println!("  AUDIO: [{}] {} (lang={:?}, default={})", a.id, a.label, a.language, a.is_default);
        }
        for s in &res.subtitle_tracks {
            println!("  SUBTITLE: [{}] {} (bilingual={})", s.id, s.label, s.is_generated_bilingual);
        }

        assert!(res.audio_tracks.len() >= 3);
        assert!(res.subtitle_tracks.len() >= 3);
        assert_eq!(res.chapters.len(), 175);

        // Test live download & synthesis of the Bilingual Vietnamese-Chinese .SRT track!
        let tmp = tempdir().unwrap();
        let db = Database::open(&tmp.path().join("live.db")).unwrap();
        let manager = DownloadManager::new(db).unwrap();
        let media = MediaEngine::new();
        let bi_id = res
            .subtitle_tracks
            .iter()
            .find(|s| s.is_generated_bilingual)
            .unwrap()
            .id
            .clone();

        let task = media
            .start_media_download(
                Arc::clone(&manager),
                AddDownloadRequest {
                    url: url.to_string(),
                    save_dir: Some(tmp.path().to_string_lossy().to_string()),
                    is_media_stream: Some(true),
                    standalone_track_mode: Some("subtitle_only".to_string()),
                    selected_subtitle_ids: Some(vec![bi_id]),
                    output_container: Some("srt".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        let done = manager.wait_for_completion(&task.id).await.unwrap();
        assert_eq!(done.status, TaskStatus::Completed);
        let saved_srt = std::fs::read_to_string(tmp.path().join(&done.file_name)).unwrap();
        println!("LIVE BILINGUAL SRT BYTES: {}, SAMPLE:\n{}", saved_srt.len(), &saved_srt[..400.min(saved_srt.len())]);
        assert!(saved_srt.len() > 100_000);
    }
}
