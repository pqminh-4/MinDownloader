//! Main Pro Workstation Views (VisionOS Spatial Glass — MinDesign v3.2):
//! - 3-Capsule Spatial Header (Brand | URL + Paste + Probe + Tải ngay + Media 4K | MV3 + ⌘K + VI/EN + Win)
//! - 6-Item Left Floating Vertical Pill Dock (zero scroll, Z-space hover-expand)
//! - Centered Bottom Floating Action Dock
//! - Pixel-Aligned Modern Glass Transfer Rows (~56px) + Status/Category/Sort toolbar
//! - Right Telemetry Inspector (330px) with 60s Sparkline + Segmented Details/Logs + 2-col SVG actions.

use std::collections::HashSet;

use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, scrollable, stack, text, text_input,
    Space,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Padding};
use min_core::models::{
    AppSettings, ConnectionLogEntry, DownloadCategory, DownloadQueue, DownloadTaskSnapshot,
    PostQueueAction, ProbeUrlResult, RpcBridgeStatus, TaskStatus, UpdateInfo,
};
use min_core::scheduler::PowerCountdownPayload;
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::dock::{bottom_action_dock, FloatingDockState};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, dock_item_style, floating_dock_style_expanded,
    ghost_btn_style, glass_card_style, glass_progress_style, glass_scrollable_style,
    header_pill_style, inset_box_style, media_violet_btn_style, primary_btn_style,
    segmented_item_style, segmented_track_style, topbar_style, workstation_dense_dock_style,
    StudioTheme,
};
use minstudio_ui::widgets::{h_divider, section_heading, v_divider};
use minstudio_ui::{svg_icon, BackdropStatus, Icon, DOCK_METRICS};

use crate::messages::{FilterView, Message, SortColumn, StatusFilter};
use crate::styles::{
    category_icon_tile, category_visual, danger_btn_style, dock_icon_orb, icon_label,
    icon_square_btn, is_active_status, svg_checkbox, tone_fg, workstation_capsule_input_style,
    workstation_row_style, workstation_status_pill_btn, workstation_table_panel_style,
};
use crate::telemetry_widgets::{
    build_32_segment_slots, format_bytes, format_eta, format_integrity_status,
    format_speed_compact, infer_protocol, is_single_stream_or_hls, task_progress_ratio,
    task_status_badge, truncate_end, truncate_middle, velocity_sparkline, workstation_byte_ribbon,
    ThroughputStats,
};

// Shared pixel-exact table column metrics (header & rows share IDENTICAL widths + spacing!)
const COL_CHECK: f32 = 24.0;
const COL_STATUS: f32 = 70.0;
const COL_PROGRESS: f32 = 112.0;
const COL_METRICS: f32 = 92.0;
const COL_ACTIONS: f32 = 92.0;
const ROW_COL_GAP: f32 = 8.0;

#[allow(clippy::too_many_arguments)]
pub fn view_main_header<'a>(
    main_id: window::Id,
    url_input: &'a str,
    probing: bool,
    is_media_active: bool,
    rpc_status: &'a RpcBridgeStatus,
    update_info: Option<&'a UpdateInfo>,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let height = DOCK_METRICS.header_height.max(t.palette.titlebar_height);

    // Cluster 1 (Left): Floating Brand + Version Pill
    let brand_pill = mouse_area(
        container(
            row![
                minstudio_logo(20.0),
                text("MinDownloader")
                    .font(DISPLAY_SEMIBOLD)
                    .size(13.0)
                    .color(t.text_primary),
                container(
                    text(concat!("v", env!("CARGO_PKG_VERSION")))
                        .font(MONO_BOLD)
                        .size(9.5)
                        .color(t.accent_text),
                )
                .padding(Padding::from([2, 7]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                )),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([6, 12]))
        .style(header_pill_style(t)),
    )
    .on_press(Message::DragWindow(main_id));

    // Cluster 2 (Center): Quick URL Command + Dual CTA (+ Tải ngay & Media 4K) + Full Options
    let media_icon_col = if is_media_active {
        Color::WHITE
    } else if t.is_dark {
        Color::from_rgb(0.867, 0.839, 0.996)
    } else {
        Color::from_rgb(0.427, 0.157, 0.851)
    };

    let center_capsule = container(
        row![
            Space::new().width(6),
            svg_icon(Icon::Link, 13.5, t.text_muted),
            text_input(
                if is_vi {
                    "Dán URL tải trực tiếp, YouTube 4K hoặc .m3u8..."
                } else {
                    "Paste direct file URL, YouTube 4K, or .m3u8..."
                },
                url_input,
            )
            .on_input(Message::UrlInputChanged)
            .on_submit(Message::QuickAddDownload)
            .font(MONO_REGULAR)
            .size(11.5)
            .padding(Padding::from([5, 8]))
            .width(Length::Fill)
            .style(workstation_capsule_input_style(t)),
            button(icon_label(
                Icon::ClipboardPaste,
                12.0,
                t.text_secondary,
                if is_vi { "Dán" } else { "Paste" },
                10.8,
            ))
            .padding(Padding::from([5, 9]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(Message::PasteUrlFromClipboard),
            button(icon_label(
                Icon::Radar,
                12.0,
                if probing { t.accent_text } else { t.text_secondary },
                if probing {
                    "…"
                } else if is_vi {
                    "Dò"
                } else {
                    "Probe"
                },
                10.8,
            ))
            .padding(Padding::from([5, 9]))
            .style(ghost_btn_style(t, probing, 999.0))
            .on_press(Message::ProbeUrl),
            button(
                row![
                    svg_icon(Icon::Plus, 12.0, t.text_on_accent),
                    text(if is_vi { "Tải ngay" } else { "Download" })
                        .font(UI_SEMIBOLD)
                        .size(11.0),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 12]))
            .style(primary_btn_style(t))
            .on_press(Message::QuickAddDownload),
            button(
                row![
                    svg_icon(Icon::Film, 12.0, media_icon_col),
                    text("Media 4K").font(UI_SEMIBOLD).size(11.0),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(media_violet_btn_style(t, is_media_active))
            .on_press(Message::OpenMediaFromHeader),
            icon_square_btn(
                Icon::Sliders,
                13.0,
                26.0,
                t.text_secondary,
                false,
                999.0,
                Message::OpenAddDownloadModal(
                    (!url_input.trim().is_empty()).then(|| url_input.to_string()),
                ),
                t,
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([3, 6]))
    .width(Length::FillPortion(6))
    .max_width(680.0)
    .style(header_pill_style(t));

    // Cluster 3 (Right): MV3 Status + Ctrl+K + Update Badge + VI/EN + SVG Window Controls
    let rpc_ok = rpc_status.running;
    let rpc_port = rpc_status.bound_port.unwrap_or(rpc_status.configured_port);
    let live_dot = container(Space::new().width(6).height(6)).style(move |_| container::Style {
        background: Some(Background::Color(if rpc_ok { t.ok } else { t.danger })),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });

    let rpc_pill = button(
        row![
            live_dot,
            text(if rpc_ok {
                format!("MV3 :{rpc_port}")
            } else {
                "MV3 OFF".to_string()
            })
            .font(MONO_BOLD)
            .size(9.8),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([4, 9]))
    .style(workstation_status_pill_btn(
        if rpc_ok { t.ok_bg } else { t.danger_bg },
        if rpc_ok { t.ok } else { t.danger },
        if rpc_ok { t.ok_text } else { t.danger_text },
    ))
    .on_press(Message::SelectFilter(FilterView::Settings));

    let palette_btn = button(
        row![
            svg_icon(Icon::Command, 11.0, t.text_secondary),
            text("K").font(MONO_BOLD).size(10.0),
        ]
        .spacing(3)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([4, 8]))
    .style(ghost_btn_style(t, false, 999.0))
    .on_press(Message::ToggleCommandPalette);

    let mut right_row = row![rpc_pill, palette_btn]
        .spacing(5)
        .align_y(Alignment::Center);

    if let Some(info) = update_info.filter(|u| u.available) {
        let ver = info.latest_version.as_deref().unwrap_or("new");
        right_row = right_row.push(
            button(text(format!("v{ver}")).font(MONO_BOLD).size(9.8))
                .padding(Padding::from([4, 9]))
                .style(workstation_status_pill_btn(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                ))
                .on_press(Message::OpenUpdateModal),
        );
    }

    right_row = right_row
        .push(
            button(text(if is_vi { "VI" } else { "EN" }).font(MONO_BOLD).size(10.0))
                .padding(Padding::from([4, 8]))
                .style(ghost_btn_style(t, true, 999.0))
                .on_press(Message::ToggleLanguage),
        )
        .push(v_divider(t, 14.0))
        .push(icon_square_btn(
            Icon::Minus,
            12.0,
            26.0,
            t.text_secondary,
            false,
            999.0,
            Message::MinimizeWindow(main_id),
            t,
        ))
        .push(icon_square_btn(
            Icon::Maximize2,
            11.0,
            26.0,
            t.text_secondary,
            false,
            999.0,
            Message::ToggleMaximize(main_id),
            t,
        ))
        .push(
            button(
                container(svg_icon(Icon::X, 12.0, t.danger_text))
                    .width(Length::Fixed(26.0))
                    .height(Length::Fixed(26.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(0)
            .style(close_btn_style(t))
            .on_press(Message::WindowCloseRequested(main_id)),
        );

    let right_pill = container(right_row)
        .padding(Padding::from([3, 6]))
        .style(header_pill_style(t));

    let drag_left = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::DragWindow(main_id));
    let drag_right = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::DragWindow(main_id));

    container(
        row![brand_pill, drag_left, center_capsule, drag_right, right_pill]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding {
        top: 10.0,
        right: 14.0,
        bottom: 4.0,
        left: 14.0,
    })
    .style(topbar_style(t))
    .into()
}

/// Ultra-clean 6-Item VisionOS Left Floating Vertical Pill Dock (ZERO scrollbar!).
#[allow(clippy::too_many_arguments)]
pub fn view_main_dock<'a>(
    dock: &FloatingDockState,
    filter: &FilterView,
    tasks: &'a [DownloadTaskSnapshot],
    queues: &'a [DownloadQueue],
    rpc_status: &'a RpcBridgeStatus,
    total_speed_bps: u64,
    disk_free_bytes: Option<u64>,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let expand_progress = dock.expand_progress();
    let show_labels = dock.width >= 118.0;

    let total_all = tasks.len();
    let total_active = tasks.iter().filter(|tk| is_active_status(tk.status)).count();
    let total_done = tasks
        .iter()
        .filter(|tk| tk.status == TaskStatus::Completed)
        .count();
    let running_queues = queues.iter().filter(|q| q.is_running).count();

    let all_sub = if is_vi {
        format!("{total_all} tác vụ")
    } else {
        format!("{total_all} tasks")
    };
    let active_sub = if total_speed_bps > 0 {
        format!("{} live", format_speed_compact(total_speed_bps))
    } else if is_vi {
        "Sẵn sàng 32 luồng".to_string()
    } else {
        "32-thread standby".to_string()
    };
    let done_sub = if is_vi {
        "BLAKE3 · Đã xong".to_string()
    } else {
        "BLAKE3 verified".to_string()
    };
    let queue_sub = if running_queues > 0 {
        if is_vi {
            format!("{running_queues} đang chạy")
        } else {
            format!("{running_queues} running")
        }
    } else if is_vi {
        format!("{} hàng đợi", queues.len())
    } else {
        format!("{} queue(s)", queues.len())
    };
    let rpc_port = rpc_status.bound_port.unwrap_or(rpc_status.configured_port);
    let rpc_sub = if rpc_status.running {
        format!("MV3 :{rpc_port} ON")
    } else {
        format!("MV3 :{rpc_port} OFF")
    };

    let dock_entry = |icon: Icon,
                      accent: Color,
                      label: &'a str,
                      sublabel: String,
                      sub_color: Color,
                      count: Option<usize>,
                      target: FilterView,
                      active: bool|
     -> Element<'a, Message> {
        let orb = dock_icon_orb(icon, accent, active, t);
        let body: Element<'a, Message> = if show_labels {
            let mut r = row![
                orb,
                column![
                    text(label)
                        .font(if active { UI_SEMIBOLD } else { UI_MEDIUM })
                        .size(12.0)
                        .color(if active { t.accent_text } else { t.text_primary }),
                    text(sublabel)
                        .font(MONO_REGULAR)
                        .size(9.2)
                        .color(sub_color),
                ]
                .spacing(1)
                .width(Length::Fill),
            ]
            .spacing(9)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            if let Some(n) = count.filter(|&c| c > 0) {
                r = r.push(
                    container(
                        text(n.to_string())
                            .font(MONO_BOLD)
                            .size(9.5)
                            .color(if active { t.accent_text } else { t.text_secondary }),
                    )
                    .padding(Padding::from([2, 6]))
                    .style(badge_pill_style(
                        if active { t.accent_soft } else { t.surface_inset },
                        if active { t.accent_border } else { t.border_hairline },
                        if active { t.accent_text } else { t.text_secondary },
                    )),
                );
            }
            r.into()
        } else {
            container(orb)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .into()
        };

        button(body)
            .width(Length::Fill)
            .padding(if show_labels {
                Padding::from([6, 7])
            } else {
                Padding::from([6, 4])
            })
            .style(dock_item_style(t, active))
            .on_press(Message::SelectFilter(target))
            .into()
    };

    let mut top_group = column![].spacing(4).width(Length::Fill);
    if show_labels {
        top_group = top_group.push(
            container(section_heading(
                t,
                if is_vi { "TẢI XUỐNG" } else { "DOWNLOADS" },
            ))
            .padding(Padding::from([2, 8])),
        );
    }

    top_group = top_group
        .push(dock_entry(
            Icon::Layers,
            t.accent_from,
            if is_vi { "Tất cả" } else { "All Transfers" },
            all_sub,
            t.text_muted,
            Some(total_all),
            FilterView::All,
            *filter == FilterView::All,
        ))
        .push(dock_entry(
            Icon::Zap,
            t.ok,
            if is_vi { "Đang tải" } else { "Active" },
            active_sub,
            if total_speed_bps > 0 {
                t.ok_text
            } else {
                t.text_muted
            },
            Some(total_active),
            FilterView::Active,
            *filter == FilterView::Active,
        ))
        .push(dock_entry(
            Icon::CheckCircle,
            t.accent_lobe3,
            if is_vi { "Hoàn tất" } else { "Completed" },
            done_sub,
            t.text_muted,
            Some(total_done),
            FilterView::Completed,
            *filter == FilterView::Completed,
        ))
        .push(Space::new().height(8));

    if show_labels {
        top_group = top_group.push(
            container(section_heading(
                t,
                if is_vi { "CÔNG CỤ & LỊCH" } else { "TOOLS & QUEUES" },
            ))
            .padding(Padding::from([2, 8])),
        );
    }

    top_group = top_group
        .push(dock_entry(
            Icon::ListChecks,
            t.warn,
            if is_vi { "Tải hàng loạt" } else { "Batch Wildcard" },
            "[01-99] · .ef2".to_string(),
            t.text_muted,
            None,
            FilterView::Batch,
            *filter == FilterView::Batch,
        ))
        .push(dock_entry(
            Icon::Clock,
            t.accent_to,
            if is_vi { "Hàng đợi & Lịch" } else { "Queues & Sched" },
            queue_sub,
            if running_queues > 0 {
                t.ok_text
            } else {
                t.text_muted
            },
            Some(queues.len()),
            FilterView::Queues,
            *filter == FilterView::Queues,
        ));

    // Pinned footer: Settings & RPC + Disk Free + Pin Toggle
    let mut footer = column![
        h_divider(t),
        Space::new().height(4),
        dock_entry(
            Icon::Settings,
            if rpc_status.running { t.ok } else { t.text_secondary },
            if is_vi { "Cài đặt & RPC" } else { "Settings & RPC" },
            rpc_sub,
            if rpc_status.running {
                t.ok_text
            } else {
                t.danger_text
            },
            None,
            FilterView::Settings,
            *filter == FilterView::Settings,
        ),
    ]
    .spacing(5)
    .width(Length::Fill);

    if show_labels {
        let free_str = disk_free_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "SSD Ready".to_string());
        footer = footer.push(
            container(
                row![
                    svg_icon(Icon::HardDrive, 12.0, t.text_muted),
                    text(if is_vi { "Ổ trống" } else { "Disk Free" })
                        .font(MONO_REGULAR)
                        .size(9.5)
                        .color(t.text_muted)
                        .width(Length::Fill),
                    text(free_str)
                        .font(MONO_BOLD)
                        .size(9.8)
                        .color(t.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 9]))
            .style(inset_box_style(t)),
        );
    }

    let pin_content: Element<'a, Message> = if show_labels {
        row![
            svg_icon(
                if dock.pinned { Icon::Pin } else { Icon::PinOff },
                12.0,
                if dock.pinned { t.ok_text } else { t.text_secondary },
            ),
            text(if dock.pinned {
                if is_vi { "Đang ghim Dock" } else { "Dock Pinned" }
            } else if is_vi {
                "Tự ẩn · Ghim"
            } else {
                "Auto-hide · Pin"
            })
            .font(MONO_MEDIUM)
            .size(9.8)
            .color(if dock.pinned {
                t.ok_text
            } else {
                t.text_secondary
            }),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        svg_icon(
            if dock.pinned { Icon::Pin } else { Icon::PinOff },
            13.0,
            if dock.pinned { t.ok_text } else { t.text_secondary },
        )
    };

    footer = footer.push(
        button(
            container(pin_content)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([6, 8]))
        .style(ghost_btn_style(t, dock.pinned, 999.0))
        .on_press(Message::ToggleDockPin),
    );

    let dock_inner = column![top_group, Space::new().height(Length::Fill), footer]
        .width(Length::Fill)
        .height(Length::Fill);

    let pinned = dock.pinned;
    let dock_box = container(dock_inner)
        .width(Length::Fixed(dock.width))
        .height(Length::Fill)
        .padding(Padding::from([12, 8]))
        .style(move |theme| {
            if pinned {
                workstation_dense_dock_style(t)(theme)
            } else {
                floating_dock_style_expanded(t, expand_progress)(theme)
            }
        });

    mouse_area(dock_box)
        .on_enter(Message::DockHover(true))
        .on_exit(Message::DockHover(false))
        .into()
}

/// Centered Bottom Floating Action Dock (anchored cleanly at bottom of Transfers view).
#[allow(clippy::too_many_arguments)]
pub fn view_bottom_action_dock<'a>(
    settings: &'a AppSettings,
    dropzone_open: bool,
    inspector_open: bool,
    active_count: usize,
    paused_count: usize,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let limit_active = settings.speed_limiter_enabled
        && settings.global_speed_limit_bps.filter(|&b| b > 0).is_some();
    let limit_label = if limit_active {
        format!(
            "{}: {}",
            if is_vi { "Tốc độ" } else { "Limit" },
            format_speed_compact(settings.global_speed_limit_bps.unwrap_or(0))
        )
    } else if is_vi {
        "Tốc độ: MAX".to_string()
    } else {
        "Speed: MAX".to_string()
    };

    let bar = row![
        button(icon_label(
            Icon::Play,
            12.0,
            if paused_count > 0 { t.ok_text } else { t.text_secondary },
            if is_vi { "Tiếp tục tất cả" } else { "Resume All" },
            10.8,
        ))
        .padding(Padding::from([5, 10]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(Message::ResumeAll),
        button(icon_label(
            Icon::Pause,
            12.0,
            if active_count > 0 { t.warn_text } else { t.text_secondary },
            if is_vi { "Tạm dừng tất cả" } else { "Pause All" },
            10.8,
        ))
        .padding(Padding::from([5, 10]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(Message::PauseAll),
        v_divider(t, 16.0),
        button(icon_label(
            Icon::Zap,
            12.0,
            if limit_active { t.accent_text } else { t.text_secondary },
            limit_label,
            10.5,
        ))
        .padding(Padding::from([5, 10]))
        .style(ghost_btn_style(t, limit_active, 999.0))
        .on_press(Message::CycleSpeedLimit),
        button(icon_label(
            Icon::Target,
            12.0,
            if dropzone_open { t.accent_text } else { t.text_secondary },
            "Dropzone",
            10.8,
        ))
        .padding(Padding::from([5, 10]))
        .style(ghost_btn_style(t, dropzone_open, 999.0))
        .on_press(Message::ToggleMiniDropzone),
        button(icon_label(
            Icon::PanelRight,
            12.0,
            if inspector_open { t.accent_text } else { t.text_secondary },
            "Inspector",
            10.8,
        ))
        .padding(Padding::from([5, 10]))
        .style(ghost_btn_style(t, inspector_open, 999.0))
        .on_press(Message::ToggleInspector),
        button(
            row![
                svg_icon(Icon::Plus, 12.0, t.text_on_accent),
                text(if is_vi { "Thêm nâng cao" } else { "New Task" })
                    .font(UI_SEMIBOLD)
                    .size(10.8),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([5, 12]))
        .style(primary_btn_style(t))
        .on_press(Message::OpenAddDownloadModal(None)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    bottom_action_dock(t, bar)
}

#[allow(clippy::too_many_arguments)]
pub fn view_downloads_workspace<'a>(
    all_tasks: &'a [DownloadTaskSnapshot],
    visible_tasks: &[&'a DownloadTaskSnapshot],
    selected_task_id: Option<&'a str>,
    selected_task: Option<&'a DownloadTaskSnapshot>,
    checked_ids: &'a HashSet<String>,
    status_filter: StatusFilter,
    category_filter: Option<DownloadCategory>,
    sort_col: SortColumn,
    sort_asc: bool,
    search_query: &'a str,
    probe_result: Option<&'a ProbeUrlResult>,
    power_countdown: Option<&'a PowerCountdownPayload>,
    file_drag_hover: bool,
    total_speed_bps: u64,
    active_count: usize,
    failed_count: usize,
    completed_count: usize,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let mut col = column![].spacing(10).height(Length::Fill);

    // 1. Cancelable 60-second Power Countdown Banner (when active)
    if let Some(pc) = power_countdown.filter(|p| !p.cancelled && p.remaining_seconds > 0) {
        let act_lbl = match pc.action {
            PostQueueAction::Shutdown => if is_vi { "TẮT MÁY" } else { "SHUTDOWN" },
            PostQueueAction::Sleep => if is_vi { "NGỦ ĐÔNG" } else { "SLEEP" },
            PostQueueAction::Notify => if is_vi { "THÔNG BÁO" } else { "NOTIFY" },
            PostQueueAction::OpenFolder => if is_vi { "MỞ THƯ MỤC" } else { "OPEN FOLDER" },
            PostQueueAction::None => "",
        };
        col = col.push(
            container(
                row![
                    svg_icon(Icon::AlertTriangle, 15.0, t.warn_text),
                    text(format!(
                        "{} {}s — {}",
                        if is_vi { "Tự động thực thi sau" } else { "Scheduled action in" },
                        pc.remaining_seconds,
                        act_lbl
                    ))
                    .font(UI_SEMIBOLD)
                    .size(12.0)
                    .color(t.warn_text)
                    .width(Length::Fill),
                    button(
                        text(if is_vi { "HỦY NGAY" } else { "CANCEL NOW" })
                            .font(MONO_BOLD)
                            .size(10.5),
                    )
                    .padding(Padding::from([5, 12]))
                    .style(danger_btn_style(t))
                    .on_press(Message::CancelPowerCountdown),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 12]))
            .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
        );
    }

    // 2. Inline Probe Preview Banner
    if let Some(pr) = probe_result {
        col = col.push(
            container(
                row![
                    container(text("PROBE").font(MONO_BOLD).size(9.5).color(t.accent_text))
                        .padding(Padding::from([3, 8]))
                        .style(badge_pill_style(
                            t.accent_soft,
                            t.accent_border,
                            t.accent_text,
                        )),
                    column![
                        text(format!(
                            "{}  ·  {}  ·  {}",
                            truncate_end(&pr.suggested_file_name, 52),
                            pr.total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| if is_vi { "Không rõ dung lượng".into() } else { "Unknown size".into() }),
                            if pr.resumable { "Range 206" } else { "Single Stream" }
                        ))
                        .font(UI_SEMIBOLD)
                        .size(11.5)
                        .color(t.text_primary),
                        text(format!(
                            "{}  ·  {}: {}",
                            truncate_middle(&pr.final_url, 60),
                            if is_vi { "Ổ trống" } else { "Disk free" },
                            pr.disk_free_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| "—".into())
                        ))
                        .font(MONO_REGULAR)
                        .size(9.8)
                        .color(t.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text(if is_vi { "Tải ngay" } else { "Download" }).font(UI_SEMIBOLD).size(10.8))
                        .padding(Padding::from([5, 12]))
                        .style(primary_btn_style(t))
                        .on_press(Message::QuickAddDownload),
                    button(text(if is_vi { "Tùy chỉnh" } else { "Options" }).font(UI_MEDIUM).size(10.5))
                        .padding(Padding::from([5, 10]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::OpenAddDownloadModal(Some(pr.url.clone()))),
                    icon_square_btn(
                        Icon::X,
                        12.0,
                        26.0,
                        t.text_muted,
                        false,
                        8.0,
                        Message::DismissProbe,
                        t,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 12]))
            .style(inset_box_style(t)),
        );
    }

    // 3. Toolbar Row 1: Segmented Status Filter Pills + Search Input + Quick Utilities
    let statuses = [
        (StatusFilter::All, if is_vi { "Tất cả" } else { "All" }),
        (StatusFilter::Downloading, if is_vi { "Đang tải" } else { "Active" }),
        (StatusFilter::Paused, if is_vi { "Tạm dừng" } else { "Paused" }),
        (StatusFilter::Queued, if is_vi { "Chờ" } else { "Queued" }),
        (StatusFilter::Completed, if is_vi { "Hoàn tất" } else { "Done" }),
        (StatusFilter::Failed, if is_vi { "Lỗi" } else { "Failed" }),
    ];
    let mut seg_status = row![].spacing(2).align_y(Alignment::Center);
    for (sf, lbl) in statuses {
        seg_status = seg_status.push(
            button(
                text(lbl)
                    .font(if status_filter == sf {
                        UI_SEMIBOLD
                    } else {
                        UI_MEDIUM
                    })
                    .size(10.8),
            )
            .padding(Padding::from([5, 10]))
            .style(segmented_item_style(t, status_filter == sf, 999.0))
            .on_press(Message::SetStatusFilter(sf)),
        );
    }

    let search_box = container(
        row![
            svg_icon(Icon::Search, 12.5, t.text_muted),
            text_input(
                if is_vi {
                    "Lọc tên tệp / URL (Ctrl+F)"
                } else {
                    "Filter files / URLs (Ctrl+F)"
                },
                search_query,
            )
            .on_input(Message::SearchChanged)
            .font(UI_REGULAR)
            .size(11.0)
            .padding(Padding::from([4, 6]))
            .width(Length::Fill)
            .style(workstation_capsule_input_style(t)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(218.0))
    .padding(Padding::from([2, 10]))
    .style(segmented_track_style(t, 999.0));

    let mut toolbar_row1 = row![
        container(seg_status)
            .padding(Padding::from([3, 4]))
            .style(segmented_track_style(t, 999.0)),
        Space::new().width(Length::Fill),
        search_box,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if failed_count > 0 {
        toolbar_row1 = toolbar_row1.push(
            button(icon_label(
                Icon::RefreshCw,
                11.5,
                t.warn_text,
                format!(
                    "{} ({failed_count})",
                    if is_vi { "Thử lại" } else { "Retry" }
                ),
                10.5,
            ))
            .padding(Padding::from([5, 10]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(Message::RetryFailed),
        );
    }
    if completed_count > 0 {
        toolbar_row1 = toolbar_row1.push(
            button(icon_label(
                Icon::Trash2,
                11.5,
                t.text_secondary,
                if is_vi { "Dọn xong" } else { "Clear" },
                10.5,
            ))
            .padding(Padding::from([5, 10]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(Message::ClearCompleted),
        );
    }

    // 4. Toolbar Row 2: Horizontal Category Filter Chips + Compact Sort Pill
    let count_cat = |cat: DownloadCategory| all_tasks.iter().filter(|tk| tk.category == cat).count();
    let mut cat_bar = row![
        button(
            text(format!(
                "{} ({})",
                if is_vi { "Tất cả" } else { "All" },
                all_tasks.len()
            ))
            .font(if category_filter.is_none() {
                UI_SEMIBOLD
            } else {
                UI_MEDIUM
            })
            .size(10.6),
        )
        .padding(Padding::from([4, 10]))
        .style(ghost_btn_style(t, category_filter.is_none(), 9.0))
        .on_press(Message::SetCategoryFilter(None)),
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    let cats = [
        (DownloadCategory::Video, "Video"),
        (DownloadCategory::Music, if is_vi { "Âm nhạc" } else { "Music" }),
        (DownloadCategory::Compressed, if is_vi { "Tệp nén" } else { "Archives" }),
        (DownloadCategory::Programs, if is_vi { "Phần mềm" } else { "Apps" }),
        (DownloadCategory::Documents, if is_vi { "Tài liệu" } else { "Docs" }),
        (DownloadCategory::Other, if is_vi { "Khác" } else { "Other" }),
    ];
    for (cat, lbl) in cats {
        let active = category_filter == Some(cat);
        let (ic, col_ic) = category_visual(cat, t);
        let n = count_cat(cat);
        let mut chip_row = row![
            svg_icon(ic, 11.5, if active { t.accent_text } else { col_ic }),
            text(lbl)
                .font(if active { UI_SEMIBOLD } else { UI_MEDIUM })
                .size(10.5),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        if n > 0 {
            chip_row = chip_row.push(
                text(n.to_string())
                    .font(MONO_BOLD)
                    .size(9.5)
                    .color(if active { t.accent_text } else { t.text_muted }),
            );
        }
        cat_bar = cat_bar.push(
            button(chip_row)
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, active, 9.0))
                .on_press(Message::SetCategoryFilter(Some(cat))),
        );
    }

    let sort_lbl = match sort_col {
        SortColumn::Created => if is_vi { "Mới nhất" } else { "Newest" },
        SortColumn::Name => if is_vi { "Tên tệp" } else { "Name" },
        SortColumn::Size => if is_vi { "Dung lượng" } else { "Size" },
        SortColumn::Progress => if is_vi { "Tiến độ" } else { "Progress" },
        SortColumn::Speed => if is_vi { "Tốc độ" } else { "Speed" },
        SortColumn::Status => if is_vi { "Trạng thái" } else { "Status" },
    };

    let toolbar_row2 = row![
        cat_bar,
        Space::new().width(Length::Fill),
        button(
            row![
                svg_icon(Icon::ArrowUpDown, 11.5, t.text_muted),
                text(sort_lbl).font(MONO_MEDIUM).size(10.2),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 9]))
        .style(ghost_btn_style(t, false, 9.0))
        .on_press(Message::CycleSortColumn),
        icon_square_btn(
            if sort_asc {
                Icon::ArrowUp
            } else {
                Icon::ArrowDown
            },
            12.0,
            25.0,
            t.accent_text,
            false,
            9.0,
            Message::ToggleSortAsc,
            t,
        ),
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    // 5. Bulk Actions Bar (when 1+ rows checked)
    let mut table_inner = column![toolbar_row1, toolbar_row2, h_divider(t)]
        .spacing(8)
        .height(Length::Fill);

    if !checked_ids.is_empty() {
        table_inner = table_inner.push(
            container(
                row![
                    text(format!(
                        "{} {}",
                        checked_ids.len(),
                        if is_vi { "tác vụ đã chọn" } else { "selected" }
                    ))
                    .font(UI_SEMIBOLD)
                    .size(11.2)
                    .color(t.accent_text),
                    Space::new().width(Length::Fill),
                    button(icon_label(
                        Icon::Play,
                        11.5,
                        t.ok_text,
                        if is_vi { "Tiếp tục" } else { "Resume" },
                        10.5,
                    ))
                    .padding(Padding::from([4, 10]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::BulkResumeSelected),
                    button(icon_label(
                        Icon::Pause,
                        11.5,
                        t.warn_text,
                        if is_vi { "Tạm dừng" } else { "Pause" },
                        10.5,
                    ))
                    .padding(Padding::from([4, 10]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::BulkPauseSelected),
                    button(icon_label(
                        Icon::Trash2,
                        11.5,
                        t.danger_text,
                        if is_vi { "Xóa đã chọn" } else { "Delete" },
                        10.5,
                    ))
                    .padding(Padding::from([4, 10]))
                    .style(danger_btn_style(t))
                    .on_press(Message::BulkRequestDeleteSelected),
                    button(text(if is_vi { "Bỏ chọn" } else { "Clear" }).font(UI_MEDIUM).size(10.2))
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::ClearSelection),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 10]))
            .style(inset_box_style(t)),
        );
    }

    // 6. Pixel-Aligned Column Header (identical widths & padding to every row!)
    let all_checked = !visible_tasks.is_empty() && checked_ids.len() >= visible_tasks.len();
    let table_header = row![
        container(svg_checkbox(
            all_checked,
            if all_checked {
                Message::ClearSelection
            } else {
                Message::SelectAllVisible
            },
            t,
        ))
        .width(Length::Fixed(COL_CHECK)),
        text(if is_vi { "TÊN TỆP & NGUỒN" } else { "FILE & SOURCE" })
            .font(MONO_BOLD)
            .size(9.5)
            .color(t.text_muted)
            .width(Length::Fill),
        text(if is_vi { "TRẠNG THÁI" } else { "STATUS" })
            .font(MONO_BOLD)
            .size(9.5)
            .color(t.text_muted)
            .width(Length::Fixed(COL_STATUS)),
        text(if is_vi { "TIẾN ĐỘ" } else { "PROGRESS" })
            .font(MONO_BOLD)
            .size(9.5)
            .color(t.text_muted)
            .width(Length::Fixed(COL_PROGRESS)),
        text(if is_vi { "TỐC ĐỘ / ETA" } else { "SPEED / ETA" })
            .font(MONO_BOLD)
            .size(9.5)
            .color(t.text_muted)
            .width(Length::Fixed(COL_METRICS)),
        container(
            text(if is_vi { "THAO TÁC" } else { "ACTIONS" })
                .font(MONO_BOLD)
                .size(9.5)
                .color(t.text_muted),
        )
        .width(Length::Fixed(COL_ACTIONS))
        .align_x(iced::alignment::Horizontal::Right),
    ]
    .spacing(ROW_COL_GAP)
    .align_y(Alignment::Center)
    .padding(Padding::from([0, 10]));

    table_inner = table_inner.push(table_header);

    // 7. Transfer Rows (~56px modern glass cards, aligned to the pixel)
    let rows_content: Element<'a, Message> = if visible_tasks.is_empty() {
        container(
            column![
                container(svg_icon(Icon::Download, 24.0, t.accent_text))
                    .width(Length::Fixed(54.0))
                    .height(Length::Fixed(54.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                    )),
                text(if is_vi {
                    "Chưa có tác vụ tải xuống nào phù hợp"
                } else {
                    "No matching download tasks yet"
                })
                .font(DISPLAY_SEMIBOLD)
                .size(15.0)
                .color(t.text_primary),
                text(if is_vi {
                    "Dán URL vào thanh trên, bấm Media 4K để tải video, hoặc kéo-thả tệp .txt / .ef2 vào đây."
                } else {
                    "Paste a URL above, click Media 4K for video streams, or drop a .txt / .ef2 list here."
                })
                .font(UI_REGULAR)
                .size(11.5)
                .color(t.text_muted),
                row![
                    button(
                        row![
                            svg_icon(Icon::Plus, 13.0, t.text_on_accent),
                            text(if is_vi { "Thêm URL (Ctrl+N)" } else { "Add URL (Ctrl+N)" })
                                .font(UI_SEMIBOLD)
                                .size(11.5),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 16]))
                    .style(primary_btn_style(t))
                    .on_press(Message::OpenAddDownloadModal(None)),
                    button(
                        row![
                            svg_icon(Icon::Film, 13.0, t.accent_to),
                            text("Media 4K Studio (Ctrl+M)")
                                .font(UI_SEMIBOLD)
                                .size(11.5),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 16]))
                    .style(media_violet_btn_style(t, false))
                    .on_press(Message::OpenMediaFromHeader),
                ]
                .spacing(10),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let mut list = column![].spacing(5);
        for (idx, tk) in visible_tasks.iter().enumerate() {
            let is_selected = selected_task_id == Some(tk.id.as_str());
            let is_checked = checked_ids.contains(&tk.id);
            let (badge_txt, tone) = task_status_badge(tk, is_vi);
            let pct = task_progress_ratio(tk);
            let pct_str = format!("{:.0}%", pct * 100.0);

            let size_summary = match tk.total_bytes {
                Some(tot) if tot > 0 => {
                    if tk.status == TaskStatus::Completed {
                        format_bytes(tot)
                    } else {
                        format!("{} / {}", format_bytes(tk.downloaded_bytes), format_bytes(tot))
                    }
                }
                _ => format_bytes(tk.downloaded_bytes),
            };
            let metric_top = if tk.status == TaskStatus::Downloading {
                format_speed_compact(tk.speed_bps)
            } else if tk.status == TaskStatus::Completed {
                tk.total_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| format_bytes(tk.downloaded_bytes))
            } else {
                "—".to_string()
            };
            let metric_sub = format_eta(tk.eta_seconds, tk.status, is_vi);

            let mut name_meta = column![
                text(truncate_end(&tk.file_name, 26))
                    .font(UI_SEMIBOLD)
                    .size(11.8)
                    .color(t.text_primary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(2)
            .width(Length::Fill);

            if tk.status == TaskStatus::Failed {
                if let Some(ref err_msg) = tk.error_message {
                    name_meta = name_meta.push(
                        row![
                            svg_icon(Icon::AlertTriangle, 10.5, t.danger_text),
                            text(truncate_end(err_msg, 28))
                                .font(UI_REGULAR)
                                .size(9.8)
                                .color(t.danger_text)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    );
                }
            } else {
                let sub = format!(
                    "{} · {}/{} {}",
                    truncate_middle(&tk.url, 18),
                    tk.active_connections,
                    tk.max_connections,
                    if is_vi { "luồng" } else { "thr" }
                );
                name_meta = name_meta.push(
                    text(sub)
                        .font(MONO_REGULAR)
                        .size(9.4)
                        .color(t.text_muted)
                        .wrapping(text::Wrapping::None),
                );
            }

            let primary_action = match tk.status {
                TaskStatus::Downloading | TaskStatus::Probing | TaskStatus::Queued => {
                    icon_square_btn(
                        Icon::Pause,
                        12.0,
                        28.0,
                        t.text_primary,
                        false,
                        8.0,
                        Message::PauseTask(tk.id.clone()),
                        t,
                    )
                }
                TaskStatus::Completed => icon_square_btn(
                    Icon::FolderOpen,
                    12.5,
                    28.0,
                    t.ok_text,
                    false,
                    8.0,
                    Message::OpenTaskFile(tk.id.clone()),
                    t,
                ),
                _ => icon_square_btn(
                    Icon::Play,
                    12.0,
                    28.0,
                    t.accent_text,
                    false,
                    8.0,
                    Message::ResumeTask(tk.id.clone()),
                    t,
                ),
            };

            let status_color = tone_fg(t, tone);
            // Clickable middle area uses padding(0) + EXACT same spacing/widths as table_header!
            let selectable_cols = mouse_area(
                row![
                    container(
                        row![category_icon_tile(tk.category, t), name_meta]
                            .spacing(9)
                            .align_y(Alignment::Center)
                            .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    container(
                        container(
                            text(badge_txt)
                                .font(MONO_BOLD)
                                .size(9.2)
                                .color(status_color),
                        )
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Center)
                        .padding(Padding::from([3, 6]))
                        .style(badge_pill_style(
                            Color {
                                a: 0.15,
                                ..status_color
                            },
                            Color {
                                a: 0.42,
                                ..status_color
                            },
                            status_color,
                        )),
                    )
                    .width(Length::Fixed(COL_STATUS)),
                    column![
                        progress_bar(0.0..=1.0, pct)
                            .length(Length::Fill)
                            .girth(Length::Fixed(5.5))
                            .style(glass_progress_style(t)),
                        row![
                            text(pct_str)
                                .font(MONO_BOLD)
                                .size(9.5)
                                .color(t.text_secondary),
                            Space::new().width(Length::Fill),
                            text(truncate_end(&size_summary, 16))
                                .font(MONO_REGULAR)
                                .size(9.2)
                                .color(t.text_muted),
                        ],
                    ]
                    .spacing(3)
                    .width(Length::Fixed(COL_PROGRESS)),
                    column![
                        text(metric_top)
                            .font(MONO_BOLD)
                            .size(10.8)
                            .color(if tk.status == TaskStatus::Downloading {
                                t.accent_text
                            } else if tk.status == TaskStatus::Completed {
                                t.text_primary
                            } else {
                                t.text_muted
                            }),
                        text(metric_sub)
                            .font(MONO_REGULAR)
                            .size(9.5)
                            .color(if tk.status == TaskStatus::Completed {
                                t.ok_text
                            } else {
                                t.text_muted
                            }),
                    ]
                    .spacing(1)
                    .width(Length::Fixed(COL_METRICS)),
                ]
                .spacing(ROW_COL_GAP)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(Message::SelectTask(tk.id.clone()));

            let row_card = container(
                row![
                    container(svg_checkbox(
                        is_checked,
                        Message::ToggleTaskChecked(tk.id.clone()),
                        t,
                    ))
                    .width(Length::Fixed(COL_CHECK)),
                    selectable_cols,
                    row![
                        primary_action,
                        icon_square_btn(
                            Icon::ExternalLink,
                            12.0,
                            28.0,
                            t.text_secondary,
                            false,
                            8.0,
                            Message::OpenTransferWindow(tk.id.clone()),
                            t,
                        ),
                        icon_square_btn(
                            Icon::MoreHorizontal,
                            13.0,
                            28.0,
                            t.text_secondary,
                            false,
                            8.0,
                            Message::OpenContextMenu(tk.id.clone()),
                            t,
                        ),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .width(Length::Fixed(COL_ACTIONS)),
                ]
                .spacing(ROW_COL_GAP)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(workstation_row_style(t, is_selected, idx % 2 == 1));

            list = list.push(row_card);
        }

        scrollable(list)
            .height(Length::Fill)
            .style(glass_scrollable_style(t))
            .into()
    };

    table_inner = table_inner.push(rows_content);

    // 8. Adaptive Footer: 32-Segment Byte Map OR Unified Single-Stream/HLS Card
    if let Some(tk) = selected_task {
        let footer_card: Element<'a, Message> = if is_single_stream_or_hls(tk) {
            let pct = task_progress_ratio(tk);
            container(
                column![
                    row![
                        text(if tk.is_media_stream {
                            "HLS / MEDIA STREAM PIPELINE"
                        } else if is_vi {
                            "LUỒNG TẢI ĐƠN (SINGLE-STREAM)"
                        } else {
                            "UNIFIED SINGLE-STREAM TRANSFER"
                        })
                        .font(MONO_BOLD)
                        .size(9.5)
                        .color(t.accent_text),
                        Space::new().width(Length::Fill),
                        text(format!(
                            "{} / {}  ·  {}  ·  {}",
                            format_bytes(tk.downloaded_bytes),
                            tk.total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| "Live".into()),
                            format_speed_compact(tk.speed_bps),
                            infer_protocol(tk)
                        ))
                        .font(MONO_MEDIUM)
                        .size(9.8)
                        .color(t.text_secondary),
                    ]
                    .align_y(Alignment::Center),
                    progress_bar(0.0..=1.0, pct)
                        .length(Length::Fill)
                        .girth(Length::Fixed(8.0))
                        .style(glass_progress_style(t)),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 12]))
            .style(inset_box_style(t))
            .into()
        } else {
            let slots = build_32_segment_slots(Some(tk));
            container(
                column![
                    row![
                        text(format!(
                            "32-SEGMENT BYTE MAP  ·  {}",
                            truncate_end(&tk.file_name, 38)
                        ))
                        .font(MONO_BOLD)
                        .size(9.5)
                        .color(t.accent_text),
                        Space::new().width(Length::Fill),
                        text(format!(
                            "{}/{} {}  ·  {}",
                            tk.active_connections,
                            tk.max_connections,
                            if is_vi { "luồng" } else { "threads" },
                            format_speed_compact(total_speed_bps)
                        ))
                        .font(MONO_MEDIUM)
                        .size(9.8)
                        .color(t.text_secondary),
                    ]
                    .align_y(Alignment::Center),
                    workstation_byte_ribbon(t, slots, 16.0),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 12]))
            .style(inset_box_style(t))
            .into()
        };
        table_inner = table_inner.push(footer_card);
    } else {
        table_inner = table_inner.push(
            container(
                row![
                    text(format!(
                        "MIN ENGINE v2.0  ·  {} {}  ·  {}",
                        active_count,
                        if is_vi { "đang tải" } else { "active" },
                        format_speed_compact(total_speed_bps)
                    ))
                    .font(MONO_MEDIUM)
                    .size(10.0)
                    .color(t.text_muted),
                    Space::new().width(Length::Fill),
                    text(if is_vi {
                        "Ctrl+K Bảng lệnh · Ctrl+N Thêm URL · Ctrl+M Media 4K"
                    } else {
                        "Ctrl+K Palette · Ctrl+N Add URL · Ctrl+M Media 4K"
                    })
                    .font(MONO_REGULAR)
                    .size(9.8)
                    .color(t.text_muted),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 12]))
            .style(inset_box_style(t)),
        );
    }

    let table_panel = container(table_inner)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([12, 12]))
        .style(workstation_table_panel_style(t));

    col = col.push(table_panel);

    if file_drag_hover {
        let drop_overlay = container(
            container(
                column![
                    svg_icon(Icon::Upload, 32.0, t.accent_text),
                    text(if is_vi {
                        "Thả tệp .txt / .ef2 / .json để nhập danh sách tải"
                    } else {
                        "Drop .txt / .ef2 / .json file to import download links"
                    })
                    .font(DISPLAY_SEMIBOLD)
                    .size(15.0)
                    .color(t.text_primary),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .padding(Padding::from([26, 38]))
            .style(glass_card_style(t)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.24,
                ..t.accent_from
            })),
            border: Border {
                color: t.accent_from,
                width: 2.0,
                radius: 20.0.into(),
            },
            ..Default::default()
        });

        stack![col, drop_overlay].into()
    } else {
        col.into()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn view_telemetry_inspector<'a>(
    selected_task: Option<&'a DownloadTaskSnapshot>,
    throughput: ThroughputStats,
    spark_series: Vec<f32>,
    show_logs_tab: bool,
    task_logs: &'a [ConnectionLogEntry],
    rpc_events: &'a [String],
    backdrop_status: BackdropStatus,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let kpi_chip = |lbl: &'a str, val: String, col: Color| -> Element<'a, Message> {
        container(
            column![
                text(lbl).font(MONO_BOLD).size(8.8).color(t.text_muted),
                text(val).font(MONO_BOLD).size(11.2).color(col),
            ]
            .spacing(2),
        )
        .width(Length::Fill)
        .padding(Padding::from([7, 8]))
        .style(inset_box_style(t))
        .into()
    };

    let tab_bar = container(
        row![
            button(
                container(
                    text(if is_vi { "Chi tiết & RPC" } else { "Details & RPC" })
                        .font(UI_SEMIBOLD)
                        .size(10.6),
                )
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 6]))
            .style(segmented_item_style(t, !show_logs_tab, 8.0))
            .on_press(Message::SetInspectorLogsTab(false)),
            button(
                container(
                    text(format!(
                        "{} ({})",
                        if is_vi { "Nhật ký" } else { "Logs" },
                        task_logs.len()
                    ))
                    .font(UI_SEMIBOLD)
                    .size(10.6),
                )
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 6]))
            .style(segmented_item_style(t, show_logs_tab, 8.0))
            .on_press(Message::SetInspectorLogsTab(true)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(segmented_track_style(t, 11.0));

    let spark_panel = column![
        row![
            section_heading(
                t,
                if is_vi {
                    "BIỂU ĐỒ TỐC ĐỘ 60 GIÂY"
                } else {
                    "60S VELOCITY SPARKLINE"
                },
            ),
            Space::new().width(Length::Fill),
            container(
                text(backdrop_status.label())
                    .font(MONO_MEDIUM)
                    .size(8.8)
                    .color(t.accent_text),
            )
            .padding(Padding::from([2, 7]))
            .style(inset_box_style(t)),
        ]
        .align_y(Alignment::Center),
        container(velocity_sparkline(t, spark_series, 74.0))
            .width(Length::Fill)
            .padding(Padding::from([6, 8]))
            .style(inset_box_style(t)),
        row![
            kpi_chip(
                if is_vi { "HIỆN TẠI" } else { "NOW" },
                format_speed_compact(throughput.current_bps),
                t.accent_text,
            ),
            kpi_chip(
                if is_vi { "ĐỈNH" } else { "PEAK" },
                format_speed_compact(throughput.peak_bps),
                t.ok_text,
            ),
            kpi_chip(
                if is_vi { "TRUNG BÌNH" } else { "AVG" },
                format_speed_compact(throughput.avg_bps),
                t.text_primary,
            ),
        ]
        .spacing(6),
    ]
    .spacing(8);

    let lower_body: Element<'a, Message> = if show_logs_tab {
        let mut logs_col = column![].spacing(4);
        if task_logs.is_empty() {
            logs_col = logs_col.push(
                text(if is_vi {
                    "Chưa có nhật ký kết nối cho tác vụ đang chọn."
                } else {
                    "No connection logs yet for the selected task."
                })
                .font(UI_REGULAR)
                .size(11.0)
                .color(t.text_muted),
            );
        } else {
            for entry in task_logs.iter().rev().take(80) {
                let col = match entry.level.as_str() {
                    "error" => t.danger_text,
                    "warn" => t.warn_text,
                    _ => t.text_secondary,
                };
                logs_col = logs_col.push(
                    container(
                        text(format!("[S{:02}] {}", entry.segment_index, entry.message))
                            .font(MONO_REGULAR)
                            .size(9.6)
                            .color(col),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(inset_box_style(t)),
                );
            }
        }
        scrollable(logs_col)
            .height(Length::Fill)
            .style(glass_scrollable_style(t))
            .into()
    } else if let Some(tk) = selected_task {
        let (integrity_txt, integrity_tone) = format_integrity_status(tk, is_vi);
        let is_zip = tk.file_name.to_ascii_lowercase().ends_with(".zip");

        let mut detail_col = column![
            text(truncate_end(&tk.file_name, 38))
                .font(UI_SEMIBOLD)
                .size(12.2)
                .color(t.text_primary),
            text(truncate_middle(&tk.url, 46))
                .font(MONO_REGULAR)
                .size(9.5)
                .color(t.text_muted),
        ]
        .spacing(4);

        if let Some(ref err_msg) = tk.error_message {
            detail_col = detail_col.push(
                container(
                    row![
                        svg_icon(Icon::AlertTriangle, 12.0, t.danger_text),
                        text(err_msg)
                            .font(UI_REGULAR)
                            .size(10.5)
                            .color(t.danger_text),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([7, 9]))
                .style(badge_pill_style(t.danger_bg, t.danger, t.danger_text)),
            );
        }

        let kv = |k: &'a str, v: String, vc: Color| -> Element<'a, Message> {
            row![
                text(k)
                    .font(UI_REGULAR)
                    .size(10.5)
                    .color(t.text_muted)
                    .width(Length::Fixed(78.0)),
                text(v)
                    .font(MONO_MEDIUM)
                    .size(10.0)
                    .color(vc)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        };

        let mut meta_card = column![
            kv(
                if is_vi { "Giao thức" } else { "Protocol" },
                infer_protocol(tk).into(),
                t.text_primary,
            ),
            kv(
                if is_vi { "Tiến độ" } else { "Progress" },
                format!(
                    "{} / {}",
                    format_bytes(tk.downloaded_bytes),
                    tk.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".into())
                ),
                t.accent_text,
            ),
            kv(
                if is_vi { "Thư mục" } else { "Save Dir" },
                truncate_middle(&tk.save_dir, 28),
                t.text_secondary,
            ),
            kv(
                if is_vi { "Toàn vẹn" } else { "Integrity" },
                integrity_txt,
                tone_fg(t, integrity_tone),
            ),
        ]
        .spacing(5);

        if let Some(ref av) = tk.av_scan_status {
            meta_card = meta_card.push(kv("Defender", av.clone(), t.ok_text));
        }

        detail_col = detail_col.push(
            container(meta_card)
                .width(Length::Fill)
                .padding(Padding::from([9, 10]))
                .style(inset_box_style(t)),
        );

        let action_btn = |icon: Icon, lbl: &'a str, msg: Message| -> Element<'a, Message> {
            button(
                container(icon_label(icon, 12.0, t.text_secondary, lbl, 10.5))
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([6, 8]))
            .style(ghost_btn_style(t, false, 10.0))
            .on_press(msg)
            .into()
        };

        let (prim_icon, prim_lbl, prim_msg) = if tk.status == TaskStatus::Completed {
            (
                Icon::FolderOpen,
                if is_vi { "Mở tệp" } else { "Open File" },
                Message::OpenTaskFile(tk.id.clone()),
            )
        } else if is_active_status(tk.status) {
            (
                Icon::Pause,
                if is_vi { "Tạm dừng" } else { "Pause" },
                Message::PauseTask(tk.id.clone()),
            )
        } else {
            (
                Icon::Play,
                if is_vi { "Tiếp tục" } else { "Resume" },
                Message::ResumeTask(tk.id.clone()),
            )
        };

        let mut actions = column![
            Space::new().height(4),
            row![
                button(
                    container(
                        row![
                            svg_icon(prim_icon, 12.0, t.text_on_accent),
                            text(prim_lbl).font(UI_SEMIBOLD).size(10.8),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 8]))
                .style(primary_btn_style(t))
                .on_press(prim_msg),
                action_btn(
                    Icon::Folder,
                    if is_vi { "Thư mục" } else { "Folder" },
                    Message::OpenTaskFolder(tk.id.clone()),
                ),
            ]
            .spacing(6),
            row![
                action_btn(
                    Icon::ExternalLink,
                    if is_vi { "Cửa sổ tải" } else { "Transfer UI" },
                    Message::OpenTransferWindow(tk.id.clone()),
                ),
                action_btn(
                    Icon::Sliders,
                    if is_vi { "Thuộc tính" } else { "Properties" },
                    Message::OpenEditPropertiesModal(tk.id.clone()),
                ),
            ]
            .spacing(6),
            row![
                action_btn(
                    Icon::Hash,
                    "Checksum",
                    Message::OpenChecksumModal(tk.id.clone()),
                ),
                action_btn(
                    Icon::RefreshCw,
                    if is_vi { "Làm mới URL" } else { "Refresh URL" },
                    Message::RefreshTaskUrl(tk.id.clone()),
                ),
            ]
            .spacing(6),
            row![
                action_btn(
                    Icon::ShieldCheck,
                    "Defender",
                    Message::ScanTaskDefender(tk.id.clone()),
                ),
                action_btn(
                    Icon::Copy,
                    if is_vi { "Chép URL" } else { "Copy URL" },
                    Message::CopyTaskUrl(tk.id.clone()),
                ),
            ]
            .spacing(6),
        ]
        .spacing(6);

        if is_zip && tk.status == TaskStatus::Completed {
            actions = actions.push(
                button(
                    container(icon_label(
                        Icon::Archive,
                        12.0,
                        t.accent_text,
                        if is_vi {
                            "Giải nén ZIP an toàn"
                        } else {
                            "Safe Extract ZIP"
                        },
                        10.8,
                    ))
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([7, 10]))
                .style(ghost_btn_style(t, true, 10.0))
                .on_press(Message::ExtractTaskZip(tk.id.clone())),
            );
        }

        detail_col = detail_col.push(actions);
        scrollable(detail_col)
            .height(Length::Fill)
            .style(glass_scrollable_style(t))
            .into()
    } else {
        let mut rpc_col = column![section_heading(
            t,
            if is_vi {
                "SỰ KIỆN RPC & EXTENSION"
            } else {
                "EXTENSION RPC FEED"
            }
        )]
        .spacing(6);
        if rpc_events.is_empty() {
            rpc_col = rpc_col.push(
                text(if is_vi {
                    "Chọn một tác vụ trong bảng để xem chi tiết, hoặc cài Extension MV3 để bắt link tự động."
                } else {
                    "Select a task to inspect details, or connect the MV3 Extension for auto-capture."
                })
                .font(UI_REGULAR)
                .size(11.0)
                .color(t.text_muted),
            );
        } else {
            for ev in rpc_events.iter().rev() {
                rpc_col = rpc_col.push(
                    container(
                        text(ev)
                            .font(MONO_REGULAR)
                            .size(9.8)
                            .color(t.text_secondary),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(inset_box_style(t)),
                );
            }
        }
        scrollable(rpc_col)
            .height(Length::Fill)
            .style(glass_scrollable_style(t))
            .into()
    };

    column![spark_panel, h_divider(t), tab_bar, lower_body]
        .spacing(10)
        .height(Length::Fill)
        .into()
}
