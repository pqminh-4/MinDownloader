//! View 4 — MediaGrabber Studio (`yt-dlp` + `FFmpeg` + Native Multi-Track HLS):
//! Web page / HLS stream analyzer, Multi-Audio Voiceover/Dubbing track picker,
//! Bilingual SRT (`bilingual_srt`), full scrollable Playlist multi-item picker,
//! format/resolution filter, and 1-click Send to Download Queue!

use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
        Styled, div, px,
        component::{
            StyledExt,
            input::{Input, InputState},
        },
    },
};

use crate::store::{DownloaderStore, FolderPickTarget, MediaFormatFilter};
use crate::telemetry::{
    format_bytes, format_duration, telemetry_label, truncate_end, truncate_middle,
};

pub fn render_media_grabber_view(
    store_entity: &Entity<DownloaderStore>,
    media_url_input: &Entity<InputState>,
    media_ref_input: &Entity<InputState>,
    media_cookie_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let m = &s.media;
    let bin = &s.bin_status;

    let show_auth = m.show_auth_drawer;
    let probing = m.probing;
    let probe = m.probe_result.clone();
    let fmt_filter = m.format_filter;
    let sel_fmt = m.selected_format_id.clone();
    let sel_audio = m.selected_audio_ids.clone();
    let sel_subs = m.selected_subtitle_ids.clone();
    let sel_pl = m.selected_playlist_indices.clone();
    let bilingual_on = m.bilingual_srt_enabled;
    let standalone_mode = m.standalone_mode.clone();
    let container_ext = m.output_container.clone();
    let embed_ch = m.embed_chapters;
    let save_dir = m.save_dir.clone();
    let inst_yt = m.installing_ytdlp;
    let inst_ff = m.installing_ffmpeg;
    let yt_ok = bin.ytdlp_available;
    let ff_ok = bin.ffmpeg_available;

    let st_paste = store_entity.clone();
    let inp_paste = media_url_input.clone();
    let st_auth = store_entity.clone();
    let st_analyze = store_entity.clone();
    let inp_url = media_url_input.clone();
    let inp_ref = media_ref_input.clone();
    let inp_ck = media_cookie_input.clone();
    let st_yt = store_entity.clone();
    let st_ff = store_entity.clone();
    let st_bi = store_entity.clone();
    let st_ch = store_entity.clone();
    let st_dir = store_entity.clone();
    let st_go = store_entity.clone();

    div()
        .id("media-grabber-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_3()
        // Header + Binary Status + 1-Click Installers
        .child(
            aether_card(&t).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_base()
                                    .child(if vi {
                                        "Bắt Media & HLS 4K Studio"
                                    } else {
                                        "MediaGrabber & 4K HLS Studio"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "Phân tích trang web / HLS AES-128 · Đa rãnh thuyết minh · Phụ đề song ngữ SRT · Tự động giải gói PNG-TS"
                                    } else {
                                        "Web page / AES-128 HLS analyzer · Multi-Audio Voiceover · Bilingual SRT · Automatic PNG-TS Unwrapper"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(aether_pill(
                                &t,
                                if yt_ok { "yt-dlp ✓" } else { "yt-dlp Missing" },
                                if yt_ok { PillTone::Ok } else { PillTone::Warn },
                            ))
                            .child(aether_pill(
                                &t,
                                if ff_ok { "FFmpeg ✓" } else { "FFmpeg Missing" },
                                if ff_ok { PillTone::Ok } else { PillTone::Warn },
                            ))
                            .child(
                                Button::new("mg-yt")
                                    .disabled(inst_yt)
                                    .label(if inst_yt {
                                        "…"
                                    } else if yt_ok {
                                        "Update yt-dlp"
                                    } else {
                                        "Install yt-dlp"
                                    })
                                    .on_click(move |_, _, cx| {
                                        st_yt.update(cx, |s, cx| s.install_ytdlp(yt_ok, cx));
                                    }),
                            )
                            .child(
                                Button::new("mg-ff")
                                    .disabled(inst_ff)
                                    .label(if inst_ff {
                                        "…"
                                    } else if ff_ok {
                                        "Reinstall FFmpeg"
                                    } else {
                                        "Install FFmpeg"
                                    })
                                    .on_click(move |_, _, cx| {
                                        st_ff.update(cx, |s, cx| s.install_ffmpeg(cx));
                                    }),
                            ),
                    ),
            ),
        )
        // URL Bar + Auth Drawer + Pipeline Switches
        .child(
            aether_card(&t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(media_url_input)))
                        .child(
                            Button::new("mg-paste")
                                .label(if vi { "Dán" } else { "Paste" })
                                .on_click(move |_, win, cx| {
                                    if let Some(txt) = st_paste.read(cx).paste_from_clipboard() {
                                        inp_paste.update(cx, |st, cx| st.set_value(txt, win, cx));
                                    }
                                }),
                        )
                        .child(
                            Button::new("mg-auth")
                                .label("Referer / Cookies")
                                .on_click(move |_, _, cx| {
                                    st_auth.update(cx, |s, cx| {
                                        s.media.show_auth_drawer = !s.media.show_auth_drawer;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            Button::new("mg-analyze")
                                .primary()
                                .disabled(probing)
                                .label(if probing {
                                    if vi { "Đang phân tích…" } else { "Analyzing…" }
                                } else if vi {
                                    "Phân tích luồng"
                                } else {
                                    "Analyze Stream"
                                })
                                .on_click(move |_, _, cx| {
                                    let url = inp_url.read(cx).value().to_string();
                                    let r = inp_ref.read(cx).value().to_string();
                                    let ck = inp_ck.read(cx).value().to_string();
                                    st_analyze.update(cx, |s, cx| {
                                        s.media.referer = r;
                                        s.media.cookies = ck;
                                        s.analyze_media_url(url, cx);
                                    });
                                }),
                        ),
                )
                .child(if show_auth {
                    div()
                        .flex()
                        .gap_2()
                        .pt_1()
                        .child(div().flex_1().min_w_0().child(Input::new(media_ref_input)))
                        .child(div().flex_1().min_w_0().child(Input::new(media_cookie_input)))
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Pipeline Switches
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .pt_1()
                        .child({
                            let mut b = Button::new("mg-bilingual").label(if bilingual_on {
                                if vi {
                                    "✓ Phụ đề Song ngữ SRT (bilingual_srt): BẬT"
                                } else {
                                    "✓ Bilingual SRT (bilingual_srt): ON"
                                }
                            } else if vi {
                                "Phụ đề Song ngữ SRT: TẮT"
                            } else {
                                "Bilingual SRT: OFF"
                            });
                            if bilingual_on {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_bi.update(cx, |s, cx| {
                                    s.media.bilingual_srt_enabled = !s.media.bilingual_srt_enabled;
                                    cx.notify();
                                });
                            })
                        })
                        .child({
                            let mut b = Button::new("mg-chap").label(if embed_ch {
                                if vi {
                                    "✓ Nhúng chương (Chapters)"
                                } else {
                                    "✓ Embed Chapters"
                                }
                            } else if vi {
                                "Nhúng chương: TẮT"
                            } else {
                                "Chapters: OFF"
                            });
                            if embed_ch {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_ch.update(cx, |s, cx| {
                                    s.media.embed_chapters = !s.media.embed_chapters;
                                    cx.notify();
                                });
                            })
                        })
                        .child(aether_pill(
                            &t,
                            if vi {
                                "Tự giải gói PNG-TS ✓"
                            } else {
                                "Auto PNG-TS Unwrapper ✓"
                            },
                            PillTone::Neutral,
                        )),
                ),
        )
        // Probed Media Details or Clean Empty State
        .child(if let Some(p) = probe {
            let filtered_formats: Vec<_> = p
                .formats
                .iter()
                .filter(|f| match fmt_filter {
                    MediaFormatFilter::All => true,
                    MediaFormatFilter::Video => f.has_video,
                    MediaFormatFilter::Audio => f.is_audio_only,
                })
                .cloned()
                .collect();
            let pl_len = p.playlist_entries.len();

            div()
                .flex()
                .flex_col()
                .gap_3()
                // Stream Info Banner
                .child(
                    aether_card(&t).bg(t.inset_bg).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(aether_pill(
                                                &t,
                                                p.engine_type
                                                    .as_deref()
                                                    .unwrap_or("yt-dlp")
                                                    .to_ascii_uppercase(),
                                                PillTone::Accent,
                                            ))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_secondary)
                                                    .child(format!(
                                                        "{} · {}",
                                                        p.uploader.as_deref().unwrap_or("Media"),
                                                        format_duration(p.duration_seconds)
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_DISPLAY)
                                            .font_bold()
                                            .text_sm()
                                            .child(truncate_end(&p.title, 80)),
                                    ),
                            )
                            .child(aether_pill(
                                &t,
                                format!(
                                    "{} formats · {} audio · {} subs",
                                    p.formats.len(),
                                    p.audio_tracks.len(),
                                    p.subtitle_tracks.len()
                                ),
                                PillTone::Ok,
                            )),
                    ),
                )
                // Format / Resolution Filter & List
                .child(
                    aether_card(&t)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(telemetry_label(
                                    &t,
                                    if vi {
                                        "CHẤT LƯỢNG & ĐỘ PHÂN GIẢI"
                                    } else {
                                        "QUALITY & RESOLUTION PICKER"
                                    },
                                ))
                                .child(div().flex().gap_1().children(
                                    [
                                        (MediaFormatFilter::All, if vi { "Tất cả" } else { "All" }),
                                        (MediaFormatFilter::Video, "Video"),
                                        (MediaFormatFilter::Audio, "Audio Only"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (ff, lbl))| {
                                        let st = store_entity.clone();
                                        let mut b = Button::new(("mg-fflt", i)).label(lbl);
                                        if fmt_filter == ff {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.media.format_filter = ff;
                                                cx.notify();
                                            });
                                        })
                                    }),
                                )),
                        )
                        .child(div().flex().flex_col().gap_1().children(
                            filtered_formats.into_iter().enumerate().map(|(i, fmt)| {
                                let selected = sel_fmt == fmt.format_id;
                                let fid = fmt.format_id.clone();
                                let st = store_entity.clone();
                                div()
                                    .id(("mg-fmt", i))
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(7.0))
                                    .cursor_pointer()
                                    .bg(if selected { t.accent_soft } else { t.inset_bg })
                                    .border_1()
                                    .border_color(if selected {
                                        t.accent_border
                                    } else {
                                        t.divider
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.media.selected_format_id = fid.clone();
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(aether_pill(
                                                &t,
                                                fmt.resolution,
                                                if fmt.is_audio_only {
                                                    PillTone::Ok
                                                } else {
                                                    PillTone::Accent
                                                },
                                            ))
                                            .child(div().text_xs().font_medium().child(fmt.label)),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .child(
                                                fmt.filesize_approx
                                                    .map(format_bytes)
                                                    .unwrap_or_else(|| "Stream".into()),
                                            ),
                                    )
                            }),
                        )),
                )
                // Multi-Audio Voiceover/Dubbing Picker + Subtitle Picker
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(
                            aether_card(&t)
                                .flex_1()
                                .min_w_0()
                                .child(telemetry_label(
                                    &t,
                                    if vi {
                                        "ĐA RÃNH THUYẾT MINH / LỒNG TIẾNG (MULTI-AUDIO)"
                                    } else {
                                        "MULTI-AUDIO VOICEOVER / DUBBING TRACKS"
                                    },
                                ))
                                .children(if p.audio_tracks.is_empty() {
                                    vec![
                                        div()
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi {
                                                "Luồng sử dụng âm thanh mặc định."
                                            } else {
                                                "Stream uses default audio track."
                                            })
                                            .into_any_element(),
                                    ]
                                } else {
                                    p.audio_tracks
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, aud)| {
                                            let on = sel_audio.contains(&aud.id);
                                            let aid = aud.id.clone();
                                            let st = store_entity.clone();
                                            div()
                                                .id(("mg-aud", i))
                                                .px_2p5()
                                                .py_1p5()
                                                .rounded(px(7.0))
                                                .cursor_pointer()
                                                .bg(if on { t.accent_soft } else { t.inset_bg })
                                                .border_1()
                                                .border_color(if on {
                                                    t.accent_border
                                                } else {
                                                    t.divider
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .on_click(move |_, _, cx| {
                                                    st.update(cx, |s, cx| {
                                                        if !s.media.selected_audio_ids.remove(&aid)
                                                        {
                                                            s.media
                                                                .selected_audio_ids
                                                                .insert(aid.clone());
                                                        }
                                                        cx.notify();
                                                    });
                                                })
                                                .child(div().text_xs().child(format!(
                                                    "{} {}",
                                                    if on { "☑" } else { "☐" },
                                                    aud.label
                                                )))
                                                .child(aether_pill(
                                                    &t,
                                                    aud.language.unwrap_or_else(|| "und".into()),
                                                    if on {
                                                        PillTone::Ok
                                                    } else {
                                                        PillTone::Neutral
                                                    },
                                                ))
                                                .into_any_element()
                                        })
                                        .collect()
                                }),
                        )
                        .child(
                            aether_card(&t)
                                .flex_1()
                                .min_w_0()
                                .child(telemetry_label(
                                    &t,
                                    if vi {
                                        "PHỤ ĐỀ (.SRT / SONG NGỮ BILINGUAL)"
                                    } else {
                                        "SUBTITLES (.SRT / BILINGUAL)"
                                    },
                                ))
                                .children(if p.subtitle_tracks.is_empty() {
                                    vec![
                                        div()
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi {
                                                "Không phát hiện rãnh phụ đề riêng."
                                            } else {
                                                "No separate subtitle tracks detected."
                                            })
                                            .into_any_element(),
                                    ]
                                } else {
                                    p.subtitle_tracks
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, sub)| {
                                            let on = sel_subs.contains(&sub.id);
                                            let sid = sub.id.clone();
                                            let st = store_entity.clone();
                                            div()
                                                .id(("mg-sub", i))
                                                .px_2p5()
                                                .py_1p5()
                                                .rounded(px(7.0))
                                                .cursor_pointer()
                                                .bg(if on { t.accent_soft } else { t.inset_bg })
                                                .border_1()
                                                .border_color(if on {
                                                    t.accent_border
                                                } else {
                                                    t.divider
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .on_click(move |_, _, cx| {
                                                    st.update(cx, |s, cx| {
                                                        if !s
                                                            .media
                                                            .selected_subtitle_ids
                                                            .remove(&sid)
                                                        {
                                                            s.media
                                                                .selected_subtitle_ids
                                                                .insert(sid.clone());
                                                        }
                                                        cx.notify();
                                                    });
                                                })
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(if sub.is_generated_bilingual {
                                                            t.accent_text
                                                        } else {
                                                            t.text_primary
                                                        })
                                                        .child(format!(
                                                            "{} {}",
                                                            if on { "☑" } else { "☐" },
                                                            sub.label
                                                        )),
                                                )
                                                .child(aether_pill(
                                                    &t,
                                                    sub.format.to_ascii_uppercase(),
                                                    if sub.is_generated_bilingual {
                                                        PillTone::Accent
                                                    } else {
                                                        PillTone::Neutral
                                                    },
                                                ))
                                                .into_any_element()
                                        })
                                        .collect()
                                }),
                        ),
                )
                // Full Scrollable Playlist Picker (NO .take(12) truncation!)
                .child(if !p.playlist_entries.is_empty() {
                    let st_pl_all = store_entity.clone();
                    let st_pl_none = store_entity.clone();
                    aether_card(&t)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(telemetry_label(
                                    &t,
                                    format!("PLAYLIST ({}/{})", sel_pl.len(), pl_len),
                                ))
                                .child(
                                    div()
                                        .flex()
                                        .gap_1()
                                        .child(
                                            Button::new("mg-pl-all")
                                                .small()
                                                .label(if vi { "Chọn hết" } else { "Select All" })
                                                .on_click(move |_, _, cx| {
                                                    st_pl_all.update(cx, |s, cx| {
                                                        s.media.selected_playlist_indices =
                                                            (0..pl_len).collect();
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new("mg-pl-none")
                                                .small()
                                                .label(if vi { "Bỏ chọn" } else { "None" })
                                                .on_click(move |_, _, cx| {
                                                    st_pl_none.update(cx, |s, cx| {
                                                        s.media.selected_playlist_indices.clear();
                                                        cx.notify();
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("mg-pl-scroll")
                                .max_h(px(220.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .children(p.playlist_entries.into_iter().enumerate().map(
                                    |(idx, entry)| {
                                        let on = sel_pl.contains(&idx);
                                        let st = store_entity.clone();
                                        div()
                                            .id(("mg-pl", idx))
                                            .px_2()
                                            .py_1()
                                            .rounded(px(6.0))
                                            .bg(if on { t.accent_soft } else { t.inset_bg })
                                            .cursor_pointer()
                                            .text_xs()
                                            .on_click(move |_, _, cx| {
                                                st.update(cx, |s, cx| {
                                                    if !s
                                                        .media
                                                        .selected_playlist_indices
                                                        .remove(&idx)
                                                    {
                                                        s.media
                                                            .selected_playlist_indices
                                                            .insert(idx);
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                            .child(format!(
                                                "{} #{:02} {}",
                                                if on { "☑" } else { "☐" },
                                                entry.index,
                                                truncate_end(&entry.title, 68)
                                            ))
                                    },
                                )),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Output Mode, Container, Folder & 1-Click Send to Queue
                .child(
                    aether_card(&t).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(div().flex().gap_1().children(
                                [
                                    ("muxed", if vi { "Video + Audio" } else { "Muxed" }),
                                    ("audio_only", if vi { "Chỉ Audio" } else { "Audio Only" }),
                                    ("subtitle_only", if vi { "Chỉ .SRT" } else { "SRT Only" }),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(i, (val, lbl))| {
                                    let st = store_entity.clone();
                                    let v = val.to_string();
                                    let mut b = Button::new(("mg-mode", i)).label(lbl);
                                    if standalone_mode == val {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.media.standalone_mode = v.clone();
                                            match v.as_str() {
                                                "subtitle_only" => {
                                                    s.media.output_container = "srt".into();
                                                }
                                                "audio_only" => {
                                                    if !matches!(
                                                        s.media.output_container.as_str(),
                                                        "m4a" | "mp3"
                                                    ) {
                                                        s.media.output_container = "m4a".into();
                                                    }
                                                }
                                                _ => {
                                                    if !matches!(
                                                        s.media.output_container.as_str(),
                                                        "mkv" | "mp4"
                                                    ) {
                                                        s.media.output_container = "mkv".into();
                                                    }
                                                }
                                            }
                                            cx.notify();
                                        });
                                    })
                                }),
                            ))
                            .child(div().flex().gap_1().children(
                                ["mkv", "mp4", "m4a", "mp3", "srt"]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, ext)| {
                                        let st = store_entity.clone();
                                        let e = ext.to_string();
                                        let mut b = Button::new(("mg-ext", i))
                                            .label(ext.to_ascii_uppercase());
                                        if container_ext == ext {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.media.output_container = e.clone();
                                                cx.notify();
                                            });
                                        })
                                    }),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(truncate_middle(&save_dir, 32)),
                                    )
                                    .child(
                                        Button::new("mg-dir")
                                            .label(if vi { "Chọn thư mục" } else { "Browse" })
                                            .on_click(move |_, _, cx| {
                                                st_dir
                                                    .read(cx)
                                                    .pick_folder_async(FolderPickTarget::MediaGrabber);
                                            }),
                                    )
                                    .child(
                                        Button::new("mg-start")
                                            .primary()
                                            .label(if vi {
                                                "▶ Gửi vào Hàng đợi Tải"
                                            } else {
                                                "▶ Send to Download Queue"
                                            })
                                            .on_click(move |_, _, cx| {
                                                st_go.update(cx, |s, cx| {
                                                    s.start_media_download(cx);
                                                });
                                            }),
                                    ),
                            ),
                    ),
                )
                .into_any_element()
        } else {
            aether_card(&t)
                .p_6()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_semibold()
                        .text_sm()
                        .text_color(t.text_secondary)
                        .child(if vi {
                            "Dán URL YouTube, trang phim hoặc luồng .m3u8/.mpd rồi nhấn Phân tích luồng"
                        } else {
                            "Paste a YouTube, video page, or .m3u8/.mpd stream URL and click Analyze Stream"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Hỗ trợ tự động dò rãnh thuyết minh đa ngôn ngữ, ghép phụ đề song ngữ .SRT và xử lý playlist."
                        } else {
                            "Automatically detects multi-audio voiceover tracks, merges bilingual .SRT subtitles, and supports playlists."
                        }),
                )
                .into_any_element()
        })
}
