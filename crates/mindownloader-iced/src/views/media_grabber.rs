//! Tier 1 — Media & 4K Stream Studio (`yt-dlp` + `FFmpeg` + Native Multi-Track HLS + Bilingual `.SRT`).
//! VisionOS Spatial Glass edition with Cinema Violet accents, Lucide SVGs, and segmented controls.

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use min_core::models::BinaryToolStatus;
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, MONO_REGULAR, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_scrollable_style, inset_box_style,
    media_violet_btn_style, primary_btn_style, segmented_item_style, segmented_track_style,
    StudioTheme,
};
use minstudio_ui::widgets::{compact_toggle, h_divider, section_heading};
use minstudio_ui::{svg_icon, Icon};

use crate::messages::{MediaFormatFilter, Message};
use crate::state::MediaGrabberState;
use crate::styles::{icon_label, svg_checkbox, workstation_table_panel_style};
use crate::telemetry_widgets::{format_bytes, format_duration, truncate_end, truncate_middle};

pub fn view_media_grabber<'a>(
    state: &'a MediaGrabberState,
    bin_status: &'a BinaryToolStatus,
    is_vi: bool,
    t: StudioTheme,
) -> Element<'a, Message> {
    let violet = if t.is_dark {
        Color::from_rgb(0.655, 0.545, 0.980)
    } else {
        Color::from_rgb(0.486, 0.227, 0.929)
    };

    let ytdlp_badge = container(
        row![
            svg_icon(
                if bin_status.ytdlp_available {
                    Icon::CheckCircle
                } else {
                    Icon::AlertTriangle
                },
                11.5,
                if bin_status.ytdlp_available {
                    t.ok_text
                } else {
                    t.warn_text
                },
            ),
            text(if bin_status.ytdlp_available {
                format!(
                    "yt-dlp {}",
                    bin_status
                        .ytdlp_version
                        .as_deref()
                        .map(|v| truncate_end(v, 14))
                        .unwrap_or_else(|| "OK".to_string())
                )
            } else if is_vi {
                "yt-dlp: Chưa cài".to_string()
            } else {
                "yt-dlp: Missing".to_string()
            })
            .font(MONO_BOLD)
            .size(9.8)
            .color(if bin_status.ytdlp_available {
                t.ok_text
            } else {
                t.warn_text
            }),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([4, 9]))
    .style(badge_pill_style(
        if bin_status.ytdlp_available { t.ok_bg } else { t.warn_bg },
        if bin_status.ytdlp_available { t.ok } else { t.warn },
        if bin_status.ytdlp_available { t.ok_text } else { t.warn_text },
    ));

    let ffmpeg_short = bin_status
        .ffmpeg_version
        .as_deref()
        .map(|v| {
            v.split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| "OK".to_string());

    let ffmpeg_badge = container(
        row![
            svg_icon(
                if bin_status.ffmpeg_available {
                    Icon::CheckCircle
                } else {
                    Icon::AlertTriangle
                },
                11.5,
                if bin_status.ffmpeg_available {
                    t.ok_text
                } else {
                    t.warn_text
                },
            ),
            text(if bin_status.ffmpeg_available {
                format!("FFmpeg {}", truncate_end(&ffmpeg_short, 16))
            } else if is_vi {
                "FFmpeg: Chưa cài".to_string()
            } else {
                "FFmpeg: Missing".to_string()
            })
            .font(MONO_BOLD)
            .size(9.8)
            .color(if bin_status.ffmpeg_available {
                t.ok_text
            } else {
                t.warn_text
            }),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([4, 9]))
    .style(badge_pill_style(
        if bin_status.ffmpeg_available { t.ok_bg } else { t.warn_bg },
        if bin_status.ffmpeg_available { t.ok } else { t.warn },
        if bin_status.ffmpeg_available { t.ok_text } else { t.warn_text },
    ));

    let hero_orb = container(svg_icon(Icon::Film, 18.0, violet))
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(38.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.16, ..violet })),
            border: Border {
                radius: 11.0.into(),
                width: 1.0,
                color: Color { a: 0.34, ..violet },
            },
            ..Default::default()
        });

    let mut header_bar = row![
        hero_orb,
        column![
            text("MEDIA & 4K STREAM STUDIO")
                .font(DISPLAY_SEMIBOLD)
                .size(15.5)
                .color(t.text_primary),
            text(if is_vi {
                "YouTube 4K/8K · Playlist · HLS AES-128 · Đa luồng thuyết minh · Phụ đề song ngữ .SRT"
            } else {
                "YouTube 4K/8K · Playlists · AES-128 HLS · Multi-Track Voiceover · Bilingual .SRT"
            })
            .font(UI_REGULAR)
            .size(11.0)
            .color(t.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        ytdlp_badge,
        ffmpeg_badge,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if !bin_status.ytdlp_available {
        header_bar = header_bar.push(
            button(
                row![
                    svg_icon(Icon::Download, 12.0, t.text_on_accent),
                    text(if state.installing_ytdlp {
                        "..."
                    } else if is_vi {
                        "Cài yt-dlp"
                    } else {
                        "Install yt-dlp"
                    })
                    .font(UI_SEMIBOLD)
                    .size(10.5),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(primary_btn_style(t))
            .on_press_maybe((!state.installing_ytdlp).then_some(Message::InstallYtDlp)),
        );
    } else {
        header_bar = header_bar.push(
            button(icon_label(
                Icon::RefreshCw,
                11.5,
                t.text_secondary,
                if state.installing_ytdlp {
                    "..."
                } else if is_vi {
                    "Cập nhật yt-dlp"
                } else {
                    "Update yt-dlp"
                },
                10.5,
            ))
            .padding(Padding::from([5, 10]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press_maybe((!state.installing_ytdlp).then_some(Message::UpdateYtDlp)),
        );
    }

    if !bin_status.ffmpeg_available {
        header_bar = header_bar.push(
            button(
                row![
                    svg_icon(Icon::Download, 12.0, t.text_on_accent),
                    text(if state.installing_ffmpeg {
                        "..."
                    } else if is_vi {
                        "Cài FFmpeg"
                    } else {
                        "Install FFmpeg"
                    })
                    .font(UI_SEMIBOLD)
                    .size(10.5),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(primary_btn_style(t))
            .on_press_maybe((!state.installing_ffmpeg).then_some(Message::InstallFfmpeg)),
        );
    }

    // URL Input Row
    let url_bar = row![
        text_input(
            if is_vi {
                "Dán URL YouTube, TikTok, Bilibili, Playlist, hoặc luồng .m3u8 / .mpd..."
            } else {
                "Paste YouTube, TikTok, Bilibili, Playlist, or .m3u8 / .mpd URL..."
            },
            &state.url,
        )
        .on_input(Message::MediaUrlChanged)
        .on_submit(Message::MediaAnalyze)
        .font(MONO_REGULAR)
        .size(11.5)
        .padding(Padding::from([8, 12]))
        .width(Length::Fill)
        .style(glass_input_style(t)),
        button(icon_label(
            Icon::ClipboardPaste,
            12.5,
            t.text_secondary,
            if is_vi { "Dán" } else { "Paste" },
            11.0,
        ))
        .padding(Padding::from([8, 12]))
        .style(ghost_btn_style(t, false, 9.0))
        .on_press(Message::MediaPasteUrl),
        button(icon_label(
            if state.show_auth_drawer {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            12.0,
            if state.show_auth_drawer {
                t.accent_text
            } else {
                t.text_secondary
            },
            "Cookies",
            11.0,
        ))
        .padding(Padding::from([8, 12]))
        .style(ghost_btn_style(t, state.show_auth_drawer, 9.0))
        .on_press(Message::MediaToggleAuthDrawer),
        button(
            row![
                svg_icon(Icon::Radar, 13.0, Color::WHITE),
                text(if state.probing {
                    if is_vi { "Đang phân tích..." } else { "Analyzing..." }
                } else if is_vi {
                    "Phân tích luồng"
                } else {
                    "Analyze Stream"
                })
                .font(UI_SEMIBOLD)
                .size(11.5),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8, 16]))
        .style(media_violet_btn_style(t, true))
        .on_press_maybe((!state.probing).then_some(Message::MediaAnalyze)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut body_col = column![header_bar, url_bar].spacing(10);

    if state.show_auth_drawer {
        body_col = body_col.push(
            container(
                column![
                    row![
                        text("Referer:")
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted)
                            .width(Length::Fixed(72.0)),
                        text_input("https://...", &state.referer)
                            .on_input(Message::MediaRefererChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .style(glass_input_style(t)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        text("Cookies:")
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted)
                            .width(Length::Fixed(72.0)),
                        text_input("session=...; token=...", &state.cookies)
                            .on_input(Message::MediaCookiesChanged)
                            .font(MONO_REGULAR)
                            .size(11.0)
                            .padding(Padding::from([6, 10]))
                            .style(glass_input_style(t)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(10)
            .style(inset_box_style(t)),
        );
    }

    if let Some(ref probe) = state.probe_result {
        let engine_label = probe
            .engine_type
            .as_deref()
            .unwrap_or("ytdlp")
            .to_ascii_uppercase();
        let hero = container(
            row![
                column![
                    row![
                        container(
                            text(engine_label)
                                .font(MONO_BOLD)
                                .size(9.5)
                                .color(violet),
                        )
                        .padding(Padding::from([2, 8]))
                        .style(badge_pill_style(
                            Color { a: 0.16, ..violet },
                            Color { a: 0.35, ..violet },
                            violet,
                        )),
                        text(format!(
                            "{}  ·  {}",
                            probe.uploader.as_deref().unwrap_or("Media Stream"),
                            format_duration(probe.duration_seconds)
                        ))
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(truncate_end(&probe.title, 88))
                        .font(DISPLAY_SEMIBOLD)
                        .size(14.5)
                        .color(t.text_primary),
                ]
                .spacing(4)
                .width(Length::Fill),
                text(format!(
                    "{} formats · {} audio · {} subs",
                    probe.formats.len(),
                    probe.audio_tracks.len(),
                    probe.subtitle_tracks.len()
                ))
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(t.ok_text),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(12)
        .style(inset_box_style(t));

        body_col = body_col.push(hero);

        // Playlist Selector
        if !probe.playlist_entries.is_empty() {
            let mut pl_list = column![].spacing(4);
            for (idx, entry) in probe.playlist_entries.iter().enumerate() {
                let checked = state.selected_playlist_indices.contains(&idx);
                pl_list = pl_list.push(
                    button(
                        row![
                            svg_checkbox(checked, Message::MediaTogglePlaylistItem(idx), t),
                            text(format!("#{:02}", entry.index))
                                .font(MONO_MEDIUM)
                                .size(10.0)
                                .color(t.accent_text),
                            text(truncate_end(&entry.title, 72))
                                .font(UI_MEDIUM)
                                .size(11.0)
                                .color(t.text_primary)
                                .width(Length::Fill),
                            text(format_duration(entry.duration_seconds))
                                .font(MONO_REGULAR)
                                .size(10.0)
                                .color(t.text_muted),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(ghost_btn_style(t, checked, 8.0))
                    .on_press(Message::MediaTogglePlaylistItem(idx)),
                );
            }

            body_col = body_col.push(
                container(
                    column![
                        row![
                            section_heading(
                                t,
                                if is_vi {
                                    "DANH SÁCH PHÁT (PLAYLIST)"
                                } else {
                                    "PLAYLIST ITEMS"
                                },
                            ),
                            Space::new().width(Length::Fill),
                            text(format!(
                                "{}/{}",
                                state.selected_playlist_indices.len(),
                                probe.playlist_entries.len()
                            ))
                            .font(MONO_BOLD)
                            .size(10.5)
                            .color(t.accent_text),
                            button(text(if is_vi { "Chọn hết" } else { "All" }).size(10.5))
                                .padding(Padding::from([3, 8]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press(Message::MediaSelectAllPlaylist(true)),
                            button(text(if is_vi { "Bỏ chọn" } else { "None" }).size(10.5))
                                .padding(Padding::from([3, 8]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press(Message::MediaSelectAllPlaylist(false)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        scrollable(pl_list)
                            .height(Length::Fixed(140.0))
                            .style(glass_scrollable_style(t)),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding(12)
                .style(inset_box_style(t)),
            );
        }

        // Format Quality Filter & Cards
        let filter_seg = container(
            row![
                button(text(if is_vi { "Tất cả" } else { "All" }).font(UI_MEDIUM).size(10.3))
                    .padding(Padding::from([4, 10]))
                    .style(segmented_item_style(
                        t,
                        state.format_filter == MediaFormatFilter::All,
                        999.0,
                    ))
                    .on_press(Message::MediaSetFormatFilter(MediaFormatFilter::All)),
                button(text("Video").font(UI_MEDIUM).size(10.3))
                    .padding(Padding::from([4, 10]))
                    .style(segmented_item_style(
                        t,
                        state.format_filter == MediaFormatFilter::Video,
                        999.0,
                    ))
                    .on_press(Message::MediaSetFormatFilter(MediaFormatFilter::Video)),
                button(text("Audio Only").font(UI_MEDIUM).size(10.3))
                    .padding(Padding::from([4, 10]))
                    .style(segmented_item_style(
                        t,
                        state.format_filter == MediaFormatFilter::Audio,
                        999.0,
                    ))
                    .on_press(Message::MediaSetFormatFilter(MediaFormatFilter::Audio)),
            ]
            .spacing(2),
        )
        .padding(2)
        .style(segmented_track_style(t, 999.0));

        let filter_row = row![
            section_heading(
                t,
                if is_vi {
                    "CHỌN CHẤT LƯỢNG & ĐỊNH DẠNG"
                } else {
                    "QUALITY & FORMAT SELECTOR"
                },
            ),
            Space::new().width(Length::Fill),
            filter_seg,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut fmt_col = column![].spacing(4);
        for fmt in &probe.formats {
            let visible = match state.format_filter {
                MediaFormatFilter::All => true,
                MediaFormatFilter::Video => fmt.has_video,
                MediaFormatFilter::Audio => fmt.is_audio_only,
            };
            if !visible {
                continue;
            }
            let selected = state.selected_format_id == fmt.format_id;
            let size_s = fmt
                .filesize_approx
                .map(format_bytes)
                .unwrap_or_else(|| "—".to_string());
            fmt_col = fmt_col.push(
                button(
                    row![
                        svg_icon(
                            if fmt.is_audio_only {
                                Icon::Music
                            } else {
                                Icon::Film
                            },
                            12.5,
                            if fmt.is_audio_only {
                                t.accent_to
                            } else {
                                violet
                            },
                        ),
                        container(
                            text(&fmt.resolution)
                                .font(MONO_BOLD)
                                .size(10.0)
                                .color(if fmt.is_audio_only {
                                    t.accent_to
                                } else {
                                    t.accent_text
                                }),
                        )
                        .width(Length::Fixed(80.0)),
                        text(truncate_end(&fmt.label, 58))
                            .font(if selected { UI_SEMIBOLD } else { UI_REGULAR })
                            .size(11.5)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        text(size_s)
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 10]))
                .style(ghost_btn_style(t, selected, 8.0))
                .on_press(Message::MediaSelectFormat(fmt.format_id.clone())),
            );
        }

        body_col = body_col.push(
            container(
                column![
                    filter_row,
                    scrollable(fmt_col)
                        .height(Length::Fixed(165.0))
                        .style(glass_scrollable_style(t)),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(12)
            .style(inset_box_style(t)),
        );

        // Multi-Track Audio Voiceovers & Bilingual .SRT Subtitles
        if !probe.audio_tracks.is_empty() || !probe.subtitle_tracks.is_empty() {
            let mut audio_col = column![section_heading(
                t,
                if is_vi {
                    "LUỒNG THUYẾT MINH / ÂM THANH"
                } else {
                    "AUDIO / VOICEOVER TRACKS"
                },
            )]
            .spacing(4);
            for aud in &probe.audio_tracks {
                let checked = state.selected_audio_ids.contains(&aud.id);
                audio_col = audio_col.push(
                    button(
                        row![
                            svg_checkbox(checked, Message::MediaToggleAudioTrack(aud.id.clone()), t),
                            text(&aud.label)
                                .font(UI_MEDIUM)
                                .size(11.0)
                                .color(t.text_primary),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(ghost_btn_style(t, checked, 7.0))
                    .on_press(Message::MediaToggleAudioTrack(aud.id.clone())),
                );
            }

            let mut sub_col = column![section_heading(
                t,
                if is_vi {
                    "PHỤ ĐỀ (.SRT / SONG NGỮ)"
                } else {
                    "SUBTITLES (.SRT / BILINGUAL)"
                },
            )]
            .spacing(4);
            for sub in &probe.subtitle_tracks {
                let checked = state.selected_subtitle_ids.contains(&sub.id);
                sub_col = sub_col.push(
                    button(
                        row![
                            svg_checkbox(
                                checked,
                                Message::MediaToggleSubtitleTrack(sub.id.clone()),
                                t,
                            ),
                            text(&sub.label)
                                .font(UI_MEDIUM)
                                .size(11.0)
                                .color(if sub.is_generated_bilingual {
                                    t.accent_text
                                } else {
                                    t.text_primary
                                }),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(ghost_btn_style(t, checked, 7.0))
                    .on_press(Message::MediaToggleSubtitleTrack(sub.id.clone())),
                );
            }

            body_col = body_col.push(
                row![
                    container(scrollable(audio_col).height(Length::Fixed(115.0)))
                        .width(Length::Fill)
                        .padding(10)
                        .style(inset_box_style(t)),
                    container(scrollable(sub_col).height(Length::Fixed(115.0)))
                        .width(Length::Fill)
                        .padding(10)
                        .style(inset_box_style(t)),
                ]
                .spacing(10),
            );
        }

        // Export Mode, Container, Chapters & Save Dir Bar
        let mode_seg = container(
            row![
                button(
                    text(if is_vi { "Video + Audio" } else { "Muxed" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(t, state.standalone_mode == "muxed", 8.0))
                .on_press(Message::MediaSetStandaloneMode("muxed".into())),
                button(
                    text(if is_vi { "Chỉ Audio" } else { "Audio Only" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(
                    t,
                    state.standalone_mode == "audio_only",
                    8.0,
                ))
                .on_press(Message::MediaSetStandaloneMode("audio_only".into())),
                button(
                    text(if is_vi { "Phụ đề .SRT" } else { "Subs .SRT" })
                        .font(UI_MEDIUM)
                        .size(10.3),
                )
                .padding(Padding::from([4, 9]))
                .style(segmented_item_style(
                    t,
                    state.standalone_mode == "subtitle_only",
                    8.0,
                ))
                .on_press(Message::MediaSetStandaloneMode("subtitle_only".into())),
            ]
            .spacing(2),
        )
        .padding(2)
        .style(segmented_track_style(t, 10.0));

        let container_seg = container(
            row![
                button(text("MKV").font(MONO_BOLD).size(9.8))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, state.output_container == "mkv", 7.0))
                    .on_press(Message::MediaSetContainer("mkv".into())),
                button(text("MP4").font(MONO_BOLD).size(9.8))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, state.output_container == "mp4", 7.0))
                    .on_press(Message::MediaSetContainer("mp4".into())),
                button(text("M4A").font(MONO_BOLD).size(9.8))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, state.output_container == "m4a", 7.0))
                    .on_press(Message::MediaSetContainer("m4a".into())),
                button(text("MP3").font(MONO_BOLD).size(9.8))
                    .padding(Padding::from([4, 8]))
                    .style(segmented_item_style(t, state.output_container == "mp3", 7.0))
                    .on_press(Message::MediaSetContainer("mp3".into())),
            ]
            .spacing(2),
        )
        .padding(2)
        .style(segmented_track_style(t, 9.0));

        let mode_bar = row![
            mode_seg,
            container_seg,
            Space::new().width(Length::Fill),
            compact_toggle(
                t,
                if is_vi { "Nhúng chương" } else { "Chapters" },
                state.embed_chapters,
                Message::MediaToggleChapters,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let save_and_go = row![
            svg_icon(Icon::Folder, 13.0, t.text_muted),
            text(truncate_middle(&state.save_dir, 48))
                .font(MONO_REGULAR)
                .size(11.0)
                .color(t.text_secondary)
                .width(Length::Fill),
            button(icon_label(
                Icon::FolderOpen,
                12.5,
                t.text_secondary,
                if is_vi { "Chọn thư mục" } else { "Browse" },
                11.0,
            ))
            .padding(Padding::from([7, 12]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::MediaPickSaveDir),
            button(
                row![
                    svg_icon(Icon::Play, 13.0, t.text_on_accent),
                    text(if is_vi {
                        "Bắt đầu tải Media"
                    } else {
                        "Start Media Download"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.8),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([8, 18]))
            .style(primary_btn_style(t))
            .on_press(Message::MediaStartDownload),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        body_col = body_col.push(h_divider(t)).push(mode_bar).push(save_and_go);
    } else {
        let empty_orb = container(svg_icon(Icon::Film, 26.0, violet))
            .width(Length::Fixed(56.0))
            .height(Length::Fixed(56.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color { a: 0.14, ..violet })),
                border: Border {
                    radius: 16.0.into(),
                    width: 1.0,
                    color: Color { a: 0.30, ..violet },
                },
                ..Default::default()
            });

        body_col = body_col.push(
            container(
                column![
                    empty_orb,
                    text(if is_vi {
                        "Sẵn sàng phân tích luồng Video 4K / Playlist / HLS đa thuyết minh"
                    } else {
                        "Ready to analyze 4K Video, Playlists, and Multi-Track HLS Streams"
                    })
                    .font(DISPLAY_SEMIBOLD)
                    .size(14.5)
                    .color(t.text_primary),
                    text(if is_vi {
                        "Dán liên kết YouTube, TikTok, Bilibili, hoặc trang web chiếu phim có luồng .m3u8 rồi nhấn \"Phân tích luồng\"."
                    } else {
                        "Paste any YouTube, TikTok, Bilibili, or streaming watch page URL above and click Analyze Stream."
                    })
                    .font(UI_REGULAR)
                    .size(11.5)
                    .color(t.text_muted),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(44)
            .center_x(Length::Fill),
        );
    }

    container(
        scrollable(body_col)
            .height(Length::Fill)
            .width(Length::Fill)
            .style(glass_scrollable_style(t)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(workstation_table_panel_style(t))
    .into()
}
