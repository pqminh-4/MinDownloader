//! Shared VisionOS Pro Workstation styling helpers, Lucide SVG primitives & theme serialization.

use iced::widget::{button, container, row, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Theme, Vector};
use min_core::models::{DownloadCategory, TaskStatus};
use minstudio_ui::fonts::UI_MEDIUM;
use minstudio_ui::theme::{badge_pill_style, ghost_btn_style, glass_card_style, glass_input_style, StudioTheme};
use minstudio_ui::{svg_icon, BackdropBlurMode, Icon, ThemeMode};

use crate::telemetry_widgets::StatusTone;

pub fn is_active_status(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Downloading
            | TaskStatus::Probing
            | TaskStatus::Queued
            | TaskStatus::MergingMedia
            | TaskStatus::VerifyingChecksum
    )
}

pub fn compact_theme_label(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "Vision",
        ThemeMode::VisionGlassLight => "Mist",
        ThemeMode::ObsidianAurora => "Obsid",
        ThemeMode::LuminousPearl => "Pearl",
        ThemeMode::OpticalLite => "Lite",
    }
}

pub fn theme_mode_to_str(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "VisionGlass",
        ThemeMode::VisionGlassLight => "VisionGlassLight",
        ThemeMode::ObsidianAurora => "ObsidianAurora",
        ThemeMode::LuminousPearl => "LuminousPearl",
        ThemeMode::OpticalLite => "OpticalLite",
    }
}

pub fn parse_theme_mode(raw: Option<&str>) -> ThemeMode {
    match raw.unwrap_or("VisionGlass") {
        "VisionGlassLight" => ThemeMode::VisionGlassLight,
        "ObsidianAurora" => ThemeMode::ObsidianAurora,
        "LuminousPearl" => ThemeMode::LuminousPearl,
        "OpticalLite" => ThemeMode::OpticalLite,
        _ => ThemeMode::VisionGlass,
    }
}

pub fn blur_mode_to_str(mode: BackdropBlurMode) -> &'static str {
    match mode {
        BackdropBlurMode::Win11Acrylic => "Win11Acrylic",
        BackdropBlurMode::ClearGlass => "ClearGlass",
    }
}

pub fn parse_blur_mode(raw: Option<&str>) -> BackdropBlurMode {
    match raw.unwrap_or("Win11Acrylic") {
        "ClearGlass" => BackdropBlurMode::ClearGlass,
        _ => BackdropBlurMode::Win11Acrylic,
    }
}

pub fn tone_fg(t: StudioTheme, tone: StatusTone) -> Color {
    match tone {
        StatusTone::Azure => t.accent_text,
        StatusTone::Violet => t.accent_to,
        StatusTone::Emerald => t.ok_text,
        StatusTone::Amber => t.warn_text,
        StatusTone::Crimson => t.danger_text,
        StatusTone::Muted => t.text_muted,
    }
}

pub fn category_visual(cat: DownloadCategory, t: StudioTheme) -> (Icon, Color) {
    match cat {
        DownloadCategory::Video => (Icon::Film, t.accent_to),
        DownloadCategory::Music => (Icon::Music, Color::from_rgb(0.925, 0.286, 0.600)),
        DownloadCategory::Compressed => (Icon::Archive, t.warn),
        DownloadCategory::Programs => (Icon::Package, t.ok),
        DownloadCategory::Documents => (Icon::FileText, t.accent_from),
        DownloadCategory::Other => (Icon::Folder, t.text_secondary),
    }
}

/// Crisp 30x30 tinted glass file-category icon badge for transfer rows.
pub fn category_icon_tile<'a, M: 'a>(cat: DownloadCategory, t: StudioTheme) -> Element<'a, M> {
    let (ic, col) = category_visual(cat, t);
    container(svg_icon(ic, 15.0, col))
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: if t.is_dark { 0.16 } else { 0.12 },
                ..col
            })),
            border: Border {
                color: Color {
                    a: if t.is_dark { 0.36 } else { 0.28 },
                    ..col
                },
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// Crisp 16x16 vector SVG checkbox square (replaces broken Unicode `☑` / `☐`).
pub fn svg_checkbox<'a, M: Clone + 'a>(
    checked: bool,
    on_press: M,
    t: StudioTheme,
) -> Element<'a, M> {
    let inner: Element<'a, M> = if checked {
        svg_icon(Icon::Check, 11.0, Color::WHITE)
    } else {
        iced::widget::Space::new().width(11).height(11).into()
    };

    button(
        container(inner)
            .width(Length::Fixed(16.0))
            .height(Length::Fixed(16.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(if checked {
                    t.accent_from
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    color: if checked {
                        t.accent_border
                    } else {
                        t.border_strong
                    },
                    width: 1.2,
                    radius: 5.0.into(),
                },
                ..Default::default()
            }),
    )
    .padding(Padding::from([4, 4]))
    .style(transparent_row_btn_style(t))
    .on_press(on_press)
    .into()
}

/// Crisp square monochrome SVG icon button (28x28 rounded).
#[allow(clippy::too_many_arguments)]
pub fn icon_square_btn<'a, M: Clone + 'a>(
    icon: Icon,
    icon_size: f32,
    btn_size: f32,
    color: Color,
    active: bool,
    radius: f32,
    on_press: M,
    t: StudioTheme,
) -> Element<'a, M> {
    button(
        container(svg_icon(icon, icon_size, color))
            .width(Length::Fixed(btn_size))
            .height(Length::Fixed(btn_size))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(ghost_btn_style(t, active, radius))
    .on_press(on_press)
    .into()
}

/// Crisp icon + label horizontal content helper for buttons.
pub fn icon_label<'a, M: 'a>(
    icon: Icon,
    icon_size: f32,
    color: Color,
    label: impl text::IntoFragment<'a>,
    text_size: f32,
) -> Element<'a, M> {
    row![
        svg_icon(icon, icon_size, color),
        text(label).font(UI_MEDIUM).size(text_size),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// Glowing circular 28x28 icon orb used in the VisionOS Left Floating Dock.
pub fn dock_icon_orb<'a, M: 'a>(
    icon: Icon,
    accent: Color,
    active: bool,
    t: StudioTheme,
) -> Element<'a, M> {
    let fg = if active { t.text_on_accent } else { accent };
    container(svg_icon(icon, 14.0, fg))
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(badge_pill_style(
            if active {
                accent
            } else {
                Color {
                    a: if t.is_dark { 0.18 } else { 0.13 },
                    ..accent
                }
            },
            if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.50)
            } else {
                Color {
                    a: if t.is_dark { 0.40 } else { 0.30 },
                    ..accent
                }
            },
            fg,
        ))
        .into()
}

pub fn workstation_table_panel_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let mut s = glass_card_style(t)(theme);
        if !t.is_lite && t.is_dark {
            let alpha = (t.glass.menu_expanded_frost - 0.12).clamp(0.66, 0.90);
            s.background = Some(Background::Color(Color::from_rgba(
                0.043, 0.064, 0.125, alpha,
            )));
            s.border.radius = 20.0.into();
        } else if !t.is_lite {
            s.border.radius = 20.0.into();
        }
        s
    }
}

pub fn workstation_row_style(
    t: StudioTheme,
    selected: bool,
    alt: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if selected {
            Color {
                a: if t.is_dark { 0.18 } else { 0.12 },
                ..t.accent_from
            }
        } else if alt {
            Color {
                a: if t.is_dark { 0.03 } else { 0.025 },
                ..t.text_primary
            }
        } else {
            Color::TRANSPARENT
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: if selected {
                    t.accent_border
                } else {
                    Color {
                        a: if t.is_dark { 0.06 } else { 0.08 },
                        ..t.border_hairline
                    }
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: if selected && !t.is_lite {
                Shadow {
                    color: Color {
                        a: 0.20,
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    }
}

pub fn transparent_row_btn_style(
    t: StudioTheme,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                Color {
                    a: if t.is_dark { 0.06 } else { 0.045 },
                    ..t.accent_from
                }
            } else {
                Color::TRANSPARENT
            })),
            text_color: t.text_primary,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 10.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn workstation_capsule_input_style(
    t: StudioTheme,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut s = glass_input_style(t)(theme, status);
        s.border.radius = 999.0.into();
        s.border.width = 0.0;
        s.background = Background::Color(Color::TRANSPARENT);
        s
    }
}

pub fn workstation_status_pill_btn(
    bg: Color,
    border_c: Color,
    fg: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                Color {
                    a: (bg.a + 0.14).min(0.95),
                    ..bg
                }
            } else {
                bg
            })),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn modal_scrim_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.01,
            0.02,
            0.06,
            if t.is_dark { 0.64 } else { 0.36 },
        ))),
        ..Default::default()
    }
}

pub fn danger_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                t.danger
            } else {
                t.danger_bg
            })),
            text_color: if hovered { Color::WHITE } else { t.danger_text },
            border: Border {
                color: t.danger,
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}
