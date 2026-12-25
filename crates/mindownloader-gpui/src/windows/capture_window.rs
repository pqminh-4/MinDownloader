//! Independent Window 2 (`WindowRole::CaptureWindow`):
//! IDM-style single-link capture popup sharing `Entity<DownloaderStore>` live.
//! Supports BOTH Direct HTTP Probe AND Media 4K probing + format picker + "Open in Media Studio",
//! async folder picker, live filename sync after probe, and clean session teardown on window close.

use min_core::models::DownloadCategory;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    BackdropPreference, PillTone, ThemeMode, aether_card, aether_pill, aether_titlebar,
    apply_gpui_theme, apply_window_backdrop, popup_window_options, set_window_topmost,
    specular_top_rim,
    fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI},
    gpui_kit::{
        self, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, InteractiveElement,
        IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task,
        Window, div, px, size,
        component::input::{Input, InputState},
    },
};

use crate::store::{CaptureMode, DownloaderStore, FolderPickTarget, WindowRole};
use crate::telemetry::{category_label, format_bytes, truncate_end, truncate_middle};

pub struct CapturePopupView {
    store: Entity<DownloaderStore>,
    capture_id: String,
    url_input: Entity<InputState>,
    file_input: Entity<InputState>,
    last_sync_rev: u64,
    last_theme: (ThemeMode, BackdropPreference),
    _sub: Subscription,
}

impl CapturePopupView {
    pub fn new(
        store: Entity<DownloaderStore>,
        capture_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mode, pref, init_url, init_file, init_rev) = {
            let s = store.read(cx);
            let cap = s.capture_sessions.get(&capture_id);
            (
                s.theme_mode,
                s.backdrop_pref,
                cap.map(|c| c.url.clone()).unwrap_or_default(),
                cap.map(|c| c.file_name.clone()).unwrap_or_default(),
                cap.map(|c| c.sync_rev).unwrap_or(0),
            )
        };
        let _ = apply_window_backdrop(mode, pref, window);
        set_window_topmost(window, true);

        let url_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("https://...");
            st.set_value(init_url, window, cx);
            st
        });
        let file_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("filename.ext");
            st.set_value(init_file, window, cx);
            st
        });

        let st_close = store.clone();
        let cid_close = capture_id.clone();
        window.on_window_should_close(cx, move |_win, cx| {
            st_close.update(cx, |s, cx| {
                s.dismiss_capture_session(&cid_close, cx);
            });
            true
        });

        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            capture_id,
            url_input,
            file_input,
            last_sync_rev: init_rev,
            last_theme: (mode, pref),
            _sub: sub,
        }
    }
}

impl Render for CapturePopupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, vi, mode, pref, cap) = {
            let s = self.store.read(cx);
            (
                s.theme(),
                s.is_vi,
                s.theme_mode,
                s.backdrop_pref,
                s.capture_sessions.get(&self.capture_id).cloned(),
            )
        };

        if self.last_theme != (mode, pref) {
            self.last_theme = (mode, pref);
            let _ = apply_window_backdrop(mode, pref, window);
            apply_gpui_theme(&t, Some(window), cx);
        }

        if let Some(ref c) = cap
            && c.sync_rev != self.last_sync_rev
        {
            self.last_sync_rev = c.sync_rev;
            let new_fname = c.file_name.clone();
            self.file_input.update(cx, |st, cx| {
                st.set_value(new_fname, window, cx);
            });
        }

        let cid_direct = self.capture_id.clone();
        let cid_media = self.capture_id.clone();
        let cid_probe = self.capture_id.clone();
        let cid_studio = self.capture_id.clone();
        let cid_dir = self.capture_id.clone();
        let cid_dismiss = self.capture_id.clone();
        let cid_later = self.capture_id.clone();
        let cid_now = self.capture_id.clone();

        let st_direct = self.store.clone();
        let st_media = self.store.clone();
        let st_probe = self.store.clone();
        let st_studio = self.store.clone();
        let inp_u_probe = self.url_input.clone();
        let st_dir = self.store.clone();
        let st_dismiss = self.store.clone();
        let st_later = self.store.clone();
        let inp_u_later = self.url_input.clone();
        let inp_f_later = self.file_input.clone();
        let st_now = self.store.clone();
        let inp_u_now = self.url_input.clone();
        let inp_f_now = self.file_input.clone();

        div()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .child(specular_top_rim(&t))
            .child(aether_titlebar(
                &t,
                if vi { "Cửa sổ Bắt link" } else { "Capture Link" },
                "IDM Popup",
                aether_pill(&t, "Always on Top", PillTone::Accent),
                div()
                    .flex()
                    .gap_1()
                    .child({
                        let mut b = Button::new("cap-m-dir").label("Direct");
                        if cap.as_ref().is_some_and(|c| c.mode == CaptureMode::Direct) {
                            b = b.primary();
                        }
                        b.on_click(move |_, _, cx| {
                            st_direct.update(cx, |s, cx| {
                                if let Some(c) = s.capture_sessions.get_mut(&cid_direct) {
                                    c.mode = CaptureMode::Direct;
                                }
                                cx.notify();
                            });
                        })
                    })
                    .child({
                        let mut b = Button::new("cap-m-med").label("Media 4K");
                        if cap.as_ref().is_some_and(|c| c.mode == CaptureMode::Media) {
                            b = b.primary();
                        }
                        b.on_click(move |_, _, cx| {
                            st_media.update(cx, |s, cx| {
                                if let Some(c) = s.capture_sessions.get_mut(&cid_media) {
                                    c.mode = CaptureMode::Media;
                                }
                                cx.notify();
                            });
                        })
                    }),
            ))
            .child(if let Some(c) = cap {
                let is_media = c.mode == CaptureMode::Media;
                div()
                    .flex_1()
                    .min_w_0()
                    .p_3p5()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .overflow_hidden()
                    // URL + Probe + (if Media) Open in Studio
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.url_input)))
                            .child(
                                Button::new("cap-probe")
                                    .disabled(c.probing)
                                    .label(if c.probing {
                                        "…"
                                    } else if is_media {
                                        if vi { "Phân tích Media" } else { "Analyze Media" }
                                    } else if vi {
                                        "Dò tệp"
                                    } else {
                                        "Probe"
                                    })
                                    .on_click(move |_, _, cx| {
                                        let u = inp_u_probe.read(cx).value().to_string();
                                        st_probe.update(cx, |s, cx| {
                                            if let Some(cs) =
                                                s.capture_sessions.get_mut(&cid_probe)
                                            {
                                                cs.url = u;
                                            }
                                            s.probe_capture_session(&cid_probe, cx);
                                        });
                                    }),
                            )
                            .child(if is_media {
                                Button::new("cap-studio")
                                    .label(if vi { "Mở Studio" } else { "Open Studio" })
                                    .on_click(move |_, win, cx| {
                                        st_studio.update(cx, |s, cx| {
                                            s.open_capture_in_media_studio(&cid_studio, cx);
                                        });
                                        win.remove_window();
                                    })
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            }),
                    )
                    // Probe badges OR Media Format Picker
                    .child(if is_media {
                        if let Some(ref mp) = c.media_probe {
                            div()
                                .id("cap-mp-fmts")
                                .max_h(px(92.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .children(mp.formats.iter().take(8).enumerate().map(|(i, f)| {
                                    let sel = c.selected_format_id == f.format_id;
                                    let fid = f.format_id.clone();
                                    let se = self.store.clone();
                                    let cid_f = self.capture_id.clone();
                                    div()
                                        .id(("cap-mf", i))
                                        .px_2()
                                        .py_1()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .bg(if sel { t.accent_soft } else { t.inset_bg })
                                        .border_1()
                                        .border_color(if sel {
                                            t.accent_border
                                        } else {
                                            t.divider
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .text_xs()
                                        .on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| {
                                                if let Some(cs) =
                                                    s.capture_sessions.get_mut(&cid_f)
                                                {
                                                    cs.selected_format_id = fid.clone();
                                                }
                                                cx.notify();
                                            });
                                        })
                                        .child(format!(
                                            "{} · {}",
                                            f.resolution,
                                            truncate_end(&f.label, 38)
                                        ))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .child(
                                                    f.filesize_approx
                                                        .map(format_bytes)
                                                        .unwrap_or_else(|| "Stream".into()),
                                                ),
                                        )
                                }))
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(aether_pill(
                                    &t,
                                    if vi {
                                        "Chế độ Media/HLS — nhấn Phân tích Media hoặc Tải ngay"
                                    } else {
                                        "Media/HLS Mode — click Analyze Media or Download Now"
                                    },
                                    PillTone::Accent,
                                ))
                                .into_any_element()
                        }
                    } else if let Some(ref pr) = c.probe_result {
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(aether_pill(
                                &t,
                                pr.total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "Unknown".into()),
                                PillTone::Accent,
                            ))
                            .child(aether_pill(
                                &t,
                                if pr.resumable {
                                    "Range 206 ✓"
                                } else {
                                    "Single Stream"
                                },
                                if pr.resumable {
                                    PillTone::Ok
                                } else {
                                    PillTone::Warn
                                },
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(aether_pill(
                                &t,
                                c.tab_title
                                    .as_deref()
                                    .map(|s| format!("SOURCE: {:?} · {}", c.source, truncate_end(s, 32)))
                                    .unwrap_or_else(|| {
                                        format!("SOURCE: {:?}", c.source).to_uppercase()
                                    }),
                                PillTone::Neutral,
                            ))
                            .child(aether_pill(
                                &t,
                                format!("{}x Threads", c.max_connections),
                                PillTone::Ok,
                            ))
                            .into_any_element()
                    })
                    // Filename + Category + Save Path + Threads
                    .child(
                        aether_card(&t)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(74.0))
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi { "Tên tệp:" } else { "Filename:" }),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().child(Input::new(&self.file_input)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_1()
                                    .child(
                                        div()
                                            .w(px(74.0))
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi { "Danh mục:" } else { "Category:" }),
                                    )
                                    .children(
                                        [
                                            DownloadCategory::Compressed,
                                            DownloadCategory::Programs,
                                            DownloadCategory::Video,
                                            DownloadCategory::Music,
                                            DownloadCategory::Documents,
                                            DownloadCategory::Other,
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, cat)| {
                                            let se = self.store.clone();
                                            let cid_cat = self.capture_id.clone();
                                            let mut b = Button::new(("cap-cat", i))
                                                .label(category_label(cat, vi));
                                            if c.category == cat {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                se.update(cx, |s, cx| {
                                                    if let Some(cs) =
                                                        s.capture_sessions.get_mut(&cid_cat)
                                                    {
                                                        cs.category = cat;
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child(truncate_middle(&c.save_dir, 46)),
                                    )
                                    .child(
                                        Button::new("cap-dir")
                                            .label(if vi { "Chọn thư mục…" } else { "Browse…" })
                                            .on_click(move |_, _, cx| {
                                                st_dir.read(cx).pick_folder_async(
                                                    FolderPickTarget::CaptureSession(
                                                        cid_dir.clone(),
                                                    ),
                                                );
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .w(px(74.0))
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi { "Kết nối:" } else { "Threads:" }),
                                    )
                                    .children([1u16, 4, 8, 16, 32].into_iter().enumerate().map(
                                        |(i, n)| {
                                            let se = self.store.clone();
                                            let cid_n = self.capture_id.clone();
                                            let mut b =
                                                Button::new(("cap-th", i)).label(format!("{n}x"));
                                            if c.max_connections == n {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                se.update(cx, |s, cx| {
                                                    if let Some(cs) =
                                                        s.capture_sessions.get_mut(&cid_n)
                                                    {
                                                        cs.max_connections = n;
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                        },
                                    )),
                            ),
                    )
                    // Footer Buttons: Dismiss | Download Later | Download Now
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                Button::new("cap-dis")
                                    .label(if vi { "Hủy bỏ" } else { "Dismiss" })
                                    .on_click(move |_, win, cx| {
                                        st_dismiss.update(cx, |s, cx| {
                                            s.dismiss_capture_session(&cid_dismiss, cx);
                                        });
                                        win.remove_window();
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new("cap-later")
                                            .label(if vi { "Tải sau" } else { "Download Later" })
                                            .on_click(move |_, win, cx| {
                                                let u = inp_u_later.read(cx).value().to_string();
                                                let f = inp_f_later.read(cx).value().to_string();
                                                st_later.update(cx, |s, cx| {
                                                    if let Some(cs) =
                                                        s.capture_sessions.get_mut(&cid_later)
                                                    {
                                                        cs.url = u;
                                                        cs.file_name = f;
                                                    }
                                                    s.submit_capture_session(&cid_later, false, cx);
                                                });
                                                win.remove_window();
                                            }),
                                    )
                                    .child(
                                        Button::new("cap-now")
                                            .primary()
                                            .label(if vi { "▶ Tải ngay" } else { "▶ Download Now" })
                                            .on_click(move |_, win, cx| {
                                                let u = inp_u_now.read(cx).value().to_string();
                                                let f = inp_f_now.read(cx).value().to_string();
                                                st_now.update(cx, |s, cx| {
                                                    if let Some(cs) =
                                                        s.capture_sessions.get_mut(&cid_now)
                                                    {
                                                        cs.url = u;
                                                        cs.file_name = f;
                                                    }
                                                    s.submit_capture_session(&cid_now, true, cx);
                                                });
                                                win.remove_window();
                                            }),
                                    ),
                            ),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(FONT_DISPLAY)
                    .text_sm()
                    .text_color(t.text_muted)
                    .child(if vi {
                        "Phiên bắt link đã đóng."
                    } else {
                        "Capture session closed."
                    })
                    .into_any_element()
            })
    }
}

pub fn open_capture_window(
    store: Entity<DownloaderStore>,
    capture_id: String,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<CapturePopupView>)>> {
    let title = WindowRole::CaptureWindow(capture_id.clone()).title(store.read(cx).is_vi);
    let bounds = Bounds::centered(None, size(px(600.0), px(440.0)), cx);
    let options = popup_window_options(Some(title.into()), bounds, false);
    gpui_kit::open_window(options, cx, move |win, cx| {
        cx.new(|cx| CapturePopupView::new(store, capture_id, win, cx))
    })
}
