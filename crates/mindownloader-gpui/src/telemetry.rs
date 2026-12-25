//! Real-time GPU Telemetry Canvas Charts (`SpeedometerArc`, `SpeedSparkline`, `SegmentRibbon`),
//! 60-second wall-clock sampler, and Velocity Azure formatting utilities for MinDownloader GPUI v4.

use std::collections::VecDeque;
use std::time::Instant;

use min_core::models::{
    ChecksumAlgorithm, DownloadCategory, DownloadTaskSnapshot, SegmentSnapshot, SegmentState,
    TaskStatus,
};
use minstudio_gpui::{
    AetherTheme, PillTone,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Rgba, Styled, canvas, div, fill,
        point, px, size,
        component::StyledExt,
    },
};

/// True 60-second wall-clock throughput history sampler (1 bucket per second).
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

    #[cfg(test)]
    pub fn seed_samples(&mut self, values: &[u64]) {
        self.samples.clear();
        let take = values.len().min(self.capacity);
        let pad = self.capacity.saturating_sub(take);
        for _ in 0..pad {
            self.samples.push_back(0);
        }
        for &v in &values[values.len().saturating_sub(take)..] {
            self.samples.push_back(v);
        }
        self.last_bucket_at = Instant::now();
        self.bucket_max_bps = values.last().copied().unwrap_or(0);
    }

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
            return vec![0.04; 60];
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

/// Visual state for a single slot in the 32-Segment Byte Map (`SegmentRibbon`).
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

/// Computes radial needle angle & normalized fill ratio `[0.0..=1.0]` for `SpeedometerArc`.
/// Scale dynamically adapts to the observed peak (at least 10 MB/s, stepping to 25 / 50 / 100 / 250 / 500 MB/s).
pub fn speedometer_metrics(current_bps: u64, peak_bps: u64) -> (f32, u64, f32) {
    let reference = peak_bps.max(current_bps);
    let mb = 1024 * 1024;
    let scale_max_bps = if reference <= 10 * mb {
        10 * mb
    } else if reference <= 25 * mb {
        25 * mb
    } else if reference <= 50 * mb {
        50 * mb
    } else if reference <= 100 * mb {
        100 * mb
    } else if reference <= 250 * mb {
        250 * mb
    } else {
        (reference as f64 * 1.25) as u64
    };
    let ratio = (current_bps as f64 / scale_max_bps.max(1) as f64).clamp(0.0, 1.0) as f32;
    // Sweep 220 degrees from 160° (bottom-left) clockwise to 380° (bottom-right), matching canvas
    let start_deg = 160.0_f32;
    let sweep_deg = 220.0_f32;
    let angle_rad = (start_deg + sweep_deg * ratio).to_radians();
    (ratio, scale_max_bps, angle_rad)
}

fn lerp_hsla(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let ra = a.to_rgb();
    let rb = b.to_rgb();
    Hsla::from(Rgba {
        r: ra.r + (rb.r - ra.r) * t,
        g: ra.g + (rb.g - ra.g) * t,
        b: ra.b + (rb.b - ra.b) * t,
        a: ra.a + (rb.a - ra.a) * t,
    })
}

/// Returns true when the task is an HLS/Media stream or single-stream download (auto-merged ribbon).
pub fn is_single_stream_or_hls(task: &DownloadTaskSnapshot) -> bool {
    task.is_media_stream
        || !task.resumable
        || task.max_connections <= 1
        || (task.status == TaskStatus::Downloading && task.segments.len() == 1)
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

/// Renders **`SpeedometerArc`**: a lush, thick radial Velocity Azure (`#0EA5E9`) → Violet (`#A855F7`)
/// → Mint (`#10B981`) arc gauge on a real GPUI `canvas` with a bold tabular-nums MB/s digital center readout.
pub fn render_speedometer_arc(
    theme: AetherTheme,
    current_bps: u64,
    peak_bps: u64,
    height_px: f32,
    is_vi: bool,
) -> impl IntoElement {
    let (ratio, scale_max_bps, needle_rad) = speedometer_metrics(current_bps, peak_bps);
    let (num_str, unit_str) = format_speed_parts(current_bps);
    let peak_label = if peak_bps > 0 {
        format!(
            "{unit_str} · {} {}",
            if is_vi { "Đỉnh" } else { "Peak" },
            format_speed_compact(peak_bps)
        )
    } else {
        format!("{unit_str} · MAX {}", format_speed_compact(scale_max_bps))
    };

    div()
        .relative()
        .w_full()
        .h(px(height_px))
        .child(
            canvas(
                |_bounds, _window, _cx| {},
                move |bounds, _state, window, _cx| {
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    if w < 30.0 || h < 30.0 {
                        return;
                    }
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let cx_p = ox + w * 0.5;
                    let cy_p = oy + h * 0.62;
                    let radius = (w * 0.38).min(h * 0.48).max(24.0);
                    let stroke = (radius * 0.20).clamp(8.0, 12.0);

                    let steps = 110usize;
                    let start_deg = 160.0_f32;
                    let sweep_deg = 220.0_f32;
                    let lit_steps = if current_bps > 0 {
                        ((ratio.max(0.06)) * steps as f32).round() as usize
                    } else {
                        0
                    };

                    // 1. Background track arc
                    let track_col = theme
                        .border_hairline
                        .opacity(if theme.is_dark { 0.48 } else { 0.35 });
                    for i in 0..=steps {
                        let frac = i as f32 / steps as f32;
                        let rad = (start_deg + sweep_deg * frac).to_radians();
                        let x = cx_p + rad.cos() * radius;
                        let y = cy_p + rad.sin() * radius;
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(x - stroke * 0.5), px(y - stroke * 0.5)),
                                    size(px(stroke), px(stroke)),
                                ),
                                track_col,
                            )
                            .corner_radii(px(stroke * 0.5)),
                        );
                    }

                    // 2. Soft ambient glow + thick Velocity Azure -> Violet -> Mint active arc
                    for i in 0..lit_steps.min(steps + 1) {
                        let frac = i as f32 / steps as f32;
                        let rad = (start_deg + sweep_deg * frac).to_radians();
                        let x = cx_p + rad.cos() * radius;
                        let y = cy_p + rad.sin() * radius;

                        let col = if frac < 0.55 {
                            lerp_hsla(theme.accent_from, theme.accent_to, frac / 0.55)
                        } else {
                            lerp_hsla(theme.accent_to, theme.ok, (frac - 0.55) / 0.45)
                        };

                        if !theme.is_lite && i % 3 == 0 {
                            let halo = stroke * 1.85;
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(px(x - halo * 0.5), px(y - halo * 0.5)),
                                        size(px(halo), px(halo)),
                                    ),
                                    col.opacity(0.16),
                                )
                                .corner_radii(px(halo * 0.5)),
                            );
                        }

                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(x - stroke * 0.5), px(y - stroke * 0.5)),
                                    size(px(stroke), px(stroke)),
                                ),
                                col,
                            )
                            .corner_radii(px(stroke * 0.5)),
                        );
                    }

                    // 3. Active luminous tip marker
                    if current_bps > 0 {
                        let tip_rad = if ratio >= 0.06 {
                            needle_rad
                        } else {
                            (start_deg + sweep_deg * 0.06).to_radians()
                        };
                        let tip_x = cx_p + tip_rad.cos() * radius;
                        let tip_y = cy_p + tip_rad.sin() * radius;
                        let tip_col = lerp_hsla(theme.accent_to, theme.ok, ratio);
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(tip_x - stroke * 0.75), px(tip_y - stroke * 0.75)),
                                    size(px(stroke * 1.5), px(stroke * 1.5)),
                                ),
                                tip_col.opacity(0.32),
                            )
                            .corner_radii(px(stroke * 0.75)),
                        );
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(px(tip_x - 3.5), px(tip_y - 3.5)),
                                    size(px(7.0), px(7.0)),
                                ),
                                theme.text_primary,
                            )
                            .corner_radii(px(3.5)),
                        );
                    }
                },
            )
            .size_full(),
        )
        // Centered Bold Digital Readout Overlay
        .child(
            div()
                .absolute()
                .inset_0()
                .pt(px(height_px * 0.34))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_0p5()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_bold()
                        .text_size(px(21.0))
                        .text_color(theme.text_primary)
                        .child(num_str),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(theme.accent_text)
                        .child(peak_label),
                ),
        )
}

/// Renders **`SpeedSparkline`**: smooth 60-second area/line throughput sparkline on a GPUI `canvas`.
pub fn render_speed_sparkline(
    theme: AetherTheme,
    values: Vec<f32>,
    height_px: f32,
) -> impl IntoElement {
    div().w_full().h(px(height_px)).child(
        canvas(
            |_bounds, _window, _cx| {},
            move |bounds, _state, window, _cx| {
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                if w < 16.0 || h < 12.0 {
                    return;
                }
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();

                // Subtle horizontal reference gridlines
                let grid_col = theme.border_hairline.opacity(0.35);
                for frac in [0.25_f32, 0.50, 0.75] {
                    let y = oy + h * frac;
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox), px(y)), size(px(w), px(1.0))),
                        grid_col,
                    ));
                }

                if values.len() < 2 {
                    return;
                }

                let pad_top = 4.0_f32;
                let pad_bot = 3.0_f32;
                let usable_h = (h - pad_top - pad_bot).max(6.0);
                let n = values.len();
                let step_x = w / (n - 1) as f32;

                let pts: Vec<(f32, f32)> = values
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        let x = ox + i as f32 * step_x;
                        let y = oy + pad_top + usable_h * (1.0 - v.clamp(0.03, 0.96));
                        (x, y)
                    })
                    .collect();

                // Translucent vertical area bars beneath the sparkline curve (Velocity Azure -> Violet)
                let col_w = (step_x + 0.8).max(1.5);
                for (i, &(x, y)) in pts.iter().enumerate() {
                    let t_frac = i as f32 / (n - 1) as f32;
                    let col = lerp_hsla(theme.accent_from, theme.accent_to, t_frac);
                    let bar_h = (oy + h - y).max(2.0);
                    window.paint_quad(fill(
                        Bounds::new(point(px(x), px(y)), size(px(col_w), px(bar_h))),
                        col.opacity(if theme.is_dark { 0.19 } else { 0.14 }),
                    ));
                }

                // Crisp Vector Stroke Polyline via GPUI PathBuilder
                let mut pb = PathBuilder::stroke(px(2.0));
                if let Some(&(fx, fy)) = pts.first() {
                    pb.move_to(point(px(fx), px(fy)));
                    for &(px_x, px_y) in pts.iter().skip(1) {
                        pb.line_to(point(px(px_x), px(px_y)));
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, theme.accent_from);
                    }
                }

                // Live terminal beacon dot at the rightmost sample
                if let Some(&(lx, ly)) = pts.last() {
                    if !theme.is_lite {
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(lx - 5.0), px(ly - 5.0)), size(px(10.0), px(10.0))),
                                theme.accent_to.opacity(0.32),
                            )
                            .corner_radii(px(5.0)),
                        );
                    }
                    window.paint_quad(
                        fill(
                            Bounds::new(point(px(lx - 2.5), px(ly - 2.5)), size(px(5.0), px(5.0))),
                            theme.accent_text,
                        )
                        .corner_radii(px(2.5)),
                    );
                }
            },
        )
        .size_full(),
    )
}

/// Renders **`SegmentRibbon`**: 32-slot multi-thread chunk map on GPUI `canvas`
/// (auto-merging into a unified Velocity Azure/Violet pipeline bar for single-stream/HLS).
pub fn render_segment_ribbon(
    theme: AetherTheme,
    task: Option<&DownloadTaskSnapshot>,
    height_px: f32,
) -> impl IntoElement {
    let single_or_hls = task.is_some_and(is_single_stream_or_hls);
    let unified_ratio = task.map(task_progress_ratio).unwrap_or(0.0);
    let is_media = task.is_some_and(|t| t.is_media_stream);
    let slots = build_32_segment_slots(task);

    div().w_full().h(px(height_px)).child(
        canvas(
            |_bounds, _window, _cx| {},
            move |bounds, _state, window, _cx| {
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                if w < 12.0 || h < 6.0 {
                    return;
                }
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();

                if single_or_hls {
                    // Auto-merged unified Single-Stream / HLS bar
                    let r = (h * 0.45).min(6.0);
                    window.paint_quad(
                        fill(
                            Bounds::new(point(px(ox), px(oy)), size(px(w), px(h))),
                            theme.inset_bg,
                        )
                        .corner_radii(px(r)),
                    );
                    let fill_w = (w * unified_ratio.clamp(0.0, 1.0)).max(if unified_ratio > 0.01 { 4.0 } else { 0.0 });
                    if fill_w > 0.0 {
                        let col = if is_media {
                            theme.accent_to
                        } else {
                            theme.accent_from
                        };
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(ox), px(oy)), size(px(fill_w), px(h))),
                                col,
                            )
                            .corner_radii(px(r)),
                        );
                    }
                    return;
                }

                let count = slots.len().max(1);
                let gap = if w > 360.0 { 4.0 } else { 2.5 };
                let seg_w = ((w - gap * (count - 1) as f32) / count as f32).max(2.5);
                let rad = if seg_w >= 8.0 { 4.5 } else { 2.5 };

                for (idx, slot) in slots.iter().enumerate() {
                    let x = ox + idx as f32 * (seg_w + gap);
                    let t_frac = idx as f32 / (count.saturating_sub(1).max(1)) as f32;
                    // Track slot background
                    window.paint_quad(
                        fill(
                            Bounds::new(point(px(x), px(oy)), size(px(seg_w), px(h))),
                            theme.inset_bg,
                        )
                        .corner_radii(px(rad)),
                    );

                    let fill_col = match slot.state {
                        SegmentState::Completed => {
                            lerp_hsla(theme.accent_to, theme.accent_from, t_frac)
                        }
                        SegmentState::Downloading | SegmentState::Connecting => {
                            if slot.was_split {
                                theme.accent_to
                            } else {
                                theme.accent_from
                            }
                        }
                        SegmentState::Retrying => theme.warn,
                        SegmentState::Failed => theme.danger,
                        SegmentState::Idle => theme.accent_from.opacity(0.28),
                    };

                    let clamped = slot.progress.clamp(0.0, 1.0);
                    if clamped > 0.01 {
                        let fill_w = (seg_w * clamped).max(3.5);
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(x), px(oy)), size(px(fill_w), px(h))),
                                fill_col,
                            )
                            .corner_radii(px(rad)),
                        );
                    } else if matches!(
                        slot.state,
                        SegmentState::Connecting | SegmentState::Retrying | SegmentState::Failed
                    ) {
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(x), px(oy)), size(px(3.5), px(h))),
                                fill_col,
                            )
                            .corner_radii(px(1.5)),
                        );
                    }
                }
            },
        )
        .size_full(),
    )
}

/// Compact Velocity Azure telemetry section label.
pub fn telemetry_label(theme: &AetherTheme, text: impl Into<String>) -> impl IntoElement {
    div()
        .font_family(FONT_DISPLAY)
        .text_size(px(10.0))
        .font_bold()
        .text_color(theme.text_muted)
        .child(text.into())
}

pub fn task_status_badge(task: &DownloadTaskSnapshot, is_vi: bool) -> (&'static str, PillTone) {
    let has_splits = task.segments.iter().any(|s| s.was_split);
    match task.status {
        TaskStatus::Downloading => {
            if task.is_media_stream {
                ("HLS/MEDIA", PillTone::Accent)
            } else if !task.resumable || task.max_connections <= 1 {
                (if is_vi { "ĐƠN LUỒNG" } else { "SINGLE" }, PillTone::Accent)
            } else if has_splits || task.active_connections >= 16 {
                ("SPLIT 32x", PillTone::Accent)
            } else {
                ("RANGE 206", PillTone::Accent)
            }
        }
        TaskStatus::Probing => (if is_vi { "DÒ TÌM" } else { "PROBE" }, PillTone::Neutral),
        TaskStatus::Queued => (if is_vi { "CHỜ" } else { "QUEUE" }, PillTone::Neutral),
        TaskStatus::MergingMedia => ("MUXING", PillTone::Accent),
        TaskStatus::VerifyingChecksum => ("HASHING", PillTone::Accent),
        TaskStatus::Paused => (if is_vi { "TẠM DỪNG" } else { "PAUSED" }, PillTone::Warn),
        TaskStatus::Completed => (if is_vi { "HOÀN TẤT" } else { "DONE" }, PillTone::Ok),
        TaskStatus::Failed => (if is_vi { "LỖI" } else { "FAILED" }, PillTone::Danger),
    }
}

pub fn is_active_status(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Probing
            | TaskStatus::Downloading
            | TaskStatus::MergingMedia
            | TaskStatus::VerifyingChecksum
    )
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

pub fn format_speed_parts(bps: u64) -> (String, &'static str) {
    if bps == 0 {
        return ("0.0".to_string(), "KB/s");
    }
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut v = bps as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        (format!("{bps}"), UNITS[0])
    } else {
        (format!("{v:.1}"), UNITS[u])
    }
}

pub fn extract_host(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| truncate_end(raw_url, 26))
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
        format!(
            "{:02}:{:02}:{:02}",
            secs / 3600,
            (secs % 3600) / 60,
            secs % 60
        )
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

pub fn format_timestamp_short(ms: i64) -> String {
    if ms <= 0 {
        return "—".to_string();
    }
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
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

pub fn category_label(cat: DownloadCategory, is_vi: bool) -> &'static str {
    match (cat, is_vi) {
        (DownloadCategory::Compressed, true) => "Tệp nén",
        (DownloadCategory::Compressed, false) => "Archives",
        (DownloadCategory::Programs, true) => "Phần mềm",
        (DownloadCategory::Programs, false) => "Programs",
        (DownloadCategory::Video, _) => "Video",
        (DownloadCategory::Music, true) => "Âm nhạc",
        (DownloadCategory::Music, false) => "Music",
        (DownloadCategory::Documents, true) => "Tài liệu",
        (DownloadCategory::Documents, false) => "Documents",
        (DownloadCategory::Other, true) => "Khác",
        (DownloadCategory::Other, false) => "Other",
    }
}

pub fn category_short_tag(cat: DownloadCategory) -> &'static str {
    match cat {
        DownloadCategory::Compressed => "ZIP",
        DownloadCategory::Programs => "APP",
        DownloadCategory::Video => "VID",
        DownloadCategory::Music => "AUD",
        DownloadCategory::Documents => "DOC",
        DownloadCategory::Other => "BIN",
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

pub fn format_integrity_status(task: &DownloadTaskSnapshot, is_vi: bool) -> (String, PillTone) {
    if let Some(verified) = task.checksum_verified {
        let algo = task
            .checksum_algo
            .map(format_checksum_algo)
            .unwrap_or("SHA-256");
        return if verified {
            (
                if is_vi {
                    format!("{algo} khớp ✓")
                } else {
                    format!("{algo} verified ✓")
                },
                PillTone::Ok,
            )
        } else {
            (
                if is_vi {
                    format!("{algo} không khớp!")
                } else {
                    format!("{algo} mismatch!")
                },
                PillTone::Danger,
            )
        };
    }

    if let Some(ref computed) = task.computed_checksum {
        let algo = task
            .checksum_algo
            .map(format_checksum_algo)
            .unwrap_or("HASH");
        let short: String = computed.chars().take(12).collect();
        return (format!("{algo} {short}…"), PillTone::Accent);
    }

    if let Some(ref etag) = task.etag {
        let cleaned = etag.trim_matches('"');
        return (format!("ETag {}", truncate_middle(cleaned, 14)), PillTone::Ok);
    }

    (
        if is_vi {
            "Chưa xác thực".to_string()
        } else {
            "Not verified".to_string()
        },
        PillTone::Neutral,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(resumable: bool, max_conn: u16, is_media: bool) -> DownloadTaskSnapshot {
        DownloadTaskSnapshot {
            id: "t-1".into(),
            url: "https://cdn.example.com/archive.iso".into(),
            final_url: None,
            file_name: "archive.iso".into(),
            save_dir: "C:\\Downloads".into(),
            category: DownloadCategory::Programs,
            total_bytes: Some(1000),
            downloaded_bytes: 500,
            speed_bps: 10 * 1024 * 1024,
            eta_seconds: Some(45),
            resumable,
            status: TaskStatus::Downloading,
            queue_id: None,
            active_connections: max_conn,
            max_connections: max_conn,
            segments: if max_conn > 1 {
                (0..4)
                    .map(|i| SegmentSnapshot {
                        index: i,
                        start_byte: i as u64 * 250,
                        current_byte: i as u64 * 250 + if i < 2 { 250 } else { 125 },
                        end_byte: (i as u64 + 1) * 250,
                        speed_bps: 2_500_000,
                        state: if i < 2 {
                            SegmentState::Completed
                        } else {
                            SegmentState::Downloading
                        },
                        was_split: i == 3,
                    })
                    .collect()
            } else {
                vec![]
            },
            speed_limit_bps: None,
            checksum_algo: None,
            expected_checksum: None,
            computed_checksum: None,
            checksum_verified: None,
            is_media_stream: is_media,
            media_format_id: None,
            audio_only: false,
            embed_subtitles: false,
            etag: None,
            last_modified: None,
            referer: None,
            user_agent: None,
            error_message: None,
            created_at_ms: 1_700_000_000_000,
            completed_at_ms: None,
            post_action: None,
            av_scan_status: None,
            extracted_dir: None,
        }
    }

    #[test]
    fn speedometer_arc_scales_and_clamps_angles() {
        let mb = 1024 * 1024;
        let (r0, max0, _) = speedometer_metrics(0, 0);
        assert_eq!(r0, 0.0);
        assert_eq!(max0, 10 * mb);

        let (r1, max1, ang1) = speedometer_metrics(50 * mb, 50 * mb);
        assert!((r1 - 1.0).abs() < 1e-4);
        assert_eq!(max1, 50 * mb);
        assert!((ang1 - 380.0_f32.to_radians()).abs() < 1e-3);

        let (r2, max2, _) = speedometer_metrics(30 * mb, 60 * mb);
        assert_eq!(max2, 100 * mb);
        assert!((r2 - 0.30).abs() < 1e-3);
    }

    #[test]
    fn sparkline_sampler_and_throughput_stats() {
        let mut sampler = SpeedHistorySampler::new(60);
        sampler.seed_samples(&[2_000_000, 4_000_000, 6_000_000, 8_000_000]);
        let vec = sampler.as_vec();
        assert_eq!(vec.len(), 60);
        let stats = ThroughputStats::compute(8_000_000, 6_000_000, &vec);
        assert_eq!(stats.peak_bps, 8_000_000);
        assert_eq!(stats.avg_bps, 5_000_000);

        let series = ThroughputStats::normalized_series(&vec, stats.peak_bps);
        assert_eq!(series.len(), 60);
        assert!(series.iter().all(|&v| (0.04..=0.96).contains(&v)));
    }

    #[test]
    fn segment_ribbon_auto_merges_hls_and_maps_32_slots() {
        let multi = sample_task(true, 16, false);
        assert!(!is_single_stream_or_hls(&multi));
        let slots = build_32_segment_slots(Some(&multi));
        assert_eq!(slots.len(), 32);
        assert_eq!(slots[0].state, SegmentState::Completed);
        assert!(slots[31].was_split);

        let hls = sample_task(true, 16, true);
        assert!(is_single_stream_or_hls(&hls));

        let single = sample_task(false, 1, false);
        assert!(is_single_stream_or_hls(&single));

        // Paused multi-segment task with empty segments vector must still show 32-slot ribbon
        let mut paused_multi = sample_task(true, 16, false);
        paused_multi.status = TaskStatus::Paused;
        paused_multi.segments.clear();
        assert!(!is_single_stream_or_hls(&paused_multi));
        assert_eq!(build_32_segment_slots(Some(&paused_multi)).len(), 32);
    }

    #[test]
    fn vi_en_formatting_helpers() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024 * 1024 * 25), "25.00 MB");
        assert_eq!(format_speed_compact(0), "0.0 KB/s");
        assert_eq!(format_speed_compact(5 * 1024 * 1024), "5.0 MB/s");
        assert_eq!(format_eta(None, TaskStatus::Completed, true), "Xong");
        assert_eq!(format_eta(None, TaskStatus::Completed, false), "Done");
        assert_eq!(format_eta(Some(125), TaskStatus::Downloading, true), "02:05");
        assert_eq!(category_label(DownloadCategory::Compressed, true), "Tệp nén");
        assert_eq!(category_label(DownloadCategory::Compressed, false), "Archives");
    }
}
