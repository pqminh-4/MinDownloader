use crate::models::MediaEpisodeChapter;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SrtCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    // Supports both SRT `HH:MM:SS,mmm` and WebVTT `HH:MM:SS.mmm` or `MM:SS.mmm`
    let clean = raw.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    let (h, m, s_ms) = match parts.as_slice() {
        [hh, mm, rest] => (hh.parse::<u64>().ok()?, mm.parse::<u64>().ok()?, *rest),
        [mm, rest] => (0, mm.parse::<u64>().ok()?, *rest),
        _ => return None,
    };
    let (s_str, ms_str) = match s_ms.split_once('.') {
        Some((s, ms)) => (s, ms),
        None => (s_ms, "0"),
    };
    let secs: u64 = s_str.parse().ok()?;
    let mut ms_norm = ms_str.chars().take(3).collect::<String>();
    while ms_norm.len() < 3 {
        ms_norm.push('0');
    }
    let millis: u64 = ms_norm.parse().ok()?;
    Some(h * 3_600_000 + m * 60_000 + secs * 1_000 + millis)
}

pub fn format_srt_timestamp(ms: u64) -> String {
    let h = ms / 3_600_000;
    let rem_h = ms % 3_600_000;
    let m = rem_h / 60_000;
    let rem_m = rem_h % 60_000;
    let s = rem_m / 1_000;
    let millis = rem_m % 1_000;
    format!("{h:02}:{m:02}:{s:02},{millis:03}")
}

/// Parses `.srt` or `.vtt` subtitle text into normalized chronological cues.
pub fn parse_subtitle_cues(raw: &str) -> Vec<SrtCue> {
    let normalized = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in normalized.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(trimmed);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }

    let mut cues = Vec::new();
    for block in blocks {
        // Filter out multi-line WebVTT header/comment/style/region blocks completely
        if let Some(first) = block.first().copied() {
            if first.starts_with("WEBVTT")
                || first.starts_with("NOTE")
                || first.starts_with("STYLE")
                || first.starts_with("REGION")
            {
                continue;
            }
        }

        let mut lines = block.into_iter().peekable();

        let Some(first) = lines.peek().copied() else {
            continue;
        };

        // Optional numeric cue index line
        if !first.contains("-->") {
            lines.next();
        }
        let Some(timing_line) = lines.next() else {
            continue;
        };
        let Some((left, right)) = timing_line.split_once("-->") else {
            continue;
        };
        // Strip optional WebVTT cue settings after timestamp (e.g. `00:01:02.000 line:85%`)
        let right_ts = right.split_whitespace().next().unwrap_or("");
        let (Some(start_ms), Some(end_ms)) = (parse_timestamp_ms(left), parse_timestamp_ms(right_ts))
        else {
            continue;
        };

        let text = lines.collect::<Vec<&str>>().join("\n").trim().to_string();
        if !text.is_empty() && end_ms >= start_ms {
            cues.push(SrtCue {
                start_ms,
                end_ms,
                text,
            });
        }
    }

    cues.sort_by_key(|c| (c.start_ms, c.end_ms));
    cues
}

pub fn serialize_srt_cues(cues: &[SrtCue]) -> String {
    let mut out = String::with_capacity(cues.len() * 64);
    for (idx, cue) in cues.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            format_srt_timestamp(cue.start_ms),
            format_srt_timestamp(cue.end_ms),
            cue.text
        ));
    }
    out
}

/// Merges a primary subtitle track (e.g. Vietnamese) and secondary subtitle track (e.g. Chinese)
/// into a clean bilingual `.srt` file (Vietnamese line on top, Chinese line underneath).
pub fn merge_bilingual_srt(primary_raw: &str, secondary_raw: &str) -> String {
    let primary = parse_subtitle_cues(primary_raw);
    let secondary = parse_subtitle_cues(secondary_raw);

    if primary.is_empty() {
        return serialize_srt_cues(&secondary);
    }
    if secondary.is_empty() {
        return serialize_srt_cues(&primary);
    }

    let mut used_sec = vec![false; secondary.len()];
    let mut merged: Vec<SrtCue> = Vec::with_capacity(primary.len() + secondary.len() / 4);
    let mut sec_cursor = 0usize;

    for p in &primary {
        while sec_cursor < secondary.len() && secondary[sec_cursor].end_ms + 600 < p.start_ms {
            sec_cursor += 1;
        }

        // Support N-to-M alignment: collect ALL secondary cues significantly overlapping this primary cue
        let mut matched_indices: Vec<usize> = Vec::new();
        let mut fallback_best: Option<(usize, i64)> = None;

        for idx in sec_cursor..secondary.len() {
            let s = &secondary[idx];
            if s.start_ms > p.end_ms + 600 {
                break;
            }
            if used_sec[idx] {
                continue;
            }

            let overlap_start = p.start_ms.max(s.start_ms);
            let overlap_end = p.end_ms.min(s.end_ms);
            let overlap = overlap_end as i64 - overlap_start as i64;
            let start_diff = (p.start_ms as i64 - s.start_ms as i64).abs();
            let s_dur = (s.end_ms.saturating_sub(s.start_ms)).max(1) as i64;

            if overlap >= 180 && overlap * 2 >= s_dur.min(800) {
                matched_indices.push(idx);
            } else if overlap >= 180 || start_diff <= 550 {
                let score = overlap * 2 - start_diff;
                if fallback_best.map(|(_, bs)| score > bs).unwrap_or(true) {
                    fallback_best = Some((idx, score));
                }
            }
        }

        if matched_indices.is_empty() {
            if let Some((idx, _)) = fallback_best {
                matched_indices.push(idx);
            }
        }

        if !matched_indices.is_empty() {
            let mut min_start = p.start_ms;
            let mut max_end = p.end_ms;
            let mut sec_parts = Vec::with_capacity(matched_indices.len());
            for idx in matched_indices {
                used_sec[idx] = true;
                let s = &secondary[idx];
                min_start = min_start.min(s.start_ms);
                max_end = max_end.max(s.end_ms);
                if s.text != p.text && !sec_parts.iter().any(|prev| prev == &s.text) {
                    sec_parts.push(s.text.clone());
                }
            }
            let combined_text = if sec_parts.is_empty() {
                p.text.clone()
            } else {
                format!("{}\n{}", p.text, sec_parts.join(" "))
            };
            merged.push(SrtCue {
                start_ms: min_start,
                end_ms: max_end,
                text: combined_text,
            });
        } else {
            merged.push(p.clone());
        }
    }

    for (idx, s) in secondary.into_iter().enumerate() {
        if !used_sec[idx] {
            merged.push(s);
        }
    }

    merged.sort_by_key(|c| (c.start_ms, c.end_ms));
    serialize_srt_cues(&merged)
}

fn escape_ffmetadata(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '=' | ';' | '#' | '\\' | '\n' => {
                out.push('\\');
                out.push(ch);
            }
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Builds an FFmpeg `;FFMETADATA1` file embedding stream title and episode chapters.
pub fn build_ffmpeg_chapters_metadata(title: &str, chapters: &[MediaEpisodeChapter]) -> String {
    let mut out = String::from(";FFMETADATA1\n");
    if !title.trim().is_empty() {
        out.push_str(&format!("title={}\n", escape_ffmetadata(title.trim())));
    }

    for ch in chapters {
        if ch.duration_seconds <= 0.0 {
            continue;
        }
        let start_ms = (ch.start_seconds.max(0.0) * 1000.0).round() as u64;
        let end_ms = ((ch.start_seconds + ch.duration_seconds).max(0.0) * 1000.0).round() as u64;
        if end_ms <= start_ms {
            continue;
        }
        out.push_str("\n[CHAPTER]\nTIMEBASE=1/1000\n");
        out.push_str(&format!("START={start_ms}\nEND={end_ms}\n"));
        out.push_str(&format!("title={}\n", escape_ffmetadata(&ch.title)));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_bilingual_srt_aligns_vi_and_zh_cues() {
        let vi = "\u{feff}1\n00:00:01,000 --> 00:00:03,500\nXin chào đạo hữu!\n\n2\n00:00:05,000 --> 00:00:07,000\nHôm nay tu luyện thế nào?\n";
        let zh = "1\n00:00:01,120 --> 00:00:03,450\n道友你好！\n\n2\n00:00:05,050 --> 00:00:07,100\n今天修炼得如何？\n";

        let merged = merge_bilingual_srt(vi, zh);
        assert!(merged.contains("Xin chào đạo hữu!\n道友你好！"));
        assert!(merged.contains("Hôm nay tu luyện thế nào?\n今天修炼得如何？"));
    }

    #[test]
    fn test_build_ffmpeg_chapters_metadata() {
        let chapters = vec![
            MediaEpisodeChapter {
                number: 1,
                title: "Tập 1".to_string(),
                start_seconds: 0.0,
                duration_seconds: 90.766,
            },
            MediaEpisodeChapter {
                number: 2,
                title: "Tập 2".to_string(),
                start_seconds: 90.766,
                duration_seconds: 92.323,
            },
        ];
        let meta = build_ffmpeg_chapters_metadata("Ai Cho Kẻ Mù Chữ Này Tu Tiên", &chapters);
        assert!(meta.starts_with(";FFMETADATA1"));
        assert!(meta.contains("START=0\nEND=90766\ntitle=Tập 1"));
        assert!(meta.contains("START=90766\nEND=183089\ntitle=Tập 2"));
    }
}
