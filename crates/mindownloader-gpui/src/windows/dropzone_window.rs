//! Independent Window 4 (`WindowRole::DropzoneWindow`):
//! Always-on-top compact floating Velocity Azure drop target orb/card supporting
//! native file drag-and-drop (`.url`, `.txt`, `.ef2`, `.json`), instant clipboard paste,
//! and clean window toggle lifecycle.

use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    BackdropPreference, PillTone, ThemeMode, aether_pill, aether_progress_bar, aether_titlebar,
    apply_gpui_theme, apply_window_backdrop, popup_window_options, set_window_topmost,
    specular_top_rim,
    fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI},
    gpui_kit::{
        self, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, ExternalPaths,
        InteractiveElement, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window,
        div, linear_color_stop, linear_gradient, px, size,
        component::StyledExt,
    },
};

use crate::store::{DownloaderStore, WindowRole};
use crate::telemetry::format_speed_compact;

pub struct DropzoneOrbView {
    store: Entity<DownloaderStore>,
    last_theme: (ThemeMode, BackdropPreference),
    _sub: Subscription,
}

impl DropzoneOrbView {
    pub fn new(
        store: Entity<DownloaderStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mode, pref) = {
            let s = store.read(cx);
            (s.theme_mode, s.backdrop_pref)
        };
        let _ = apply_window_backdrop(mode, pref, window);
        set_window_topmost(window, true);

        let st_close = store.clone();
        window.on_window_should_close(cx, move |_win, cx| {
            st_close.update(cx, |s, cx| {
                s.dropzone_open = false;
                cx.notify();
            });
            true
        });

        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            last_theme: (mode, pref),
            _sub: sub,
        }
    }
}

impl Render for DropzoneOrbView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, vi, mode, pref, speed, active, progress) = {
            let s = self.store.read(cx);
            (
                s.theme(),
                s.is_vi,
                s.theme_mode,
                s.backdrop_pref,
                s.total_speed_bps,
                s.active_task_count,
                s.aggregate_progress(),
            )
        };

        if self.last_theme != (mode, pref) {
            self.last_theme = (mode, pref);
            let _ = apply_window_backdrop(mode, pref, window);
            apply_gpui_theme(&t, Some(window), cx);
        }

        let st_paste = self.store.clone();
        let st_cap = self.store.clone();
        let st_drop = self.store.clone();

        div()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .on_drop(move |paths: &ExternalPaths, _win, cx| {
                let list = paths.paths().to_vec();
                st_drop.update(cx, |s, cx| s.import_dropped_paths(list, cx));
            })
            .child(specular_top_rim(&t))
            .child(aether_titlebar(
                &t,
                "Dropzone",
                "Velocity",
                aether_pill(&t, format!("{active} active"), PillTone::Accent),
                div(),
            ))
            .child(
                div()
                    .flex_1()
                    .p_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    // Luminous Velocity Azure Target Orb
                    .child(
                        div()
                            .w(px(58.0))
                            .h(px(58.0))
                            .rounded(px(29.0))
                            .flex_shrink_0()
                            .bg(linear_gradient(
                                135.0,
                                linear_color_stop(t.accent_from, 0.0),
                                linear_color_stop(t.accent_to, 1.0),
                            ))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(FONT_DISPLAY)
                            .font_bold()
                            .text_xl()
                            .text_color(t.cta_ink)
                            .child("↓"),
                    )
                    // Status + Progress + Quick Paste/Capture Controls
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .font_bold()
                                            .text_sm()
                                            .text_color(t.accent_text)
                                            .child(format_speed_compact(speed)),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .child(format!("{:.0}%", progress * 100.0)),
                                    ),
                            )
                            .child(aether_progress_bar(&t, progress, 5.0))
                            .child(
                                div()
                                    .flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("dz-paste")
                                            .primary()
                                            .label(if vi { "Dán link nhanh" } else { "Quick Paste" })
                                            .on_click(move |_, _, cx| {
                                                st_paste.update(cx, |s, cx| {
                                                    s.capture_from_clipboard_dropzone(cx);
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("dz-cap")
                                            .label(if vi { "Bắt link" } else { "Capture" })
                                            .on_click(move |_, _, cx| {
                                                st_cap.update(cx, |s, cx| {
                                                    s.request_open_capture_window(None, cx);
                                                });
                                            }),
                                    ),
                            ),
                    ),
            )
    }
}

pub fn open_dropzone_window(
    store: Entity<DownloaderStore>,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<DropzoneOrbView>)>> {
    let title = WindowRole::DropzoneWindow.title(store.read(cx).is_vi);
    let bounds = Bounds::centered(None, size(px(360.0), px(152.0)), cx);
    let options = popup_window_options(Some(title.into()), bounds, false);
    gpui_kit::open_window(options, cx, move |win, cx| {
        cx.new(|cx| DropzoneOrbView::new(store, win, cx))
    })
}
