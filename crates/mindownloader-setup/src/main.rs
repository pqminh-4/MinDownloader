#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod installer_ops;

use std::time::Instant;

use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, text, text_input, Space,
};
use iced::{window, Alignment, Color, Element, Length, Padding, Size, Task, Theme};
use installer_ops::{
    execute_installation, execute_uninstall, launch_app, load_setup_defaults, open_folder_safe,
    sanitize_install_dir, InstallOptions, InstallResult, InstallScope, SetupDefaults,
};
use minstudio_ui::chrome::{crafted_by_badge, minstudio_logo};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, ghost_btn_style, glass_input_style, glass_progress_style,
    inset_box_style, primary_btn_style, topbar_style, StudioTheme,
};
use minstudio_ui::widgets::{h_divider, secondary_window_shell, setting_toggle_row};
use minstudio_ui::{
    apply_window_backdrop_with_blur, svg_icon, window_clear_color, AppId, BackdropBlurMode,
    BackdropStatus, GlassSettings, Icon, ThemeMode,
};

fn load_setup_icon() -> Option<window::Icon> {
    const ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/128x128.png");
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SetupScreen {
    Configure,
    Installing,
    Complete,
    Uninstalled,
}

#[derive(Debug, Clone)]
enum Message {
    DragWindow,
    MinimizeWindow,
    CloseWindow,
    BackdropApplied(BackdropStatus),
    ToggleLanguage,
    ToggleTheme,
    SelectScope(InstallScope),
    InstallDirChanged(String),
    PickInstallDir,
    InstallDirPicked(Option<String>),
    ToggleDesktopShortcut,
    ToggleStartup,
    ToggleExtension,
    StartInstall,
    InstallFinished(Result<InstallResult, String>),
    StartUninstall,
    UninstallFinished(Result<(), String>),
    LaunchInstalled,
    OpenFolder(String),
    BackToConfigure,
}

struct GlassSetupApp {
    defaults: SetupDefaults,
    started_at: Instant,
    screen: SetupScreen,
    is_vi: bool,
    theme_mode: ThemeMode,
    glass: GlassSettings,
    backdrop_status: BackdropStatus,
    scope: InstallScope,
    install_dir: String,
    create_desktop_shortcut: bool,
    launch_at_startup: bool,
    extract_extension: bool,
    busy: bool,
    progress_pct: f32,
    stage_label: String,
    result: Option<InstallResult>,
    error_message: Option<String>,
}

impl GlassSetupApp {
    fn boot() -> (Self, Task<Message>) {
        let defaults = load_setup_defaults();
        let scope = defaults.existing_scope.unwrap_or(InstallScope::CurrentUser);
        let install_dir = defaults
            .existing_install_dir
            .clone()
            .unwrap_or_else(|| match scope {
                InstallScope::CurrentUser => defaults.current_user_dir.clone(),
                InstallScope::AllUsers => defaults.all_users_dir.clone(),
            });
        let launch_at_startup = defaults.existing_launch_at_startup;
        let glass = GlassSettings::balanced();
        let theme_mode = ThemeMode::VisionGlass;

        let app = Self {
            defaults,
            started_at: Instant::now(),
            screen: SetupScreen::Configure,
            is_vi: true,
            theme_mode,
            glass,
            backdrop_status: BackdropStatus::Disabled,
            scope,
            install_dir,
            create_desktop_shortcut: true,
            launch_at_startup,
            extract_extension: true,
            busy: false,
            progress_pct: 0.0,
            stage_label: String::new(),
            result: None,
            error_message: None,
        };

        let backdrop_task = apply_window_backdrop_with_blur(
            theme_mode,
            BackdropBlurMode::Win11Acrylic,
            Message::BackdropApplied,
        );
        (app, backdrop_task)
    }

    fn title(&self) -> String {
        format!("Min Downloader v{} — GlassSetup", self.defaults.version)
    }

    fn studio_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinDownloader,
            self.theme_mode,
            None,
            self.backdrop_status,
            self.glass,
        )
    }

    fn theme(&self) -> Theme {
        self.studio_theme().iced_theme()
    }

    fn style(&self, _theme: &Theme) -> iced::theme::Style {
        let t = self.studio_theme();
        iced::theme::Style {
            background_color: window_clear_color(t, self.backdrop_status),
            text_color: t.text_primary,
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::DragWindow => window::oldest().and_then(window::drag),
            Message::MinimizeWindow => window::oldest().and_then(|id| window::minimize(id, true)),
            Message::CloseWindow => {
                if self.busy {
                    return Task::none();
                }
                iced::exit()
            }
            Message::BackdropApplied(st) => {
                self.backdrop_status = st;
                Task::none()
            }
            Message::ToggleLanguage => {
                self.is_vi = !self.is_vi;
                Task::none()
            }
            Message::ToggleTheme => {
                self.theme_mode = match self.theme_mode {
                    ThemeMode::VisionGlass => ThemeMode::VisionGlassLight,
                    _ => ThemeMode::VisionGlass,
                };
                apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropApplied,
                )
            }
            Message::SelectScope(scope) => {
                self.scope = scope;
                self.install_dir = match scope {
                    InstallScope::CurrentUser => self.defaults.current_user_dir.clone(),
                    InstallScope::AllUsers => self.defaults.all_users_dir.clone(),
                };
                self.error_message = None;
                Task::none()
            }
            Message::InstallDirChanged(v) => {
                self.install_dir = v;
                self.error_message = None;
                Task::none()
            }
            Message::PickInstallDir => {
                let initial = self.install_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let picked = rfd::FileDialog::new()
                                .set_directory(&initial)
                                .pick_folder()?;
                            let final_p = if picked
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|s| s.eq_ignore_ascii_case("Min Downloader"))
                                .unwrap_or(false)
                            {
                                picked
                            } else {
                                picked.join("Min Downloader")
                            };
                            Some(final_p.to_string_lossy().to_string())
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    Message::InstallDirPicked,
                )
            }
            Message::InstallDirPicked(Some(dir)) => {
                self.install_dir = dir;
                self.error_message = None;
                Task::none()
            }
            Message::InstallDirPicked(None) => Task::none(),
            Message::ToggleDesktopShortcut => {
                self.create_desktop_shortcut = !self.create_desktop_shortcut;
                Task::none()
            }
            Message::ToggleStartup => {
                self.launch_at_startup = !self.launch_at_startup;
                Task::none()
            }
            Message::ToggleExtension => {
                self.extract_extension = !self.extract_extension;
                Task::none()
            }
            Message::StartInstall => {
                if self.busy {
                    return Task::none();
                }
                if let Err(err) = sanitize_install_dir(&self.install_dir) {
                    self.error_message = Some(err);
                    return Task::none();
                }
                self.busy = true;
                self.error_message = None;
                self.screen = SetupScreen::Installing;
                self.progress_pct = 0.35;
                self.stage_label = if self.is_vi {
                    "Đang đóng tiến trình cũ & cài đặt Min Downloader Pure Rust...".into()
                } else {
                    "Stopping running instances & installing Pure Rust Min Downloader...".into()
                };
                let opts = InstallOptions {
                    scope: self.scope,
                    install_dir: self.install_dir.clone(),
                    create_desktop_shortcut: self.create_desktop_shortcut,
                    launch_at_startup: self.launch_at_startup,
                    extract_extension: self.extract_extension,
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || execute_installation(opts, |_, _| {}))
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    Message::InstallFinished,
                )
            }
            Message::InstallFinished(res) => {
                self.busy = false;
                match res {
                    Ok(r) => {
                        self.progress_pct = 1.0;
                        self.result = Some(r);
                        self.screen = SetupScreen::Complete;
                    }
                    Err(err) => {
                        self.error_message = Some(err);
                        self.screen = SetupScreen::Configure;
                    }
                }
                Task::none()
            }
            Message::StartUninstall => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.error_message = None;
                self.screen = SetupScreen::Installing;
                self.progress_pct = 0.5;
                self.stage_label = if self.is_vi {
                    "Đang gỡ cài đặt Min Downloader an toàn...".into()
                } else {
                    "Safely uninstalling Min Downloader...".into()
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(execute_uninstall)
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    Message::UninstallFinished,
                )
            }
            Message::UninstallFinished(res) => {
                self.busy = false;
                match res {
                    Ok(()) => {
                        self.defaults = load_setup_defaults();
                        self.screen = SetupScreen::Uninstalled;
                    }
                    Err(err) => {
                        self.error_message = Some(err);
                        self.screen = SetupScreen::Configure;
                    }
                }
                Task::none()
            }
            Message::LaunchInstalled => {
                if let Some(ref res) = self.result {
                    match launch_app(&res.exe_path) {
                        Ok(()) => return iced::exit(),
                        Err(err) => self.error_message = Some(err),
                    }
                }
                Task::none()
            }
            Message::OpenFolder(p) => {
                if let Err(err) = open_folder_safe(&p) {
                    self.error_message = Some(err);
                }
                Task::none()
            }
            Message::BackToConfigure => {
                self.error_message = None;
                self.screen = SetupScreen::Configure;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let t = self.studio_theme();
        let is_vi = self.is_vi;

        let sq_btn = |icon: Icon, color: Color, msg: Message| {
            button(
                container(svg_icon(icon, 13.0, color))
                    .width(Length::Fixed(28.0))
                    .height(Length::Fixed(28.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(0)
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(msg)
        };

        let header = container(
            row![
                mouse_area(
                    row![
                        minstudio_logo(24.0),
                        column![
                            text("Min Downloader GlassSetup")
                                .font(DISPLAY_SEMIBOLD)
                                .size(13.5)
                                .color(t.text_primary),
                            text(format!(
                                "v{} · Pure Rust Native VisionOS Installer",
                                self.defaults.version
                            ))
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.accent_text),
                        ]
                        .spacing(0),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::DragWindow),
                mouse_area(Space::new().width(Length::Fill).height(Length::Fixed(30.0)))
                    .on_press(Message::DragWindow),
                sq_btn(
                    if self.theme_mode.is_dark() {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    },
                    t.text_secondary,
                    Message::ToggleTheme,
                ),
                button(text(if is_vi { "VI" } else { "EN" }).font(MONO_BOLD).size(10.0))
                    .padding(Padding::from([5, 9]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::ToggleLanguage),
                sq_btn(Icon::Minus, t.text_secondary, Message::MinimizeWindow),
                button(
                    container(svg_icon(Icon::X, 12.5, t.danger_text))
                        .width(Length::Fixed(28.0))
                        .height(Length::Fixed(28.0))
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .padding(0)
                .style(close_btn_style(t))
                .on_press(Message::CloseWindow),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([9, 14]))
        .style(topbar_style(t));

        let mut content = column![].spacing(12).height(Length::Fill);

        if let Some(ref err) = self.error_message {
            content = content.push(
                container(
                    row![
                        svg_icon(Icon::AlertTriangle, 14.0, t.danger_text),
                        text(err)
                            .font(UI_MEDIUM)
                            .size(11.2)
                            .color(t.danger_text),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(badge_pill_style(t.danger_bg, t.danger, t.danger_text)),
            );
        }

        match self.screen {
            SetupScreen::Configure => {
                if let Some(ref existing) = self.defaults.existing_install_dir {
                    let mut maint_row = row![
                        svg_icon(Icon::CheckCircle, 15.0, t.accent_text),
                        column![
                            text(if is_vi {
                                "Đã phát hiện bản cài đặt Min Downloader hiện có"
                            } else {
                                "Existing Min Downloader installation detected"
                            })
                            .font(UI_SEMIBOLD)
                            .size(11.8)
                            .color(t.accent_text),
                            text(existing)
                                .font(MONO_REGULAR)
                                .size(10.0)
                                .color(t.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center);

                    if self.defaults.existing_uninstaller_path.is_some() {
                        maint_row = maint_row.push(
                            button(
                                row![
                                    svg_icon(Icon::Trash2, 12.0, t.danger_text),
                                    text(if is_vi { "Gỡ cài đặt" } else { "Uninstall" })
                                        .font(UI_SEMIBOLD)
                                        .size(11.0),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            )
                            .padding(Padding::from([6, 12]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::StartUninstall),
                        );
                    }

                    content = content.push(
                        container(maint_row)
                            .width(Length::Fill)
                            .padding(Padding::from([9, 12]))
                            .style(inset_box_style(t)),
                    );
                }

                // Scope selector cards with Lucide User / Users icons
                let scope_row = row![
                    button(
                        row![
                            svg_icon(
                                Icon::User,
                                18.0,
                                if self.scope == InstallScope::CurrentUser {
                                    t.accent_text
                                } else {
                                    t.text_secondary
                                },
                            ),
                            column![
                                text(if is_vi {
                                    "Chỉ cho tôi (Khuyên dùng)"
                                } else {
                                    "Current User (Recommended)"
                                })
                                .font(UI_SEMIBOLD)
                                .size(12.0)
                                .color(t.text_primary),
                                text(if is_vi {
                                    "AppData\\Local · Không cần UAC Admin"
                                } else {
                                    "AppData\\Local · No Admin UAC needed"
                                })
                                .font(UI_REGULAR)
                                .size(10.2)
                                .color(t.text_muted),
                            ]
                            .spacing(2),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([11, 13]))
                    .style(ghost_btn_style(
                        t,
                        self.scope == InstallScope::CurrentUser,
                        12.0,
                    ))
                    .on_press(Message::SelectScope(InstallScope::CurrentUser)),
                    button(
                        row![
                            svg_icon(
                                Icon::Users,
                                18.0,
                                if self.scope == InstallScope::AllUsers {
                                    t.accent_text
                                } else {
                                    t.text_secondary
                                },
                            ),
                            column![
                                text(if is_vi {
                                    "Mọi người dùng (Program Files)"
                                } else {
                                    "All Users (Program Files)"
                                })
                                .font(UI_SEMIBOLD)
                                .size(12.0)
                                .color(t.text_primary),
                                text(if is_vi {
                                    "Cài hệ thống · 1 lần xác nhận UAC"
                                } else {
                                    "System-wide · Single native UAC prompt"
                                })
                                .font(UI_REGULAR)
                                .size(10.2)
                                .color(t.text_muted),
                            ]
                            .spacing(2),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([11, 13]))
                    .style(ghost_btn_style(
                        t,
                        self.scope == InstallScope::AllUsers,
                        12.0,
                    ))
                    .on_press(Message::SelectScope(InstallScope::AllUsers)),
                ]
                .spacing(10);

                // Directory picker
                let dir_row = row![
                    text_input("C:\\...", &self.install_dir)
                        .on_input(Message::InstallDirChanged)
                        .font(MONO_REGULAR)
                        .size(11.0)
                        .padding(Padding::from([8, 10]))
                        .width(Length::Fill)
                        .style(glass_input_style(t)),
                    button(
                        row![
                            svg_icon(Icon::FolderOpen, 13.0, t.text_secondary),
                            text(if is_vi { "Chọn thư mục..." } else { "Browse..." })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 14]))
                    .style(ghost_btn_style(t, false, 9.0))
                    .on_press(Message::PickInstallDir),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                // VisionOS capsule toggle options card
                let opts_card = container(
                    column![
                        setting_toggle_row(
                            t,
                            if is_vi {
                                "Tạo biểu tượng ngoài màn hình Desktop"
                            } else {
                                "Create Desktop Shortcut"
                            },
                            "",
                            self.create_desktop_shortcut,
                            Message::ToggleDesktopShortcut,
                        ),
                        h_divider(t),
                        setting_toggle_row(
                            t,
                            if is_vi {
                                "Khởi động cùng Windows (ẩn xuống System Tray)"
                            } else {
                                "Launch with Windows (start in System Tray)"
                            },
                            "",
                            self.launch_at_startup,
                            Message::ToggleStartup,
                        ),
                        h_divider(t),
                        setting_toggle_row(
                            t,
                            if is_vi {
                                "Kèm tiện ích mở rộng Chrome / Edge / Firefox MV3"
                            } else {
                                "Bundle Chrome / Edge / Firefox MV3 Extension"
                            },
                            "",
                            self.extract_extension,
                            Message::ToggleExtension,
                        ),
                    ]
                    .spacing(3),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 14]))
                .style(inset_box_style(t));

                let cta_label = if self.defaults.existing_install_dir.is_some() {
                    if is_vi {
                        format!("Nâng cấp lên v{}", self.defaults.version)
                    } else {
                        format!("Upgrade to v{}", self.defaults.version)
                    }
                } else if is_vi {
                    format!("Cài đặt Min Downloader v{}", self.defaults.version)
                } else {
                    format!("Install Min Downloader v{}", self.defaults.version)
                };

                content = content
                    .push(scope_row)
                    .push(dir_row)
                    .push(opts_card)
                    .push(Space::new().height(Length::Fill))
                    .push(h_divider(t))
                    .push(
                        row![
                            crafted_by_badge(t, is_vi),
                            Space::new().width(Length::Fill),
                            text(format!(
                                "~{} MB · 0 WebView2",
                                self.defaults.estimated_size_mb
                            ))
                            .font(MONO_REGULAR)
                            .size(9.8)
                            .color(t.text_muted)
                            .wrapping(text::Wrapping::None),
                            button(
                                row![
                                    svg_icon(Icon::Download, 13.5, t.text_on_accent),
                                    text(cta_label)
                                        .font(UI_SEMIBOLD)
                                        .size(11.8)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .padding(Padding::from([9, 18]))
                            .style(primary_btn_style(t))
                            .on_press(Message::StartInstall),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    );
            }

            SetupScreen::Installing => {
                content = content
                    .push(Space::new().height(Length::Fill))
                    .push(
                        column![
                            svg_icon(Icon::Rocket, 28.0, t.accent_text),
                            text(&self.stage_label)
                                .font(DISPLAY_SEMIBOLD)
                                .size(14.5)
                                .color(t.text_primary),
                            progress_bar(0.0..=1.0, self.progress_pct)
                                .length(Length::Fill)
                                .girth(Length::Fixed(10.0))
                                .style(glass_progress_style(t)),
                            text(if is_vi {
                                "Vui lòng không tắt cửa sổ trong khi tiến trình hệ thống hoàn tất..."
                            } else {
                                "Please keep this window open while installation completes..."
                            })
                            .font(UI_REGULAR)
                            .size(11.2)
                            .color(t.text_muted),
                        ]
                        .spacing(12)
                        .align_x(Alignment::Center),
                    )
                    .push(Space::new().height(Length::Fill));
            }

            SetupScreen::Complete => {
                let dir_str = self
                    .result
                    .as_ref()
                    .map(|r| r.install_dir.clone())
                    .unwrap_or_default();
                let ext_dir = self.result.as_ref().and_then(|r| r.extension_dir.clone());
                let ext_warn = self
                    .result
                    .as_ref()
                    .and_then(|r| r.extension_warning.clone());

                let mut done_col = column![
                    row![
                        svg_icon(Icon::CheckCircle, 22.0, t.ok_text),
                        text(if is_vi {
                            format!("Cài đặt Min Downloader v{} hoàn tất!", self.defaults.version)
                        } else {
                            format!("Min Downloader v{} Installed Successfully!", self.defaults.version)
                        })
                        .font(DISPLAY_SEMIBOLD)
                        .size(16.5)
                        .color(t.ok_text),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                    container(
                        text(format!(
                            "{}: {dir_str}",
                            if is_vi { "Thư mục cài đặt" } else { "Install location" }
                        ))
                        .font(MONO_REGULAR)
                        .size(10.5)
                        .color(t.text_secondary),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 12]))
                    .style(inset_box_style(t)),
                ]
                .spacing(10);

                if let Some(warn) = ext_warn {
                    done_col = done_col.push(
                        row![
                            svg_icon(Icon::AlertTriangle, 13.0, t.warn_text),
                            text(warn).font(UI_REGULAR).size(11.0).color(t.warn_text),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    );
                }

                let mut folder_btns = row![
                    button(
                        row![
                            svg_icon(Icon::FolderOpen, 13.0, t.text_secondary),
                            text(if is_vi {
                                "Mở thư mục cài đặt"
                            } else {
                                "Open Install Dir"
                            })
                            .font(UI_MEDIUM)
                            .size(11.0),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([7, 13]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::OpenFolder(dir_str)),
                ]
                .spacing(8);

                if let Some(ext) = ext_dir {
                    folder_btns = folder_btns.push(
                        button(
                            row![
                                svg_icon(Icon::Globe, 13.0, t.accent_text),
                                text(if is_vi {
                                    "Mở thư mục Extension"
                                } else {
                                    "Open Extension Dir"
                                })
                                .font(UI_MEDIUM)
                                .size(11.0),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding(Padding::from([7, 13]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::OpenFolder(ext)),
                    );
                }

                content = content
                    .push(done_col)
                    .push(folder_btns)
                    .push(Space::new().height(Length::Fill))
                    .push(h_divider(t))
                    .push(
                        row![
                            Space::new().width(Length::Fill),
                            button(
                                text(if is_vi { "Đóng" } else { "Close" })
                                    .font(UI_MEDIUM)
                                    .size(11.5),
                            )
                            .padding(Padding::from([8, 16]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::CloseWindow),
                            button(
                                row![
                                    svg_icon(Icon::Rocket, 13.5, t.text_on_accent),
                                    text(if is_vi {
                                        "Mở Min Downloader ngay"
                                    } else {
                                        "Launch Min Downloader"
                                    })
                                    .font(UI_SEMIBOLD)
                                    .size(11.8)
                                    .wrapping(text::Wrapping::None),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .padding(Padding::from([8, 20]))
                            .style(primary_btn_style(t))
                            .on_press(Message::LaunchInstalled),
                        ]
                        .spacing(8),
                    );
            }

            SetupScreen::Uninstalled => {
                content = content
                    .push(Space::new().height(Length::Fill))
                    .push(
                        column![
                            svg_icon(Icon::CheckCircle, 30.0, t.ok_text),
                            text(if is_vi {
                                "Đã gỡ cài đặt Min Downloader hoàn toàn"
                            } else {
                                "Min Downloader Has Been Uninstalled"
                            })
                            .font(DISPLAY_SEMIBOLD)
                            .size(16.0)
                            .color(t.ok_text),
                            text(if is_vi {
                                "Các tệp chương trình và khóa Registry đã được dọn sạch an toàn."
                            } else {
                                "Program files and registry keys were removed cleanly."
                            })
                            .font(UI_REGULAR)
                            .size(11.5)
                            .color(t.text_muted),
                            row![
                                button(
                                    text(if is_vi { "Cài đặt lại" } else { "Reinstall" })
                                        .font(UI_MEDIUM)
                                        .size(11.5),
                                )
                                .padding(Padding::from([8, 16]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::BackToConfigure),
                                button(
                                    text(if is_vi { "Đóng" } else { "Close" })
                                        .font(UI_SEMIBOLD)
                                        .size(11.5),
                                )
                                .padding(Padding::from([8, 18]))
                                .style(primary_btn_style(t))
                                .on_press(Message::CloseWindow),
                            ]
                            .spacing(10),
                        ]
                        .spacing(12)
                        .align_x(Alignment::Center),
                    )
                    .push(Space::new().height(Length::Fill));
            }
        }

        secondary_window_shell(
            t,
            self.started_at.elapsed().as_secs_f32(),
            [-1.0, -1.0],
            column![
                header,
                container(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(Padding::from([16, 18])),
            ]
            .height(Length::Fill),
        )
    }
}

fn main() -> iced::Result {
    if std::env::args().any(|a| a == "--smoke-test") {
        assert!(load_setup_icon().is_some(), "Setup icon failed to decode");
        assert!(sanitize_install_dir(r"C:\Program Files\Min Downloader").is_ok());
        assert!(sanitize_install_dir(r"C:\..\Windows").is_err());
        let defaults = load_setup_defaults();
        println!(
            "mindownloader-setup v{} smoke-test OK: Pure Rust Iced GlassSetup · embed_payload={} · {} fonts + icon.",
            defaults.version,
            cfg!(feature = "embed-payload"),
            minstudio_ui::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    let platform_specific = window::settings::PlatformSpecific {
        drag_and_drop: false,
        skip_taskbar: false,
        undecorated_shadow: true,
        corner_preference: window::settings::platform::CornerPreference::Round,
    };
    #[cfg(not(target_os = "windows"))]
    let platform_specific = window::settings::PlatformSpecific::default();

    let mut builder =
        iced::application(GlassSetupApp::boot, GlassSetupApp::update, GlassSetupApp::view)
            .title(GlassSetupApp::title)
            .theme(GlassSetupApp::theme)
            .style(GlassSetupApp::style)
            .default_font(minstudio_ui::fonts::UI_REGULAR)
            .antialiasing(true)
            .window(window::Settings {
                size: Size::new(690.0, 505.0),
                min_size: Some(Size::new(660.0, 470.0)),
                position: window::Position::Centered,
                decorations: false,
                resizable: false,
                transparent: true,
                icon: load_setup_icon(),
                platform_specific,
                ..Default::default()
            });

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        builder = builder.font(*font_bytes);
    }

    builder.run()
}
