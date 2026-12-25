//! Embedded Vietnamese-optimized font family triad for MinStudio v4:
//! - Display: `Be Vietnam Pro` (Regular / Medium / SemiBold / Bold)
//! - UI Body: `Inter` (Regular / Medium / SemiBold / Bold)
//! - Telemetry / OTP / Code: `JetBrains Mono` (Regular / Medium / Bold)

use gpui_kit::App;
use std::borrow::Cow;

pub const FONT_DISPLAY: &str = "Be Vietnam Pro";
pub const FONT_UI: &str = "Inter";
pub const FONT_MONO: &str = "JetBrains Mono";

pub const BE_VIETNAM_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-Regular.ttf");
pub const BE_VIETNAM_MEDIUM: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-Medium.ttf");
pub const BE_VIETNAM_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-SemiBold.ttf");
pub const BE_VIETNAM_BOLD: &[u8] = include_bytes!("../../../assets/fonts/BeVietnamPro-Bold.ttf");

pub const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
pub const INTER_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");

pub const MONO_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
pub const MONO_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");
pub const MONO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");

pub const ALL_FONT_BYTES: &[&[u8]] = &[
    BE_VIETNAM_REGULAR,
    BE_VIETNAM_MEDIUM,
    BE_VIETNAM_SEMIBOLD,
    BE_VIETNAM_BOLD,
    INTER_REGULAR,
    INTER_MEDIUM,
    INTER_SEMIBOLD,
    INTER_BOLD,
    MONO_REGULAR,
    MONO_MEDIUM,
    MONO_BOLD,
];

/// Registers all 11 embedded MinStudio Vietnamese fonts into GPUI's DirectWrite text system.
pub fn load_minstudio_fonts(cx: &App) -> usize {
    let fonts: Vec<Cow<'static, [u8]>> = ALL_FONT_BYTES.iter().map(|b| Cow::Borrowed(*b)).collect();
    let count = fonts.len();
    let _ = cx.text_system().add_fonts(fonts);
    count
}
