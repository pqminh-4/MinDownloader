//! Reusable **Aether Studio Pro** GPUI UI primitives matching the approved 2.8K demos.

use crate::fonts::{FONT_DISPLAY, FONT_MONO};
use crate::logos::app_logo;
use crate::theme::AetherTheme;
use gpui_kit::{
    Div, ElementId, InteractiveElement, IntoElement, ParentElement, RenderImage, SharedString,
    Stateful, Styled, div, linear_color_stop, linear_gradient, px,
    component::{StyledExt, TitleBar},
};
use smallvec::smallvec;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Accent,
    Ok,
    Warn,
    Danger,
    Neutral,
}

/// Top 1.5px Aether Studio Pro luminous specular catchlight along the window crown.
pub fn specular_top_rim(t: &AetherTheme) -> Div {
    div().h(px(1.5)).w_full().flex_shrink_0().bg(linear_gradient(
        90.0,
        linear_color_stop(t.accent_from.opacity(0.85), 0.15),
        linear_color_stop(t.accent_to.opacity(0.80), 0.85),
    ))
}

/// Subtle multi-corner **Aether Studio Pro** ambient Signature Aurora atmospheric wash.
/// Place as the first `.absolute().inset_0()` child inside a `.relative()` root shell.
/// Automatically yields an empty transparent layer in `OpticalLite` mode.
pub fn aether_ambient_backdrop(t: &AetherTheme) -> Div {
    if t.is_lite {
        return div();
    }
    let a1 = if t.is_dark { 0.13 } else { 0.08 };
    let a2 = if t.is_dark { 0.09 } else { 0.06 };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(linear_gradient(
                    132.0,
                    linear_color_stop(t.accent_from.opacity(a1), 0.0),
                    linear_color_stop(t.accent_from.opacity(0.0), 0.44),
                )),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(linear_gradient(
                    312.0,
                    linear_color_stop(t.accent_to.opacity(a2), 0.0),
                    linear_color_stop(t.accent_to.opacity(0.0), 0.40),
                )),
        )
}

/// Borderless Windows 11 TitleBar with official **MinLogo v2.0** icon, app title, version pill & extra slots.
pub fn aether_titlebar(
    t: &AetherTheme,
    app_title: impl Into<SharedString>,
    version_badge: impl Into<SharedString>,
    left_extra: impl IntoElement,
    right_extra: impl IntoElement,
) -> TitleBar {
    TitleBar::new()
        .h(px(38.0))
        .bg(t.titlebar_bg)
        .border_b_1()
        .border_color(t.divider)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .pr_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(app_logo(t.app_id, 20.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_size(px(13.0))
                                .text_color(t.text_primary)
                                .child(app_title.into()),
                        )
                        .child(aether_pill(t, version_badge, PillTone::Accent))
                        .child(left_extra),
                )
                .child(div().flex().items_center().gap_1p5().child(right_extra)),
        )
}

/// Multi-depth frosted Aether card container (`10px` radius, hairline border).
pub fn aether_card(t: &AetherTheme) -> Div {
    div()
        .rounded(px(10.0))
        .bg(t.card_bg)
        .border_1()
        .border_color(t.border_hairline)
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
}

/// Structured `38px` workstation toolbar row (Zero Hidden Features grouped action bar).
pub fn aether_toolbar(t: &AetherTheme) -> Div {
    div()
        .h(px(38.0))
        .w_full()
        .flex_shrink_0()
        .px_3()
        .bg(t.toolbar_bg)
        .border_b_1()
        .border_color(t.divider)
        .flex()
        .items_center()
        .justify_between()
        .gap_1p5()
}

/// Persistent labeled sidebar navigation item with left 2.5px Signature Aurora active indicator.
pub fn aether_nav_item(
    id: impl Into<ElementId>,
    t: &AetherTheme,
    label: impl Into<SharedString>,
    badge: Option<SharedString>,
    active: bool,
) -> Stateful<Div> {
    let mut row = div()
        .id(id)
        .h(px(30.0))
        .w_full()
        .px_2()
        .rounded(px(7.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .border_1()
        .border_color(if active {
            t.accent_from.opacity(0.28)
        } else {
            gpui_kit::transparent_black()
        })
        .bg(if active {
            t.accent_soft
        } else {
            gpui_kit::transparent_black()
        })
        .hover(|s| s.bg(if active { t.accent_soft } else { t.card_hover_bg }));

    let left = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(2.5))
                .h(px(14.0))
                .rounded(px(99.0))
                .bg(if active {
                    t.accent_from
                } else {
                    gpui_kit::transparent_black()
                }),
        )
        .child(
            div()
                .text_size(px(11.5))
                .font_medium()
                .text_color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .child(label.into()),
        );

    row = row.child(left);
    if let Some(b) = badge {
        row = row.child(
            div()
                .px_1p5()
                .py(px(1.0))
                .rounded(px(99.0))
                .bg(if active {
                    t.accent_from.opacity(0.22)
                } else {
                    t.btn_bg
                })
                .font_family(FONT_MONO)
                .text_color(if active { t.text_primary } else { t.text_muted })
                .text_size(px(9.5))
                .child(b),
        );
    }
    row
}

/// Compact semantic badge pill with delicate hairline rim.
pub fn aether_pill(t: &AetherTheme, label: impl Into<SharedString>, tone: PillTone) -> Div {
    let (bg, border, fg) = match tone {
        PillTone::Accent => (t.accent_soft, t.accent_from.opacity(0.28), t.accent_text),
        PillTone::Ok => (t.ok_bg, t.ok.opacity(0.28), t.ok),
        PillTone::Warn => (t.warn_bg, t.warn.opacity(0.28), t.warn),
        PillTone::Danger => (t.danger_bg, t.danger.opacity(0.28), t.danger),
        PillTone::Neutral => (t.btn_bg, t.border_hairline.opacity(0.75), t.text_secondary),
    };
    div()
        .px(px(7.0))
        .py(px(1.5))
        .rounded(px(99.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .font_family(FONT_MONO)
        .text_size(px(9.5))
        .font_medium()
        .text_color(fg)
        .child(label.into())
}

/// Signature gradient progress bar (`ratio` in `0.0..=1.0`).
pub fn aether_progress_bar(t: &AetherTheme, ratio: f32, height: f32) -> Div {
    let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u32;
    div()
        .w_full()
        .h(px(height))
        .rounded(px(99.0))
        .bg(t.border_hairline)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui_kit::relative(pct as f32 / 100.0))
                .rounded(px(99.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(t.accent_from, 0.0),
                    linear_color_stop(t.accent_to, 1.0),
                )),
        )
}

/// Bottom `32px` telemetry status bar with glowing Signature indicator dot.
pub fn aether_statusbar(
    t: &AetherTheme,
    left_text: impl Into<SharedString>,
    right_text: impl Into<SharedString>,
) -> Div {
    div()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px_3()
        .bg(t.titlebar_bg)
        .border_t_1()
        .border_color(t.divider)
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.0))
        .text_color(t.text_secondary)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(7.0)).h(px(7.0)).rounded(px(99.0)).bg(t.accent_from))
                .child(left_text.into()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(right_text.into()),
        )
}

/// Converts raw RGBA8 pixels into a GPUI BGRA `RenderImage` (swapping R<->B cleanly).
pub fn rgba_to_render_image(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
) -> Option<Arc<RenderImage>> {
    for chunk in rgba.as_chunks_mut::<4>().0 {
        chunk.swap(0, 2);
    }
    bgra_to_render_image(width, height, rgba)
}

/// Wraps raw BGRA8 pixels directly into a GPUI `RenderImage` without extra copies.
pub fn bgra_to_render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buf = image::RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![image::Frame::new(buf)])))
}
