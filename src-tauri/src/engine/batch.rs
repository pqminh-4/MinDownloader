use crate::engine::probe::{filename_from_url, sanitize_filename};
use crate::models::{BatchExpandRequest, BatchPreviewItem, DownloadCategory};
use anyhow::{bail, Context, Result};
use regex::Regex;
use std::sync::OnceLock;
use url::Url;

pub const MAX_BATCH_URLS: usize = 1_000;

#[derive(Debug, Clone)]
enum SegmentToken {
    Literal(String),
    Choices(Vec<String>),
}

fn range_token_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[(\d{1,9}-\d{1,9}|[a-z]-[a-z]|[A-Z]-[A-Z])\]")
            .expect("Valid batch range regex")
    })
}

/// Expands wildcard URL patterns supporting zero-padded numeric ranges (`[01-25]`, `[001-100]`, `[1-10]`)
/// and ASCII alphabetic ranges (`[a-z]`, `[A-Z]`), capped at 1,000 URLs maximum.
pub fn expand_batch_pattern(req: &BatchExpandRequest) -> Result<Vec<BatchPreviewItem>> {
    let pattern = req.pattern.trim();
    if pattern.is_empty() {
        bail!("Batch URL pattern must not be empty");
    }

    let tokens = parse_pattern_tokens(pattern)?;
    let mut urls = Vec::new();
    expand_recursive(&tokens, 0, &mut String::new(), &mut urls);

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

    for cap in re.captures_iter(pattern) {
        let m = cap.get(0).expect("full match");
        if m.start() > last_end {
            tokens.push(SegmentToken::Literal(
                pattern[last_end..m.start()].to_string(),
            ));
        }

        let inner = &cap[1];
        let (start_s, end_s) = inner
            .split_once('-')
            .expect("regex guarantees hyphen separator");

        let choices = if start_s.chars().all(|c| c.is_ascii_digit()) {
            let start_num: u64 = start_s
                .parse()
                .with_context(|| format!("Invalid range start '{start_s}'"))?;
            let end_num: u64 = end_s
                .parse()
                .with_context(|| format!("Invalid range end '{end_s}'"))?;
            if start_num > end_num {
                bail!("Invalid numeric range [{inner}]: start ({start_num}) > end ({end_num})");
            }

            let pad_width = if (start_s.len() > 1 && start_s.starts_with('0'))
                || (end_s.len() > 1 && end_s.starts_with('0'))
            {
                start_s.len()
            } else {
                0
            };

            // Cap individual range generation at MAX_BATCH_URLS so [000001-999999] stays O(1000)
            let count = (end_num - start_num + 1).min(MAX_BATCH_URLS as u64);
            let mut vals = Vec::with_capacity(count as usize);
            for n in start_num..(start_num + count) {
                if pad_width > 0 {
                    vals.push(format!("{n:0width$}", width = pad_width));
                } else {
                    vals.push(n.to_string());
                }
            }
            vals
        } else {
            let start_ch = start_s.chars().next().expect("single char");
            let end_ch = end_s.chars().next().expect("single char");
            if start_ch > end_ch {
                bail!("Invalid alphabetic range [{inner}]: '{start_ch}' > '{end_ch}'");
            }
            (start_ch..=end_ch).map(|c| c.to_string()).collect()
        };

        tokens.push(SegmentToken::Choices(choices));
        last_end = m.end();
    }

    if last_end < pattern.len() {
        tokens.push(SegmentToken::Literal(pattern[last_end..].to_string()));
    }

    Ok(tokens)
}

fn expand_recursive(
    tokens: &[SegmentToken],
    idx: usize,
    buf: &mut String,
    out: &mut Vec<String>,
) {
    if out.len() >= MAX_BATCH_URLS {
        return;
    }
    if idx == tokens.len() {
        out.push(buf.clone());
        return;
    }

    let orig_len = buf.len();
    match &tokens[idx] {
        SegmentToken::Literal(lit) => {
            buf.push_str(lit);
            expand_recursive(tokens, idx + 1, buf, out);
            buf.truncate(orig_len);
        }
        SegmentToken::Choices(choices) => {
            for choice in choices {
                if out.len() >= MAX_BATCH_URLS {
                    break;
                }
                buf.push_str(choice);
                expand_recursive(tokens, idx + 1, buf, out);
                buf.truncate(orig_len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
