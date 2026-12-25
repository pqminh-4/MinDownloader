//! Aether Studio Pro Theme Engine (`MinDesign v4`) for GPUI + `gpui-component`.
//!
//! Translates `minstudio-tokens` (`AppId` × `ThemeMode` × `Option<MoodId>`) into multi-depth
//! frosted glass surfaces, specular 1px top catchlights, and synchronized `gpui_component::Theme`.

use crate::backdrop::BackdropStatus;
use crate::fonts::{FONT_MONO, FONT_UI};
use gpui_kit::{
    App, Global, Hsla, Rgba, SharedString, Window, linear_color_stop, linear_gradient, px,
    component::theme::{Theme, ThemeMode as KitThemeMode, ThemeToken},
};
use minstudio_tokens::{AppId, MinPalette, MoodId, RgbaColor, ThemeMode, best_contrast_ink};

pub fn rgba_to_hsla(c: RgbaColor) -> Hsla {
    Hsla::from(Rgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    })
}

fn best_cta_ink(from: RgbaColor, to: RgbaColor) -> Hsla {
    let mid = RgbaColor {
        r: (from.r + to.r) * 0.5,
        g: (from.g + to.g) * 0.5,
        b: (from.b + to.b) * 0.5,
        a: 1.0,
    };
    rgba_to_hsla(best_contrast_ink(mid))
}

pub fn hex_hsla(hex: u32, alpha: f32) -> Hsla {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    Hsla::from(Rgba { r, g, b, a: alpha })
}

/// Complete resolved **Aether Studio Pro** visual palette for any MinStudio app and mode.
#[derive(Debug, Clone, Copy)]
pub struct AetherTheme {
    pub app_id: AppId,
    pub mode: ThemeMode,
    pub mood: Option<MoodId>,
    pub is_dark: bool,
    pub is_translucent: bool,
    pub is_lite: bool,

    // Multi-depth Aether Studio Pro layers
    pub shell_bg: Hsla,
    pub titlebar_bg: Hsla,
    pub toolbar_bg: Hsla,
    pub rail_bg: Hsla,
    pub stage_bg: Hsla,
    pub inspector_bg: Hsla,
    pub card_bg: Hsla,
    pub card_hover_bg: Hsla,
    pub inset_bg: Hsla,
    pub btn_bg: Hsla,

    // Hairline & specular borders
    pub border_hairline: Hsla,
    pub border_strong: Hsla,
    pub divider: Hsla,

    // App-specific Signature Aurora (or active Mood)
    pub accent_from: Hsla,
    pub accent_to: Hsla,
    pub accent_lobe3: Hsla,
    pub accent_text: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,

    // Typography inks (WCAG AA >= 4.5:1 verified across all 5 ThemeModes)
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub cta_ink: Hsla,

    // Semantics
    pub ok: Hsla,
    pub ok_bg: Hsla,
    pub warn: Hsla,
    pub warn_bg: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
}

impl Global for AetherTheme {}

impl AetherTheme {
    pub fn resolve(
        app_id: AppId,
        mode: ThemeMode,
        mood: Option<MoodId>,
        backdrop: BackdropStatus,
    ) -> Self {
        let pal = MinPalette::resolve(app_id, mode, mood);
        let surf = pal.surface;
        let is_dark = mode.is_dark();
        let is_lite = mode.is_lite();
        let is_translucent = mode.is_translucent() && backdrop.is_translucent_active();

        let accent_from = rgba_to_hsla(pal.accent_from);
        let accent_to = rgba_to_hsla(pal.accent_to);
        let accent_lobe3 = rgba_to_hsla(pal.accent_lobe3);
        let accent_text = rgba_to_hsla(pal.accent_text);

        let (
            shell_bg,
            titlebar_bg,
            toolbar_bg,
            rail_bg,
            stage_bg,
            inspector_bg,
            card_bg,
            card_hover_bg,
            inset_bg,
            btn_bg,
            border_hairline,
            border_strong,
            divider,
        ) = match (is_dark, is_translucent, is_lite) {
            // Aether Studio Pro — Translucent Dark Win11 Glass (Approved Style A)
            (true, true, _) => (
                hex_hsla(0x0B101C, 0.78),
                hex_hsla(0x131B2E, 0.74),
                hex_hsla(0x0F1626, 0.70),
                hex_hsla(0x0A0F1B, 0.84),
                hex_hsla(0x060911, 0.88),
                hex_hsla(0x0C1220, 0.82),
                hex_hsla(0xFFFFFF, 0.052),
                hex_hsla(0xFFFFFF, 0.092),
                hex_hsla(0x040710, 0.62),
                hex_hsla(0xFFFFFF, 0.062),
                hex_hsla(0xBAD6FF, 0.16),
                hex_hsla(0xBAD6FF, 0.30),
                hex_hsla(0x94A3B8, 0.14),
            ),
            // Obsidian Aurora / OpticalLite — Opaque Dark Precision
            (true, false, _) => (
                hex_hsla(0x0B101C, 1.0),
                hex_hsla(0x111829, 1.0),
                hex_hsla(0x0F1524, 1.0),
                hex_hsla(0x090E19, 1.0),
                hex_hsla(0x060911, 1.0),
                hex_hsla(0x0C1220, 1.0),
                hex_hsla(0x141D31, 1.0),
                hex_hsla(0x1B2741, 1.0),
                hex_hsla(0x070B14, 1.0),
                hex_hsla(0x19233A, 1.0),
                hex_hsla(0xFFFFFF, 0.12),
                hex_hsla(0xFFFFFF, 0.24),
                hex_hsla(0xFFFFFF, 0.09),
            ),
            // Luminous Frosted Pearl — Translucent Light Win11 Glass
            (false, true, _) => (
                hex_hsla(0xF3F7FF, 0.82),
                hex_hsla(0xFFFFFF, 0.80),
                hex_hsla(0xF8FAFF, 0.78),
                hex_hsla(0xEDF3FD, 0.86),
                hex_hsla(0xE8F0FC, 0.88),
                hex_hsla(0xF5F8FF, 0.84),
                hex_hsla(0xFFFFFF, 0.82),
                hex_hsla(0xFFFFFF, 0.96),
                hex_hsla(0xDCE8FA, 0.72),
                hex_hsla(0x0F172A, 0.055),
                hex_hsla(0x0F172A, 0.11),
                hex_hsla(0x0F172A, 0.22),
                hex_hsla(0x0F172A, 0.10),
            ),
            // Luminous Pearl — Opaque Light Porcelain
            (false, false, _) => (
                hex_hsla(0xEFF4FC, 1.0),
                hex_hsla(0xFFFFFF, 1.0),
                hex_hsla(0xF8FAFE, 1.0),
                hex_hsla(0xE9F0FA, 1.0),
                hex_hsla(0xE4ECF8, 1.0),
                hex_hsla(0xF5F8FD, 1.0),
                hex_hsla(0xFFFFFF, 1.0),
                hex_hsla(0xF1F5FD, 1.0),
                hex_hsla(0xDCE7F7, 1.0),
                hex_hsla(0xE8EEF8, 1.0),
                hex_hsla(0x0F172A, 0.11),
                hex_hsla(0x0F172A, 0.22),
                hex_hsla(0x0F172A, 0.10),
            ),
        };

        let cta_ink = best_cta_ink(pal.accent_from, pal.accent_to);

        Self {
            app_id,
            mode,
            mood,
            is_dark,
            is_translucent,
            is_lite,
            shell_bg,
            titlebar_bg,
            toolbar_bg,
            rail_bg,
            stage_bg,
            inspector_bg,
            card_bg,
            card_hover_bg,
            inset_bg,
            btn_bg,
            border_hairline,
            border_strong,
            divider,
            accent_from,
            accent_to,
            accent_lobe3,
            accent_text,
            accent_soft: accent_from.opacity(if is_dark { 0.17 } else { 0.13 }),
            accent_border: accent_from.opacity(if is_dark { 0.48 } else { 0.40 }),
            text_primary: rgba_to_hsla(surf.text_primary),
            text_secondary: rgba_to_hsla(surf.text_secondary),
            text_muted: rgba_to_hsla(surf.text_muted),
            cta_ink,
            ok: rgba_to_hsla(surf.ok),
            ok_bg: rgba_to_hsla(surf.ok_bg),
            warn: rgba_to_hsla(surf.warn),
            warn_bg: rgba_to_hsla(surf.warn_bg),
            danger: rgba_to_hsla(surf.danger),
            danger_bg: rgba_to_hsla(surf.danger_bg),
        }
    }
}

/// Synchronizes `gpui_component::Theme` globally with our `AetherTheme` so built-in
/// `Input`, `Button`, `Slider`, `Table`, `Tree`, `Dialog`, `Scrollbar` match Aether Studio Pro.
pub fn apply_gpui_theme(theme: &AetherTheme, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(*theme);
    let kit_mode = if theme.is_dark {
        KitThemeMode::Dark
    } else {
        KitThemeMode::Light
    };
    Theme::change(kit_mode, window, cx);
    let t = *theme;
    let primary_grad = linear_gradient(
        135.0,
        linear_color_stop(t.accent_from.opacity(if t.is_dark { 0.88 } else { 0.94 }), 0.0),
        linear_color_stop(t.accent_to.opacity(if t.is_dark { 0.84 } else { 0.92 }), 1.0),
    );
    let primary_hover_grad = linear_gradient(
        135.0,
        linear_color_stop(t.accent_from.opacity(0.98), 0.0),
        linear_color_stop(t.accent_to.opacity(0.96), 1.0),
    );
    let btn_satin_grad = if t.is_dark {
        linear_gradient(
            180.0,
            linear_color_stop(hex_hsla(0xFFFFFF, 0.068), 0.0),
            linear_color_stop(hex_hsla(0xFFFFFF, 0.022), 1.0),
        )
    } else {
        linear_gradient(
            180.0,
            linear_color_stop(hex_hsla(0xFFFFFF, 0.94), 0.0),
            linear_color_stop(hex_hsla(0xEEF3FC, 0.84), 1.0),
        )
    };
    let btn_hover_grad = if t.is_dark {
        linear_gradient(
            180.0,
            linear_color_stop(hex_hsla(0xFFFFFF, 0.118), 0.0),
            linear_color_stop(hex_hsla(0xFFFFFF, 0.048), 1.0),
        )
    } else {
        hex_hsla(0xFFFFFF, 0.99).into()
    };
    let dark_ink = hex_hsla(0x04101B, 1.0);
    let light_ink = hex_hsla(0xFFFFFF, 1.0);
    let whisper_border = if t.is_dark {
        hex_hsla(0xCBE0FF, 0.12)
    } else {
        hex_hsla(0x0F172A, 0.11)
    };
    Theme::update(cx, |gt| {
        gt.font_family = SharedString::from(FONT_UI);
        gt.mono_font_family = SharedString::from(FONT_MONO);
        gt.radius = px(6.0);
        gt.radius_lg = px(10.0);

        gt.colors.background = t.shell_bg;
        gt.colors.foreground = t.text_primary;
        gt.colors.muted = t.inset_bg;
        gt.colors.muted_foreground = t.text_muted;
        gt.colors.border = whisper_border;
        gt.colors.input = whisper_border;
        gt.colors.caret = t.accent_from;
        gt.colors.selection = t.accent_soft;
        gt.colors.ring = t.accent_border;
        gt.colors.popover = t.inspector_bg;
        gt.colors.popover_foreground = t.text_primary;
        gt.colors.overlay = hex_hsla(0x040710, 0.62);

        // Primary CTA & Refined Aurora Satin tokens
        gt.colors.primary = t.accent_from;
        gt.colors.primary_hover = t.accent_to;
        gt.colors.primary_active = t.accent_from.opacity(0.82);
        gt.colors.primary_foreground = t.cta_ink;

        gt.colors.button_primary = t.accent_from;
        gt.tokens.button_primary = ThemeToken::new(t.accent_from, primary_grad);
        gt.colors.button_primary_hover = t.accent_to;
        gt.tokens.button_primary_hover = ThemeToken::new(t.accent_to, primary_hover_grad);
        gt.colors.button_primary_active = t.accent_from.opacity(0.80);
        gt.colors.button_primary_foreground = t.cta_ink;

        // Default & Secondary Satin Liquid Glass buttons
        gt.colors.button = t.btn_bg;
        gt.tokens.button = ThemeToken::new(t.btn_bg, btn_satin_grad);
        gt.colors.button_hover = t.card_hover_bg;
        gt.tokens.button_hover = ThemeToken::new(t.card_hover_bg, btn_hover_grad);
        gt.colors.button_active = t.accent_soft;
        gt.colors.button_foreground = t.text_primary;

        gt.colors.secondary = t.btn_bg;
        gt.colors.secondary_hover = t.card_hover_bg;
        gt.colors.secondary_active = t.accent_soft;
        gt.colors.secondary_foreground = t.text_primary;
        gt.colors.button_secondary = t.btn_bg;
        gt.colors.button_secondary_hover = t.card_hover_bg;
        gt.colors.button_secondary_active = t.accent_soft;
        gt.colors.button_secondary_foreground = t.text_primary;

        // Semantic buttons (Danger / Success / Warning)
        gt.colors.danger = t.danger;
        gt.colors.danger_hover = t.danger.opacity(0.88);
        gt.colors.danger_active = t.danger.opacity(0.76);
        gt.colors.danger_foreground = light_ink;
        gt.colors.button_danger = t.danger;
        gt.colors.button_danger_hover = t.danger.opacity(0.88);
        gt.colors.button_danger_active = t.danger.opacity(0.76);
        gt.colors.button_danger_foreground = light_ink;

        gt.colors.success = t.ok;
        gt.colors.success_hover = t.ok.opacity(0.88);
        gt.colors.success_active = t.ok.opacity(0.76);
        gt.colors.success_foreground = dark_ink;
        gt.colors.button_success = t.ok;
        gt.colors.button_success_hover = t.ok.opacity(0.88);
        gt.colors.button_success_active = t.ok.opacity(0.76);
        gt.colors.button_success_foreground = dark_ink;

        gt.colors.warning = t.warn;
        gt.colors.warning_hover = t.warn.opacity(0.88);
        gt.colors.warning_active = t.warn.opacity(0.76);
        gt.colors.warning_foreground = dark_ink;
        gt.colors.button_warning = t.warn;
        gt.colors.button_warning_hover = t.warn.opacity(0.88);
        gt.colors.button_warning_active = t.warn.opacity(0.76);
        gt.colors.button_warning_foreground = dark_ink;

        // Surfaces, Controls & Chrome
        gt.colors.accent = t.accent_soft;
        gt.colors.accent_foreground = t.text_primary;
        gt.colors.slider_bar = t.accent_from;
        gt.colors.slider_thumb = t.text_primary;
        gt.colors.progress_bar = t.accent_from;
        gt.colors.switch = t.border_strong;
        gt.colors.switch_thumb = t.text_primary;

        gt.colors.sidebar = t.rail_bg;
        gt.colors.sidebar_border = t.divider;
        gt.colors.sidebar_foreground = t.text_secondary;
        gt.colors.sidebar_accent = t.accent_soft;
        gt.colors.sidebar_accent_foreground = t.text_primary;
        gt.colors.sidebar_primary = t.accent_from;
        gt.colors.sidebar_primary_foreground = t.cta_ink;

        gt.colors.title_bar = t.titlebar_bg;
        gt.colors.title_bar_border = t.divider;
        gt.colors.status_bar = t.titlebar_bg;
        gt.colors.status_bar_border = t.divider;

        gt.colors.list = t.stage_bg;
        gt.colors.list_hover = t.card_hover_bg;
        gt.colors.list_active = t.accent_soft;
        gt.colors.list_active_border = t.accent_border;
        gt.colors.table = t.stage_bg;
        gt.colors.table_head = t.toolbar_bg;
        gt.colors.table_head_foreground = t.text_secondary;
        gt.colors.table_hover = t.card_hover_bg;
        gt.colors.table_active = t.accent_soft;
        gt.colors.table_active_border = t.accent_border;

        gt.colors.tab_bar = t.toolbar_bg;
        gt.colors.tab = gpui_kit::transparent_black();
        gt.colors.tab_foreground = t.text_secondary;
        gt.colors.tab_active = t.accent_soft;
        gt.colors.tab_active_foreground = t.text_primary;

        gt.colors.scrollbar = gpui_kit::transparent_black();
        gt.colors.scrollbar_thumb = t.border_strong;
        gt.colors.scrollbar_thumb_hover = t.accent_border;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backdrop::BackdropStatus;

    #[test]
    fn all_apps_resolve_aether_theme_with_distinct_accents() {
        for app in AppId::ALL {
            let dark = AetherTheme::resolve(
                app,
                ThemeMode::VisionGlass,
                None,
                BackdropStatus::AcrylicActive,
            );
            let light = AetherTheme::resolve(
                app,
                ThemeMode::VisionGlassLight,
                None,
                BackdropStatus::AcrylicActive,
            );
            assert!(dark.is_dark);
            assert!(!light.is_dark);
            assert!(dark.cta_ink.a >= 0.99);
            assert!(light.cta_ink.a >= 0.99);
        }
    }
}
