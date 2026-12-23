//! Tier 2 — Batch Wildcard Downloader (`[01-99]`, `[a-z]`) & Import / Export (`.txt`, `.ef2`, `.json`).
//! VisionOS Spatial Glass edition with Lucide SVGs, crisp checkboxes, and capsule toggles.

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    ghost_btn_style, glass_input_style, glass_scrollable_style, inset_box_style, primary_btn_style,
    StudioTheme,
};
use minstudio_ui::widgets::{compact_toggle, h_divider, section_heading};
use minstudio_ui::{svg_icon, Icon};

use crate::messages::Message;
use crate::state::BatchDownloadState;
use crate::styles::{icon_label, svg_checkbox, workstation_table_panel_style};
use crate::telemetry_widgets::{truncate_end, truncate_middle};

pub fn view_batch_workspace<'a>(
    state: &'a BatchDownloadState,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let selected_count = state.items.iter().filter(|r| r.selected).count();

    let hero_orb = container(svg_icon(Icon::ListChecks, 18.0, t.warn))
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(38.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.16, ..t.warn })),
            border: Border {
                radius: 11.0.into(),
                width: 1.0,
                color: Color { a: 0.34, ..t.warn },
            },
            ..Default::default()
        });

    let header = row![
        hero_orb,
        column![
            text(if is_vi {
                "TẢI HÀNG LOẠT & NHẬP / XUẤT DANH SÁCH"
            } else {
                "BATCH WILDCARD & IMPORT / EXPORT"
            })
            .font(DISPLAY_SEMIBOLD)
            .size(15.5)
            .color(t.text_primary),
            text(if is_vi {
                "Hỗ trợ mẫu dãy số [01-50], bước nhảy [001-100:2], ký tự [a-z] và định dạng .txt / .ef2 (IDM) / .json"
            } else {
                "Supports numeric ranges [01-50], step [001-100:2], alpha [a-z], and .txt / .ef2 (IDM) / .json"
            })
            .font(UI_REGULAR)
            .size(11.0)
            .color(t.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(icon_label(
            Icon::Upload,
            12.0,
            t.text_secondary,
            if is_vi { "Nhập .txt / .ef2" } else { "Import .txt / .ef2" },
            10.8,
        ))
        .padding(Padding::from([6, 11]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(Message::ImportLinksPickFile),
        button(icon_label(
            Icon::Download,
            11.5,
            t.text_secondary,
            ".TXT",
            10.3,
        ))
        .padding(Padding::from([6, 9]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(Message::ExportLinks("txt".into())),
        button(icon_label(
            Icon::Download,
            11.5,
            t.text_secondary,
            ".EF2",
            10.3,
        ))
        .padding(Padding::from([6, 9]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(Message::ExportLinks("ef2".into())),
        button(icon_label(
            Icon::Download,
            11.5,
            t.text_secondary,
            ".JSON",
            10.3,
        ))
        .padding(Padding::from([6, 9]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(Message::ExportLinks("json".into())),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let pattern_row = row![
        text_input(
            "https://cdn.example.com/archive/part_[001-020].zip",
            &state.pattern,
        )
        .on_input(Message::BatchPatternChanged)
        .on_submit(Message::BatchExpandPreview)
        .font(MONO_REGULAR)
        .size(11.5)
        .padding(Padding::from([8, 12]))
        .width(Length::Fill)
        .style(glass_input_style(t)),
        button(
            row![
                svg_icon(Icon::Sparkles, 12.5, t.text_on_accent),
                text(if is_vi { "Mở rộng xem trước" } else { "Expand Preview" })
                    .font(UI_SEMIBOLD)
                    .size(11.3),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8, 16]))
        .style(primary_btn_style(t))
        .on_press(Message::BatchExpandPreview),
    ]
    .spacing(8);

    let creds_row = row![
        text_input("Referer (optional)", &state.referer)
            .on_input(Message::BatchRefererChanged)
            .font(MONO_REGULAR)
            .size(11.0)
            .padding(Padding::from([6, 10]))
            .width(Length::Fill)
            .style(glass_input_style(t)),
        text_input("Cookies (optional)", &state.cookies)
            .on_input(Message::BatchCookiesChanged)
            .font(MONO_REGULAR)
            .size(11.0)
            .padding(Padding::from([6, 10]))
            .width(Length::Fill)
            .style(glass_input_style(t)),
    ]
    .spacing(8);

    let mut preview_list = column![].spacing(4);
    if state.items.is_empty() {
        preview_list = preview_list.push(
            container(
                column![
                    svg_icon(Icon::ListChecks, 22.0, t.text_muted),
                    text(if is_vi {
                        "Nhập mẫu URL có dãy [01-10] rồi nhấn \"Mở rộng xem trước\", hoặc nhập tệp danh sách .txt / .ef2."
                    } else {
                        "Enter a wildcard URL pattern like [01-10] and click Expand Preview, or import a .txt / .ef2 list."
                    })
                    .font(UI_REGULAR)
                    .size(11.5)
                    .color(t.text_muted),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .padding(32)
            .center_x(Length::Fill),
        );
    } else {
        for (idx, row_item) in state.items.iter().enumerate() {
            preview_list = preview_list.push(
                button(
                    row![
                        svg_checkbox(row_item.selected, Message::BatchToggleItem(idx), t),
                        text(truncate_end(&row_item.item.suggested_file_name, 34))
                            .font(UI_MEDIUM)
                            .size(11.5)
                            .color(t.text_primary)
                            .width(Length::Fixed(230.0)),
                        text(truncate_middle(&row_item.item.url, 68))
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .color(t.text_secondary)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([5, 8]))
                .style(ghost_btn_style(t, row_item.selected, 8.0))
                .on_press(Message::BatchToggleItem(idx)),
            );
        }
    }

    let preview_toolbar = row![
        section_heading(
            t,
            if is_vi {
                "DANH SÁCH XEM TRƯỚC"
            } else {
                "EXPANDED PREVIEW LIST"
            },
        ),
        Space::new().width(Length::Fill),
        text(format!("{selected_count}/{}", state.items.len()))
            .font(MONO_BOLD)
            .size(10.5)
            .color(t.accent_text),
        button(text(if is_vi { "Chọn hết" } else { "All" }).size(10.5))
            .padding(Padding::from([3, 9]))
            .style(ghost_btn_style(t, false, 6.0))
            .on_press(Message::BatchSelectAll(true)),
        button(text(if is_vi { "Bỏ chọn" } else { "None" }).size(10.5))
            .padding(Padding::from([3, 9]))
            .style(ghost_btn_style(t, false, 6.0))
            .on_press(Message::BatchSelectAll(false)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let footer_bar = row![
        svg_icon(Icon::Folder, 13.0, t.text_muted),
        text(truncate_middle(&state.save_dir, 40))
            .font(MONO_REGULAR)
            .size(11.0)
            .color(t.text_secondary)
            .width(Length::Fill),
        button(icon_label(
            Icon::FolderOpen,
            12.0,
            t.text_secondary,
            if is_vi { "Chọn thư mục" } else { "Browse" },
            10.8,
        ))
        .padding(Padding::from([6, 11]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(Message::BatchPickDir),
        compact_toggle(
            t,
            if is_vi { "Tải ngay" } else { "Start Now" },
            state.start_immediately,
            Message::BatchToggleStartNow,
        ),
        button(
            row![
                svg_icon(Icon::Plus, 12.5, t.text_on_accent),
                text(if is_vi {
                    format!("Thêm {selected_count} tác vụ")
                } else {
                    format!("Enqueue {selected_count} item(s)")
                })
                .font(UI_SEMIBOLD)
                .size(11.3),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8, 16]))
        .style(primary_btn_style(t))
        .on_press_maybe((selected_count > 0).then_some(Message::BatchSubmitSelected)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    container(
        column![
            header,
            h_divider(t),
            pattern_row,
            creds_row,
            preview_toolbar,
            container(
                scrollable(preview_list)
                    .height(Length::Fill)
                    .style(glass_scrollable_style(t)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(8)
            .style(inset_box_style(t)),
            footer_bar,
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(workstation_table_panel_style(t))
    .into()
}
