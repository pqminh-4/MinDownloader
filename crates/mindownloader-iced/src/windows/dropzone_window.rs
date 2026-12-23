//! Tier 3 — Compact 310x78 Always-on-Top VisionOS Spatial Glass Mini Dropzone Pill.
//! Displays live aggregate throughput, active task count, mini progress bar,
//! one-click Paste Clipboard capture, and Drag-and-Drop file/URL target.

use iced::widget::{button, column, container, mouse_area, progress_bar, row, text};
use iced::{window, Alignment, Element, Length, Padding};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::fonts::MONO_BOLD;
use minstudio_ui::theme::{close_btn_style, glass_progress_style, StudioTheme};
use minstudio_ui::widgets::secondary_window_shell;
use minstudio_ui::{svg_icon, Icon};

use crate::messages::Message;
use crate::styles::icon_square_btn;
use crate::telemetry_widgets::format_speed_compact;

#[allow(clippy::too_many_arguments)]
pub fn view_dropzone_window<'a>(
    win_id: window::Id,
    total_speed_bps: u64,
    active_count: usize,
    aggregate_progress: f32,
    drag_hover: bool,
    time_sec: f32,
    cursor_norm: [f32; 2],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let status_line = if drag_hover {
        if is_vi {
            "Thả tệp để tải".to_string()
        } else {
            "Drop to import".to_string()
        }
    } else if active_count > 0 {
        format!(
            "{} · {} active",
            format_speed_compact(total_speed_bps),
            active_count
        )
    } else if is_vi {
        "Sẵn sàng · Kéo-thả / Dán".to_string()
    } else {
        "Ready · Drop or Paste".to_string()
    };

    let drag_brand = mouse_area(
        row![
            minstudio_logo(26.0),
            column![
                row![
                    svg_icon(
                        if drag_hover {
                            Icon::Download
                        } else if active_count > 0 {
                            Icon::Zap
                        } else {
                            Icon::Target
                        },
                        11.5,
                        if active_count > 0 || drag_hover {
                            t.accent_text
                        } else {
                            t.text_muted
                        },
                    ),
                    text(status_line)
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(if active_count > 0 || drag_hover {
                            t.accent_text
                        } else {
                            t.text_primary
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
                progress_bar(0.0..=1.0, aggregate_progress.clamp(0.0, 1.0))
                    .length(Length::Fill)
                    .girth(Length::Fixed(4.0))
                    .style(glass_progress_style(t)),
            ]
            .spacing(5)
            .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::DragWindow(win_id));

    secondary_window_shell(
        t,
        time_sec,
        cursor_norm,
        container(
            row![
                drag_brand,
                icon_square_btn(
                    Icon::ClipboardPaste,
                    12.5,
                    26.0,
                    t.text_secondary,
                    false,
                    8.0,
                    Message::DropzonePasteClipboard,
                    t,
                ),
                icon_square_btn(
                    Icon::ExternalLink,
                    12.5,
                    26.0,
                    t.accent_text,
                    false,
                    8.0,
                    Message::ShowOrFocusMainWindow,
                    t,
                ),
                button(
                    container(svg_icon(Icon::X, 11.5, t.danger_text))
                        .width(Length::Fixed(26.0))
                        .height(Length::Fixed(26.0))
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .padding(0)
                .style(close_btn_style(t))
                .on_press(Message::WindowCloseRequested(win_id)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([10, 12])),
    )
}
