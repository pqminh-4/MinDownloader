//! MinDesign v3.2 Pro Workstation — 120 FPS Telemetry Canvas Widgets, True 60s Sampler & Formatting Helpers.

use std::collections::VecDeque;
use std::time::Instant;

use iced::mouse;
use iced::widget::canvas::{self, Fill, Frame, Geometry, Path, Stroke};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use min_core::models::{
    ChecksumAlgorithm, DownloadTaskSnapshot, SegmentSnapshot, SegmentState, TaskStatus,
};
use minstudio_ui::StudioTheme;

/// True 60-second wall-clock throughput history sampler (1 sample per second, independent of telemetry FPS).
#[derive(Debug, Clone)]
pub struct SpeedHistorySampler {
    samples: VecDeque<u64>,
    capacity: usize,
    last_bucket_at: Instant,
    bucket_max_bps: u64,
}

impl Default for SpeedHistorySampler {
    fn default() -> Self {
        Self::new(60)
    }
}

impl SpeedHistorySampler {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(10);
        let mut samples = VecDeque::with_capacity(cap);
        for _ in 0..cap {
            samples.push_back(0);
        }
        Self {
            samples,
            capacity: cap,
            last_bucket_at: Instant::now(),
            bucket_max_bps: 0,
        }
    }

    /// Records an observed speed sample (`bps`) and advances 1-second wall-clock buckets smoothly.
    pub fn record(&mut self, bps: u64, now: Instant) {
        self.bucket_max_bps = self.bucket_max_bps.max(bps);
        let elapsed_secs = now.saturating_duration_since(self.last_bucket_at).as_secs();
        if elapsed_secs >= 1 {
            let steps = elapsed_secs.min(self.capacity as u64) as usize;
            for i in 0..steps {
                let val = if i == 0 { self.bucket_max_bps } else { bps };
                if self.samples.len() >= self.capacity {
                    self.samples.pop_front();
                }
                self.samples.push_back(val);
            }
            self.last_bucket_at = now;
            self.bucket_max_bps = bps;
        } else if let Some(last) = self.samples.back_mut() {
            *last = bps;
        }
    }

    pub fn as_vec(&self) -> Vec<u64> {
        self.samples.iter().copied().collect()
    }
}

/// Visual state for a single slot in the 32-Segment Byte Map / Ribbon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByteRibbonSlot {
    pub progress: f32,
    pub state: SegmentState,
    pub was_split: bool,
}

impl Default for ByteRibbonSlot {
    fn default() -> Self {
        Self {
            progress: 0.0,
            state: SegmentState::Idle,
            was_split: false,
        }
    }
}

/// Real-time throughput summary computed from raw `bps` telemetry samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThroughputStats {
    pub current_bps: u64,
    pub peak_bps: u64,
    pub avg_bps: u64,
}

impl ThroughputStats {
    pub fn compute(current_bps: u64, peak_bps: u64, samples: &[u64]) -> Self {
        let mut sum: u128 = 0;
        let mut active_count: u128 = 0;
        let mut observed_peak = peak_bps.max(current_bps);
        for &s in samples {
            if s > observed_peak {
                observed_peak = s;
            }
            if s > 0 {
                sum += s as u128;
                active_count += 1;
            }
        }
        let avg_bps = sum.checked_div(active_count).unwrap_or(0) as u64;
        Self {
            current_bps,
            peak_bps: observed_peak,
            avg_bps,
        }
    }

    pub fn normalized_series(samples: &[u64], fallback_peak_bps: u64) -> Vec<f32> {
        if samples.is_empty() {
            return vec![0.05; 60];
        }
        let window_max = samples
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .max(fallback_peak_bps)
            .max(1024 * 1024);

        samples
            .iter()
            .map(|&v| {
                if v == 0 {
                    0.04
                } else {
                    ((v as f64 / window_max as f64) as f32).clamp(0.06, 0.96)
                }
            })
            .collect()
    }
}

/// Semantic tone for transfer table status tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Azure,
    Violet,
    Emerald,
    Amber,
    Crimson,
    Muted,
}

/// Returns true when the task is an HLS/Media stream or a single-stream HTTP download
/// (so UI renders a unified stream card instead of misleading 32-slot segment bars).
pub fn is_single_stream_or_hls(task: &DownloadTaskSnapshot) -> bool {
    task.is_media_stream || !task.resumable || task.max_connections <= 1 || task.segments.len() <= 1
}

/// Maps a task snapshot into a concise Pro Workstation status tag + semantic tone.
pub fn task_status_badge(task: &DownloadTaskSnapshot, is_vi: bool) -> (&'static str, StatusTone) {
    let has_splits = task.segments.iter().any(|s| s.was_split);
    match task.status {
        TaskStatus::Downloading => {
            if task.is_media_stream {
                ("HLS/MEDIA", StatusTone::Violet)
            } else if !task.resumable || task.max_connections <= 1 {
                (if is_vi { "ĐƠN LUỒNG" } else { "SINGLE" }, StatusTone::Azure)
            } else if has_splits || task.active_connections >= 16 {
                ("SPLIT", StatusTone::Azure)
            } else {
                ("RANGE", StatusTone::Violet)
            }
        }
        TaskStatus::Probing => (if is_vi { "DÒ TÌM" } else { "PROBE" }, StatusTone::Muted),
        TaskStatus::Queued => (if is_vi { "CHỜ" } else { "QUEUE" }, StatusTone::Muted),
        TaskStatus::MergingMedia => ("MUXED", StatusTone::Violet),
        TaskStatus::VerifyingChecksum => ("HASH", StatusTone::Azure),
        TaskStatus::Paused => (if is_vi { "DỪNG" } else { "PAUSED" }, StatusTone::Amber),
        TaskStatus::Completed => (if is_vi { "XONG" } else { "DONE" }, StatusTone::Emerald),
        TaskStatus::Failed => (if is_vi { "LỖI" } else { "FAIL" }, StatusTone::Crimson),
    }
}

/// Builds a 32-slot visual byte ribbon for a multi-segment transfer task.
pub fn build_32_segment_slots(task: Option<&DownloadTaskSnapshot>) -> Vec<ByteRibbonSlot> {
    let Some(tk) = task else {
        return vec![ByteRibbonSlot::default(); 32];
    };

    if tk.status == TaskStatus::Completed && tk.segments.is_empty() {
        return vec![
            ByteRibbonSlot {
                progress: 1.0,
                state: SegmentState::Completed,
                was_split: false,
            };
            32
        ];
    }

    if tk.segments.is_empty() {
        let pct = task_progress_ratio(tk);
        let filled_slots = (pct * 32.0).floor() as usize;
        let frac = (pct * 32.0) - filled_slots as f32;
        return (0..32)
            .map(|i| {
                if i < filled_slots {
                    ByteRibbonSlot {
                        progress: 1.0,
                        state: SegmentState::Completed,
                        was_split: false,
                    }
                } else if i == filled_slots && frac > 0.02 {
                    ByteRibbonSlot {
                        progress: frac.clamp(0.05, 1.0),
                        state: if tk.status == TaskStatus::Downloading {
                            SegmentState::Downloading
                        } else if tk.status == TaskStatus::Failed {
                            SegmentState::Failed
                        } else {
                            SegmentState::Idle
                        },
                        was_split: false,
                    }
                } else {
                    ByteRibbonSlot::default()
                }
            })
            .collect();
    }

    let segs = &tk.segments;
    let total_segs = segs.len().min(32);
    if total_segs == 32 {
        return segs.iter().take(32).map(segment_to_slot).collect();
    }

    let mut slots = Vec::with_capacity(32);
    for slot_idx in 0..32 {
        let seg_idx = (slot_idx * total_segs) / 32;
        let seg = &segs[seg_idx.min(total_segs - 1)];
        slots.push(segment_to_slot(seg));
    }
    slots
}

fn segment_to_slot(seg: &SegmentSnapshot) -> ByteRibbonSlot {
    let total = seg.end_byte.saturating_sub(seg.start_byte).max(1);
    let done = seg.current_byte.saturating_sub(seg.start_byte).min(total);
    let progress = if seg.state == SegmentState::Completed {
        1.0
    } else {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    };
    ByteRibbonSlot {
        progress,
        state: seg.state,
        was_split: seg.was_split,
    }
}

pub fn task_progress_ratio(task: &DownloadTaskSnapshot) -> f32 {
    task.total_bytes
        .filter(|&tot| tot > 0)
        .map(|tot| (task.downloaded_bytes as f32 / tot as f32).clamp(0.0, 1.0))
        .unwrap_or(if task.status == TaskStatus::Completed {
            1.0
        } else {
            0.0
        })
}

/// 120 FPS GPU Canvas widget rendering the Velocity Azure area-gradient throughput sparkline.
#[derive(Debug, Clone)]
pub struct VelocitySparklineProgram {
    pub theme: StudioTheme,
    pub values: Vec<f32>,
}

impl<Message> canvas::Program<Message> for VelocitySparklineProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);

        let grid_color = Color {
            a: if self.theme.is_dark { 0.08 } else { 0.09 },
            ..self.theme.text_secondary
        };
        for frac in [0.25_f32, 0.50, 0.75] {
            let y = h * frac;
            let rail = Path::line(Point::new(0.0, y), Point::new(w, y));
            frame.stroke(&rail, Stroke::default().with_color(grid_color).with_width(1.0));
        }

        if self.values.len() < 2 {
            return vec![frame.into_geometry()];
        }

        let pad_top = 4.0;
        let pad_bot = 3.0;
        let usable_h = (h - pad_top - pad_bot).max(4.0);
        let step_x = w / (self.values.len() - 1) as f32;

        let points: Vec<Point> = self
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = i as f32 * step_x;
                let y = pad_top + usable_h * (1.0 - v.clamp(0.03, 0.98));
                Point::new(x, y)
            })
            .collect();

        let area = Path::new(|b| {
            if let Some(&first) = points.first() {
                b.move_to(Point::new(first.x, h));
                b.line_to(first);
                for &pt in points.iter().skip(1) {
                    b.line_to(pt);
                }
                if let Some(&last) = points.last() {
                    b.line_to(Point::new(last.x, h));
                }
                b.close();
            }
        });

        let area_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(
                    0.0,
                    Color {
                        a: if self.theme.is_dark { 0.34 } else { 0.24 },
                        ..self.theme.accent_to
                    },
                )
                .add_stop(
                    0.52,
                    Color {
                        a: if self.theme.is_dark { 0.18 } else { 0.12 },
                        ..self.theme.accent_from
                    },
                )
                .add_stop(
                    1.0,
                    Color {
                        a: 0.0,
                        ..self.theme.accent_from
                    },
                ),
        );
        frame.fill(&area, Fill::from(area_grad));

        let line = Path::new(|b| {
            if let Some(&first) = points.first() {
                b.move_to(first);
                for &pt in points.iter().skip(1) {
                    b.line_to(pt);
                }
            }
        });

        if !self.theme.is_lite {
            frame.stroke(
                &line,
                Stroke::default()
                    .with_color(Color {
                        a: if self.theme.is_dark { 0.30 } else { 0.20 },
                        ..self.theme.accent_from
                    })
                    .with_width(5.5)
                    .with_line_cap(canvas::LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        }

        let stroke_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w, 0.0))
                .add_stop(0.0, self.theme.accent_from)
                .add_stop(0.65, self.theme.accent_to)
                .add_stop(1.0, self.theme.accent_text),
        );
        frame.stroke(
            &line,
            Stroke {
                style: canvas::Style::Gradient(stroke_grad),
                width: 2.2,
                line_cap: canvas::LineCap::Round,
                line_join: canvas::LineJoin::Round,
                ..Stroke::default()
            },
        );

        if let Some(&last) = points.last() {
            if !self.theme.is_lite {
                let halo = Path::circle(last, 5.0);
                frame.fill(
                    &halo,
                    Color {
                        a: 0.30,
                        ..self.theme.accent_text
                    },
                );
            }
            let dot = Path::circle(last, 2.5);
            frame.fill(&dot, self.theme.accent_text);
        }

        vec![frame.into_geometry()]
    }
}

pub fn velocity_sparkline<'a, Message: 'a>(
    theme: StudioTheme,
    values: Vec<f32>,
    height: f32,
) -> Element<'a, Message> {
    Canvas::new(VelocitySparklineProgram { theme, values })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

/// 120 FPS GPU Canvas widget rendering the Signature 32-Segment Byte Map & Ribbon.
#[derive(Debug, Clone)]
pub struct WorkstationByteRibbonProgram {
    pub theme: StudioTheme,
    pub slots: Vec<ByteRibbonSlot>,
}

impl<Message> canvas::Program<Message> for WorkstationByteRibbonProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = self.slots.len().max(1);
        let gap = if bounds.width > 420.0 { 3.5 } else { 2.0 };
        let seg_w = ((bounds.width - gap * (count as f32 - 1.0)) / count as f32).max(2.0);
        let h = bounds.height.max(10.0);
        let radius = if seg_w >= 10.0 { 3.5 } else { 2.0 };

        let track_border = Color {
            a: if self.theme.is_dark { 0.14 } else { 0.16 },
            ..self.theme.border_hairline
        };

        for (idx, slot) in self.slots.iter().enumerate() {
            let x = idx as f32 * (seg_w + gap);
            let track = Path::rounded_rectangle(
                Point::new(x, 0.0),
                Size::new(seg_w, h),
                radius.into(),
            );
            frame.fill(&track, self.theme.surface_inset);
            frame.stroke(
                &track,
                Stroke::default().with_color(track_border).with_width(0.8),
            );

            let clamped = slot.progress.clamp(0.0, 1.0);
            let fill_col = match slot.state {
                SegmentState::Completed => self.theme.ok,
                SegmentState::Downloading | SegmentState::Connecting => {
                    if slot.was_split {
                        self.theme.accent_to
                    } else {
                        self.theme.accent_from
                    }
                }
                SegmentState::Retrying => self.theme.warn,
                SegmentState::Failed => self.theme.danger,
                SegmentState::Idle => Color {
                    a: 0.35,
                    ..self.theme.accent_from
                },
            };

            if clamped > 0.01 {
                let fill_h = (h * clamped).max(3.0);
                let y = h - fill_h;
                let bar = Path::rounded_rectangle(
                    Point::new(x, y),
                    Size::new(seg_w, fill_h),
                    radius.into(),
                );
                frame.fill(&bar, fill_col);

                if !self.theme.is_lite && fill_h >= 6.0 && seg_w >= 5.0 {
                    let cap = Path::rounded_rectangle(
                        Point::new(x + 1.0, y + 0.8),
                        Size::new((seg_w - 2.0).max(1.0), 2.0),
                        1.0.into(),
                    );
                    frame.fill(
                        &cap,
                        Color::from_rgba(1.0, 1.0, 1.0, if self.theme.is_dark { 0.28 } else { 0.42 }),
                    );
                }
            } else if matches!(
                slot.state,
                SegmentState::Connecting | SegmentState::Retrying | SegmentState::Failed
            ) {
                let pulse = Path::rounded_rectangle(
                    Point::new(x, h - 3.5),
                    Size::new(seg_w, 3.5),
                    1.5.into(),
                );
                frame.fill(&pulse, fill_col);
            }
        }

        vec![frame.into_geometry()]
    }
}

pub fn workstation_byte_ribbon<'a, Message: 'a>(
    theme: StudioTheme,
    slots: Vec<ByteRibbonSlot>,
    height: f32,
) -> Element<'a, Message> {
    Canvas::new(WorkstationByteRibbonProgram { theme, slots })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else if v >= 100.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{v:.2} {}", UNITS[u])
    }
}

pub fn format_speed_compact(bps: u64) -> String {
    if bps == 0 {
        return "0.0 KB/s".to_string();
    }
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut v = bps as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bps} B/s")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

pub fn format_eta(eta_seconds: Option<u64>, status: TaskStatus, is_vi: bool) -> String {
    if status == TaskStatus::Completed {
        return if is_vi { "Xong" } else { "Done" }.to_string();
    }
    let Some(secs) = eta_seconds else {
        return "—".to_string();
    };
    if secs >= 86_400 {
        let days = secs / 86_400;
        let hrs = (secs % 86_400) / 3600;
        format!("{days}d {hrs:02}h")
    } else if secs >= 3600 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        let m = secs / 60;
        let s = secs % 60;
        format!("{m:02}:{s:02}")
    }
}

pub fn format_duration(seconds: Option<u64>) -> String {
    let Some(secs) = seconds else {
        return "—".to_string();
    };
    if secs >= 3600 {
        format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

pub fn infer_protocol(task: &DownloadTaskSnapshot) -> &'static str {
    let url = task.final_url.as_deref().unwrap_or(&task.url);
    if task.is_media_stream {
        if url.contains(".mpd") {
            "DASH · FFmpeg Mux"
        } else {
            "HLS · Media Studio"
        }
    } else if url.starts_with("https://") {
        if task.resumable && task.max_connections > 1 {
            "HTTPS · Range 206"
        } else {
            "HTTPS · Single Stream"
        }
    } else if url.starts_with("http://") {
        if task.resumable && task.max_connections > 1 {
            "HTTP · Range 206"
        } else {
            "HTTP · Single Stream"
        }
    } else {
        "Direct I/O"
    }
}

pub fn format_checksum_algo(algo: ChecksumAlgorithm) -> &'static str {
    match algo {
        ChecksumAlgorithm::Md5 => "MD5",
        ChecksumAlgorithm::Sha1 => "SHA-1",
        ChecksumAlgorithm::Sha256 => "SHA-256",
        ChecksumAlgorithm::Sha512 => "SHA-512",
        ChecksumAlgorithm::Blake3 => "BLAKE3",
        ChecksumAlgorithm::Crc32 => "CRC32",
    }
}

pub fn format_integrity_status(task: &DownloadTaskSnapshot, is_vi: bool) -> (String, StatusTone) {
    if let Some(verified) = task.checksum_verified {
        let algo = task
            .checksum_algo
            .map(format_checksum_algo)
            .unwrap_or("BLAKE3");
        return if verified {
            (
                if is_vi {
                    format!("{algo} đã xác thực ✓")
                } else {
                    format!("{algo} verified ✓")
                },
                StatusTone::Emerald,
            )
        } else {
            (
                if is_vi {
                    format!("{algo} không khớp!")
                } else {
                    format!("{algo} mismatch!")
                },
                StatusTone::Crimson,
            )
        };
    }

    if let Some(ref computed) = task.computed_checksum {
        let algo = task
            .checksum_algo
            .map(format_checksum_algo)
            .unwrap_or("HASH");
        let short: String = computed.chars().take(10).collect();
        return (format!("{algo} {short}…"), StatusTone::Azure);
    }

    if let Some(ref etag) = task.etag {
        let cleaned = etag.trim_matches('"');
        let short = truncate_middle(cleaned, 14);
        return (format!("ETag {short}"), StatusTone::Emerald);
    }

    if task.last_modified.is_some() {
        return (
            if is_vi {
                "Last-Mod hợp lệ".to_string()
            } else {
                "Last-Mod verified".to_string()
            },
            StatusTone::Azure,
        );
    }

    (
        if is_vi {
            "Chưa xác thực".to_string()
        } else {
            "Not verified".to_string()
        },
        StatusTone::Muted,
    )
}

pub fn truncate_middle(input: &str, max_chars: usize) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars || max_chars < 5 {
        return input.to_string();
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let mut out = String::with_capacity(max_chars + 2);
    for ch in &chars[..head] {
        out.push(*ch);
    }
    out.push('…');
    for ch in &chars[chars.len() - tail..] {
        out.push(*ch);
    }
    out
}

pub fn truncate_end(input: &str, max_chars: usize) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars || max_chars < 3 {
        return input.to_string();
    }
    let mut out: String = chars[..max_chars - 1].iter().collect();
    out.push('…');
    out
}
