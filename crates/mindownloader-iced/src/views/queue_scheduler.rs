//! Tier 2 — Queue Manager, Time-Window Scheduler & Priority Reordering.
//! VisionOS Spatial Glass edition with Lucide SVGs, segmented selectors, and capsule toggles.

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};
use min_core::models::{DownloadQueue, DownloadTaskSnapshot, PostQueueAction};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_scrollable_style, inset_box_style,
    primary_btn_style, segmented_item_style, segmented_track_style, StudioTheme,
};
use minstudio_ui::widgets::{h_divider, section_heading, setting_toggle_row};
use minstudio_ui::{svg_icon, workstation_split_frame, Icon};

use crate::messages::Message;
use crate::state::QueueFormState;
use crate::styles::{danger_btn_style, icon_square_btn, workstation_table_panel_style};
use crate::telemetry_widgets::truncate_end;

pub fn view_queues_workspace<'a>(
    queues: &'a [DownloadQueue],
    form: Option<&'a QueueFormState>,
    tasks: &'a [DownloadTaskSnapshot],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let mut left_list = column![
        row![
            svg_icon(Icon::Clock, 13.5, t.accent_text),
            section_heading(
                t,
                if is_vi { "DANH SÁCH HÀNG ĐỢI" } else { "DOWNLOAD QUEUES" },
            ),
            Space::new().width(Length::Fill),
            button(
                row![
                    svg_icon(Icon::Plus, 12.0, t.text_on_accent),
                    text(if is_vi { "Tạo mới" } else { "New" })
                        .font(UI_SEMIBOLD)
                        .size(10.5),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(primary_btn_style(t))
            .on_press(Message::CreateNewQueue),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        h_divider(t),
    ]
    .spacing(8);

    for q in queues {
        let selected = form.map(|f| f.id == q.id).unwrap_or(false);
        let status_pill = container(
            text(if q.is_running {
                if is_vi { "ĐANG CHẠY" } else { "RUNNING" }
            } else if is_vi {
                "DỪNG"
            } else {
                "IDLE"
            })
            .font(MONO_BOLD)
            .size(9.0)
            .color(if q.is_running { t.ok_text } else { t.text_muted }),
        )
        .padding(Padding::from([2, 7]))
        .style(badge_pill_style(
            if q.is_running { t.ok_bg } else { t.surface_inset },
            if q.is_running { t.ok } else { t.border_hairline },
            if q.is_running { t.ok_text } else { t.text_muted },
        ));

        left_list = left_list.push(
            container(
                row![
                    button(
                        column![
                            row![
                                text(&q.name)
                                    .font(UI_SEMIBOLD)
                                    .size(12.2)
                                    .color(t.text_primary)
                                    .width(Length::Fill),
                                status_pill,
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                            text(format!(
                                "{} {} · max {} · {}",
                                q.task_ids.len(),
                                if is_vi { "tác vụ" } else { "tasks" },
                                q.max_concurrent,
                                if q.enabled_schedule {
                                    format!(
                                        "{}-{}",
                                        q.start_time.as_deref().unwrap_or("--:--"),
                                        q.stop_time.as_deref().unwrap_or("--:--")
                                    )
                                } else if is_vi {
                                    "Thủ công".to_string()
                                } else {
                                    "Manual".to_string()
                                }
                            ))
                            .font(MONO_REGULAR)
                            .size(9.8)
                            .color(t.text_muted),
                        ]
                        .spacing(3),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(t, selected, 8.0))
                    .on_press(Message::SelectQueueForEdit(q.id.clone())),
                    icon_square_btn(
                        if q.is_running {
                            Icon::SquareStop
                        } else {
                            Icon::Play
                        },
                        13.0,
                        32.0,
                        if q.is_running { t.warn_text } else { t.ok_text },
                        q.is_running,
                        9.0,
                        if q.is_running {
                            Message::StopQueue(q.id.clone())
                        } else {
                            Message::StartQueue(q.id.clone())
                        },
                        t,
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(5)
            .style(inset_box_style(t)),
        );
    }

    let left_pane = container(
        scrollable(left_list)
            .height(Length::Fill)
            .style(glass_scrollable_style(t)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .style(workstation_table_panel_style(t));

    let right_pane: Element<'a, Message> = if let Some(f) = form {
        let day_labels = if is_vi {
            ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
        } else {
            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
        };
        let mut days_row = row![].spacing(5);
        for (i, lbl) in day_labels.iter().enumerate() {
            days_row = days_row.push(
                button(
                    container(text(*lbl).font(MONO_BOLD).size(10.0))
                        .width(Length::Fixed(30.0))
                        .height(Length::Fixed(28.0))
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .padding(0)
                .style(ghost_btn_style(t, f.active_days[i], 999.0))
                .on_press(Message::QueueToggleDay(i as u8)),
            );
        }

        let mut conc_seg = row![].spacing(2);
        for n in [1u16, 2, 4, 8] {
            conc_seg = conc_seg.push(
                button(text(format!("{n}")).font(MONO_BOLD).size(10.2))
                    .padding(Padding::from([4, 10]))
                    .style(segmented_item_style(t, f.max_concurrent == n, 8.0))
                    .on_press(Message::QueueMaxConcurrentChanged(n)),
            );
        }

        let post_actions = [
            (PostQueueAction::None, if is_vi { "Không" } else { "None" }),
            (PostQueueAction::Notify, if is_vi { "Thông báo" } else { "Notify" }),
            (
                PostQueueAction::OpenFolder,
                if is_vi { "Mở thư mục" } else { "Folder" },
            ),
            (PostQueueAction::Sleep, if is_vi { "Ngủ" } else { "Sleep" }),
            (
                PostQueueAction::Shutdown,
                if is_vi { "Tắt máy" } else { "Shutdown" },
            ),
        ];
        let mut pa_row = row![].spacing(2);
        for (pa, lbl) in post_actions {
            pa_row = pa_row.push(
                button(text(lbl).font(UI_MEDIUM).size(10.0))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, f.post_action == pa, 8.0))
                    .on_press(Message::QueuePostActionChanged(pa)),
            );
        }

        let cur_q = queues.iter().find(|q| q.id == f.id);
        let mut q_tasks_col = column![section_heading(
            t,
            if is_vi {
                "THỨ TỰ ƯU TIÊN TÁC VỤ"
            } else {
                "TASK PRIORITY ORDER"
            },
        )]
        .spacing(4);

        if let Some(q) = cur_q {
            if q.task_ids.is_empty() {
                q_tasks_col = q_tasks_col.push(
                    text(if is_vi {
                        "Chưa có tác vụ nào trong hàng đợi này."
                    } else {
                        "No tasks assigned to this queue."
                    })
                    .font(UI_REGULAR)
                    .size(11.0)
                    .color(t.text_muted),
                );
            } else {
                for (idx, tid) in q.task_ids.iter().enumerate() {
                    let fname = tasks
                        .iter()
                        .find(|tk| &tk.id == tid)
                        .map(|tk| tk.file_name.as_str())
                        .unwrap_or(tid.as_str());
                    q_tasks_col = q_tasks_col.push(
                        container(
                            row![
                                text(format!("#{}", idx + 1))
                                    .font(MONO_BOLD)
                                    .size(10.0)
                                    .color(t.accent_text)
                                    .width(Length::Fixed(26.0)),
                                text(truncate_end(fname, 34))
                                    .font(UI_MEDIUM)
                                    .size(11.0)
                                    .color(t.text_primary)
                                    .width(Length::Fill),
                                button(svg_icon(
                                    Icon::ArrowUp,
                                    11.5,
                                    if idx > 0 { t.text_primary } else { t.text_muted },
                                ))
                                .padding(Padding::from([3, 6]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press_maybe(
                                    (idx > 0)
                                        .then(|| Message::MoveQueueTask(q.id.clone(), idx, true)),
                                ),
                                button(svg_icon(
                                    Icon::ArrowDown,
                                    11.5,
                                    if idx + 1 < q.task_ids.len() {
                                        t.text_primary
                                    } else {
                                        t.text_muted
                                    },
                                ))
                                .padding(Padding::from([3, 6]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press_maybe(
                                    (idx + 1 < q.task_ids.len())
                                        .then(|| Message::MoveQueueTask(q.id.clone(), idx, false)),
                                ),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding(Padding::from([5, 8]))
                        .style(inset_box_style(t)),
                    );
                }
            }
        }

        let mut action_btns = row![
            button(
                row![
                    svg_icon(Icon::Save, 12.5, t.text_on_accent),
                    text(if is_vi { "Lưu hàng đợi" } else { "Save Queue" })
                        .font(UI_SEMIBOLD)
                        .size(11.3),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([8, 16]))
            .style(primary_btn_style(t))
            .on_press(Message::SaveQueue),
        ]
        .spacing(8);

        if f.id != "main-queue" {
            action_btns = action_btns.push(
                button(
                    row![
                        svg_icon(Icon::Trash2, 12.5, t.danger_text),
                        text(if is_vi { "Xóa hàng đợi" } else { "Delete Queue" })
                            .font(UI_MEDIUM)
                            .size(11.3),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([8, 14]))
                .style(danger_btn_style(t))
                .on_press(Message::DeleteQueue(f.id.clone())),
            );
        }

        scrollable(
            column![
                text(if is_vi {
                    "CẤU HÌNH HÀNG ĐỢI & LẬP LỊCH"
                } else {
                    "QUEUE & SCHEDULER EDITOR"
                })
                .font(DISPLAY_SEMIBOLD)
                .size(14.0)
                .color(t.text_primary),
                text_input(if is_vi { "Tên hàng đợi" } else { "Queue name" }, &f.name)
                    .on_input(Message::QueueNameChanged)
                    .font(UI_MEDIUM)
                    .size(12.0)
                    .padding(Padding::from([7, 10]))
                    .style(glass_input_style(t)),
                row![
                    text(if is_vi { "Tải song song:" } else { "Max concurrent:" })
                        .font(UI_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    container(conc_seg).padding(2).style(segmented_track_style(t, 10.0)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(if is_vi { "Giới hạn tốc độ (MB/s):" } else { "Speed cap (MB/s):" })
                        .font(UI_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text_input("0 = ∞", &f.speed_limit_mb_s)
                        .on_input(Message::QueueSpeedLimitChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fixed(96.0))
                        .style(glass_input_style(t)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                h_divider(t),
                setting_toggle_row(
                    t,
                    if is_vi { "Lịch chạy tự động" } else { "Auto-Schedule Window" },
                    if is_vi {
                        "Tự động bật và dừng hàng đợi theo khung giờ hàng tuần."
                    } else {
                        "Start and pause this queue automatically on schedule."
                    },
                    f.enabled_schedule,
                    Message::QueueToggleSchedule,
                ),
                row![
                    text(if is_vi { "Bắt đầu:" } else { "Start:" })
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_muted),
                    text_input("00:00", &f.start_time)
                        .on_input(Message::QueueStartTimeChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fixed(74.0))
                        .style(glass_input_style(t)),
                    text(if is_vi { "Kết thúc:" } else { "Stop:" })
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_muted),
                    text_input("06:00", &f.stop_time)
                        .on_input(Message::QueueStopTimeChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fixed(74.0))
                        .style(glass_input_style(t)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                days_row,
                text(if is_vi {
                    "Hành động khi hoàn tất hàng đợi:"
                } else {
                    "Action when queue finishes:"
                })
                .font(UI_MEDIUM)
                .size(11.0)
                .color(t.text_secondary),
                container(pa_row)
                    .padding(2)
                    .style(segmented_track_style(t, 10.0)),
                h_divider(t),
                q_tasks_col,
                h_divider(t),
                action_btns,
            ]
            .spacing(10),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t))
        .into()
    } else {
        text(if is_vi {
            "Chọn một hàng đợi bên trái để chỉnh sửa."
        } else {
            "Select a queue on the left to configure."
        })
        .color(t.text_muted)
        .into()
    };

    workstation_split_frame(t, left_pane, right_pane, 430.0)
}
