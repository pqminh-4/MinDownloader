//! Full 5-Section Settings Preferences Workspace (VisionOS Spatial Glass — MinDesign v3.2):
//! Engine & Network (Proxy DPAPI + Bandwidth Schedule), Smart Categories, Media & Tools,
//! Extension Hub (Port Rebind + Token Regen + Folder), and System & Appearance
//! (VisionOS Glass + Persistence + Startup/Tray/IDM Windows + Notifications/Defender/AutoExtract + DB Maintenance + Site Rules + Ed25519 Updater).

use iced::widget::{
    button, column, container, progress_bar, row, scrollable, slider, text, text_input, Space,
};
use iced::{Alignment, Element, Length, Padding};
use min_core::models::{
    AppSettings, BinaryToolStatus, DownloadCategory, DuplicateUrlPolicy, ProxyMode, ProxyProtocol,
    RpcBridgeStatus, UpdateInfo, UpdateProgressEvent,
};
use minstudio_ui::chrome::crafted_by_badge;
use minstudio_ui::fonts::{MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_progress_style,
    glass_scrollable_style, glass_slider_style, inset_box_style, primary_btn_style,
    segmented_item_style, segmented_track_style, StudioTheme,
};
use minstudio_ui::widgets::{h_divider, section_heading, setting_toggle_row};
use minstudio_ui::{
    svg_icon, workstation_split_frame, BackdropBlurMode, GlassSettings, Icon, ThemeMode,
};

use crate::messages::{Message, SettingsTab};
use crate::state::SettingsInputs;
use crate::styles::{
    category_icon_tile, compact_theme_label, icon_label, icon_square_btn,
    workstation_table_panel_style,
};
use crate::telemetry_widgets::{format_speed_compact, truncate_end, truncate_middle};

#[allow(clippy::too_many_arguments)]
pub fn view_settings_workspace<'a>(
    tab: SettingsTab,
    settings: &'a AppSettings,
    inputs: &'a SettingsInputs,
    rpc_status: &'a RpcBridgeStatus,
    bin_status: &'a BinaryToolStatus,
    ext_dir: Option<&'a str>,
    theme_mode: ThemeMode,
    glass: GlassSettings,
    update_info: Option<&'a UpdateInfo>,
    update_checking: bool,
    update_installing: bool,
    update_progress: Option<&'a UpdateProgressEvent>,
    update_error: Option<&'a str>,
    installing_ytdlp: bool,
    installing_ffmpeg: bool,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let tabs = [
        (
            SettingsTab::Engine,
            Icon::Sliders,
            if is_vi { "Động cơ & Mạng" } else { "Engine & Net" },
        ),
        (
            SettingsTab::Categories,
            Icon::Folder,
            if is_vi { "Danh mục" } else { "Categories" },
        ),
        (
            SettingsTab::Media,
            Icon::Film,
            if is_vi { "Media & Công cụ" } else { "Media Tools" },
        ),
        (SettingsTab::Extension, Icon::Globe, "Extension Hub"),
        (
            SettingsTab::System,
            Icon::Settings,
            if is_vi { "Hệ thống" } else { "System" },
        ),
    ];

    let mut seg_tabs = row![].spacing(3).align_y(Alignment::Center);
    for (st, icon, lbl) in tabs {
        let active = tab == st;
        seg_tabs = seg_tabs.push(
            button(icon_label(
                icon,
                12.5,
                if active { t.accent_text } else { t.text_secondary },
                lbl,
                11.0,
            ))
            .padding(Padding::from([5, 11]))
            .style(segmented_item_style(t, active, 999.0))
            .on_press(Message::SelectSettingsTab(st)),
        );
    }

    let tab_bar = row![
        container(seg_tabs)
            .padding(3)
            .style(segmented_track_style(t, 999.0)),
        Space::new().width(Length::Fill),
        button(
            row![
                svg_icon(Icon::Save, 12.5, t.text_on_accent),
                text(if is_vi { "Lưu cài đặt" } else { "Save Settings" })
                    .font(UI_SEMIBOLD)
                    .size(11.3),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([7, 15]))
        .style(primary_btn_style(t))
        .on_press(Message::SaveSettings),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let main_pane: Element<'a, Message> = match tab {
        SettingsTab::Engine => view_engine_tab(settings, inputs, is_vi, t),
        SettingsTab::Categories => view_categories_tab(settings, inputs, is_vi, t),
        SettingsTab::Media => {
            view_media_tab(bin_status, installing_ytdlp, installing_ffmpeg, is_vi, t)
        }
        SettingsTab::Extension => view_extension_tab(settings, inputs, rpc_status, ext_dir, is_vi, t),
        SettingsTab::System => view_system_tab(
            settings,
            inputs,
            update_info,
            update_checking,
            update_installing,
            update_progress,
            update_error,
            is_vi,
            t,
        ),
    };

    let left_col = column![tab_bar, main_pane].spacing(10).height(Length::Fill);

    // Right Persistent VisionOS Glass & Theme Inspector
    let is_clear = matches!(glass.blur_mode, BackdropBlurMode::ClearGlass);
    let mut mode_row = row![].spacing(2).align_y(Alignment::Center);
    for mode in ThemeMode::ALL {
        let active = theme_mode == mode;
        mode_row = mode_row.push(
            button(
                container(text(compact_theme_label(mode)).font(MONO_MEDIUM).size(9.6))
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 4]))
            .style(segmented_item_style(t, active, 999.0))
            .on_press(Message::SetThemeMode(mode)),
        );
    }

    let is_balanced = !is_clear && (glass.backdrop_frost - 0.24).abs() < 0.05;
    let is_frosted = !is_clear && glass.backdrop_frost > 0.55;

    let glass_presets = container(
        row![
            button(
                container(
                    text(if is_vi { "Siêu trong" } else { "Ultra Clear" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 6]))
            .style(segmented_item_style(t, is_clear, 8.0))
            .on_press(Message::ApplyGlassSettings(GlassSettings::clear())),
            button(
                container(
                    text(if is_vi { "Cân bằng" } else { "Balanced" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 6]))
            .style(segmented_item_style(t, is_balanced, 8.0))
            .on_press(Message::ApplyGlassSettings(
                GlassSettings::balanced().with_menu_expanded_frost(0.92),
            )),
            button(
                container(
                    text(if is_vi { "Mờ sâu" } else { "Frosted" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([5, 6]))
            .style(segmented_item_style(t, is_frosted, 8.0))
            .on_press(Message::ApplyGlassSettings(GlassSettings::frosted())),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding(3)
    .style(segmented_track_style(t, 10.0));

    let glass_inspector = scrollable(
        column![
            row![
                svg_icon(Icon::Sparkles, 13.0, t.accent_text),
                section_heading(
                    t,
                    if is_vi {
                        "GIAO DIỆN VISIONOS & KÍNH MỜ"
                    } else {
                        "VISIONOS THEME & GLASS OPTICS"
                    },
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            container(mode_row)
                .width(Length::Fill)
                .padding(3)
                .style(segmented_track_style(t, 999.0)),
            h_divider(t),
            glass_presets,
            row![
                text(if is_vi { "Độ mờ nền" } else { "Backdrop Frost" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary),
                Space::new().width(Length::Fill),
                text(format!("{}%", (glass.backdrop_frost * 100.0).round() as u32))
                    .font(MONO_BOLD)
                    .size(10.5)
                    .color(t.accent_text),
            ],
            slider(0.0_f32..=1.0_f32, glass.backdrop_frost, Message::SetBackdropFrost)
                .step(0.01_f32)
                .style(glass_slider_style(t)),
            row![
                text(if is_vi { "Độ mờ Dock & Inspector" } else { "Dock & Inspector Frost" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary),
                Space::new().width(Length::Fill),
                text(format!(
                    "{}%",
                    (glass.menu_expanded_frost * 100.0).round() as u32
                ))
                .font(MONO_BOLD)
                .size(10.5)
                .color(t.ok_text),
            ],
            slider(
                0.65_f32..=0.98_f32,
                glass.menu_expanded_frost,
                Message::SetMenuExpandedFrost,
            )
            .step(0.01_f32)
            .style(glass_slider_style(t)),
            button(
                container(icon_label(
                    Icon::Sparkles,
                    12.5,
                    t.accent_text,
                    if is_clear {
                        "ClearGlass (0-Blur)"
                    } else {
                        "Win11 Acrylic"
                    },
                    10.8,
                ))
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 10]))
            .style(ghost_btn_style(t, true, 999.0))
            .on_press(Message::SetBackdropBlurMode(glass.blur_mode.toggle())),
            h_divider(t),
            crafted_by_badge(t, is_vi),
        ]
        .spacing(10),
    )
    .height(Length::Fill)
    .style(glass_scrollable_style(t));

    workstation_split_frame(t, left_col, glass_inspector, 320.0)
}

fn view_engine_tab<'a>(
    settings: &'a AppSettings,
    inputs: &'a SettingsInputs,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let dup_label = match settings.duplicate_url_policy {
        DuplicateUrlPolicy::AutoRename => "AutoRename",
        DuplicateUrlPolicy::Skip => "Skip",
        DuplicateUrlPolicy::ResumeExisting => "ResumeExisting",
        DuplicateUrlPolicy::Overwrite => "Overwrite",
        DuplicateUrlPolicy::Prompt => "Prompt",
    };

    let day_labels = if is_vi {
        ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
    } else {
        ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
    };
    let mut bw_days_row = row![].spacing(5);
    for (i, lbl) in day_labels.iter().enumerate() {
        bw_days_row = bw_days_row.push(
            button(
                container(text(*lbl).font(MONO_BOLD).size(9.8))
                    .width(Length::Fixed(28.0))
                    .height(Length::Fixed(24.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(0)
            .style(ghost_btn_style(t, inputs.bw_days[i], 999.0))
            .on_press(Message::SettingsBwToggleDay(i as u8)),
        );
    }

    let proxy_mode_seg = container(
        row![
            button(text("None").font(UI_MEDIUM).size(10.5))
                .padding(Padding::from([4, 10]))
                .style(segmented_item_style(t, settings.proxy.mode == ProxyMode::None, 8.0))
                .on_press(Message::SettingsProxyModeChanged(ProxyMode::None)),
            button(text("System").font(UI_MEDIUM).size(10.5))
                .padding(Padding::from([4, 10]))
                .style(segmented_item_style(t, settings.proxy.mode == ProxyMode::System, 8.0))
                .on_press(Message::SettingsProxyModeChanged(ProxyMode::System)),
            button(text("Manual").font(UI_MEDIUM).size(10.5))
                .padding(Padding::from([4, 10]))
                .style(segmented_item_style(t, settings.proxy.mode == ProxyMode::Manual, 8.0))
                .on_press(Message::SettingsProxyModeChanged(ProxyMode::Manual)),
        ]
        .spacing(2),
    )
    .padding(3)
    .style(segmented_track_style(t, 10.0));

    let proxy_proto_seg = container(
        row![
            button(text("HTTP").font(MONO_BOLD).size(9.8))
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(
                    t,
                    settings.proxy.protocol == ProxyProtocol::Http,
                    8.0,
                ))
                .on_press(Message::SettingsProxyProtocolChanged(ProxyProtocol::Http)),
            button(text("HTTPS").font(MONO_BOLD).size(9.8))
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(
                    t,
                    settings.proxy.protocol == ProxyProtocol::Https,
                    8.0,
                ))
                .on_press(Message::SettingsProxyProtocolChanged(ProxyProtocol::Https)),
            button(text("SOCKS5").font(MONO_BOLD).size(9.8))
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(
                    t,
                    settings.proxy.protocol == ProxyProtocol::Socks5,
                    8.0,
                ))
                .on_press(Message::SettingsProxyProtocolChanged(ProxyProtocol::Socks5)),
        ]
        .spacing(2),
    )
    .padding(3)
    .style(segmented_track_style(t, 10.0));

    scrollable(
        column![
            container(
                column![
                    section_heading(
                        t,
                        if is_vi {
                            "ĐỘNG CƠ 32 LUỒNG & LƯU TRỮ"
                        } else {
                            "32-STREAM ENGINE & STORAGE"
                        },
                    ),
                    row![
                        container(
                            row![
                                svg_icon(Icon::Folder, 13.0, t.accent_text),
                                text(truncate_middle(&settings.default_save_dir, 52))
                                    .font(MONO_MEDIUM)
                                    .size(11.0)
                                    .color(t.text_primary)
                                    .width(Length::Fill),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding(Padding::from([7, 10]))
                        .style(inset_box_style(t)),
                        button(icon_label(
                            Icon::FolderOpen,
                            12.5,
                            t.text_secondary,
                            if is_vi { "Chọn thư mục" } else { "Browse" },
                            11.0,
                        ))
                        .padding(Padding::from([7, 12]))
                        .style(ghost_btn_style(t, false, 9.0))
                        .on_press(Message::PickSaveDir),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        button(icon_label(
                            Icon::Zap,
                            12.5,
                            t.accent_text,
                            format!(
                                "{}: {}x",
                                if is_vi { "Luồng mặc định" } else { "Default Threads" },
                                settings.default_max_connections
                            ),
                            11.0,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, true, 999.0))
                        .on_press(Message::CycleDefaultConnections),
                        button(icon_label(
                            Icon::RefreshCw,
                            12.0,
                            t.text_secondary,
                            format!(
                                "{}: {dup_label}",
                                if is_vi { "Trùng URL" } else { "Duplicate URL" }
                            ),
                            11.0,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::SettingsCycleDuplicatePolicy),
                    ]
                    .spacing(8),
                    row![
                        text("Min split (MB):").font(MONO_REGULAR).size(10.5).color(t.text_muted),
                        text_input("1.0", &inputs.min_split_mb)
                            .on_input(Message::SettingsMinSplitMbChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(64.0))
                            .style(glass_input_style(t)),
                        text("Retries:").font(MONO_REGULAR).size(10.5).color(t.text_muted),
                        text_input("5", &inputs.max_retries)
                            .on_input(Message::SettingsMaxRetriesChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(52.0))
                            .style(glass_input_style(t)),
                        text("Conn(s):").font(MONO_REGULAR).size(10.5).color(t.text_muted),
                        text_input("20", &inputs.connect_timeout)
                            .on_input(Message::SettingsConnectTimeoutChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(52.0))
                            .style(glass_input_style(t)),
                        text("Read(s):").font(MONO_REGULAR).size(10.5).color(t.text_muted),
                        text_input("30", &inputs.read_timeout)
                            .on_input(Message::SettingsReadTimeoutChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(52.0))
                            .style(glass_input_style(t)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text_input("Default User-Agent (optional)", &inputs.default_ua)
                        .on_input(Message::SettingsDefaultUaChanged)
                        .font(MONO_REGULAR)
                        .size(10.8)
                        .padding(Padding::from([6, 10]))
                        .style(glass_input_style(t)),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi {
                            "Cho phép chứng chỉ TLS không hợp lệ"
                        } else {
                            "Allow Insecure TLS Certificates"
                        },
                        if is_vi {
                            "Chỉ bật khi tải từ máy chủ nội bộ hoặc chứng chỉ tự ký."
                        } else {
                            "Enable only for private or self-signed HTTPS servers."
                        },
                        settings.allow_insecure_tls,
                        Message::SettingsToggleInsecureTls,
                    ),
                ]
                .spacing(10),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
            container(
                column![
                    section_heading(
                        t,
                        if is_vi {
                            "GIỚI HẠN BĂNG THÔNG & LỊCH BĂNG THÔNG"
                        } else {
                            "SPEED LIMITER & BANDWIDTH SCHEDULE"
                        },
                    ),
                    setting_toggle_row(
                        t,
                        if is_vi { "Giới hạn tốc độ toàn cục" } else { "Global Speed Limiter" },
                        if is_vi {
                            "Áp dụng trần băng thông Token-Bucket cho mọi tác vụ đang chạy."
                        } else {
                            "Apply a global Token-Bucket cap across all active transfers."
                        },
                        settings.speed_limiter_enabled,
                        Message::SettingsToggleSpeedLimiter,
                    ),
                    row![
                        text(if is_vi { "Mức giới hạn (MB/s):" } else { "Cap (MB/s):" })
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .color(t.text_muted),
                        text_input("20.0", &inputs.global_limit_mb_s)
                            .on_input(Message::SettingsGlobalLimitChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(86.0))
                            .style(glass_input_style(t)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Lịch giới hạn theo khung giờ" } else { "Scheduled Bandwidth Window" },
                        if is_vi {
                            "Tự động giảm băng thông trong giờ làm việc theo các ngày đã chọn."
                        } else {
                            "Automatically throttle speed during selected hours and weekdays."
                        },
                        inputs.bw_enabled,
                        Message::SettingsToggleBwSchedule,
                    ),
                    row![
                        text_input("09:00", &inputs.bw_start)
                            .on_input(Message::SettingsBwStartChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(64.0))
                            .style(glass_input_style(t)),
                        text("→").color(t.text_muted),
                        text_input("18:00", &inputs.bw_stop)
                            .on_input(Message::SettingsBwStopChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(64.0))
                            .style(glass_input_style(t)),
                        text_input("5.0", &inputs.bw_limit_mb_s)
                            .on_input(Message::SettingsBwLimitChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(64.0))
                            .style(glass_input_style(t)),
                        text("MB/s").font(MONO_REGULAR).size(10.5).color(t.text_muted),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    bw_days_row,
                ]
                .spacing(9),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
            container(
                column![
                    section_heading(t, "PROXY (HTTP / HTTPS / SOCKS5 · DPAPI)"),
                    row![proxy_mode_seg, Space::new().width(8), proxy_proto_seg]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    row![
                        text_input("127.0.0.1", &inputs.proxy_host)
                            .on_input(Message::SettingsProxyHostChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                        text_input("8080", &inputs.proxy_port)
                            .on_input(Message::SettingsProxyPortChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .width(Length::Fixed(80.0))
                            .style(glass_input_style(t)),
                    ]
                    .spacing(8),
                    row![
                        text_input("Username (optional)", &inputs.proxy_user)
                            .on_input(Message::SettingsProxyUserChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                        text_input("Password (DPAPI encrypted)", &inputs.proxy_pass)
                            .on_input(Message::SettingsProxyPassChanged)
                            .secure(true)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                    ]
                    .spacing(8),
                    text_input(
                        "Bypass hosts (localhost, 127.0.0.1, *.local)",
                        &inputs.proxy_bypass,
                    )
                    .on_input(Message::SettingsProxyBypassChanged)
                    .font(MONO_REGULAR)
                    .size(10.8)
                    .padding(Padding::from([6, 10]))
                    .style(glass_input_style(t)),
                ]
                .spacing(9),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
        ]
        .spacing(12),
    )
    .height(Length::Fill)
    .style(glass_scrollable_style(t))
    .into()
}

fn view_categories_tab<'a>(
    settings: &'a AppSettings,
    inputs: &'a SettingsInputs,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let mut col = column![section_heading(
        t,
        if is_vi {
            "QUY TẮC PHÂN LOẠI TỰ ĐỘNG THEO ĐUÔI TỆP"
        } else {
            "SMART AUTO-CATEGORIZATION RULES"
        },
    )]
    .spacing(10);

    for rule in &settings.category_rules {
        let cat_name = match rule.category {
            DownloadCategory::Compressed => if is_vi { "Tệp nén" } else { "Compressed" },
            DownloadCategory::Programs => if is_vi { "Phần mềm" } else { "Programs" },
            DownloadCategory::Video => "Video",
            DownloadCategory::Music => if is_vi { "Âm nhạc" } else { "Music" },
            DownloadCategory::Documents => if is_vi { "Tài liệu" } else { "Documents" },
            DownloadCategory::Other => if is_vi { "Khác" } else { "Other" },
        };
        let ext_val = inputs
            .category_exts
            .get(&rule.category)
            .map(String::as_str)
            .unwrap_or("");
        let cat = rule.category;
        col = col.push(
            container(
                column![
                    row![
                        category_icon_tile(cat, t),
                        text(cat_name).font(UI_SEMIBOLD).size(12.2).color(t.text_primary),
                        Space::new().width(Length::Fill),
                        text(truncate_middle(&rule.save_dir, 42))
                            .font(MONO_REGULAR)
                            .size(10.5)
                            .color(t.text_secondary),
                        button(icon_label(
                            Icon::FolderOpen,
                            12.0,
                            t.text_secondary,
                            if is_vi { "Đổi thư mục" } else { "Folder" },
                            10.5,
                        ))
                        .padding(Padding::from([4, 10]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::SettingsCatPickDir(cat)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text_input("zip, rar, 7z...", ext_val)
                        .on_input(move |s| Message::SettingsCatExtChanged(cat, s))
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([6, 10]))
                        .style(glass_input_style(t)),
                ]
                .spacing(7),
            )
            .width(Length::Fill)
            .padding(12)
            .style(inset_box_style(t)),
        );
    }

    container(scrollable(col).height(Length::Fill).style(glass_scrollable_style(t)))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(workstation_table_panel_style(t))
        .into()
}

fn view_media_tab<'a>(
    bin: &'a BinaryToolStatus,
    installing_ytdlp: bool,
    installing_ffmpeg: bool,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    container(
        column![
            section_heading(t, "MEDIA TOOLS (YT-DLP & FFMPEG · SHA-256 VERIFIED)"),
            container(
                row![
                    svg_icon(
                        if bin.ytdlp_available {
                            Icon::CheckCircle
                        } else {
                            Icon::AlertTriangle
                        },
                        16.0,
                        if bin.ytdlp_available { t.ok_text } else { t.warn_text },
                    ),
                    column![
                        text("yt-dlp Engine").font(UI_SEMIBOLD).size(12.5).color(t.text_primary),
                        text(
                            bin.ytdlp_path
                                .as_deref()
                                .unwrap_or(if is_vi { "Chưa cài đặt" } else { "Not installed" }),
                        )
                        .font(MONO_REGULAR)
                        .size(10.5)
                        .color(t.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        row![
                            svg_icon(
                                if bin.ytdlp_available {
                                    Icon::RefreshCw
                                } else {
                                    Icon::Download
                                },
                                12.5,
                                t.text_on_accent,
                            ),
                            text(if installing_ytdlp {
                                "..."
                            } else if bin.ytdlp_available {
                                if is_vi { "Cập nhật yt-dlp" } else { "Update yt-dlp" }
                            } else if is_vi {
                                "Cài 1-Click yt-dlp"
                            } else {
                                "1-Click Install yt-dlp"
                            })
                            .font(UI_SEMIBOLD)
                            .size(11.0),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([7, 14]))
                    .style(primary_btn_style(t))
                    .on_press_maybe((!installing_ytdlp).then_some(if bin.ytdlp_available {
                        Message::UpdateYtDlp
                    } else {
                        Message::InstallYtDlp
                    })),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(12)
            .style(inset_box_style(t)),
            container(
                row![
                    svg_icon(
                        if bin.ffmpeg_available {
                            Icon::CheckCircle
                        } else {
                            Icon::AlertTriangle
                        },
                        16.0,
                        if bin.ffmpeg_available { t.ok_text } else { t.warn_text },
                    ),
                    column![
                        text("FFmpeg Muxer").font(UI_SEMIBOLD).size(12.5).color(t.text_primary),
                        text(
                            bin.ffmpeg_path
                                .as_deref()
                                .unwrap_or(if is_vi { "Chưa cài đặt" } else { "Not installed" }),
                        )
                        .font(MONO_REGULAR)
                        .size(10.5)
                        .color(t.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        row![
                            svg_icon(Icon::Download, 12.5, t.text_on_accent),
                            text(if installing_ffmpeg {
                                "..."
                            } else if is_vi {
                                "Cài 1-Click FFmpeg (SHA-256)"
                            } else {
                                "1-Click Install FFmpeg (SHA-256)"
                            })
                            .font(UI_SEMIBOLD)
                            .size(11.0),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([7, 14]))
                    .style(primary_btn_style(t))
                    .on_press_maybe((!installing_ffmpeg).then_some(Message::InstallFfmpeg)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(12)
            .style(inset_box_style(t)),
            button(icon_label(
                Icon::RefreshCw,
                12.5,
                t.text_secondary,
                if is_vi {
                    "Làm mới trạng thái công cụ"
                } else {
                    "Refresh Status"
                },
                11.0,
            ))
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::RefreshBinaryToolsStatus),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(workstation_table_panel_style(t))
    .into()
}

fn view_extension_tab<'a>(
    settings: &'a AppSettings,
    inputs: &'a SettingsInputs,
    rpc: &'a RpcBridgeStatus,
    ext_dir: Option<&'a str>,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let rpc_port = rpc.bound_port.unwrap_or(rpc.configured_port);
    let masked_token = truncate_middle(&settings.rpc_token, 30);

    container(
        scrollable(
            column![
                section_heading(t, "CHROME / EDGE / FIREFOX MV3 EXTENSION HUB"),
                row![
                    container(
                        row![
                            svg_icon(
                                if rpc.running {
                                    Icon::CheckCircle
                                } else {
                                    Icon::AlertTriangle
                                },
                                12.0,
                                if rpc.running { t.ok_text } else { t.danger_text },
                            ),
                            text(if rpc.running {
                                format!("ONLINE · 127.0.0.1:{rpc_port}")
                            } else {
                                format!("OFFLINE · :{rpc_port}")
                            })
                            .font(MONO_BOLD)
                            .size(10.5)
                            .color(if rpc.running { t.ok_text } else { t.danger_text }),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([4, 10]))
                    .style(badge_pill_style(
                        if rpc.running { t.ok_bg } else { t.danger_bg },
                        if rpc.running { t.ok } else { t.danger },
                        if rpc.running { t.ok_text } else { t.danger_text },
                    )),
                    text(if is_vi { "Cổng RPC:" } else { "RPC Port:" })
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .color(t.text_muted),
                    text_input("46890", &inputs.rpc_port)
                        .on_input(Message::SettingsRpcPortChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fixed(80.0))
                        .style(glass_input_style(t)),
                    text(if is_vi { "Bắt tự động ≥ (MB):" } else { "Auto-capture ≥ (MB):" })
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .color(t.text_muted),
                    text_input("1.0", &inputs.auto_capture_mb)
                        .on_input(Message::SettingsAutoCaptureMbChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([5, 8]))
                        .width(Length::Fixed(64.0))
                        .style(glass_input_style(t)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                container(
                    row![
                        svg_icon(Icon::ShieldCheck, 14.0, t.accent_text),
                        text(format!("X-Min-Token: {masked_token}"))
                            .font(MONO_MEDIUM)
                            .size(11.0)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        button(
                            row![
                                svg_icon(Icon::Copy, 12.0, t.text_on_accent),
                                text(if is_vi { "Chép Token" } else { "Copy Token" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.0),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding(Padding::from([6, 12]))
                        .style(primary_btn_style(t))
                        .on_press(Message::CopyRpcToken),
                        button(icon_label(
                            Icon::RefreshCw,
                            12.0,
                            t.text_secondary,
                            if is_vi { "Tạo lại 256-bit" } else { "Regenerate" },
                            11.0,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::RegenerateRpcToken),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([8, 12]))
                .style(inset_box_style(t)),
                h_divider(t),
                row![
                    svg_icon(Icon::Folder, 13.0, t.text_muted),
                    text(format!(
                        "{}: {}",
                        if is_vi { "Thư mục Extension" } else { "Extension folder" },
                        ext_dir.unwrap_or(if is_vi { "Chưa tìm thấy" } else { "Not found" }),
                    ))
                    .font(MONO_REGULAR)
                    .size(10.5)
                    .color(t.text_secondary)
                    .width(Length::Fill),
                    button(icon_label(
                        Icon::FolderOpen,
                        12.5,
                        t.text_secondary,
                        if is_vi {
                            "Mở thư mục Extension"
                        } else {
                            "Open Extension Dir"
                        },
                        11.0,
                    ))
                    .padding(Padding::from([6, 12]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::OpenExtensionFolder),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                container(
                    column![
                        text(if is_vi {
                            "Hướng dẫn cài nhanh (2 bước):"
                        } else {
                            "Quick Install Guide (2 steps):"
                        })
                        .font(UI_SEMIBOLD)
                        .size(11.5)
                        .color(t.text_primary),
                        text(if is_vi {
                            "1. Chrome/Edge: mở chrome://extensions → bật Developer Mode → Load unpacked → chọn thư mục browser-extension.\n2. Firefox: mở about:debugging#/runtime/this-firefox → Load Temporary Add-on → chọn manifest.json.\n3. Nhấn 'Chép Token' ở trên và dán vào tab Cài đặt của Popup tiện ích trình duyệt."
                        } else {
                            "1. Chrome/Edge: open chrome://extensions → enable Developer Mode → Load unpacked → pick browser-extension.\n2. Firefox: open about:debugging#/runtime/this-firefox → Load Temporary Add-on → pick manifest.json.\n3. Click 'Copy Token' above and paste into the Extension Popup Settings tab."
                        })
                        .font(UI_REGULAR)
                        .size(11.0)
                        .color(t.text_muted),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding(12)
                .style(inset_box_style(t)),
            ]
            .spacing(12),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(workstation_table_panel_style(t))
    .into()
}

#[allow(clippy::too_many_arguments)]
fn view_system_tab<'a>(
    settings: &'a AppSettings,
    inputs: &'a SettingsInputs,
    update_info: Option<&'a UpdateInfo>,
    update_checking: bool,
    update_installing: bool,
    update_progress: Option<&'a UpdateProgressEvent>,
    update_error: Option<&'a str>,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let mut site_rules_col = column![].spacing(4);
    for r in &settings.site_rules {
        site_rules_col = site_rules_col.push(
            container(
                row![
                    text(&r.domain_pattern)
                        .font(MONO_BOLD)
                        .size(10.8)
                        .color(t.accent_text)
                        .width(Length::Fill),
                    text(r.username.as_deref().unwrap_or("—"))
                        .font(MONO_REGULAR)
                        .size(10.5)
                        .color(t.text_secondary),
                    icon_square_btn(
                        Icon::Trash2,
                        12.0,
                        24.0,
                        t.danger_text,
                        false,
                        6.0,
                        Message::SiteRuleDelete(r.id.clone()),
                        t,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 9]))
            .style(inset_box_style(t)),
        );
    }

    let cur_ver = env!("CARGO_PKG_VERSION");
    let available_ver = update_info
        .filter(|u| u.available)
        .and_then(|u| u.latest_version.as_deref());

    let upd_status = if update_installing {
        if let Some(p) = update_progress {
            p.message.clone().unwrap_or_else(|| {
                format!("{:.0}% ({})", p.percent, format_speed_compact(p.speed_bps))
            })
        } else {
            "Installing Ed25519 update...".to_string()
        }
    } else if update_checking {
        if is_vi {
            "Đang kiểm tra GitHub Releases...".to_string()
        } else {
            "Checking GitHub Releases...".to_string()
        }
    } else if let Some(v) = available_ver {
        format!("v{v} (Ed25519 signed)")
    } else if let Some(err) = update_error {
        truncate_end(err, 90)
    } else {
        format!("v{cur_ver} · Ed25519 Verified")
    };

    let mut upd_col = column![
        section_heading(t, "ED25519 AUTO-UPDATER"),
        row![
            svg_icon(
                if update_error.is_some() {
                    Icon::AlertTriangle
                } else {
                    Icon::ShieldCheck
                },
                15.0,
                if update_error.is_some() {
                    t.danger_text
                } else if available_ver.is_some() {
                    t.ok_text
                } else {
                    t.accent_text
                },
            ),
            text(upd_status)
                .font(UI_MEDIUM)
                .size(11.5)
                .color(if update_error.is_some() {
                    t.danger_text
                } else if available_ver.is_some() {
                    t.ok_text
                } else {
                    t.text_secondary
                })
                .width(Length::Fill),
            button(icon_label(
                Icon::RefreshCw,
                12.0,
                t.text_secondary,
                if is_vi { "Kiểm tra cập nhật" } else { "Check Updates" },
                11.0,
            ))
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press_maybe(
                (!update_checking && !update_installing)
                    .then_some(Message::CheckForUpdate { manual: true }),
            ),
            button(
                row![
                    svg_icon(Icon::Sparkles, 12.0, t.text_on_accent),
                    text(if is_vi { "Chi tiết" } else { "Details" })
                        .font(UI_SEMIBOLD)
                        .size(11.0),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([6, 12]))
            .style(primary_btn_style(t))
            .on_press(Message::OpenUpdateModal),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    if update_installing {
        if let Some(prog) = update_progress {
            upd_col = upd_col.push(
                progress_bar(0.0..=100.0, prog.percent as f32)
                    .girth(6.0)
                    .style(glass_progress_style(t)),
            );
        }
    }

    scrollable(
        column![
            container(
                column![
                    section_heading(
                        t,
                        if is_vi {
                            "CỬA SỔ IDM, KHỞI ĐỘNG WINDOWS & SYSTEM TRAY"
                        } else {
                            "IDM WINDOWS, WINDOWS STARTUP & SYSTEM TRAY"
                        },
                    ),
                    setting_toggle_row(
                        t,
                        if is_vi { "Khởi động cùng Windows" } else { "Launch at Windows Startup" },
                        if is_vi {
                            "Tự chạy nền khi mở máy để Extension trình duyệt luôn sẵn sàng."
                        } else {
                            "Run automatically on sign-in so the MV3 Extension stays linked."
                        },
                        settings.launch_at_startup,
                        Message::SettingsToggleLaunchStartup,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Thu gọn xuống khay hệ thống khi khởi động" } else { "Start Minimized to Tray" },
                        if is_vi { "Khởi chạy im lặng mà không hiện cửa sổ chính." } else { "Launch silently into the Windows System Tray." },
                        settings.start_minimized_to_tray,
                        Message::SettingsToggleStartMinimized,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Nút Đóng (×) thu xuống System Tray" } else { "Close Window to System Tray" },
                        if is_vi { "Giữ động cơ tải và cầu nối MV3 tiếp tục chạy nền." } else { "Keep active transfers and the MV3 bridge running in background." },
                        settings.close_to_tray,
                        Message::SettingsToggleCloseToTray,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Mở cửa sổ Capture nổi riêng biệt (IDM-style)" } else { "Standalone Floating Capture Window" },
                        if is_vi { "Hiện hộp thoại bắt link gọn nổi trên cùng khi Extension gửi tải." } else { "Pop up a compact Always-on-Top capture window on browser intercept." },
                        settings.standalone_capture_window,
                        Message::SettingsToggleStandaloneCapture,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tải tức thì (bỏ qua hộp thoại xác nhận)" } else { "Quick-Start Immediately (Skip Capture Dialog)" },
                        if is_vi { "Bắt đầu tải 32 luồng ngay lập tức vào thư mục phân loại tự động." } else { "Start 32-stream transfer directly into auto-categorized folders." },
                        settings.skip_capture_dialog,
                        Message::SettingsToggleSkipCaptureDialog,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự động theo dõi Clipboard" } else { "Monitor Clipboard URLs" },
                        if is_vi { "Phát hiện URL tải trực tiếp khi bạn nhấn Ctrl+C." } else { "Detect downloadable links automatically when copied to clipboard." },
                        settings.clipboard_monitor_enabled,
                        Message::SettingsToggleClipboardMonitor,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Hiện Popup khi bắt được link Clipboard" } else { "Show Capture Popup on Clipboard URL" },
                        "",
                        settings.clipboard_popup_enabled,
                        Message::SettingsToggleClipboardPopup,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự mở cửa sổ tiến độ riêng (Transfer Popup)" } else { "Auto-Open Per-File Transfer Popup" },
                        if is_vi { "Mở cửa sổ theo dõi 32 luồng độc lập cho mỗi tác vụ mới." } else { "Launch an independent 32-segment progress window per new task." },
                        settings.auto_open_transfer_window_manual,
                        Message::SettingsToggleAutoOpenTransfer,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự đóng Transfer Popup khi tải xong" } else { "Auto-Close Transfer Popup on Complete" },
                        "",
                        settings.auto_close_transfer_on_complete,
                        Message::SettingsToggleAutoCloseTransfer,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Hiện thanh thả Mini Dropzone nổi" } else { "Show Floating Mini Dropzone Pill" },
                        if is_vi { "Viên thuốc gọn luôn trên cùng để kéo-thả URL / .txt / .ef2." } else { "Always-on-top compact capsule for quick drag-and-drop URLs." },
                        settings.show_mini_widget,
                        Message::SettingsToggleShowMiniWidget,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự kiểm tra cập nhật chữ ký Ed25519 khi khởi chạy" } else { "Auto-Check Signed Ed25519 Updates on Launch" },
                        "",
                        settings.auto_check_updates,
                        Message::SettingsToggleAutoCheckUpdates,
                    ),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
            container(
                column![
                    row![
                        section_heading(
                            t,
                            if is_vi {
                                "THÔNG BÁO, BẢO MẬT DEFENDER & GIẢI NÉN ZIP"
                            } else {
                                "NOTIFICATIONS, WINDOWS DEFENDER & AUTO-EXTRACT"
                            },
                        ),
                        Space::new().width(Length::Fill),
                        button(icon_label(
                            Icon::Bell,
                            12.0,
                            t.text_secondary,
                            if is_vi { "Thử thông báo" } else { "Test Toast" },
                            10.5,
                        ))
                        .padding(Padding::from([5, 10]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::SettingsTestNotification),
                    ]
                    .align_y(Alignment::Center),
                    setting_toggle_row(
                        t,
                        if is_vi { "Thông báo Windows Toast khi hoàn tất" } else { "Windows Native Toast Notifications" },
                        if is_vi { "Hiển thị thông báo hệ thống khi tác vụ hoặc hàng đợi xong." } else { "Display native Windows notifications when tasks finish." },
                        settings.notifications_enabled,
                        Message::SettingsToggleNotifications,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Âm thanh báo hoàn tất" } else { "Completion Chime Sound" },
                        "",
                        settings.completion_sound_enabled,
                        Message::SettingsToggleSound,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự giải nén tệp .ZIP an toàn (chống Zip-Slip)" } else { "Auto-Extract .ZIP Archives (Zip-Slip Safe)" },
                        if is_vi { "Tự giải nén vào thư mục con cùng tên sau khi tải xong." } else { "Safely extract completed .zip downloads into a subfolder." },
                        settings.auto_extract_archives,
                        Message::SettingsToggleAutoExtract,
                    ),
                    h_divider(t),
                    setting_toggle_row(
                        t,
                        if is_vi { "Tự động quét Windows Defender sau khi tải" } else { "Auto-Scan with Windows Defender" },
                        if is_vi { "Chạy MpCmdRun kiểm tra mã độc tự động cho tệp vừa tải." } else { "Run MpCmdRun malware scan automatically upon completion." },
                        settings.antivirus_scan_enabled,
                        Message::SettingsToggleDefenderScan,
                    ),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
            container(
                column![
                    section_heading(
                        t,
                        if is_vi {
                            "BẢO TRÌ SQLITE & KHO XÁC THỰC TÊN MIỀN (DPAPI)"
                        } else {
                            "SQLITE MAINTENANCE & SITE CREDENTIALS VAULT (DPAPI)"
                        },
                    ),
                    row![
                        button(icon_label(
                            Icon::Database,
                            12.0,
                            t.text_secondary,
                            if is_vi { "Sao lưu .db" } else { "Backup .db" },
                            11.0,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::SettingsBackupDb),
                        button(icon_label(
                            Icon::Sparkles,
                            12.0,
                            t.text_secondary,
                            "SQLite VACUUM",
                            10.8,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::SettingsVacuumDb),
                        button(icon_label(
                            Icon::Trash2,
                            12.0,
                            t.text_secondary,
                            if is_vi { "Dọn .minpart mồ côi" } else { "Clean Orphan .minpart" },
                            11.0,
                        ))
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::SettingsCleanupOrphans),
                    ]
                    .spacing(8),
                    h_divider(t),
                    row![
                        text_input("*.example.com", &inputs.new_site_domain)
                            .on_input(Message::SiteRuleDomainChanged)
                            .font(MONO_REGULAR)
                            .size(10.8)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fill)
                            .style(glass_input_style(t)),
                        text_input("User", &inputs.new_site_user)
                            .on_input(Message::SiteRuleUserChanged)
                            .font(MONO_REGULAR)
                            .size(10.8)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(100.0))
                            .style(glass_input_style(t)),
                        text_input("Pass", &inputs.new_site_pass)
                            .on_input(Message::SiteRulePassChanged)
                            .secure(true)
                            .font(MONO_REGULAR)
                            .size(10.8)
                            .padding(Padding::from([5, 8]))
                            .width(Length::Fixed(100.0))
                            .style(glass_input_style(t)),
                        button(svg_icon(Icon::Plus, 13.0, t.text_on_accent))
                            .padding(Padding::from([6, 11]))
                            .style(primary_btn_style(t))
                            .on_press(Message::SiteRuleAdd),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    site_rules_col,
                ]
                .spacing(9),
            )
            .width(Length::Fill)
            .padding(16)
            .style(workstation_table_panel_style(t)),
            container(upd_col)
                .width(Length::Fill)
                .padding(16)
                .style(workstation_table_panel_style(t)),
        ]
        .spacing(12),
    )
    .height(Length::Fill)
    .style(glass_scrollable_style(t))
    .into()
}
