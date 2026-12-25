//! **Aether Studio Pro Refined Button (`MinDesign v4.1`)** — Precision-milled Liquid Glass buttons.
//!
//! Drop-in API replacement for `gpui_component::button::{Button, ButtonVariants}` tuned specifically
//! for high-craft desktop density:
//! - Compact, balanced height (`24px` default, `21px` compact/small, `30px` hero CTA) instead of
//!   bloated `32px` web blocks.
//! - Crisp `11.5px` DirectWrite typography (`Be Vietnam Pro` / `Inter`) with `cursor_pointer`.
//! - Whisper-thin frosted hairline rims (`~10-12%` opacity) and subtle top-lit vertical satin glass
//!   gradients instead of loud opaque wireframe outlines.
//! - Jewel-satin Signature Aurora primary buttons with luminous `rgba(255,255,255,0.24)` specular
//!   edge rims and tight ambient micro-glow shadows (auto-disabled in `OpticalLite`).
//! - Refined translucent rose-glass danger buttons instead of harsh stop-sign red blocks.

use crate::backdrop::BackdropStatus;
use crate::fonts::FONT_UI;
use crate::theme::{AetherTheme, hex_hsla, rgba_to_hsla};
use gpui_kit::{
    AnyElement, App, Background, BoxShadow, ClickEvent, ElementId, Hsla, InteractiveElement,
    Interactivity, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, div, linear_color_stop,
    linear_gradient, px, relative, transparent_black,
    component::StyledExt,
};
use minstudio_tokens::{AppId, RgbaColor, ThemeMode, best_contrast_ink};
use std::rc::Rc;

/// Visual semantic variant of an Aether Refined Button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    #[default]
    Default,
    Primary,
    Secondary,
    Danger,
    Success,
    Warning,
    Info,
    Ghost,
    Link,
    Text,
}

/// Precision desktop size scale for Aether buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    XSmall,
    Small,
    #[default]
    Medium,
    Large,
}

impl ButtonSize {
    pub const fn height_px(self) -> f32 {
        match self {
            Self::XSmall => 19.0,
            Self::Small => 21.0,
            Self::Medium => 24.0,
            Self::Large => 30.0,
        }
    }

    pub const fn font_size_px(self) -> f32 {
        match self {
            Self::XSmall => 10.0,
            Self::Small => 10.5,
            Self::Medium => 11.5,
            Self::Large => 12.5,
        }
    }

    pub const fn pad_x_px(self, is_compact: bool, is_short_glyph: bool) -> f32 {
        if is_short_glyph {
            return match self {
                Self::XSmall => 4.5,
                Self::Small => 5.5,
                Self::Medium => 6.5,
                Self::Large => 10.0,
            };
        }
        if is_compact {
            return match self {
                Self::XSmall => 5.0,
                Self::Small => 6.0,
                Self::Medium => 7.0,
                Self::Large => 11.0,
            };
        }
        match self {
            Self::XSmall => 6.0,
            Self::Small => 7.5,
            Self::Medium => 9.0,
            Self::Large => 14.0,
        }
    }

    pub const fn radius_px(self) -> f32 {
        match self {
            Self::XSmall => 5.0,
            Self::Small => 5.5,
            Self::Medium => 6.0,
            Self::Large => 7.5,
        }
    }
}

/// Drop-in variant builder trait matching `gpui_component::button::ButtonVariants`.
pub trait ButtonVariants: Sized {
    fn with_variant(self, variant: ButtonVariant) -> Self;

    fn primary(self) -> Self {
        self.with_variant(ButtonVariant::Primary)
    }

    fn secondary(self) -> Self {
        self.with_variant(ButtonVariant::Secondary)
    }

    fn danger(self) -> Self {
        self.with_variant(ButtonVariant::Danger)
    }

    fn success(self) -> Self {
        self.with_variant(ButtonVariant::Success)
    }

    fn warning(self) -> Self {
        self.with_variant(ButtonVariant::Warning)
    }

    fn info(self) -> Self {
        self.with_variant(ButtonVariant::Info)
    }

    fn ghost(self) -> Self {
        self.with_variant(ButtonVariant::Ghost)
    }

    fn link(self) -> Self {
        self.with_variant(ButtonVariant::Link)
    }

    fn text(self) -> Self {
        self.with_variant(ButtonVariant::Text)
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Precision-milled **Aether Studio Pro** Liquid Glass button.
#[derive(IntoElement)]
pub struct Button {
    base: gpui_kit::Stateful<gpui_kit::Div>,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
    variant: ButtonVariant,
    size: ButtonSize,
    compact: bool,
    disabled: bool,
    selected: bool,
    outline: bool,
    pill: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            base: div().id(id.into()),
            label: None,
            children: Vec::new(),
            variant: ButtonVariant::Default,
            size: ButtonSize::Medium,
            compact: false,
            disabled: false,
            selected: false,
            outline: false,
            pill: false,
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn xsmall(mut self) -> Self {
        self.size = ButtonSize::XSmall;
        self
    }

    pub fn small(mut self) -> Self {
        self.size = ButtonSize::Small;
        self
    }

    pub fn large(mut self) -> Self {
        self.size = ButtonSize::Large;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ButtonVariants for Button {
    fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl InteractiveElement for Button {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

struct ResolvedButtonStyle {
    bg: Background,
    hover_bg: Background,
    active_bg: Background,
    border: Hsla,
    hover_border: Hsla,
    fg: Hsla,
    hover_fg: Hsla,
    shadows: Vec<BoxShadow>,
    hover_shadows: Vec<BoxShadow>,
    semibold: bool,
    has_border: bool,
}

fn hsla_to_rgba(c: Hsla) -> RgbaColor {
    let r: gpui_kit::Rgba = c.into();
    RgbaColor::new(r.r, r.g, r.b, r.a)
}

fn refined_primary_ink(t: &AetherTheme) -> Hsla {
    let base = if t.is_dark {
        RgbaColor::new(0.043, 0.063, 0.11, 1.0)
    } else {
        RgbaColor::new(0.95, 0.97, 1.0, 1.0)
    };
    let a = hsla_to_rgba(t.accent_from.opacity(0.88)).composite_over(base);
    let b = hsla_to_rgba(t.accent_to.opacity(0.84)).composite_over(base);
    let mid = RgbaColor::new((a.r + b.r) * 0.5, (a.g + b.g) * 0.5, (a.b + b.b) * 0.5, 1.0);
    rgba_to_hsla(best_contrast_ink(mid))
}

fn resolve_style(
    t: &AetherTheme,
    variant: ButtonVariant,
    selected: bool,
    outline: bool,
) -> ResolvedButtonStyle {
    let effective = if selected && matches!(variant, ButtonVariant::Default | ButtonVariant::Ghost)
    {
        ButtonVariant::Primary
    } else {
        variant
    };
    let allow_shadow = !t.is_lite;

    match effective {
        ButtonVariant::Primary if !outline => {
            let fg = refined_primary_ink(t);
            let bg = if t.is_lite {
                t.accent_from.into()
            } else {
                linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(if t.is_dark { 0.88 } else { 0.94 }), 0.0),
                    linear_color_stop(t.accent_to.opacity(if t.is_dark { 0.84 } else { 0.92 }), 1.0),
                )
            };
            let hover_bg = if t.is_lite {
                t.accent_to.into()
            } else {
                linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(0.98), 0.0),
                    linear_color_stop(t.accent_to.opacity(0.96), 1.0),
                )
            };
            let active_bg = t.accent_from.opacity(0.78).into();
            let border = if t.is_dark {
                hex_hsla(0xFFFFFF, 0.22)
            } else {
                hex_hsla(0xFFFFFF, 0.34)
            };
            let hover_border = hex_hsla(0xFFFFFF, 0.38);
            let shadows = if allow_shadow {
                vec![
                    BoxShadow::new(px(0.0), px(1.0), hex_hsla(0x000000, if t.is_dark { 0.28 } else { 0.10 }))
                        .blur_radius(px(2.0)),
                    BoxShadow::new(px(0.0), px(2.0), t.accent_from.opacity(if t.is_dark { 0.22 } else { 0.18 }))
                        .blur_radius(px(5.0))
                        .spread_radius(px(-1.0)),
                ]
            } else {
                Vec::new()
            };
            let hover_shadows = if allow_shadow {
                vec![
                    BoxShadow::new(px(0.0), px(1.5), hex_hsla(0x000000, if t.is_dark { 0.32 } else { 0.12 }))
                        .blur_radius(px(2.5)),
                    BoxShadow::new(px(0.0), px(2.5), t.accent_from.opacity(if t.is_dark { 0.34 } else { 0.26 }))
                        .blur_radius(px(7.0))
                        .spread_radius(px(-1.0)),
                ]
            } else {
                Vec::new()
            };
            ResolvedButtonStyle {
                bg,
                hover_bg,
                active_bg,
                border,
                hover_border,
                fg,
                hover_fg: fg,
                shadows,
                hover_shadows,
                semibold: true,
                has_border: true,
            }
        }
        ButtonVariant::Primary => {
            // Outline primary — delicate jewel-tinted glass pill
            ResolvedButtonStyle {
                bg: t.accent_from.opacity(0.12).into(),
                hover_bg: t.accent_from.opacity(0.20).into(),
                active_bg: t.accent_from.opacity(0.28).into(),
                border: t.accent_from.opacity(0.36),
                hover_border: t.accent_from.opacity(0.56),
                fg: t.accent_text,
                hover_fg: t.text_primary,
                shadows: Vec::new(),
                hover_shadows: Vec::new(),
                semibold: true,
                has_border: true,
            }
        }
        ButtonVariant::Danger => {
            let (bg, hover_bg, active_bg, border, hover_border, fg, hover_fg) = if t.is_dark {
                (
                    linear_gradient(
                        180.0,
                        linear_color_stop(hex_hsla(0xF43F5E, 0.17), 0.0),
                        linear_color_stop(hex_hsla(0xE11D48, 0.10), 1.0),
                    ),
                    linear_gradient(
                        180.0,
                        linear_color_stop(hex_hsla(0xF43F5E, 0.30), 0.0),
                        linear_color_stop(hex_hsla(0xE11D48, 0.22), 1.0),
                    ),
                    hex_hsla(0xE11D48, 0.36).into(),
                    hex_hsla(0xFB7185, 0.28),
                    hex_hsla(0xFB7185, 0.48),
                    hex_hsla(0xFDA4AF, 1.0),
                    hex_hsla(0xFFF1F2, 1.0),
                )
            } else {
                (
                    hex_hsla(0xE11D48, 0.08).into(),
                    hex_hsla(0xE11D48, 0.15).into(),
                    hex_hsla(0xE11D48, 0.22).into(),
                    hex_hsla(0xE11D48, 0.24),
                    hex_hsla(0xE11D48, 0.42),
                    hex_hsla(0xBE123C, 1.0),
                    hex_hsla(0x9F1239, 1.0),
                )
            };
            ResolvedButtonStyle {
                bg,
                hover_bg,
                active_bg,
                border,
                hover_border,
                fg,
                hover_fg,
                shadows: Vec::new(),
                hover_shadows: Vec::new(),
                semibold: false,
                has_border: true,
            }
        }
        ButtonVariant::Success => ResolvedButtonStyle {
            bg: t.ok.opacity(if t.is_dark { 0.15 } else { 0.10 }).into(),
            hover_bg: t.ok.opacity(if t.is_dark { 0.24 } else { 0.17 }).into(),
            active_bg: t.ok.opacity(0.32).into(),
            border: t.ok.opacity(0.30),
            hover_border: t.ok.opacity(0.50),
            fg: t.ok,
            hover_fg: t.text_primary,
            shadows: Vec::new(),
            hover_shadows: Vec::new(),
            semibold: false,
            has_border: true,
        },
        ButtonVariant::Warning => ResolvedButtonStyle {
            bg: t.warn.opacity(if t.is_dark { 0.15 } else { 0.10 }).into(),
            hover_bg: t.warn.opacity(if t.is_dark { 0.24 } else { 0.17 }).into(),
            active_bg: t.warn.opacity(0.32).into(),
            border: t.warn.opacity(0.30),
            hover_border: t.warn.opacity(0.50),
            fg: t.warn,
            hover_fg: t.text_primary,
            shadows: Vec::new(),
            hover_shadows: Vec::new(),
            semibold: false,
            has_border: true,
        },
        ButtonVariant::Info => ResolvedButtonStyle {
            bg: t.accent_soft.into(),
            hover_bg: t.accent_from.opacity(0.24).into(),
            active_bg: t.accent_from.opacity(0.32).into(),
            border: t.accent_from.opacity(0.30),
            hover_border: t.accent_from.opacity(0.50),
            fg: t.accent_text,
            hover_fg: t.text_primary,
            shadows: Vec::new(),
            hover_shadows: Vec::new(),
            semibold: false,
            has_border: true,
        },
        ButtonVariant::Ghost => ResolvedButtonStyle {
            bg: transparent_black().into(),
            hover_bg: if t.is_dark {
                hex_hsla(0xFFFFFF, 0.075).into()
            } else {
                hex_hsla(0x0F172A, 0.06).into()
            },
            active_bg: t.accent_soft.into(),
            border: transparent_black(),
            hover_border: if t.is_dark {
                hex_hsla(0xCBE0FF, 0.12)
            } else {
                hex_hsla(0x0F172A, 0.08)
            },
            fg: t.text_secondary,
            hover_fg: t.text_primary,
            shadows: Vec::new(),
            hover_shadows: Vec::new(),
            semibold: false,
            has_border: false,
        },
        ButtonVariant::Link | ButtonVariant::Text => ResolvedButtonStyle {
            bg: transparent_black().into(),
            hover_bg: transparent_black().into(),
            active_bg: transparent_black().into(),
            border: transparent_black(),
            hover_border: transparent_black(),
            fg: if matches!(effective, ButtonVariant::Link) {
                t.accent_text
            } else {
                t.text_secondary
            },
            hover_fg: t.text_primary,
            shadows: Vec::new(),
            hover_shadows: Vec::new(),
            semibold: false,
            has_border: false,
        },
        ButtonVariant::Default | ButtonVariant::Secondary => {
            let (bg, hover_bg, active_bg, border, hover_border, fg, hover_fg, shadows, hover_shadows) =
                if t.is_dark {
                    let bg: Background = if t.is_lite {
                        hex_hsla(0x162036, 1.0).into()
                    } else {
                        linear_gradient(
                            180.0,
                            linear_color_stop(hex_hsla(0xFFFFFF, 0.068), 0.0),
                            linear_color_stop(hex_hsla(0xFFFFFF, 0.022), 1.0),
                        )
                    };
                    let hover_bg: Background = if t.is_lite {
                        hex_hsla(0x1E2B48, 1.0).into()
                    } else {
                        linear_gradient(
                            180.0,
                            linear_color_stop(hex_hsla(0xFFFFFF, 0.118), 0.0),
                            linear_color_stop(hex_hsla(0xFFFFFF, 0.048), 1.0),
                        )
                    };
                    let active_bg: Background = t.accent_from.opacity(0.16).into();
                    let shadows = if allow_shadow {
                        vec![
                            BoxShadow::new(px(0.0), px(1.0), hex_hsla(0x000000, 0.22))
                                .blur_radius(px(1.5)),
                        ]
                    } else {
                        Vec::new()
                    };
                    let hover_shadows = if allow_shadow {
                        vec![
                            BoxShadow::new(px(0.0), px(1.0), hex_hsla(0x000000, 0.28))
                                .blur_radius(px(2.0)),
                            BoxShadow::new(px(0.0), px(0.0), t.accent_from.opacity(0.14))
                                .blur_radius(px(3.0)),
                        ]
                    } else {
                        Vec::new()
                    };
                    (
                        bg,
                        hover_bg,
                        active_bg,
                        hex_hsla(0xCBE0FF, 0.105),
                        t.accent_from.opacity(0.36),
                        hex_hsla(0xE2ECFC, 0.90),
                        t.text_primary,
                        shadows,
                        hover_shadows,
                    )
                } else {
                    let bg: Background = if t.is_lite {
                        hex_hsla(0xFFFFFF, 1.0).into()
                    } else {
                        linear_gradient(
                            180.0,
                            linear_color_stop(hex_hsla(0xFFFFFF, 0.94), 0.0),
                            linear_color_stop(hex_hsla(0xEEF3FC, 0.84), 1.0),
                        )
                    };
                    let hover_bg: Background = hex_hsla(0xFFFFFF, 0.99).into();
                    let active_bg: Background = t.accent_soft.into();
                    let shadows = if allow_shadow {
                        vec![
                            BoxShadow::new(px(0.0), px(1.0), hex_hsla(0x0F172A, 0.06))
                                .blur_radius(px(1.5)),
                        ]
                    } else {
                        Vec::new()
                    };
                    let hover_shadows = if allow_shadow {
                        vec![
                            BoxShadow::new(px(0.0), px(1.5), hex_hsla(0x0F172A, 0.09))
                                .blur_radius(px(2.5)),
                        ]
                    } else {
                        Vec::new()
                    };
                    (
                        bg,
                        hover_bg,
                        active_bg,
                        hex_hsla(0x0F172A, 0.10),
                        t.accent_from.opacity(0.38),
                        hex_hsla(0x1E293B, 0.94),
                        t.text_primary,
                        shadows,
                        hover_shadows,
                    )
                };
            ResolvedButtonStyle {
                bg,
                hover_bg,
                active_bg,
                border,
                hover_border,
                fg,
                hover_fg,
                shadows,
                hover_shadows,
                semibold: false,
                has_border: true,
            }
        }
    }
}

impl RenderOnce for Button {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.try_global::<AetherTheme>().copied().unwrap_or_else(|| {
            AetherTheme::resolve(
                AppId::MinStudio,
                ThemeMode::VisionGlass,
                None,
                BackdropStatus::AcrylicActive,
            )
        });

        let st = resolve_style(&theme, self.variant, self.selected, self.outline);
        let is_short_glyph = self
            .label
            .as_ref()
            .is_some_and(|l| l.chars().count() <= 2)
            && self.children.is_empty();

        let h: Pixels = px(self.size.height_px());
        let font_sz: Pixels = px(self.size.font_size_px());
        let pad_x: Pixels = px(self.size.pad_x_px(self.compact, is_short_glyph));
        let radius: Pixels = if self.pill {
            px(99.0)
        } else {
            px(self.size.radius_px())
        };

        let disabled = self.disabled;
        let is_text_only = matches!(self.variant, ButtonVariant::Link | ButtonVariant::Text);
        let caller_style = self.base.style().clone();
        let show_specular_rim = !is_text_only
            && !theme.is_lite
            && !disabled
            && !matches!(self.variant, ButtonVariant::Ghost);
        let top_sheen_alpha = match self.variant {
            ButtonVariant::Primary if !self.outline => {
                if theme.is_dark { 0.36 } else { 0.48 }
            }
            ButtonVariant::Danger => {
                if theme.is_dark { 0.22 } else { 0.14 }
            }
            _ => {
                if theme.is_dark { 0.14 } else { 0.72 }
            }
        };

        let mut el = self
            .base
            .relative()
            .overflow_hidden()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap_1()
            .font_family(FONT_UI)
            .text_size(font_sz)
            .line_height(relative(1.15))
            .whitespace_nowrap();

        if !is_text_only {
            el = el.h(h).px(pad_x).rounded(radius);
            if is_short_glyph {
                el = el.min_w(h);
            }
        }

        if st.semibold {
            el = el.font_semibold();
        } else {
            el = el.font_medium();
        }

        if st.has_border {
            el = el.border_1().border_color(st.border);
        }

        el = el.bg(st.bg).text_color(st.fg);

        if !st.shadows.is_empty() && !disabled {
            el = el.shadow(st.shadows);
        }

        el = el.refine_style(&caller_style);

        if show_specular_rim {
            el = el.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(6.0))
                    .right(px(6.0))
                    .h(px(1.0))
                    .bg(hex_hsla(0xFFFFFF, top_sheen_alpha)),
            );
        }

        if disabled {
            el = el.opacity(0.45).cursor_default();
        } else {
            let hover_bg = st.hover_bg;
            let hover_border = st.hover_border;
            let hover_fg = st.hover_fg;
            let hover_shadows = st.hover_shadows;
            let has_border = st.has_border;
            let active_bg = st.active_bg;
            el = el
                .cursor_pointer()
                .hover(move |mut s| {
                    s = s.bg(hover_bg).text_color(hover_fg);
                    if has_border {
                        s = s.border_color(hover_border);
                    }
                    if !hover_shadows.is_empty() {
                        s = s.shadow(hover_shadows);
                    }
                    s
                })
                .active(move |s| s.bg(active_bg));
            if let Some(handler) = self.on_click {
                el = el.on_click(move |ev, win, cx| handler(ev, win, cx));
            }
        }

        if let Some(label) = self.label {
            el = el.child(div().whitespace_nowrap().child(label));
        }

        el.children(self.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_sizes_are_sleek_desktop_proportions() {
        assert!(ButtonSize::Medium.height_px() <= 25.0);
        assert!(ButtonSize::Small.height_px() < ButtonSize::Medium.height_px());
        assert!(ButtonSize::XSmall.height_px() < ButtonSize::Small.height_px());
        assert!(ButtonSize::Large.height_px() > ButtonSize::Medium.height_px());
        assert!(ButtonSize::Medium.font_size_px() <= 12.0);
    }

    #[test]
    fn refined_button_styles_resolve_for_all_apps_and_modes() {
        for app in AppId::ALL {
            for mode in ThemeMode::ALL {
                let status = if mode.is_translucent() {
                    BackdropStatus::AcrylicActive
                } else {
                    BackdropStatus::Disabled
                };
                let t = AetherTheme::resolve(app, mode, None, status);
                for v in [
                    ButtonVariant::Default,
                    ButtonVariant::Primary,
                    ButtonVariant::Danger,
                    ButtonVariant::Ghost,
                    ButtonVariant::Success,
                    ButtonVariant::Warning,
                ] {
                    let s = resolve_style(&t, v, false, false);
                    assert!(s.fg.a > 0.5);
                    if t.is_lite {
                        assert!(s.shadows.is_empty());
                    }
                }
            }
        }
    }
}
