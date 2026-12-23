//! Tier 3 — Per-File Transfer Progress Popup Window (VisionOS Spatial Glass IDM-style monitor).
//! Features Pin-on-Top, 4 KPIs, 60s sparkline, adaptive 32-segment ribbon / Single-Stream card,
//! segmented per-task speed limits, collapsible live logs, and VisionOS Auto-Open/Auto-Close switches.

use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, scrollable, text, Space,
};
use iced::{window, Alignment, Color, Element, Length, Padding};
use min_core::models::{ConnectionLogEntry, DownloadTaskSnapshot, TaskStatus};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, ghost_btn_style, glass_progress_style,
    glass_scrollable_style, inset_box_style, primary_btn_style, segmented_item_style,
    segmented_track_style, topbar_style, StudioTheme,
};
use minstudio_ui::widgets::{compact_toggle, h_divider, secondary_window_shell};
use minstudio_ui::{svg_icon, Icon};

use crate::messages::Message;
use crate::state::TransferWindowState;
use crate::styles::{icon_label, icon_square_btn, is_active_status, tone_fg};
use crate::telemetry_widgets::{
    build_32_segment_slots, format_bytes, format_eta, format_speed_compact, infer_protocol,
    is_single_stream_or_hls, task_progress_ratio, task_status_badge, truncate_end,
    velocity_sparkline, workstation_byte_ribbon, ThroughputStats,
};

#[allow(clippy::too_many_arguments)]
pub fn view_transfer_window<'a>(
    win_id: window::Id,
    state: &'a TransferWindowState,
    task: Option<&'a DownloadTaskSnapshot>,
    logs: &'a [ConnectionLogEntry],
    time_sec: f32,
    cursor_norm: [f32; 2],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let header = container(
        row![
            mouse_area(
                row![
                    minstudio_logo(20.0),
                    text(
                        task.map(|tk| truncate_end(&tk.file_name, 34))
                            .unwrap_or_else(|| "Transfer".into()),
                    )
                    .font(DISPLAY_SEMIBOLD)
                    .size(12.5)
                    .color(t.text_primary),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::DragWindow(win_id)),
            mouse_area(Space::new().width(Length::Fill).height(Length::Fixed(24.0)))
                .on_press(Message::DragWindow(win_id)),
            icon_square_btn(
                if state.pinned_on_top {
                    Icon::Pin
                } else {
                    Icon::PinOff
                },
                12.0,
                26.0,
                if state.pinned_on_top {
                    t.ok_text
                } else {
                    t.text_secondary
                },
                state.pinned_on_top,
                7.0,
                Message::ToggleTransferPin(win_id),
                t,
            ),
            icon_square_btn(
                Icon::Minus,
                12.0,
                26.0,
                t.text_secondary,
                false,
                7.0,
                Message::MinimizeWindow(win_id),
                t,
            ),
            button(
                container(svg_icon(Icon::X, 12.0, t.danger_text))
                    .width(Length::Fixed(26.0))
                    .height(Length::Fixed(26.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(0)
            .style(close_btn_style(t))
            .on_press(Message::WindowCloseRequested(win_id)),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([7, 10]))
    .style(topbar_style(t));

    let body: Element<'a, Message> = if let Some(tk) = task {
        let pct = task_progress_ratio(tk);
        let (badge_txt, tone) = task_status_badge(tk, is_vi);
        let samples = state.speed_sampler.as_vec();
        let stats = ThroughputStats::compute(tk.speed_bps, state.peak_bps, &samples);
        let series = ThroughputStats::normalized_series(&samples, stats.peak_bps);

        let kpi = |lbl: &'a str, val: String, col: Color| -> Element<'a, Message> {
            container(
                column![
                    text(lbl).font(MONO_BOLD).size(8.8).color(t.text_muted),
                    text(val).font(MONO_BOLD).size(11.5).color(col),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 9]))
            .style(inset_box_style(t))
            .into()
        };

        let seg_widget: Element<'a, Message> = if is_single_stream_or_hls(tk) {
            container(
                column![
                    row![
                        text(infer_protocol(tk))
                            .font(MONO_BOLD)
                            .size(9.5)
                            .color(t.accent_text),
                        Space::new().width(Length::Fill),
                        text(format!("{:.1}%", pct * 100.0))
                            .font(MONO_BOLD)
                            .size(10.0)
                            .color(t.text_primary),
                    ],
                    progress_bar(0.0..=1.0, pct)
                        .length(Length::Fill)
                        .girth(Length::Fixed(9.0))
                        .style(glass_progress_style(t)),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 10]))
            .style(inset_box_style(t))
            .into()
        } else {
            container(
                column![
                    row![
                        text("32-SEGMENT BYTE RIBBON")
                            .font(MONO_BOLD)
                            .size(9.2)
                            .color(t.accent_text),
                        Space::new().width(Length::Fill),
                        text(format!(
                            "{}/{} threads · {:.1}%",
                            tk.active_connections,
                            tk.max_connections,
                            pct * 100.0
                        ))
                        .font(MONO_MEDIUM)
                        .size(9.6)
                        .color(t.text_secondary),
                    ],
                    workstation_byte_ribbon(t, build_32_segment_slots(Some(tk)), 16.0),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 10]))
            .style(inset_box_style(t))
            .into()
        };

        let presets: [(Option<u64>, &str); 5] = [
            (None, "MAX"),
            (Some(1024 * 1024), "1 MB/s"),
            (Some(5 * 1024 * 1024), "5 MB/s"),
            (Some(15 * 1024 * 1024), "15 MB/s"),
            (Some(50 * 1024 * 1024), "50 MB/s"),
        ];
        let mut limit_seg = row![].spacing(2);
        for (bps, lbl) in presets {
            limit_seg = limit_seg.push(
                button(text(lbl).font(MONO_MEDIUM).size(9.4))
                    .padding(Padding::from([3, 7]))
                    .style(segmented_item_style(t, tk.speed_limit_bps == bps, 999.0))
                    .on_press(Message::TransferSetSpeedLimit(tk.id.clone(), bps)),
            );
        }
        let limit_bar = row![
            text(if is_vi { "Giới hạn:" } else { "Limit:" })
                .font(UI_MEDIUM)
                .size(10.2)
                .color(t.text_muted),
            container(limit_seg)
                .padding(2)
                .style(segmented_track_style(t, 999.0)),
            Space::new().width(Length::Fill),
            button(icon_label(
                Icon::Terminal,
                11.5,
                if state.show_logs {
                    t.accent_text
                } else {
                    t.text_secondary
                },
                "Logs",
                10.0,
            ))
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, state.show_logs, 999.0))
            .on_press(Message::TransferToggleLogs(win_id)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut col = column![
            row![
                container(
                    text(badge_txt)
                        .font(MONO_BOLD)
                        .size(9.5)
                        .color(tone_fg(t, tone)),
                )
                .padding(Padding::from([3, 8]))
                .style(badge_pill_style(
                    Color {
                        a: 0.16,
                        ..tone_fg(t, tone)
                    },
                    Color {
                        a: 0.45,
                        ..tone_fg(t, tone)
                    },
                    tone_fg(t, tone),
                )),
                text(format!(
                    "{} / {}",
                    format_bytes(tk.downloaded_bytes),
                    tk.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".into())
                ))
                .font(MONO_MEDIUM)
                .size(10.8)
                .color(t.text_secondary),
                Space::new().width(Length::Fill),
                text(format!("{:.1}%", pct * 100.0))
                    .font(DISPLAY_SEMIBOLD)
                    .size(16.0)
                    .color(t.accent_text),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                kpi(
                    if is_vi { "TỐC ĐỘ" } else { "SPEED" },
                    format_speed_compact(tk.speed_bps),
                    t.accent_text,
                ),
                kpi(
                    if is_vi { "ĐỈNH" } else { "PEAK" },
                    format_speed_compact(stats.peak_bps),
                    t.ok_text,
                ),
                kpi(
                    "ETA",
                    format_eta(tk.eta_seconds, tk.status, is_vi),
                    t.text_primary,
                ),
                kpi(
                    if is_vi { "LUỒNG" } else { "CONN" },
                    format!("{}/{}", tk.active_connections, tk.max_connections),
                    t.text_secondary,
                ),
            ]
            .spacing(6),
            velocity_sparkline(t, series, 64.0),
            seg_widget,
            limit_bar,
            row![
                compact_toggle(
                    t,
                    if is_vi { "Mở tệp" } else { "Open file" },
                    state.auto_open_file,
                    Message::TransferToggleAutoOpenFile(win_id),
                ),
                Space::new().width(8),
                compact_toggle(
                    t,
                    if is_vi { "Mở thư mục" } else { "Open folder" },
                    state.auto_open_folder,
                    Message::TransferToggleAutoOpenFolder(win_id),
                ),
                Space::new().width(8),
                compact_toggle(
                    t,
                    if is_vi { "Đóng khi xong" } else { "Auto close" },
                    state.auto_close_on_complete,
                    Message::TransferToggleAutoClose(win_id),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        if state.show_logs {
            let mut lc = column![].spacing(3);
            for e in logs.iter().rev().take(24) {
                lc = lc.push(
                    text(format!("[S{:02}] {}", e.segment_index, e.message))
                        .font(MONO_REGULAR)
                        .size(9.5)
                        .color(t.text_secondary),
                );
            }
            col = col.push(
                container(
                    scrollable(lc)
                        .height(Length::Fixed(86.0))
                        .style(glass_scrollable_style(t)),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 8]))
                .style(inset_box_style(t)),
            );
        }

        if let Some(ref err_msg) = tk.error_message {
            col = col.push(
                row![
                    svg_icon(Icon::AlertTriangle, 12.5, t.danger_text),
                    text(truncate_end(err_msg, 72))
                        .font(UI_REGULAR)
                        .size(10.5)
                        .color(t.danger_text),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }

        let primary_btn = if tk.status == TaskStatus::Completed {
            button(
                row![
                    svg_icon(Icon::Play, 12.0, t.text_on_accent),
                    text(if is_vi { "Mở tệp" } else { "Open File" })
                        .font(UI_SEMIBOLD)
                        .size(11.0),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([6, 15]))
            .style(primary_btn_style(t))
            .on_press(Message::OpenTaskFile(tk.id.clone()))
        } else if is_active_status(tk.status) {
            button(icon_label(
                Icon::Pause,
                12.0,
                t.warn_text,
                if is_vi { "Tạm dừng" } else { "Pause" },
                11.0,
            ))
            .padding(Padding::from([6, 15]))
            .style(ghost_btn_style(t, true, 8.0))
            .on_press(Message::PauseTask(tk.id.clone()))
        } else {
            button(
                row![
                    svg_icon(Icon::Play, 12.0, t.text_on_accent),
                    text(if is_vi { "Tiếp tục" } else { "Resume" })
                        .font(UI_SEMIBOLD)
                        .size(11.0),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([6, 15]))
            .style(primary_btn_style(t))
            .on_press(Message::ResumeTask(tk.id.clone()))
        };

        col = col.push(Space::new().height(Length::Fill)).push(h_divider(t)).push(
            row![
                button(icon_label(
                    Icon::FolderOpen,
                    12.5,
                    t.text_secondary,
                    if is_vi { "Thư mục" } else { "Folder" },
                    10.8,
                ))
                .padding(Padding::from([6, 11]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::OpenTaskFolder(tk.id.clone())),
                Space::new().width(Length::Fill),
                primary_btn,
                button(
                    text(if is_vi { "Đóng" } else { "Close" })
                        .font(UI_MEDIUM)
                        .size(10.8),
                )
                .padding(Padding::from([6, 11]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::WindowCloseRequested(win_id)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        col.into()
    } else {
        container(
            text(if is_vi {
                "Tác vụ không còn tồn tại."
            } else {
                "Task no longer exists."
            })
            .font(UI_MEDIUM)
            .size(12.0)
            .color(t.text_muted),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    };

    secondary_window_shell(
        t,
        time_sec,
        cursor_norm,
        column![
            header,
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([10, 12])),
        ]
        .height(Length::Fill),
    )
}
