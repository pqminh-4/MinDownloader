use crate::engine::probe::{filename_from_url, sanitize_filename};
use crate::models::{
    AddDownloadRequest, BatchExpandRequest, BatchPreviewItem, DownloadCategory,
    DownloadTaskSnapshot,
};
use anyhow::{bail, Context, Result};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use url::Url;

pub const MAX_BATCH_URLS: usize = 1_000;
const MAX_RANGE_TOKENS_PER_LINE: usize = 16;

#[derive(Debug, Clone)]
enum SegmentToken {
    Literal(String),
    Choices(Vec<String>),
}

fn range_token_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[(\d{1,9}-\d{1,9}(?::\d{1,6})?|[a-z]-[a-z]|[A-Z]-[A-Z])\]")
            .expect("Valid batch range regex")
    })
}

/// Expands wildcard URL patterns and/or multi-line URL lists supporting zero-padded numeric ranges
/// (`[01-25]`, `[1-010]`, `[1-20:2]`, descending `[10-01]`) and ASCII alphabetic ranges
/// (`[a-z]`, `[Z-A]`), capped at 1,000 unique URLs maximum.
pub fn expand_batch_pattern(req: &BatchExpandRequest) -> Result<Vec<BatchPreviewItem>> {
    let raw = req.pattern.trim();
    if raw.is_empty() {
        bail!("Batch URL pattern must not be empty");
    }

    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    if lines.is_empty() {
        bail!("Batch URL pattern must not be empty");
    }

    let mut urls = Vec::new();
    let mut seen = HashSet::new();

    for line in lines {
        if urls.len() >= MAX_BATCH_URLS {
            break;
        }
        let tokens = parse_pattern_tokens(line)?;
        let remaining = MAX_BATCH_URLS.saturating_sub(urls.len());
        for expanded in expand_iterative(&tokens, remaining) {
            if seen.insert(expanded.clone()) {
                urls.push(expanded);
                if urls.len() >= MAX_BATCH_URLS {
                    break;
                }
            }
        }
    }

    if urls.is_empty() {
        bail!("Pattern produced zero URLs");
    }

    let mut items = Vec::with_capacity(urls.len());
    for (idx, expanded_url) in urls.into_iter().enumerate() {
        let parsed = Url::parse(&expanded_url)
            .with_context(|| format!("Expanded string is not a valid URL: {expanded_url}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!(
                "Unsupported URL scheme '{}' in batch pattern",
                parsed.scheme()
            );
        }

        let suggested_file_name = filename_from_url(&expanded_url)
            .map(|n| sanitize_filename(&n))
            .filter(|n| !n.is_empty() && n != "download.bin")
            .unwrap_or_else(|| format!("download_{:03}.bin", idx + 1));

        let category = DownloadCategory::from_filename(&suggested_file_name);
        items.push(BatchPreviewItem {
            url: expanded_url,
            suggested_file_name,
            category,
        });
    }

    Ok(items)
}

fn parse_pattern_tokens(pattern: &str) -> Result<Vec<SegmentToken>> {
    let re = range_token_regex();
    let mut tokens = Vec::new();
    let mut last_end = 0usize;
    let mut range_count = 0usize;

    for cap in re.captures_iter(pattern) {
        range_count += 1;
        if range_count > MAX_RANGE_TOKENS_PER_LINE {
            bail!(
                "Too many wildcard ranges in a single URL (maximum {MAX_RANGE_TOKENS_PER_LINE})"
            );
        }

        let m = cap.get(0).expect("full match");
        if m.start() > last_end {
            tokens.push(SegmentToken::Literal(
                pattern[last_end..m.start()].to_string(),
            ));
        }

        let inner = &cap[1];
        let (range_part, step_part) = match inner.split_once(':') {
            Some((r, s)) => (r, Some(s)),
            None => (inner, None),
        };
        let (start_s, end_s) = range_part
            .split_once('-')
            .expect("regex guarantees hyphen separator");

        let choices = if start_s.chars().all(|c| c.is_ascii_digit()) {
            let start_num: u64 = start_s
                .parse()
                .with_context(|| format!("Invalid range start '{start_s}'"))?;
            let end_num: u64 = end_s
                .parse()
                .with_context(|| format!("Invalid range end '{end_s}'"))?;
            let step: u64 = match step_part {
                Some(s) => {
                    let parsed = s
                        .parse::<u64>()
                        .with_context(|| format!("Invalid range step '{s}'"))?;
                    if parsed == 0 {
                        bail!("Invalid step 0 in range [{inner}]");
                    }
                    parsed
                }
                None => 1,
            };

            let pad_width = if (start_s.len() > 1 && start_s.starts_with('0'))
                || (end_s.len() > 1 && end_s.starts_with('0'))
            {
                start_s.len().max(end_s.len())
            } else {
                0
            };

            let mut vals = Vec::new();
            let mut cur = start_num;
            if start_num <= end_num {
                while cur <= end_num && vals.len() < MAX_BATCH_URLS {
                    if pad_width > 0 {
                        vals.push(format!("{cur:0width$}", width = pad_width));
                    } else {
                        vals.push(cur.to_string());
                    }
                    match cur.checked_add(step) {
                        Some(next) => cur = next,
                        None => break,
                    }
                }
            } else {
                while cur >= end_num && vals.len() < MAX_BATCH_URLS {
                    if pad_width > 0 {
                        vals.push(format!("{cur:0width$}", width = pad_width));
                    } else {
                        vals.push(cur.to_string());
                    }
                    if cur < step || cur - step < end_num {
                        break;
                    }
                    cur -= step;
                }
            }
            vals
        } else {
            let start_ch = start_s.chars().next().expect("single char");
            let end_ch = end_s.chars().next().expect("single char");
            if start_ch <= end_ch {
                (start_ch..=end_ch).map(|c| c.to_string()).collect()
            } else {
                (end_ch..=start_ch).rev().map(|c| c.to_string()).collect()
            }
        };

        tokens.push(SegmentToken::Choices(choices));
        last_end = m.end();
    }

    if last_end < pattern.len() {
        tokens.push(SegmentToken::Literal(pattern[last_end..].to_string()));
    }

    Ok(tokens)
}

/// Iterative Cartesian product expansion bounded by `limit` (stack-safe for any token count).
fn expand_iterative(tokens: &[SegmentToken], limit: usize) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }
    let mut results = vec![String::new()];
    for token in tokens {
        match token {
            SegmentToken::Literal(lit) => {
                for r in &mut results {
                    r.push_str(lit);
                }
            }
            SegmentToken::Choices(choices) => {
                let mut next = Vec::with_capacity(
                    results.len().saturating_mul(choices.len()).min(limit),
                );
                'outer: for base in &results {
                    for choice in choices {
                        if next.len() >= limit {
                            break 'outer;
                        }
                        let mut combined = String::with_capacity(base.len() + choice.len());
                        combined.push_str(base);
                        combined.push_str(choice);
                        next.push(combined);
                    }
                }
                results = next;
                if results.is_empty() {
                    break;
                }
            }
        }
    }
    results
}

/// Parses download links from `.txt` (one URL per line), `.ef2` (IDM Export Format), or `.json`.
pub fn parse_import_links(format_hint: &str, content: &str) -> Result<Vec<AddDownloadRequest>> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        bail!("Nội dung tệp nhập trống.");
    }

    let hint = format_hint.trim().to_ascii_lowercase();
    if hint == "json" || trimmed.starts_with('[') || trimmed.starts_with('{') {
        if let Ok(reqs) = serde_json::from_str::<Vec<AddDownloadRequest>>(trimmed) {
            return Ok(reqs
                .into_iter()
                .filter(|r| {
                    Url::parse(r.url.trim())
                        .map(|u| matches!(u.scheme(), "http" | "https"))
                        .unwrap_or(false)
                })
                .take(MAX_BATCH_URLS)
                .collect());
        }
        if let Ok(snaps) = serde_json::from_str::<Vec<DownloadTaskSnapshot>>(trimmed) {
            return Ok(snaps
                .into_iter()
                .filter(|s| {
                    Url::parse(s.url.trim())
                        .map(|u| matches!(u.scheme(), "http" | "https"))
                        .unwrap_or(false)
                })
                .take(MAX_BATCH_URLS)
                .map(|s| AddDownloadRequest {
                    url: s.url,
                    file_name: Some(s.file_name),
                    save_dir: Some(s.save_dir),
                    category: Some(s.category),
                    max_connections: Some(s.max_connections),
                    start_immediately: Some(false),
                    queue_id: s.queue_id,
                    speed_limit_bps: s.speed_limit_bps,
                    referer: s.referer,
                    user_agent: s.user_agent,
                    is_media_stream: Some(s.is_media_stream),
                    ..Default::default()
                })
                .collect());
        }
    }

    // IDM .ef2 format: blocks delimited by `<` and `>`
    if hint == "ef2" || trimmed.contains("\n<\n") || trimmed.starts_with("<\n") || trimmed.starts_with("<\r\n") {
        let mut reqs = Vec::new();
        let mut in_block = false;
        let mut cur_url: Option<String> = None;
        let mut cur_referer: Option<String> = None;
        let mut cur_cookie: Option<String> = None;
        let mut cur_ua: Option<String> = None;
        let mut cur_filename: Option<String> = None;

        for raw_line in trimmed.lines() {
            let line = raw_line.trim();
            if line == "<" {
                in_block = true;
                cur_url = None;
                cur_referer = None;
                cur_cookie = None;
                cur_ua = None;
                cur_filename = None;
                continue;
            }
            if line == ">" {
                if in_block {
                    if let Some(u) = cur_url.take() {
                        if Url::parse(&u)
                            .map(|p| matches!(p.scheme(), "http" | "https"))
                            .unwrap_or(false)
                        {
                            reqs.push(AddDownloadRequest {
                                url: u,
                                file_name: cur_filename.take(),
                                referer: cur_referer.take(),
                                cookies: cur_cookie.take(),
                                user_agent: cur_ua.take(),
                                start_immediately: Some(false),
                                ..Default::default()
                            });
                            if reqs.len() >= MAX_BATCH_URLS {
                                break;
                            }
                        }
                    }
                }
                in_block = false;
                continue;
            }
            if !in_block || line.is_empty() {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(v) = line.strip_prefix("referer:").or_else(|| {
                if lower.starts_with("referer:") { Some(&line[8..]) } else { None }
            }) {
                cur_referer = Some(v.trim().to_string());
            } else if lower.starts_with("cookie:") {
                cur_cookie = Some(line[7..].trim().to_string());
            } else if lower.starts_with("user-agent:") {
                cur_ua = Some(line[11..].trim().to_string());
            } else if lower.starts_with("filename:") {
                cur_filename = Some(line[9..].trim().to_string());
            } else if cur_url.is_none() && (lower.starts_with("http://") || lower.starts_with("https://")) {
                cur_url = Some(line.to_string());
            }
        }
        if !reqs.is_empty() {
            return Ok(reqs);
        }
    }

    // Default: `.txt` newline-separated URLs (supports wildcard patterns too!)
    let mut reqs = Vec::new();
    let mut seen = HashSet::new();
    for line in trimmed.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Ok(parsed) = Url::parse(line) {
            if matches!(parsed.scheme(), "http" | "https") && seen.insert(line.to_string()) {
                reqs.push(AddDownloadRequest {
                    url: line.to_string(),
                    start_immediately: Some(false),
                    ..Default::default()
                });
                if reqs.len() >= MAX_BATCH_URLS {
                    break;
                }
            }
        }
    }
    if reqs.is_empty() {
        bail!("Không tìm thấy liên kết HTTP/HTTPS hợp lệ nào trong tệp nhập.");
    }
    Ok(reqs)
}

/// Exports tasks to `.txt`, `.ef2` (IDM Export Format), or `.json`.
pub fn export_tasks_to_format(tasks: &[DownloadTaskSnapshot], format: &str) -> Result<String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "json" => serde_json::to_string_pretty(tasks).context("Failed to serialize tasks JSON"),
        "ef2" => {
            let mut out = String::new();
            for t in tasks {
                out.push_str("<\n");
                out.push_str(&t.url);
                out.push('\n');
                if !t.file_name.trim().is_empty() {
                    out.push_str(&format!("filename: {}\n", t.file_name));
                }
                if let Some(ref r) = t.referer {
                    if !r.trim().is_empty() {
                        out.push_str(&format!("referer: {r}\n"));
                    }
                }
                if let Some(ref ua) = t.user_agent {
                    if !ua.trim().is_empty() {
                        out.push_str(&format!("user-agent: {ua}\n"));
                    }
                }
                out.push_str(">\n");
            }
            Ok(out)
        }
        _ => {
            let lines: Vec<&str> = tasks.iter().map(|t| t.url.as_str()).collect();
            Ok(lines.join("\n"))
        }
    }
}

/// Safely extracts a `.zip` archive into a sibling directory named after the archive stem,
/// rejecting Zip-Slip traversal, Windows reserved DOS device names, excessive entry counts,
/// and enforcing a hard streaming byte cap before writing to disk (zip-bomb protection).
pub fn extract_zip_archive(archive_path: &Path) -> Result<PathBuf> {
    const MAX_TOTAL_EXTRACTED_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB safety cap
    const MAX_ENTRIES: usize = 20_000;
    extract_zip_archive_with_limits(archive_path, MAX_TOTAL_EXTRACTED_BYTES, MAX_ENTRIES)
}

fn is_windows_reserved_component(name: &str) -> bool {
    let stem_upper = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem_upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_zip_relative_path(enclosed: &Path) -> Option<PathBuf> {
    let mut safe_rel = PathBuf::new();
    for comp in enclosed.components() {
        match comp {
            Component::Normal(os_part) => {
                let raw = os_part.to_string_lossy();
                let mut part = sanitize_filename(&raw);
                if is_windows_reserved_component(&part) {
                    part = format!("_{part}");
                }
                safe_rel.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if safe_rel.as_os_str().is_empty() {
        None
    } else {
        Some(safe_rel)
    }
}

fn extract_zip_archive_with_limits(
    archive_path: &Path,
    max_total_bytes: u64,
    max_entries: usize,
) -> Result<PathBuf> {
    use std::io::Read as _;

    let ext = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "zip" {
        bail!("Tự động giải nén hiện hỗ trợ định dạng .zip (nhận '.{ext}').");
    }

    let file = std::fs::File::open(archive_path)
        .with_context(|| format!("Không thể mở tệp nén {}", archive_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Tệp nén .zip không hợp lệ: {}", archive_path.display()))?;

    if archive.len() > max_entries {
        bail!(
            "Tệp nén chứa {} mục, vượt quá giới hạn an toàn {} mục.",
            archive.len(),
            max_entries
        );
    }

    let stem = archive_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("extracted");
    let parent = archive_path.parent().unwrap_or_else(|| Path::new("."));
    let dest_root = parent.join(sanitize_filename(stem));
    std::fs::create_dir_all(&dest_root)?;

    let mut total_written: u64 = 0;
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        let Some(enclosed) = entry.enclosed_name() else {
            // Skip Zip-Slip traversal paths (`../` or absolute paths)
            continue;
        };
        let Some(safe_rel) = sanitize_zip_relative_path(&enclosed) else {
            continue;
        };
        let out_path = dest_root.join(safe_rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
        } else {
            if let Some(p) = out_path.parent() {
                std::fs::create_dir_all(p)?;
            }
            let remaining = max_total_bytes.saturating_sub(total_written);
            let mut out_file = std::fs::File::create(&out_path)?;
            let mut limited = entry.by_ref().take(remaining.saturating_add(1));
            let copied = std::io::copy(&mut limited, &mut out_file)?;
            total_written = total_written.saturating_add(copied);
            if total_written > max_total_bytes {
                drop(out_file);
                let _ = std::fs::remove_dir_all(&dest_root);
                bail!(
                    "Giải nén vượt quá giới hạn an toàn ({} bytes, zip-bomb protection).",
                    max_total_bytes
                );
            }
        }
    }

    Ok(dest_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_import_export_ef2_and_txt() {
        let ef2 = "<\nhttps://cdn.example.com/file1.zip\nreferer: https://example.com\ncookie: sid=123\nfilename: custom1.zip\n>\n<\nhttps://cdn.example.com/file2.iso\n>\n";
        let imported = parse_import_links("ef2", ef2).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].url, "https://cdn.example.com/file1.zip");
        assert_eq!(imported[0].referer.as_deref(), Some("https://example.com"));
        assert_eq!(imported[0].cookies.as_deref(), Some("sid=123"));
        assert_eq!(imported[0].file_name.as_deref(), Some("custom1.zip"));

        let txt = "# comment\nhttps://example.com/a.zip\njavascript:alert(1)\nhttps://example.com/b.iso\n";
        let txt_imp = parse_import_links("txt", txt).unwrap();
        assert_eq!(txt_imp.len(), 2);
    }

    #[test]
    fn test_numeric_zero_padded_and_alpha_batch_expansion() {
        let req_num = BatchExpandRequest {
            pattern: "https://cdn.example.com/archive/part_[001-010].rar".to_string(),
            referer: None,
        };
        let items = expand_batch_pattern(&req_num).unwrap();
        assert_eq!(items.len(), 10);
        assert_eq!(items[0].url, "https://cdn.example.com/archive/part_001.rar");
        assert_eq!(items[0].suggested_file_name, "part_001.rar");
        assert_eq!(items[0].category, DownloadCategory::Compressed);
        assert_eq!(items[9].url, "https://cdn.example.com/archive/part_010.rar");

        // Zero-pad width bug fix: [1-010] must pad to 3 digits ("001".."010")
        let req_pad = BatchExpandRequest {
            pattern: "https://cdn.example.com/item_[1-010].zip".to_string(),
            referer: None,
        };
        let pad_items = expand_batch_pattern(&req_pad).unwrap();
        assert_eq!(pad_items[0].url, "https://cdn.example.com/item_001.zip");
        assert_eq!(pad_items[9].url, "https://cdn.example.com/item_010.zip");

        // Multi-line + step + descending support
        let req_multi = BatchExpandRequest {
            pattern: "https://cdn.example.com/ep_[10-06:2].mp4\nhttps://cdn.example.com/doc_[b-a].pdf".to_string(),
            referer: None,
        };
        let multi = expand_batch_pattern(&req_multi).unwrap();
        assert_eq!(multi.len(), 5);
        assert_eq!(multi[0].url, "https://cdn.example.com/ep_10.mp4");
        assert_eq!(multi[2].url, "https://cdn.example.com/ep_06.mp4");
        assert_eq!(multi[3].url, "https://cdn.example.com/doc_b.pdf");
        assert_eq!(multi[4].url, "https://cdn.example.com/doc_a.pdf");

        let req_alpha = BatchExpandRequest {
            pattern: "https://cdn.example.com/videos/[1080p]_ep_[a-d].mkv".to_string(),
            referer: None,
        };
        let alpha_items = expand_batch_pattern(&req_alpha).unwrap();
        assert_eq!(alpha_items.len(), 4);
        assert_eq!(
            alpha_items[0].url,
            "https://cdn.example.com/videos/[1080p]_ep_a.mkv"
        );
        assert_eq!(
            alpha_items[3].url,
            "https://cdn.example.com/videos/[1080p]_ep_d.mkv"
        );
        assert_eq!(alpha_items[0].category, DownloadCategory::Video);

        // Verify 1,000 URL cap
        let req_huge = BatchExpandRequest {
            pattern: "https://cdn.example.com/img_[0001-5000].png".to_string(),
            referer: None,
        };
        let capped = expand_batch_pattern(&req_huge).unwrap();
        assert_eq!(capped.len(), MAX_BATCH_URLS);
        assert_eq!(capped[0].suggested_file_name, "img_0001.png");
        assert_eq!(capped[999].suggested_file_name, "img_1000.png");
    }

    #[test]
    fn test_extract_zip_enforces_streaming_cap_entry_limit_and_reserved_names() {
        use std::io::Write as _;
        let dir = tempfile::tempdir().unwrap();

        // 1. Streaming zip-bomb cap must abort BEFORE writing full payload and clean dest_root
        let bomb_zip = dir.path().join("bomb.zip");
        {
            let f = std::fs::File::create(&bomb_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("huge.bin", opts).unwrap();
            zw.write_all(&vec![b'A'; 64 * 1024]).unwrap();
            zw.finish().unwrap();
        }
        let err = extract_zip_archive_with_limits(&bomb_zip, 4 * 1024, 100).unwrap_err();
        assert!(err.to_string().contains("zip-bomb"));
        assert!(!dir.path().join("bomb").exists());

        // 2. Entry count cap must error explicitly instead of silently truncating
        let many_zip = dir.path().join("many.zip");
        {
            let f = std::fs::File::create(&many_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            for i in 0..4 {
                zw.start_file(format!("f{i}.txt"), opts).unwrap();
                zw.write_all(b"hi").unwrap();
            }
            zw.finish().unwrap();
        }
        assert!(extract_zip_archive_with_limits(&many_zip, 1024 * 1024, 3).is_err());

        // 3. Windows reserved DOS device names inside zip must be prefixed safely
        let dos_zip = dir.path().join("dos.zip");
        {
            let f = std::fs::File::create(&dos_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("sub/CON.txt", opts).unwrap();
            zw.write_all(b"safe").unwrap();
            zw.finish().unwrap();
        }
        let extracted = extract_zip_archive_with_limits(&dos_zip, 1024 * 1024, 100).unwrap();
        assert!(extracted.join("sub").join("_CON.txt").is_file());
    }
}
