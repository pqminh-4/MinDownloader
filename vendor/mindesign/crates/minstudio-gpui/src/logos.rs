//! Embedded **MinLogo v2.0 (*Haute-Joaillerie Crowned M*)** official ecosystem icons.
//!
//! All 12 128×128 RGBA PNG logos are embedded directly from `assets/logos-v2/*.png`
//! (sourced from `MinLogo/dist/<slug>/png/icon-128.png`) and lazily decoded once into
//! GPU-ready BGRA `Arc<RenderImage>` instances for zero-allocation Titlebar, Hero, and Dock rendering.

use crate::widgets::rgba_to_render_image;
use gpui_kit::{Div, ObjectFit, ParentElement, RenderImage, Styled, StyledImage, div, img, px};
use minstudio_tokens::AppId;
use std::sync::{Arc, OnceLock};

const LOGO_MINSTUDIO: &[u8] = include_bytes!("../../../assets/logos-v2/minstudio.png");
const LOGO_MIN2FA: &[u8] = include_bytes!("../../../assets/logos-v2/min2fa.png");
const LOGO_MINKEY: &[u8] = include_bytes!("../../../assets/logos-v2/minkey.png");
const LOGO_MINVIEWER: &[u8] = include_bytes!("../../../assets/logos-v2/minviewer.png");
const LOGO_MINPLAYER: &[u8] = include_bytes!("../../../assets/logos-v2/minplayer.png");
const LOGO_MINDOWNLOADER: &[u8] = include_bytes!("../../../assets/logos-v2/mindownloader.png");
const LOGO_MINCAPTURE: &[u8] = include_bytes!("../../../assets/logos-v2/mincapture.png");
const LOGO_MINPDF: &[u8] = include_bytes!("../../../assets/logos-v2/minpdf.png");
const LOGO_MINCLEAN: &[u8] = include_bytes!("../../../assets/logos-v2/minclean.png");
const LOGO_MINDROP: &[u8] = include_bytes!("../../../assets/logos-v2/mindrop.png");
const LOGO_MINIMAGE: &[u8] = include_bytes!("../../../assets/logos-v2/minimage.png");
const LOGO_MINPACK: &[u8] = include_bytes!("../../../assets/logos-v2/minpack.png");

/// Returns the raw embedded PNG bytes for the official MinLogo v2.0 icon of `app`.
pub const fn app_logo_png_bytes(app: AppId) -> &'static [u8] {
    match app {
        AppId::MinStudio => LOGO_MINSTUDIO,
        AppId::Min2Fa => LOGO_MIN2FA,
        AppId::MinKey => LOGO_MINKEY,
        AppId::MinViewer => LOGO_MINVIEWER,
        AppId::MinPlayer => LOGO_MINPLAYER,
        AppId::MinDownloader => LOGO_MINDOWNLOADER,
        AppId::MinCapture => LOGO_MINCAPTURE,
        AppId::MinPdf => LOGO_MINPDF,
        AppId::MinClean => LOGO_MINCLEAN,
        AppId::MinDrop => LOGO_MINDROP,
        AppId::MinImage => LOGO_MINIMAGE,
        AppId::MinPack => LOGO_MINPACK,
    }
}

fn decode_logo(bytes: &[u8]) -> Arc<RenderImage> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded MinLogo v2.0 PNG must decode")
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    rgba_to_render_image(w, h, decoded.into_raw()).expect("valid MinLogo v2.0 RenderImage")
}

/// Returns the lazily cached GPU-ready BGRA `RenderImage` for `app`'s MinLogo v2.0 icon.
pub fn app_logo_image(app: AppId) -> Arc<RenderImage> {
    static CACHE: [OnceLock<Arc<RenderImage>>; 12] = [const { OnceLock::new() }; 12];
    let idx = match app {
        AppId::MinStudio => 0,
        AppId::Min2Fa => 1,
        AppId::MinKey => 2,
        AppId::MinViewer => 3,
        AppId::MinPlayer => 4,
        AppId::MinDownloader => 5,
        AppId::MinCapture => 6,
        AppId::MinPdf => 7,
        AppId::MinClean => 8,
        AppId::MinDrop => 9,
        AppId::MinImage => 10,
        AppId::MinPack => 11,
    };
    CACHE[idx]
        .get_or_init(|| decode_logo(app_logo_png_bytes(app)))
        .clone()
}

/// Renders the crisp **MinLogo v2.0** icon for `app` at `size_px × size_px`.
pub fn app_logo(app: AppId, size_px: f32) -> Div {
    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            img(app_logo_image(app))
                .w(px(size_px))
                .h(px(size_px))
                .object_fit(ObjectFit::Contain),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_12_minlogo_v2_icons_embedded_and_decode_cleanly() {
        for app in AppId::ALL {
            let raw = app_logo_png_bytes(app);
            assert!(raw.len() > 8_000, "{} logo bytes unexpectedly small", app.slug());
            let img = app_logo_image(app);
            let sz = img.size(0);
            assert_eq!(sz.width.0, 128, "{} logo width mismatch", app.slug());
            assert_eq!(sz.height.0, 128, "{} logo height mismatch", app.slug());
        }
    }
}
