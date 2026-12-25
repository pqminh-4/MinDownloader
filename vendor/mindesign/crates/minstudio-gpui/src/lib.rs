//! MinDesign v4 — **Aether Studio Pro** Pure Rust GPUI Design System (`minstudio-gpui`).
//!
//! Unified native Windows 11 GPUI 0.3 + `gpui-component` 1.1 visual foundation for all
//! 10 MinStudio Desktop applications and their 1-file Pure Rust `MinSetup` installers.

pub use gpui_kit;
pub use minstudio_tokens::{self, AppId, MoodId, RgbaColor, SignatureSpec, ThemeMode};

pub mod backdrop;
pub mod button;
pub mod fonts;
pub mod logos;
pub mod setup_shell;
pub mod theme;
pub mod widgets;

pub use backdrop::{
    BackdropPreference, BackdropStatus, aether_window_options, apply_window_backdrop,
    popup_window_options, set_window_click_through, set_window_topmost, window_hwnd,
    windows_transparency_enabled,
};
pub use button::{Button, ButtonSize, ButtonVariant, ButtonVariants};
pub use fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI, load_minstudio_fonts};
pub use logos::{app_logo, app_logo_image, app_logo_png_bytes};
pub use setup_shell::{
    MinSetupAppSpec, MinSetupIntegration, SetupBranding, SetupInstallScope, SetupShellProps,
    SetupWizardStep, render_setup_hero_panel, render_setup_split_hero,
};
pub use theme::{AetherTheme, apply_gpui_theme};
pub use widgets::{
    PillTone, aether_ambient_backdrop, aether_card, aether_nav_item, aether_pill,
    aether_progress_bar, aether_statusbar, aether_titlebar, aether_toolbar, bgra_to_render_image,
    rgba_to_render_image, specular_top_rim,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_12_apps_across_all_5_modes() {
        for app in AppId::ALL {
            for mode in ThemeMode::ALL {
                let status = if mode.is_translucent() {
                    BackdropStatus::AcrylicActive
                } else {
                    BackdropStatus::Disabled
                };
                let t = AetherTheme::resolve(app, mode, None, status);
                assert_eq!(t.app_id, app);
                assert_eq!(t.mode, mode);
                assert_eq!(t.is_dark, mode.is_dark());
            }
        }
    }

    #[test]
    fn all_11_vietnamese_fonts_embedded() {
        assert_eq!(fonts::ALL_FONT_BYTES.len(), 11);
        for f in fonts::ALL_FONT_BYTES {
            assert!(f.len() > 10_000);
        }
    }

    #[test]
    fn rgba_swaps_to_bgra_for_gpui_render_image() {
        // Single pixel RGBA = (255, 10, 20, 255) -> BGRA = (20, 10, 255, 255)
        let img = rgba_to_render_image(1, 1, vec![255, 10, 20, 255]).expect("valid 1x1 image");
        assert_eq!(img.as_bytes(0), Some(&[20u8, 10, 255, 255][..]));
    }
}

