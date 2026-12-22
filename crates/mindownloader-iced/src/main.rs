#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod telemetry_widgets;

use app::MinDownloaderApp;
use iced::{window, Size};
use minstudio_ui::{AppId, LayoutPreset, StudioTheme, ThemeMode};

fn load_app_icon() -> Option<window::Icon> {
    const ICON_PNG: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("mindownloader_iced=info,min_core=info")
        .try_init();

    if std::env::args().any(|a| a == "--smoke-test") {
        let preset = LayoutPreset::default_for_app(AppId::MinDownloader);
        assert_eq!(preset, LayoutPreset::ProWorkstation);
        let dock = preset.initial_dock_state();
        assert!(dock.pinned);

        for mode in ThemeMode::ALL {
            let t = StudioTheme::new(AppId::MinDownloader, mode, None);
            assert_eq!(t.palette.app, AppId::MinDownloader);
        }
        assert!(
            load_app_icon().is_some(),
            "Embedded MinDownloader window icon failed to decode"
        );
        println!(
            "mindownloader-iced v{} smoke-test OK: AppId::MinDownloader (Velocity Azure) · {:?} (pinned={}) x 5 modes (MinDesign v3.2) + {} embedded fonts + icon.",
            env!("CARGO_PKG_VERSION"),
            preset,
            dock.pinned,
            minstudio_ui::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    let platform_specific = window::settings::PlatformSpecific {
        drag_and_drop: true,
        skip_taskbar: false,
        undecorated_shadow: true,
        corner_preference: window::settings::platform::CornerPreference::Round,
    };
    #[cfg(not(target_os = "windows"))]
    let platform_specific = window::settings::PlatformSpecific::default();

    let mut builder = iced::application(
        MinDownloaderApp::boot,
        MinDownloaderApp::update,
        MinDownloaderApp::view,
    )
    .title(MinDownloaderApp::title)
    .theme(MinDownloaderApp::theme)
    .style(MinDownloaderApp::style)
    .subscription(MinDownloaderApp::subscription)
    .default_font(minstudio_ui::fonts::UI_REGULAR)
    .antialiasing(true)
    .window(window::Settings {
        size: Size::new(1320.0, 820.0),
        min_size: Some(Size::new(980.0, 620.0)),
        position: window::Position::Centered,
        decorations: false,
        resizable: true,
        transparent: true,
        icon: load_app_icon(),
        platform_specific,
        ..Default::default()
    });

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        builder = builder.font(*font_bytes);
    }

    builder.run()
}
