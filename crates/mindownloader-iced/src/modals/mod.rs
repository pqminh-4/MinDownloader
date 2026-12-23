//! Modal Overlays (VisionOS Spatial Glass — MinDesign v3.2):
//! Full Add Download / Edit Properties, Delete Confirmation, Checksum 6-Algorithm Verifier,
//! Ed25519 Update Modal, Command Palette (Ctrl+K), and Task Context Menu.
//! 100% Lucide monochrome SVG icons — zero raw Unicode emojis.

use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Color, Element, Length, Padding};
use min_core::models::{
    ChecksumAlgorithm, DownloadQueue, DownloadTaskSnapshot, TaskPostAction, TaskStatus, UpdateInfo,
    UpdateProgressEvent,
};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_elevated_style, glass_input_style,
    glass_progress_style, glass_scrollable_style, inset_box_style, primary_btn_style,
    segmented_item_style, segmented_track_style, StudioTheme,
};
use minstudio_ui::widgets::{compact_toggle, h_divider, section_heading};
use minstudio_ui::{svg_icon, Icon};

use crate::messages::Message;
use crate::state::{AddDownloadForm, ChecksumModalState, CommandPaletteState, DeleteConfirmState};
use crate::styles::{
    danger_btn_style, icon_label, icon_square_btn, is_active_status, modal_scrim_style,
};
use crate::telemetry_widgets::{format_bytes, format_checksum_algo, truncate_end, truncate_middle};

pub struct PaletteCommand {
    pub icon: Icon,
    pub title: String,
    pub subtitle: String,
    pub shortcut: &'static str,
    pub action: Message,
}

pub fn build_palette_commands(
    query: &str,
    tasks: &[DownloadTaskSnapshot],
    is_vi: bool,
) -> Vec<PaletteCommand> {
    let q = query.trim().to_ascii_lowercase();
    let mut items = vec![
        PaletteCommand {
            icon: Icon::Plus,
            title: if is_vi { "Thêm URL tải xuống mới".into() } else { "New Download URL".into() },
            subtitle: if is_vi { "Mở hộp thoại cấu hình đầy đủ".into() } else { "Open full Add Download dialog".into() },
            shortcut: "Ctrl+N",
            action: Message::OpenAddDownloadModal(None),
        },
        PaletteCommand {
            icon: Icon::Film,
            title: "Media & 4K Stream Studio".into(),
            subtitle: if is_vi { "Tải YouTube 4K, Playlist, HLS & phụ đề".into() } else { "Grab YouTube 4K, Playlists, HLS & Subtitles".into() },
            shortcut: "Ctrl+M",
            action: Message::SelectFilter(crate::messages::FilterView::MediaGrabber),
        },
        PaletteCommand {
            icon: Icon::ListChecks,
            title: if is_vi { "Tải hàng loạt (Wildcard) & Import/Export".into() } else { "Batch Wildcard & Import/Export".into() },
            subtitle: "[01-99], [a-z], .txt / .ef2 / .json".into(),
            shortcut: "Ctrl+B",
            action: Message::SelectFilter(crate::messages::FilterView::Batch),
        },
        PaletteCommand {
            icon: Icon::Clock,
            title: if is_vi { "Hàng đợi & Lập lịch tự động".into() } else { "Queues & Time-Window Scheduler".into() },
            subtitle: if is_vi { "Quản lý hàng đợi, ưu tiên & hẹn giờ tắt máy".into() } else { "Manage queues, priority & power actions".into() },
            shortcut: "Ctrl+Q",
            action: Message::SelectFilter(crate::messages::FilterView::Queues),
        },
        PaletteCommand {
            icon: Icon::Settings,
            title: if is_vi { "Cài đặt hệ thống & VisionOS Glass".into() } else { "Settings & VisionOS Glass".into() },
            subtitle: if is_vi { "Động cơ, Proxy, RPC Token, CSDL, Cập nhật".into() } else { "Engine, Proxy, RPC Token, DB, Updater".into() },
            shortcut: "Ctrl+,",
            action: Message::SelectFilter(crate::messages::FilterView::Settings),
        },
        PaletteCommand {
            icon: Icon::Target,
            title: if is_vi { "Bật / Tắt Mini Dropzone".into() } else { "Toggle Mini Dropzone Pill".into() },
            subtitle: if is_vi { "Cửa sổ nổi luôn trên cùng".into() } else { "Always-on-top compact floating pill".into() },
            shortcut: "",
            action: Message::ToggleMiniDropzone,
        },
        PaletteCommand {
            icon: Icon::Pause,
            title: if is_vi { "Tạm dừng tất cả tác vụ".into() } else { "Pause All Transfers".into() },
            subtitle: if is_vi { "Dừng HTTP, Media & Hàng đợi".into() } else { "Pause HTTP, Media & Queues".into() },
            shortcut: "",
            action: Message::PauseAll,
        },
        PaletteCommand {
            icon: Icon::Play,
            title: if is_vi { "Tiếp tục tất cả tác vụ".into() } else { "Resume All Transfers".into() },
            subtitle: if is_vi { "Khôi phục các tác vụ đang dừng".into() } else { "Resume paused HTTP & Media tasks".into() },
            shortcut: "",
            action: Message::ResumeAll,
        },
        PaletteCommand {
            icon: Icon::Sparkles,
            title: if is_vi { "Kiểm tra cập nhật (Ed25519)".into() } else { "Check for Updates (Ed25519)".into() },
            subtitle: format!("Current v{}", env!("CARGO_PKG_VERSION")),
            shortcut: "",
            action: Message::CheckForUpdate { manual: true },
        },
    ];

    for tk in tasks.iter().take(20) {
        let icon = match tk.category {
            min_core::models::DownloadCategory::Video => Icon::Film,
            min_core::models::DownloadCategory::Music => Icon::Music,
            min_core::models::DownloadCategory::Compressed => Icon::Archive,
            min_core::models::DownloadCategory::Programs => Icon::Package,
            min_core::models::DownloadCategory::Documents => Icon::FileText,
            min_core::models::DownloadCategory::Other => Icon::Folder,
        };
        items.push(PaletteCommand {
            icon,
            title: truncate_end(&tk.file_name, 48),
            subtitle: truncate_middle(&tk.url, 56),
            shortcut: "",
            action: Message::SelectTask(tk.id.clone()),
        });
    }

    if q.is_empty() {
        return items;
    }
    items
        .into_iter()
        .filter(|it| {
            it.title.to_ascii_lowercase().contains(&q)
                || it.subtitle.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn view_add_download_modal<'a>(
    form: &'a AddDownloadForm,
    queues: &'a [DownloadQueue],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let is_edit = form.editing_task_id.is_some();
    let title = if is_edit {
        if is_vi { "CHỈNH SỬA THUỘC TÍNH TÁC VỤ" } else { "EDIT TASK PROPERTIES" }
    } else if is_vi {
        "THÊM TẢI XUỐNG MỚI"
    } else {
        "ADD NEW DOWNLOAD"
    };

    let mut conn_seg = row![].spacing(2);
    for c in [4u16, 8, 16, 32] {
        conn_seg = conn_seg.push(
            button(text(format!("{c}x")).font(MONO_BOLD).size(10.2))
                .padding(Padding::from([4, 11]))
                .style(segmented_item_style(t, form.max_connections == c, 999.0))
                .on_press(Message::AddFormSetConnections(c)),
        );
    }
    let conn_row = row![
        text(if is_vi { "Số luồng:" } else { "Threads:" })
            .font(UI_MEDIUM)
            .size(11.0)
            .color(t.text_secondary)
            .width(Length::Fixed(88.0)),
        container(conn_seg).padding(2).style(segmented_track_style(t, 999.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut queue_row = row![text(if is_vi { "Hàng đợi:" } else { "Queue:" })
        .font(UI_MEDIUM)
        .size(11.0)
        .color(t.text_secondary)
        .width(Length::Fixed(88.0))]
    .spacing(5)
    .align_y(Alignment::Center)
    .push(
        button(text(if is_vi { "Mặc định" } else { "None" }).font(UI_MEDIUM).size(10.2))
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, form.queue_id.is_none(), 8.0))
            .on_press(Message::AddFormSelectQueue(None)),
    );
    for q in queues.iter().take(4) {
        let sel = form.queue_id.as_deref() == Some(q.id.as_str());
        queue_row = queue_row.push(
            button(text(truncate_end(&q.name, 14)).font(UI_MEDIUM).size(10.2))
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, sel, 8.0))
                .on_press(Message::AddFormSelectQueue(Some(q.id.clone()))),
        );
    }

    let mut body = column![
        row![
            svg_icon(
                if is_edit { Icon::Edit } else { Icon::Download },
                15.0,
                t.accent_text,
            ),
            text(title)
                .font(DISPLAY_SEMIBOLD)
                .size(14.5)
                .color(t.text_primary),
            Space::new().width(Length::Fill),
            icon_square_btn(
                Icon::X,
                13.0,
                28.0,
                t.text_secondary,
                false,
                8.0,
                Message::CloseAddDownloadModal,
                t,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        h_divider(t),
        row![
            text_input("https://...", &form.url)
                .on_input(Message::AddFormUrlChanged)
                .on_submit(Message::AddFormProbe)
                .font(MONO_REGULAR)
                .size(11.2)
                .padding(Padding::from([7, 10]))
                .width(Length::Fill)
                .style(glass_input_style(t)),
            button(icon_label(
                Icon::Radar,
                12.5,
                if form.probing { t.accent_text } else { t.text_secondary },
                if form.probing {
                    "…"
                } else if is_vi {
                    "Dò tệp"
                } else {
                    "Probe"
                },
                11.0,
            ))
            .padding(Padding::from([7, 12]))
            .style(ghost_btn_style(t, form.probing, 8.0))
            .on_press(Message::AddFormProbe),
        ]
        .spacing(6),
    ]
    .spacing(9);

    if let Some(ref pr) = form.probe_result {
        body = body.push(
            container(
                row![
                    svg_icon(Icon::CheckCircle, 13.0, t.ok_text),
                    text(format!(
                        "{} · {} · {}: {}",
                        pr.total_bytes
                            .map(format_bytes)
                            .unwrap_or_else(|| "Unknown".into()),
                        if pr.resumable { "Range 206" } else { "Single Stream" },
                        if is_vi { "Ổ trống" } else { "Disk free" },
                        pr.disk_free_bytes
                            .map(format_bytes)
                            .unwrap_or_else(|| "—".into())
                    ))
                    .font(MONO_MEDIUM)
                    .size(10.2)
                    .color(t.ok_text),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 10]))
            .style(inset_box_style(t)),
        );
    }

    body = body
        .push(
            row![
                text(if is_vi { "Tên tệp:" } else { "Filename:" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary)
                    .width(Length::Fixed(88.0)),
                text_input(
                    if is_vi { "(Tự động phát hiện)" } else { "(Auto-detect)" },
                    &form.file_name,
                )
                .on_input(Message::AddFormFileNameChanged)
                .font(MONO_REGULAR)
                .size(11.0)
                .padding(Padding::from([6, 10]))
                .width(Length::Fill)
                .style(glass_input_style(t)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .push(
            row![
                text(if is_vi { "Lưu tại:" } else { "Save to:" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary)
                    .width(Length::Fixed(88.0)),
                container(
                    text(truncate_middle(&form.save_dir, 46))
                        .font(MONO_REGULAR)
                        .size(10.5)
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
                .padding(Padding::from([6, 11]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::AddFormPickDir),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .push(conn_row)
        .push(
            row![
                text(if is_vi { "Giới hạn MB/s:" } else { "Speed MB/s:" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary)
                    .width(Length::Fixed(88.0)),
                text_input("0 = Unlimited", &form.speed_limit_mb_s)
                    .on_input(Message::AddFormSpeedLimitChanged)
                    .font(MONO_REGULAR)
                    .size(11.0)
                    .padding(Padding::from([6, 10]))
                    .width(Length::Fixed(120.0))
                    .style(glass_input_style(t)),
                Space::new().width(Length::Fill),
                button(icon_label(
                    if form.show_advanced {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    12.0,
                    if form.show_advanced {
                        t.accent_text
                    } else {
                        t.text_secondary
                    },
                    if form.show_advanced {
                        if is_vi { "Ẩn nâng cao" } else { "Hide Advanced" }
                    } else if is_vi {
                        "Nâng cao (Auth/Hash/Hậu xử lý)"
                    } else {
                        "Advanced (Auth/Hash/Post)"
                    },
                    10.5,
                ))
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, form.show_advanced, 8.0))
                .on_press(Message::AddFormToggleAdvanced),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );

    if !is_edit {
        body = body.push(queue_row);
    }

    if form.show_advanced {
        let mut algo_row = row![].spacing(2);
        for a in [
            ChecksumAlgorithm::Sha256,
            ChecksumAlgorithm::Md5,
            ChecksumAlgorithm::Sha1,
            ChecksumAlgorithm::Blake3,
        ] {
            algo_row = algo_row.push(
                button(text(format_checksum_algo(a)).font(MONO_BOLD).size(9.5))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, form.checksum_algo == a, 7.0))
                    .on_press(Message::AddFormChecksumAlgoChanged(a)),
            );
        }

        let post_actions = [
            (TaskPostAction::None, if is_vi { "Không" } else { "None" }),
            (TaskPostAction::AutoExtract, "ZIP"),
            (TaskPostAction::DefenderScan, "Defender"),
            (TaskPostAction::AutoExtractAndScan, "ZIP + Defender"),
        ];
        let mut post_row = row![].spacing(2);
        for (pa, lbl) in post_actions {
            post_row = post_row.push(
                button(text(lbl).font(UI_MEDIUM).size(10.0))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, form.post_action == pa, 7.0))
                    .on_press(Message::AddFormPostActionChanged(pa)),
            );
        }

        body = body.push(
            container(
                column![
                    row![
                        text_input("Referer", &form.referer)
                            .on_input(Message::AddFormRefererChanged)
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                        text_input("User-Agent", &form.user_agent)
                            .on_input(Message::AddFormUserAgentChanged)
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                    ]
                    .spacing(6),
                    text_input("Cookies (a=1; b=2)", &form.cookies)
                        .on_input(Message::AddFormCookiesChanged)
                        .font(MONO_REGULAR)
                        .size(10.5)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fill)
                        .style(glass_input_style(t)),
                    row![
                        text_input("HTTP Basic User", &form.auth_user)
                            .on_input(Message::AddFormAuthUserChanged)
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                        text_input("HTTP Basic Password", &form.auth_pass)
                            .on_input(Message::AddFormAuthPassChanged)
                            .secure(true)
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                    ]
                    .spacing(6),
                    row![
                        container(algo_row).padding(2).style(segmented_track_style(t, 9.0)),
                        text_input("Expected Checksum Hash...", &form.expected_checksum)
                            .on_input(Message::AddFormChecksumChanged)
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    row![
                        text(if is_vi { "Sau khi xong:" } else { "Post-action:" })
                            .font(UI_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted),
                        container(post_row).padding(2).style(segmented_track_style(t, 9.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(inset_box_style(t)),
        );
    }

    let footer = row![
        if !is_edit {
            compact_toggle(
                t,
                if is_vi { "Tải ngay lập tức" } else { "Start immediately" },
                form.start_immediately,
                Message::AddFormToggleStartNow,
            )
        } else {
            Space::new().width(Length::Shrink).into()
        },
        Space::new().width(Length::Fill),
        button(text(if is_vi { "Hủy" } else { "Cancel" }).font(UI_MEDIUM).size(11.0))
            .padding(Padding::from([7, 14]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::CloseAddDownloadModal),
        button(
            row![
                svg_icon(
                    if is_edit {
                        Icon::Save
                    } else if form.start_immediately {
                        Icon::Play
                    } else {
                        Icon::Clock
                    },
                    12.5,
                    t.text_on_accent,
                ),
                text(if is_edit {
                    if is_vi { "Lưu thay đổi" } else { "Save Changes" }
                } else if form.start_immediately {
                    if is_vi { "Bắt đầu tải" } else { "Start Download" }
                } else if is_vi {
                    "Lưu tải sau"
                } else {
                    "Queue Later"
                })
                .font(UI_SEMIBOLD)
                .size(11.5),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([7, 18]))
        .style(primary_btn_style(t))
        .on_press(Message::AddFormSubmit),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    body = body.push(h_divider(t)).push(footer);

    center_modal(
        container(scrollable(body).style(glass_scrollable_style(t)))
            .max_width(640.0)
            .max_height(660.0)
            .padding(Padding::from([18, 20]))
            .style(glass_elevated_style(t)),
        Message::CloseAddDownloadModal,
        t,
    )
}

pub fn view_delete_confirm_modal<'a>(
    state: &'a DeleteConfirmState,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let count = state.task_ids.len();
    let card = container(
        column![
            row![
                svg_icon(Icon::AlertTriangle, 18.0, t.danger_text),
                text(if is_vi {
                    format!("Xóa {count} tác vụ tải xuống?")
                } else {
                    format!("Delete {count} download task(s)?")
                })
                .font(DISPLAY_SEMIBOLD)
                .size(15.0)
                .color(t.text_primary),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
            text(if is_vi {
                "Tác vụ đang chạy sẽ được dừng an toàn và dọn dẹp tệp tạm .minpart / HLS."
            } else {
                "Active transfers will be stopped cleanly and temporary .minpart / HLS files removed."
            })
            .font(UI_REGULAR)
            .size(11.5)
            .color(t.text_secondary),
            container(compact_toggle(
                t,
                if is_vi {
                    "Xóa luôn tệp đã tải trên ổ đĩa"
                } else {
                    "Also delete downloaded file(s) from disk"
                },
                state.delete_files,
                Message::ToggleDeleteFilesFromDisk,
            ))
            .width(Length::Fill)
            .padding(Padding::from([9, 12]))
            .style(inset_box_style(t)),
            row![
                Space::new().width(Length::Fill),
                button(text(if is_vi { "Hủy" } else { "Cancel" }).font(UI_MEDIUM).size(11.0))
                    .padding(Padding::from([7, 14]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::CancelDelete),
                button(
                    row![
                        svg_icon(Icon::Trash2, 12.5, t.danger_text),
                        text(if is_vi { "Xác nhận xóa" } else { "Confirm Delete" })
                            .font(UI_SEMIBOLD)
                            .size(11.2),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([7, 16]))
                .style(danger_btn_style(t))
                .on_press(Message::ConfirmDelete),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
    .width(Length::Fixed(430.0))
    .padding(Padding::from([20, 22]))
    .style(glass_elevated_style(t));

    center_modal(card, Message::CancelDelete, t)
}

pub fn view_checksum_modal<'a>(
    state: &'a ChecksumModalState,
    task_name: &'a str,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let algos = [
        ChecksumAlgorithm::Md5,
        ChecksumAlgorithm::Sha1,
        ChecksumAlgorithm::Sha256,
        ChecksumAlgorithm::Sha512,
        ChecksumAlgorithm::Blake3,
        ChecksumAlgorithm::Crc32,
    ];
    let mut algo_row = row![].spacing(2);
    for a in algos {
        algo_row = algo_row.push(
            button(text(format_checksum_algo(a)).font(MONO_BOLD).size(10.0))
                .padding(Padding::from([5, 10]))
                .style(segmented_item_style(t, state.algo == a, 8.0))
                .on_press(Message::ChecksumAlgoSelected(a)),
        );
    }

    let mut body = column![
        row![
            svg_icon(Icon::Hash, 15.0, t.accent_text),
            text(if is_vi {
                "XÁC THỰC TOÀN VẸN CHECKSUM"
            } else {
                "CHECKSUM INTEGRITY VERIFIER"
            })
            .font(DISPLAY_SEMIBOLD)
            .size(14.5)
            .color(t.text_primary),
            Space::new().width(Length::Fill),
            icon_square_btn(
                Icon::X,
                13.0,
                28.0,
                t.text_secondary,
                false,
                8.0,
                Message::CloseChecksumModal,
                t,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(truncate_end(task_name, 56))
            .font(MONO_MEDIUM)
            .size(10.8)
            .color(t.accent_text),
        h_divider(t),
        container(algo_row)
            .padding(2)
            .style(segmented_track_style(t, 10.0)),
        text_input(
            if is_vi {
                "Dán mã hash dự kiến để so khớp (để trống nếu chỉ muốn tính mã hash)..."
            } else {
                "Paste expected hash to compare (leave blank to compute only)..."
            },
            &state.expected_input,
        )
        .on_input(Message::ChecksumExpectedChanged)
        .on_submit(Message::RunChecksumVerify)
        .font(MONO_REGULAR)
        .size(11.0)
        .padding(Padding::from([7, 10]))
        .width(Length::Fill)
        .style(glass_input_style(t)),
    ]
    .spacing(10);

    if let Some(ref res) = state.result {
        let (v_icon, v_lbl, v_bg, v_bd, v_fg) = match res.matched {
            Some(true) => (
                Icon::CheckCircle,
                if is_vi { "KHỚP CHÍNH XÁC 100%" } else { "EXACT MATCH" },
                t.ok_bg,
                t.ok,
                t.ok_text,
            ),
            Some(false) => (
                Icon::AlertTriangle,
                if is_vi {
                    "KHÔNG KHỚP (TỆP CÓ THỂ BỊ LỖI)"
                } else {
                    "MISMATCH"
                },
                t.danger_bg,
                t.danger,
                t.danger_text,
            ),
            None => (
                Icon::CheckCircle,
                if is_vi { "ĐÃ TÍNH MÃ HASH" } else { "HASH COMPUTED" },
                t.accent_soft,
                t.accent_border,
                t.accent_text,
            ),
        };
        body = body.push(
            container(
                column![
                    row![
                        container(
                            row![
                                svg_icon(v_icon, 12.0, v_fg),
                                text(v_lbl).font(MONO_BOLD).size(10.2).color(v_fg),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding(Padding::from([3, 9]))
                        .style(badge_pill_style(v_bg, v_bd, v_fg)),
                        Space::new().width(Length::Fill),
                        button(icon_label(
                            Icon::Copy,
                            11.5,
                            t.text_secondary,
                            if is_vi { "Chép Hash" } else { "Copy Hash" },
                            10.2,
                        ))
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, false, 7.0))
                        .on_press(Message::CopyComputedChecksum),
                    ]
                    .align_y(Alignment::Center),
                    text(&res.computed_checksum)
                        .font(MONO_REGULAR)
                        .size(10.2)
                        .color(t.text_primary),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(inset_box_style(t)),
        );
    }

    body = body.push(
        row![
            Space::new().width(Length::Fill),
            button(text(if is_vi { "Đóng" } else { "Close" }).font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([7, 14]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::CloseChecksumModal),
            button(
                row![
                    svg_icon(Icon::ShieldCheck, 12.5, t.text_on_accent),
                    text(if state.computing {
                        if is_vi { "Đang băm tệp..." } else { "Hashing..." }
                    } else if is_vi {
                        "Tính & Xác thực"
                    } else {
                        "Compute & Verify"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.2),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([7, 16]))
            .style(primary_btn_style(t))
            .on_press(Message::RunChecksumVerify),
        ]
        .spacing(8),
    );

    center_modal(
        container(body)
            .width(Length::Fixed(540.0))
            .padding(Padding::from([18, 20]))
            .style(glass_elevated_style(t)),
        Message::CloseChecksumModal,
        t,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn view_update_modal<'a>(
    info: &'a UpdateInfo,
    installing: bool,
    progress: Option<&'a UpdateProgressEvent>,
    error: Option<&'a str>,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let mut body = column![
        row![
            svg_icon(Icon::Sparkles, 18.0, t.accent_text),
            column![
                text(if is_vi {
                    "CẬP NHẬT MIN DOWNLOADER"
                } else {
                    "MIN DOWNLOADER UPDATE"
                })
                .font(DISPLAY_SEMIBOLD)
                .size(15.0)
                .color(t.text_primary),
                text(format!(
                    "v{}  →  v{}  ·  Ed25519 Signed",
                    info.current_version,
                    info.latest_version.as_deref().unwrap_or(&info.current_version)
                ))
                .font(MONO_BOLD)
                .size(11.0)
                .color(t.accent_text),
            ]
            .spacing(2),
            Space::new().width(Length::Fill),
            icon_square_btn(
                Icon::X,
                13.0,
                28.0,
                t.text_secondary,
                false,
                8.0,
                Message::CloseUpdateModal,
                t,
            ),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
        h_divider(t),
        section_heading(t, if is_vi { "GHI CHÚ PHÁT HÀNH" } else { "RELEASE NOTES" }),
        container(
            scrollable(
                text(
                    info.release_notes
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Security & performance improvements."),
                )
                .font(UI_REGULAR)
                .size(11.2)
                .color(t.text_secondary),
            )
            .height(Length::Fixed(180.0))
            .style(glass_scrollable_style(t)),
        )
        .width(Length::Fill)
        .padding(Padding::from([10, 12]))
        .style(inset_box_style(t)),
    ]
    .spacing(10);

    if let Some(ev) = progress {
        let frac = (ev.percent.clamp(0.0, 100.0) / 100.0) as f32;
        body = body.push(
            column![
                text(ev.message.as_deref().unwrap_or(ev.stage.as_str()))
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text),
                progress_bar(0.0..=1.0, frac)
                    .length(Length::Fill)
                    .girth(Length::Fixed(7.0))
                    .style(glass_progress_style(t)),
            ]
            .spacing(4),
        );
    }

    if let Some(err) = error {
        body = body.push(
            container(
                row![
                    svg_icon(Icon::AlertTriangle, 13.0, t.danger_text),
                    text(err).font(UI_REGULAR).size(11.0).color(t.danger_text),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(badge_pill_style(t.danger_bg, t.danger, t.danger_text)),
        );
    }

    body = body.push(
        row![
            button(
                text(if is_vi { "Bỏ qua bản này" } else { "Skip Version" })
                    .font(UI_MEDIUM)
                    .size(10.5),
            )
            .padding(Padding::from([6, 11]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::SkipUpdateVersion),
            button(icon_label(
                Icon::ExternalLink,
                11.5,
                t.text_secondary,
                "GitHub Release",
                10.5,
            ))
            .padding(Padding::from([6, 11]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::OpenReleasePage),
            Space::new().width(Length::Fill),
            button(
                row![
                    svg_icon(Icon::Download, 12.5, t.text_on_accent),
                    text(if installing {
                        if is_vi {
                            "Đang tải & xác thực..."
                        } else {
                            "Downloading & Verifying..."
                        }
                    } else if is_vi {
                        "Cài đặt ngay"
                    } else {
                        "Install Update"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([7, 16]))
            .style(primary_btn_style(t))
            .on_press(Message::InstallUpdate),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    center_modal(
        container(body)
            .width(Length::Fixed(560.0))
            .padding(Padding::from([20, 22]))
            .style(glass_elevated_style(t)),
        Message::CloseUpdateModal,
        t,
    )
}

pub fn view_command_palette_modal<'a>(
    state: &'a CommandPaletteState,
    tasks: &'a [DownloadTaskSnapshot],
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let items = build_palette_commands(&state.query, tasks, is_vi);
    let mut list = column![].spacing(4);
    for (idx, cmd) in items.iter().enumerate() {
        let active = idx == state.highlighted.min(items.len().saturating_sub(1));
        list = list.push(
            button(
                row![
                    svg_icon(
                        cmd.icon,
                        14.0,
                        if active { t.accent_text } else { t.text_secondary },
                    ),
                    column![
                        text(cmd.title.clone())
                            .font(UI_SEMIBOLD)
                            .size(11.8)
                            .color(t.text_primary),
                        text(cmd.subtitle.clone())
                            .font(MONO_REGULAR)
                            .size(9.8)
                            .color(t.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    if !cmd.shortcut.is_empty() {
                        Element::from(
                            container(
                                text(cmd.shortcut)
                                    .font(MONO_BOLD)
                                    .size(9.5)
                                    .color(t.accent_text),
                            )
                            .padding(Padding::from([2, 7]))
                            .style(badge_pill_style(
                                t.surface_inset,
                                t.border_hairline,
                                t.accent_text,
                            )),
                        )
                    } else {
                        Space::new().width(Length::Shrink).into()
                    },
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 10]))
            .style(ghost_btn_style(t, active, 9.0))
            .on_press(Message::CommandPaletteRunIndex(idx)),
        );
    }

    let card = container(
        column![
            row![
                svg_icon(Icon::Search, 14.5, t.accent_text),
                text_input(
                    if is_vi {
                        "Gõ lệnh hoặc tên tệp... (Enter để chạy · Esc để đóng)"
                    } else {
                        "Type a command or filename... (Enter to run · Esc to close)"
                    },
                    &state.query,
                )
                .on_input(Message::CommandPaletteQueryChanged)
                .on_submit(Message::CommandPaletteExecute)
                .font(UI_REGULAR)
                .size(12.5)
                .padding(Padding::from([8, 10]))
                .width(Length::Fill)
                .style(glass_input_style(t)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            h_divider(t),
            scrollable(list)
                .height(Length::Fixed(310.0))
                .style(glass_scrollable_style(t)),
        ]
        .spacing(8),
    )
    .width(Length::Fixed(540.0))
    .padding(Padding::from([16, 18]))
    .style(glass_elevated_style(t));

    center_modal(card, Message::ToggleCommandPalette, t)
}

pub fn view_context_menu_modal<'a>(
    task: &'a DownloadTaskSnapshot,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let id = &task.id;
    let is_zip = task.file_name.to_ascii_lowercase().ends_with(".zip");
    let item = |icon: Icon, color: Color, lbl: &'a str, msg: Message| -> Element<'a, Message> {
        button(
            row![
                svg_icon(icon, 13.5, color),
                text(lbl).font(UI_MEDIUM).size(11.5).color(t.text_primary),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([7, 12]))
        .style(ghost_btn_style(t, false, 8.0))
        .on_press(msg)
        .into()
    };

    let mut col = column![
        row![
            text(truncate_end(&task.file_name, 34))
                .font(UI_SEMIBOLD)
                .size(12.0)
                .color(t.accent_text)
                .width(Length::Fill),
            icon_square_btn(
                Icon::X,
                12.0,
                26.0,
                t.text_secondary,
                false,
                7.0,
                Message::CloseContextMenu,
                t,
            ),
        ]
        .align_y(Alignment::Center),
        h_divider(t),
    ]
    .spacing(4);

    if is_active_status(task.status) {
        col = col.push(item(
            Icon::Pause,
            t.warn_text,
            if is_vi { "Tạm dừng" } else { "Pause" },
            Message::PauseTask(id.clone()),
        ));
    } else if task.status != TaskStatus::Completed {
        col = col.push(item(
            Icon::Play,
            t.ok_text,
            if is_vi { "Tiếp tục tải" } else { "Resume" },
            Message::ResumeTask(id.clone()),
        ));
    } else {
        col = col.push(item(
            Icon::Play,
            t.ok_text,
            if is_vi { "Mở tệp" } else { "Open File" },
            Message::OpenTaskFile(id.clone()),
        ));
    }

    col = col
        .push(item(
            Icon::FolderOpen,
            t.text_secondary,
            if is_vi { "Hiển thị trong Explorer" } else { "Show in Explorer" },
            Message::OpenTaskFolder(id.clone()),
        ))
        .push(item(
            Icon::ExternalLink,
            t.accent_text,
            if is_vi {
                "Mở cửa sổ tiến độ riêng"
            } else {
                "Open Transfer Progress Popup"
            },
            Message::OpenTransferWindow(id.clone()),
        ))
        .push(item(
            Icon::Edit,
            t.text_secondary,
            if is_vi { "Chỉnh sửa thuộc tính..." } else { "Edit Properties..." },
            Message::OpenEditPropertiesModal(id.clone()),
        ))
        .push(item(
            Icon::Hash,
            t.text_secondary,
            if is_vi { "Kiểm tra Checksum..." } else { "Verify Checksum..." },
            Message::OpenChecksumModal(id.clone()),
        ))
        .push(item(
            Icon::RefreshCw,
            t.text_secondary,
            if is_vi {
                "Làm mới URL tải (từ Clipboard)"
            } else {
                "Refresh URL (from Clipboard)"
            },
            Message::RefreshTaskUrl(id.clone()),
        ))
        .push(item(
            Icon::ShieldCheck,
            t.ok_text,
            if is_vi { "Quét Windows Defender" } else { "Scan with Windows Defender" },
            Message::ScanTaskDefender(id.clone()),
        ));

    if is_zip && task.status == TaskStatus::Completed {
        col = col.push(item(
            Icon::Archive,
            t.warn_text,
            if is_vi { "Giải nén ZIP an toàn" } else { "Safe Extract ZIP" },
            Message::ExtractTaskZip(id.clone()),
        ));
    }

    col = col
        .push(item(
            Icon::Copy,
            t.text_secondary,
            if is_vi { "Sao chép URL" } else { "Copy URL" },
            Message::CopyTaskUrl(id.clone()),
        ))
        .push(h_divider(t))
        .push(
            button(
                row![
                    svg_icon(Icon::Trash2, 13.0, t.danger_text),
                    text(if is_vi { "Xóa tác vụ..." } else { "Delete Task..." })
                        .font(UI_SEMIBOLD)
                        .size(11.2),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 12]))
            .style(danger_btn_style(t))
            .on_press(Message::RequestDeleteTask(id.clone())),
        );

    center_modal(
        container(col)
            .width(Length::Fixed(340.0))
            .padding(Padding::from([16, 18]))
            .style(glass_elevated_style(t)),
        Message::CloseContextMenu,
        t,
    )
}

fn center_modal<'a>(
    card: impl Into<Element<'a, Message>>,
    dismiss: Message,
    t: StudioTheme,
) -> Element<'a, Message> {
    let scrim = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(modal_scrim_style(t)),
    )
    .on_press(dismiss);

    let centered = container(mouse_area(card.into()).on_press(Message::NoOp))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(20);

    iced::widget::stack![scrim, centered].into()
}
