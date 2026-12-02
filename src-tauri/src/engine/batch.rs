use crate::engine::probe::{filename_from_url, sanitize_filename};
use crate::models::{BatchExpandRequest, BatchPreviewItem, DownloadCategory};
use anyhow::{bail, Context, Result};
use regex::Regex;
use std::collections::HashSet;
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
}
