#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod messages;
mod modals;
mod state;
mod styles;
mod telemetry_widgets;
mod tray;
mod views;
mod windows;

use app::{LaunchOptions, MinDownloaderApp};
use iced::window;
use minstudio_ui::{AppId, LayoutPreset, StudioTheme, ThemeMode};

pub fn load_app_icon() -> Option<window::Icon> {
    const ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/128x128.png");
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("mindownloader_iced=info,min_core=info")
        .try_init();

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--smoke-test") {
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

        let mut sampler = telemetry_widgets::SpeedHistorySampler::new(60);
        let now = std::time::Instant::now();
        sampler.record(10_000_000, now);
        assert_eq!(sampler.as_vec().len(), 60);

        println!(
            "mindownloader-iced v{} smoke-test OK: AppId::MinDownloader (Velocity Azure) · multi-window iced::daemon · {:?} (pinned={}) x 5 modes + {} embedded fonts + icon.",
            env!("CARGO_PKG_VERSION"),
            preset,
            dock.pinned,
            minstudio_ui::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    let autostart = args.iter().any(|a| a == "--autostart");
    let start_minimized = args
        .iter()
        .any(|a| a == "--minimized" || a == "--hidden" || a == "--tray");

    // Acquire Single-Instance Mutex before booting CoreRuntime or any window.
    let instance_guard = match min_core::win_native::SingleInstanceGuard::acquire(
        "Local\\MinDownloader_SingleInstance_Mutex",
        "Local\\MinDownloader_Activate_Event",
        "MinDownloader",
        autostart,
    ) {
        Ok(Some(mut guard)) => {
            guard.start_activation_listener(|| {
                app::emit_show_main_window();
            });
            Some(guard)
        }
        Ok(None) => {
            // Existing primary instance was signaled to come to foreground; exit cleanly.
            return Ok(());
        }
        Err(err) => {
            tracing::warn!("SingleInstanceGuard warning (continuing): {err}");
            None
        }
    };

    app::set_launch_options(LaunchOptions {
        autostart,
        start_minimized,
    });

    let mut builder = iced::daemon(
        MinDownloaderApp::boot,
        MinDownloaderApp::update,
        MinDownloaderApp::view,
    )
    .title(MinDownloaderApp::title)
    .theme(MinDownloaderApp::theme)
    .style(MinDownloaderApp::style)
    .subscription(MinDownloaderApp::subscription)
    .default_font(minstudio_ui::fonts::UI_REGULAR)
    .antialiasing(true);

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        builder = builder.font(*font_bytes);
    }

    let result = builder.run();
    drop(instance_guard);
    result
}
