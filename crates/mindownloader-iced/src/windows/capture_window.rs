//! Tier 3 — Borderless VisionOS Spatial Glass Standalone Capture Window (IDM Download Info Popup).
//! Supports Direct File & Media 4K modes, live Probe preview, editable filename/save dir/connections,
//! Download Now (promoting 0ms to Transfer Window), Download Later, and Dismiss.

use iced::widget::{button, column, container, mouse_area, row, scrollable, text, text_input, Space};
use iced::{window, Alignment, Element, Length, Padding};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, ghost_btn_style, glass_input_style, glass_scrollable_style,
    inset_box_style, primary_btn_style, segmented_item_style, segmented_track_style, topbar_style,
    StudioTheme,
};
use minstudio_ui::widgets::{h_divider, secondary_window_shell};
use minstudio_ui::{svg_icon, Icon};

use crate::messages::{CaptureMode, Message};
use crate::state::CaptureWindowState;
use crate::styles::icon_label;
use crate::telemetry_widgets::{format_bytes, format_duration, truncate_end, truncate_middle};

pub fn view_capture_window<'a>(
    win_id: window::Id,
    cap: &'a CaptureWindowState,
    time_sec: f32,
    cursor_norm: [f32; 2],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let cid = cap.capture_id.clone();

    let mode_seg = container(
        row![
            button(icon_label(
                Icon::Download,
                11.5,
                if cap.mode == CaptureMode::Direct {
                    t.accent_text
                } else {
                    t.text_secondary
                },
                "Direct",
                10.2,
            ))
            .padding(Padding::from([4, 9]))
            .style(segmented_item_style(
                t,
                cap.mode == CaptureMode::Direct,
                999.0,
            ))
            .on_press(Message::CaptureSwitchMode(cid.clone(), CaptureMode::Direct)),
            button(icon_label(
                Icon::Film,
                11.5,
                if cap.mode == CaptureMode::Media {
                    t.accent_text
                } else {
                    t.text_secondary
                },
                "Media 4K",
                10.2,
            ))
            .padding(Padding::from([4, 9]))
            .style(segmented_item_style(
                t,
                cap.mode == CaptureMode::Media,
                999.0,
            ))
            .on_press(Message::CaptureSwitchMode(cid.clone(), CaptureMode::Media)),
        ]
        .spacing(2),
    )
    .padding(2)
    .style(segmented_track_style(t, 999.0));

    let header = container(
        row![
            mouse_area(
                row![
                    minstudio_logo(22.0),
                    text(if is_vi {
                        "Min Capture — Bắt tải xuống"
                    } else {
                        "Min Capture — Download Info"
                    })
                    .font(DISPLAY_SEMIBOLD)
                    .size(13.0)
                    .color(t.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::DragWindow(win_id)),
            mouse_area(Space::new().width(Length::Fill).height(Length::Fixed(26.0)))
                .on_press(Message::DragWindow(win_id)),
            mode_seg,
            button(
                container(svg_icon(Icon::X, 12.0, t.danger_text))
                    .width(Length::Fixed(26.0))
                    .height(Length::Fixed(26.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(0)
            .style(close_btn_style(t))
            .on_press(Message::CaptureDismiss(cid.clone())),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([8, 12]))
    .style(topbar_style(t));

    let url_display = cap
        .envelope
        .payload
        .page_url
        .as_deref()
        .filter(|_| cap.mode == CaptureMode::Media)
        .unwrap_or(&cap.envelope.payload.url);

    let mut body = column![
        container(
            column![
                row![
                    container(
                        text(format!("{:?}", cap.envelope.source).to_uppercase())
                            .font(MONO_BOLD)
                            .size(9.0)
                            .color(t.accent_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                    )),
                    text(
                        cap.envelope
                            .payload
                            .tab_title
                            .as_deref()
                            .map(|s| truncate_end(s, 46))
                            .unwrap_or_else(|| truncate_middle(url_display, 48)),
                    )
                    .font(UI_SEMIBOLD)
                    .size(11.5)
                    .color(t.text_primary)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(truncate_middle(url_display, 76))
                    .font(MONO_REGULAR)
                    .size(9.8)
                    .color(t.text_muted),
            ]
            .spacing(4),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 10]))
        .style(inset_box_style(t)),
    ]
    .spacing(10);

    if cap.probing {
        body = body.push(
            row![
                svg_icon(Icon::Radar, 13.5, t.accent_text),
                text(if is_vi {
                    "Đang phân tích liên kết & dung lượng tệp..."
                } else {
                    "Probing URL metadata & file size..."
                })
                .font(MONO_MEDIUM)
                .size(11.0)
                .color(t.accent_text),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        );
    }

    match cap.mode {
        CaptureMode::Direct => {
            if let Some(ref pr) = cap.probe_result {
                body = body.push(
                    row![
                        container(
                            text(
                                pr.total_bytes.map(format_bytes).unwrap_or_else(|| {
                                    if is_vi {
                                        "Không rõ".into()
                                    } else {
                                        "Unknown".into()
                                    }
                                }),
                            )
                            .font(MONO_BOLD)
                            .size(11.0)
                            .color(t.accent_text),
                        )
                        .padding(Padding::from([4, 9]))
                        .style(badge_pill_style(
                            t.accent_soft,
                            t.accent_border,
                            t.accent_text,
                        )),
                        container(
                            row![
                                svg_icon(
                                    if pr.resumable {
                                        Icon::CheckCircle
                                    } else {
                                        Icon::AlertTriangle
                                    },
                                    11.0,
                                    if pr.resumable { t.ok_text } else { t.warn_text },
                                ),
                                text(if pr.resumable {
                                    "Range 206"
                                } else {
                                    "Single Stream"
                                })
                                .font(MONO_BOLD)
                                .size(10.0)
                                .color(if pr.resumable { t.ok_text } else { t.warn_text }),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding(Padding::from([4, 9]))
                        .style(badge_pill_style(
                            if pr.resumable { t.ok_bg } else { t.warn_bg },
                            if pr.resumable { t.ok } else { t.warn },
                            if pr.resumable { t.ok_text } else { t.warn_text },
                        )),
                        Space::new().width(Length::Fill),
                        text(
                            pr.disk_free_bytes
                                .map(|b| format!(
                                    "{}: {}",
                                    if is_vi { "Ổ trống" } else { "Free" },
                                    format_bytes(b)
                                ))
                                .unwrap_or_default(),
                        )
                        .font(MONO_REGULAR)
                        .size(10.0)
                        .color(t.text_muted),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }

            let mut conn_seg = row![].spacing(2);
            for c in [4u16, 8, 16, 32] {
                conn_seg = conn_seg.push(
                    button(text(format!("{c}x")).font(MONO_BOLD).size(10.2))
                        .padding(Padding::from([4, 10]))
                        .style(segmented_item_style(t, cap.max_connections == c, 999.0))
                        .on_press(Message::CaptureSetConnections(cid.clone(), c)),
                );
            }
            let conn_row = row![
                text(if is_vi { "Số luồng:" } else { "Threads:" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary)
                    .width(Length::Fixed(78.0)),
                container(conn_seg)
                    .padding(2)
                    .style(segmented_track_style(t, 999.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            body = body
                .push(
                    row![
                        text(if is_vi { "Tên tệp:" } else { "File:" })
                            .font(UI_MEDIUM)
                            .size(11.0)
                            .color(t.text_secondary)
                            .width(Length::Fixed(78.0)),
                        text_input("filename", &cap.file_name)
                            .on_input({
                                let c = cid.clone();
                                move |v| Message::CaptureFileNameChanged(c.clone(), v)
                            })
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .push(conn_row);
        }
        CaptureMode::Media => {
            if let Some(ref mp) = cap.media_probe {
                body = body.push(
                    row![
                        svg_icon(Icon::Film, 14.0, t.accent_text),
                        text(format!(
                            "{} · {}",
                            truncate_end(&mp.title, 54),
                            format_duration(mp.duration_seconds)
                        ))
                        .font(UI_SEMIBOLD)
                        .size(12.0)
                        .color(t.text_primary),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                );

                let mut fmt_col = column![].spacing(4);
                for fmt in mp.formats.iter().take(12) {
                    let active = cap.selected_format_id == fmt.format_id;
                    fmt_col = fmt_col.push(
                        button(
                            row![
                                text(&fmt.resolution)
                                    .font(MONO_BOLD)
                                    .size(10.5)
                                    .color(if active { t.accent_text } else { t.text_primary })
                                    .width(Length::Fixed(90.0)),
                                text(fmt.ext.to_uppercase())
                                    .font(MONO_MEDIUM)
                                    .size(10.0)
                                    .color(t.text_secondary)
                                    .width(Length::Fixed(48.0)),
                                text(
                                    fmt.filesize_approx
                                        .map(format_bytes)
                                        .unwrap_or_else(|| "Stream".into()),
                                )
                                .font(MONO_REGULAR)
                                .size(10.0)
                                .color(t.text_muted)
                                .width(Length::Fill),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding(Padding::from([5, 8]))
                        .style(ghost_btn_style(t, active, 8.0))
                        .on_press(Message::CaptureSelectFormat(
                            cid.clone(),
                            fmt.format_id.clone(),
                        )),
                    );
                }

                body = body.push(
                    scrollable(fmt_col)
                        .height(Length::Fixed(140.0))
                        .style(glass_scrollable_style(t)),
                );
            } else if !cap.probing {
                body = body.push(
                    text(if is_vi {
                        "Sẵn sàng tải bằng chất lượng tốt nhất (best) hoặc đợi kết quả dò luồng."
                    } else {
                        "Ready to download best available stream quality."
                    })
                    .font(UI_REGULAR)
                    .size(11.0)
                    .color(t.text_muted),
                );
            }
        }
    }

    body = body
        .push(
            row![
                text(if is_vi { "Lưu tại:" } else { "Save to:" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary)
                    .width(Length::Fixed(78.0)),
                container(
                    text(truncate_middle(&cap.save_dir, 44))
                        .font(MONO_REGULAR)
                        .size(10.2)
                        .color(t.text_primary),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 10]))
                .style(inset_box_style(t)),
                button(icon_label(
                    Icon::FolderOpen,
                    12.0,
                    t.text_secondary,
                    if is_vi { "Chọn..." } else { "Browse..." },
                    10.5,
                ))
                .padding(Padding::from([6, 10]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::CapturePickDir(cid.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .push(Space::new().height(Length::Fill))
        .push(h_divider(t))
        .push(
            row![
                button(
                    text(if is_vi { "Hủy bỏ" } else { "Dismiss" })
                        .font(UI_MEDIUM)
                        .size(11.0),
                )
                .padding(Padding::from([7, 13]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::CaptureDismiss(cid.clone())),
                Space::new().width(Length::Fill),
                button(icon_label(
                    Icon::Clock,
                    12.0,
                    t.text_secondary,
                    if is_vi { "Tải sau" } else { "Download Later" },
                    11.0,
                ))
                .padding(Padding::from([7, 13]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::CaptureStart(cid.clone(), false)),
                button(
                    row![
                        svg_icon(Icon::Zap, 13.0, t.text_on_accent),
                        text(if is_vi { "Tải ngay" } else { "Download Now" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([7, 18]))
                .style(primary_btn_style(t))
                .on_press(Message::CaptureStart(cid, true)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

    secondary_window_shell(
        t,
        time_sec,
        cursor_norm,
        column![
            header,
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([12, 14])),
        ]
        .height(Length::Fill),
    )
}
