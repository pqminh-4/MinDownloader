//! View 7 — Comprehensive 5-Subtab Settings Workspace:
//! 1. `Engine` (Threads/Chunks, Speed Cap, Min Split, Timeouts, UA, Bandwidth Schedule, Proxy + Auth/Bypass, Site Rules Vault)
//! 2. `Categories` (Editable extensions + async save paths for every category)
//! 3. `Media` (FFmpeg / yt-dlp 1-click install, update, custom binary path picker, Bilingual SRT defaults)
//! 4. `Extension` (MV3 RPC Server port/token/error diagnostics, auto-capture min size, workflow toggles, live RPC feed)
//! 5. `System` (5 `ThemeMode`s, 3 Win11 Backdrops VI/EN, Clipboard, Tray, Notifications, Auto-Check Updates, SQLite, Ed25519 Auto-Updater).

use min_core::models::{DownloadCategory, DuplicateUrlPolicy, ProxyMode, ProxyProtocol};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    BackdropPreference, PillTone, ThemeMode, aether_card, aether_pill, aether_progress_bar,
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

use crate::store::{DownloaderStore, FolderPickTarget, SettingsTab};
use crate::telemetry::{category_label, telemetry_label, truncate_end, truncate_middle};

pub struct SettingsFieldInputs {
    pub global_limit: Entity<InputState>,
    pub min_split_mb: Entity<InputState>,
    pub retries: Entity<InputState>,
    pub connect_timeout: Entity<InputState>,
    pub read_timeout: Entity<InputState>,
    pub default_ua: Entity<InputState>,
    pub bw_start: Entity<InputState>,
    pub bw_stop: Entity<InputState>,
    pub bw_limit: Entity<InputState>,
    pub proxy_host: Entity<InputState>,
    pub proxy_port: Entity<InputState>,
    pub proxy_user: Entity<InputState>,
    pub proxy_pass: Entity<InputState>,
    pub proxy_bypass: Entity<InputState>,
    pub site_domain: Entity<InputState>,
    pub site_user: Entity<InputState>,
    pub site_pass: Entity<InputState>,
    pub rpc_port: Entity<InputState>,
    pub auto_capture_mb: Entity<InputState>,
    pub cat_exts: Vec<(DownloadCategory, Entity<InputState>)>,
}

pub fn render_settings_view(
    store_entity: &Entity<DownloaderStore>,
    fields: &SettingsFieldInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let active_tab = s.settings_tab;

    let st_save = store_entity.clone();
    let f_lim = fields.global_limit.clone();
    let f_ms = fields.min_split_mb.clone();
    let f_ret = fields.retries.clone();
    let f_ct = fields.connect_timeout.clone();
    let f_rt = fields.read_timeout.clone();
    let f_ua = fields.default_ua.clone();
    let f_bws = fields.bw_start.clone();
    let f_bwe = fields.bw_stop.clone();
    let f_bwl = fields.bw_limit.clone();
    let f_ph = fields.proxy_host.clone();
    let f_pp = fields.proxy_port.clone();
    let f_pu = fields.proxy_user.clone();
    let f_pw = fields.proxy_pass.clone();
    let f_pb = fields.proxy_bypass.clone();
    let f_rpc = fields.rpc_port.clone();
    let f_acm = fields.auto_capture_mb.clone();
    let f_cats = fields.cat_exts.clone();

    let tab_body = match active_tab {
        SettingsTab::Engine => render_engine_tab(store_entity, fields, cx).into_any_element(),
        SettingsTab::Categories => {
            render_categories_tab(store_entity, fields, cx).into_any_element()
        }
        SettingsTab::Media => render_media_tab(store_entity, cx).into_any_element(),
        SettingsTab::Extension => render_extension_tab(store_entity, fields, cx).into_any_element(),
        SettingsTab::System => render_system_tab(store_entity, cx).into_any_element(),
    };

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_hidden()
        // Explicit 5-Subtab Bar + Save Settings Button
        .child(
            aether_card(&t).p_2p5().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(div().flex().flex_wrap().gap_1p5().children(
                        SettingsTab::ALL.into_iter().enumerate().map(|(i, st)| {
                            let se = store_entity.clone();
                            let mut b = Button::new(("set-sub", i)).label(st.label(vi));
                            if active_tab == st {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                se.update(cx, |s, cx| {
                                    s.settings_tab = st;
                                    cx.notify();
                                });
                            })
                        }),
                    ))
                    .child(
                        Button::new("set-save")
                            .primary()
                            .label(if vi { "Lưu tất cả cài đặt" } else { "Save Settings" })
                            .on_click(move |_, _, cx| {
                                let lim = f_lim.read(cx).value().to_string();
                                let ms = f_ms.read(cx).value().to_string();
                                let ret = f_ret.read(cx).value().to_string();
                                let ct = f_ct.read(cx).value().to_string();
                                let rt = f_rt.read(cx).value().to_string();
                                let ua = f_ua.read(cx).value().to_string();
                                let bws = f_bws.read(cx).value().to_string();
                                let bwe = f_bwe.read(cx).value().to_string();
                                let bwl = f_bwl.read(cx).value().to_string();
                                let ph = f_ph.read(cx).value().to_string();
                                let pp = f_pp.read(cx).value().to_string();
                                let pu = f_pu.read(cx).value().to_string();
                                let pw = f_pw.read(cx).value().to_string();
                                let pb = f_pb.read(cx).value().to_string();
                                let rp = f_rpc.read(cx).value().to_string();
                                let acm = f_acm.read(cx).value().to_string();
                                let cat_vals: Vec<(DownloadCategory, String)> = f_cats
                                    .iter()
                                    .map(|(cat, inp)| (*cat, inp.read(cx).value().to_string()))
                                    .collect();
                                st_save.update(cx, |s, cx| {
                                    s.settings_inputs.global_limit_mb_s = lim;
                                    s.settings_inputs.min_split_mb = ms;
                                    s.settings_inputs.max_retries = ret;
                                    s.settings_inputs.connect_timeout = ct;
                                    s.settings_inputs.read_timeout = rt;
                                    s.settings_inputs.default_ua = ua;
                                    s.settings_inputs.bw_start = bws;
                                    s.settings_inputs.bw_stop = bwe;
                                    s.settings_inputs.bw_limit_mb_s = bwl;
                                    s.settings_inputs.proxy_host = ph;
                                    s.settings_inputs.proxy_port = pp;
                                    s.settings_inputs.proxy_user = pu;
                                    s.settings_inputs.proxy_pass = pw;
                                    s.settings_inputs.proxy_bypass = pb;
                                    s.settings_inputs.rpc_port = rp;
                                    s.settings_inputs.auto_capture_mb = acm;
                                    for (cat, exts) in cat_vals {
                                        s.settings_inputs.category_exts.insert(cat, exts);
                                    }
                                    s.save_settings(cx);
                                });
                            }),
                    ),
            ),
        )
        // Active Subtab Scroll Body
        .child(
            div()
                .id("settings-body-scroll")
                .flex_1()
                .min_w_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_3()
                .child(tab_body),
        )
}

fn render_engine_tab(
    store_entity: &Entity<DownloaderStore>,
    fields: &SettingsFieldInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let st = &s.settings;
    let default_dir = st.default_save_dir.clone();
    let conns = st.default_max_connections;
    let limiter_on = st.speed_limiter_enabled;
    let proxy_mode = st.proxy.mode;
    let proxy_proto = st.proxy.protocol;
    let dup = st.duplicate_url_policy;
    let insecure_tls = st.allow_insecure_tls;
    let bw_enabled = s.settings_inputs.bw_enabled;
    let bw_days = s.settings_inputs.bw_days;
    let site_rules = st.site_rules.clone();

    let dup_lbl = match dup {
        DuplicateUrlPolicy::AutoRename => "AutoRename",
        DuplicateUrlPolicy::Skip => "Skip",
        DuplicateUrlPolicy::ResumeExisting => "ResumeExisting",
        DuplicateUrlPolicy::Overwrite => "Overwrite",
        DuplicateUrlPolicy::Prompt => "Prompt",
    };
    let day_labels = if vi {
        ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
    } else {
        ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
    };

    let st_dir = store_entity.clone();
    let st_dup = store_entity.clone();
    let st_lim = store_entity.clone();
    let st_tls = store_entity.clone();
    let st_bw = store_entity.clone();
    let st_add_sr = store_entity.clone();
    let inp_sd = fields.site_domain.clone();
    let inp_su = fields.site_user.clone();
    let inp_sp = fields.site_pass.clone();

    div()
        .flex()
        .flex_col()
        .gap_3()
        // 1. 32-Stream Engine & Network Timeouts
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    if vi {
                        "ĐỘNG CƠ 32 LUỒNG, BĂNG THÔNG & THỜI GIAN CHỜ"
                    } else {
                        "32-STREAM ENGINE, SPEED CAP & TIMEOUTS"
                    },
                ))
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
                                .child(truncate_middle(&default_dir, 56)),
                        )
                        .child(
                            Button::new("eng-dir")
                                .label(if vi { "Chọn thư mục lưu" } else { "Browse Save Dir" })
                                .on_click(move |_, _, cx| {
                                    st_dir
                                        .read(cx)
                                        .pick_folder_async(FolderPickTarget::SettingsDefaultDir);
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Số luồng/chunks:" } else { "Threads/Chunks:" }),
                        )
                        .children([4u16, 8, 16, 32].into_iter().enumerate().map(|(i, c)| {
                            let se = store_entity.clone();
                            let mut b = Button::new(("eng-c", i)).label(format!("{c}x"));
                            if conns == c {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                se.update(cx, |s, cx| {
                                    s.settings.default_max_connections = c;
                                    cx.notify();
                                });
                            })
                        }))
                        .child(
                            Button::new("eng-dup")
                                .label(format!(
                                    "{}: {dup_lbl}",
                                    if vi { "Trùng URL" } else { "Duplicate" }
                                ))
                                .on_click(move |_, _, cx| {
                                    st_dup.update(cx, |s, cx| s.cycle_duplicate_policy(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child({
                            let mut b = Button::new("eng-lim").label(if limiter_on {
                                if vi {
                                    "✓ Giới hạn tốc độ: BẬT"
                                } else {
                                    "✓ Speed Cap: ON"
                                }
                            } else if vi {
                                "Giới hạn tốc độ: TẮT"
                            } else {
                                "Speed Cap: OFF"
                            });
                            if limiter_on {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_lim.update(cx, |s, cx| {
                                    s.settings.speed_limiter_enabled =
                                        !s.settings.speed_limiter_enabled;
                                    cx.notify();
                                });
                            })
                        })
                        .child(div().text_xs().text_color(t.text_muted).child("MB/s:"))
                        .child(div().w(px(76.0)).child(Input::new(&fields.global_limit)))
                        .child(div().text_xs().text_color(t.text_muted).child("Min Split MB:"))
                        .child(div().w(px(64.0)).child(Input::new(&fields.min_split_mb)))
                        .child(div().text_xs().text_color(t.text_muted).child("Retries:"))
                        .child(div().w(px(58.0)).child(Input::new(&fields.retries)))
                        .child(div().text_xs().text_color(t.text_muted).child("Conn(s):"))
                        .child(div().w(px(58.0)).child(Input::new(&fields.connect_timeout)))
                        .child(div().text_xs().text_color(t.text_muted).child("Read(s):"))
                        .child(div().w(px(58.0)).child(Input::new(&fields.read_timeout))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("User-Agent:"),
                        )
                        .child(div().flex_1().min_w_0().child(Input::new(&fields.default_ua)))
                        .child({
                            let mut b = Button::new("eng-tls").label(if insecure_tls {
                                "✓ Insecure TLS: ON"
                            } else {
                                "Insecure TLS: OFF"
                            });
                            if insecure_tls {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_tls.update(cx, |s, cx| {
                                    s.settings.allow_insecure_tls = !s.settings.allow_insecure_tls;
                                    cx.notify();
                                });
                            })
                        }),
                ),
        )
        // 2. Bandwidth Schedule Card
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
                                "LỊCH GIỚI HẠN BĂNG THÔNG THEO KHUNG GIỜ"
                            } else {
                                "BANDWIDTH SCHEDULE (TIME-WINDOW THROTTLE)"
                            },
                        ))
                        .child({
                            let mut b = Button::new("bw-tog").label(if bw_enabled {
                                if vi { "✓ Đang bật lịch" } else { "✓ Schedule ON" }
                            } else if vi {
                                "Lịch băng thông: TẮT"
                            } else {
                                "Bandwidth Schedule: OFF"
                            });
                            if bw_enabled {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_bw.update(cx, |s, cx| {
                                    s.settings_inputs.bw_enabled = !s.settings_inputs.bw_enabled;
                                    cx.notify();
                                });
                            })
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Từ (HH:MM):" } else { "Start:" }),
                        )
                        .child(div().w(px(80.0)).child(Input::new(&fields.bw_start)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Đến (HH:MM):" } else { "Stop:" }),
                        )
                        .child(div().w(px(80.0)).child(Input::new(&fields.bw_stop)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Giới hạn (MB/s):" } else { "Cap (MB/s):" }),
                        )
                        .child(div().w(px(80.0)).child(Input::new(&fields.bw_limit))),
                )
                .child(div().flex().flex_wrap().gap_1p5().children(
                    day_labels.into_iter().enumerate().map(|(idx, lbl)| {
                        let on = bw_days[idx];
                        let se = store_entity.clone();
                        let mut b = Button::new(("bw-day", idx)).small().label(lbl);
                        if on {
                            b = b.primary();
                        }
                        b.on_click(move |_, _, cx| {
                            se.update(cx, |s, cx| {
                                s.settings_inputs.bw_days[idx] = !s.settings_inputs.bw_days[idx];
                                cx.notify();
                            });
                        })
                    }),
                )),
        )
        // 3. Proxy Settings Card (Host, Port, Auth DPAPI, Bypass)
        .child(
            aether_card(&t)
                .child(telemetry_label(&t, "PROXY (HTTP / HTTPS / SOCKS5 · WIN32 DPAPI)"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .children(
                            [
                                (ProxyMode::None, "None"),
                                (ProxyMode::System, "System"),
                                (ProxyMode::Manual, "Manual"),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (m, lbl))| {
                                let se = store_entity.clone();
                                let mut b = Button::new(("px-m", i)).label(lbl);
                                if proxy_mode == m {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    se.update(cx, |s, cx| s.cycle_proxy_mode(m, cx));
                                })
                            }),
                        )
                        .children(
                            [
                                (ProxyProtocol::Http, "HTTP"),
                                (ProxyProtocol::Https, "HTTPS"),
                                (ProxyProtocol::Socks5, "SOCKS5"),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (p, lbl))| {
                                let se = store_entity.clone();
                                let mut b = Button::new(("px-p", i)).label(lbl);
                                if proxy_proto == p {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    se.update(cx, |s, cx| s.set_proxy_protocol(p, cx));
                                })
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&fields.proxy_host)))
                        .child(div().w(px(100.0)).child(Input::new(&fields.proxy_port))),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&fields.proxy_user)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&fields.proxy_pass).mask_toggle()),
                        ),
                )
                .child(Input::new(&fields.proxy_bypass)),
        )
        // 4. Site Rules Credential Vault (DPAPI Encrypted)
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    if vi {
                        "QUY TẮC TÊN MIỀN & XÁC THỰC SITE RULES (WIN32 DPAPI)"
                    } else {
                        "PER-DOMAIN SITE RULES & CREDENTIALS VAULT (WIN32 DPAPI)"
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&fields.site_domain)))
                        .child(div().w(px(140.0)).child(Input::new(&fields.site_user)))
                        .child(
                            div()
                                .w(px(140.0))
                                .child(Input::new(&fields.site_pass).mask_toggle()),
                        )
                        .child(
                            Button::new("sr-add")
                                .primary()
                                .label(if vi { "+ Thêm" } else { "+ Add" })
                                .on_click(move |_, _, cx| {
                                    let d = inp_sd.read(cx).value().to_string();
                                    let u = inp_su.read(cx).value().to_string();
                                    let p = inp_sp.read(cx).value().to_string();
                                    st_add_sr.update(cx, |s, cx| s.add_site_rule(d, u, p, cx));
                                }),
                        ),
                )
                .children(if site_rules.is_empty() {
                    vec![
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(if vi {
                                "Chưa có quy tắc tên miền nào. Mật khẩu được mã hóa bằng Windows DPAPI."
                            } else {
                                "No site rules configured yet. Credentials are protected with Windows DPAPI."
                            })
                            .into_any_element(),
                    ]
                } else {
                    site_rules
                        .into_iter()
                        .enumerate()
                        .map(|(idx, rule)| {
                            let se = store_entity.clone();
                            div()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(7.0))
                                .bg(t.inset_bg)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_xs()
                                        .child(format!(
                                            "{}  ·  user: {}",
                                            rule.domain_pattern,
                                            rule.username.as_deref().unwrap_or("—")
                                        )),
                                )
                                .child(
                                    Button::new(("sr-del", idx))
                                        .xsmall()
                                        .danger()
                                        .label("×")
                                        .on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| s.remove_site_rule(idx, cx));
                                        }),
                                )
                                .into_any_element()
                        })
                        .collect()
                }),
        )
}

fn render_categories_tab(
    store_entity: &Entity<DownloaderStore>,
    fields: &SettingsFieldInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let rules = s.settings.category_rules.clone();

    aether_card(&t)
        .child(telemetry_label(
            &t,
            if vi {
                "PHÂN LOẠI TỰ ĐỘNG (CHỈNH SỬA ĐUÔI TỆP & THƯ MỤC LƯU)"
            } else {
                "SMART CATEGORY RULES (EDIT EXTENSIONS & SAVE PATHS)"
            },
        ))
        .children(rules.into_iter().enumerate().map(|(i, rule)| {
            let cat = rule.category;
            let se = store_entity.clone();
            let ext_input = fields
                .cat_exts
                .iter()
                .find(|(c, _)| *c == cat)
                .map(|(_, inp)| inp.clone());
            div()
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .bg(t.inset_bg)
                .border_1()
                .border_color(t.divider)
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_semibold()
                                .text_xs()
                                .child(category_label(cat, vi)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(truncate_middle(&rule.save_dir, 52)),
                        )
                        .child(
                            Button::new(("cat-dir", i))
                                .small()
                                .label(if vi { "Đổi thư mục" } else { "Change Dir" })
                                .on_click(move |_, _, cx| {
                                    se.read(cx)
                                        .pick_folder_async(FolderPickTarget::SettingsCategory(cat));
                                }),
                        ),
                )
                .child(if let Some(ref inp) = ext_input {
                    Input::new(inp).into_any_element()
                } else {
                    div()
                        .font_family(FONT_MONO)
                        .text_xs()
                        .text_color(t.accent_text)
                        .child(rule.extensions.join(", "))
                        .into_any_element()
                })
        }))
}

fn render_media_tab(store_entity: &Entity<DownloaderStore>, cx: &App) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let bin = s.bin_status.clone();
    let inst_yt = s.media.installing_ytdlp;
    let inst_ff = s.media.installing_ffmpeg;
    let bi_default = s.media.bilingual_srt_enabled;
    let custom_yt = s.settings.ytdlp_path.clone();
    let custom_ff = s.settings.ffmpeg_path.clone();

    let st_yt = store_entity.clone();
    let st_yt_b = store_entity.clone();
    let st_yt_c = store_entity.clone();
    let st_ff = store_entity.clone();
    let st_ff_b = store_entity.clone();
    let st_ff_c = store_entity.clone();
    let st_bi = store_entity.clone();
    let yt_ok = bin.ytdlp_available;
    let ff_ok = bin.ffmpeg_available;

    aether_card(&t)
        .child(telemetry_label(
            &t,
            "FFMPEG / YT-DLP / HLS / BILINGUAL SRT DEFAULTS",
        ))
        .child(
            div()
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .bg(t.inset_bg)
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_xs().font_semibold().child("yt-dlp Binary Engine"))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(
                                    custom_yt
                                        .clone()
                                        .or(bin.ytdlp_path)
                                        .unwrap_or_else(|| "Not installed yet".into()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("sm-yt-br")
                                .small()
                                .label(if vi { "Chọn .exe…" } else { "Browse…" })
                                .on_click(move |_, _, cx| {
                                    st_yt_b
                                        .read(cx)
                                        .pick_binary_async(FolderPickTarget::SettingsYtDlpPath);
                                }),
                        )
                        .child(if custom_yt.is_some() {
                            Button::new("sm-yt-clr")
                                .small()
                                .label("Reset")
                                .on_click(move |_, _, cx| {
                                    st_yt_c.update(cx, |s, cx| {
                                        s.settings.ytdlp_path = None;
                                        s.save_settings(cx);
                                    });
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("sm-yt")
                                .primary()
                                .disabled(inst_yt)
                                .label(if inst_yt {
                                    "…"
                                } else if yt_ok {
                                    "Update yt-dlp"
                                } else {
                                    "1-Click Install yt-dlp"
                                })
                                .on_click(move |_, _, cx| {
                                    st_yt.update(cx, |s, cx| s.install_ytdlp(yt_ok, cx));
                                }),
                        ),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .bg(t.inset_bg)
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_xs().font_semibold().child("FFmpeg Muxer (SHA-256)"))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(
                                    custom_ff
                                        .clone()
                                        .or(bin.ffmpeg_path)
                                        .unwrap_or_else(|| "Not installed yet".into()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("sm-ff-br")
                                .small()
                                .label(if vi { "Chọn .exe…" } else { "Browse…" })
                                .on_click(move |_, _, cx| {
                                    st_ff_b
                                        .read(cx)
                                        .pick_binary_async(FolderPickTarget::SettingsFfmpegPath);
                                }),
                        )
                        .child(if custom_ff.is_some() {
                            Button::new("sm-ff-clr")
                                .small()
                                .label("Reset")
                                .on_click(move |_, _, cx| {
                                    st_ff_c.update(cx, |s, cx| {
                                        s.settings.ffmpeg_path = None;
                                        s.save_settings(cx);
                                    });
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("sm-ff")
                                .primary()
                                .disabled(inst_ff)
                                .label(if inst_ff {
                                    "…"
                                } else if ff_ok {
                                    "Reinstall / Update FFmpeg"
                                } else {
                                    "1-Click Install FFmpeg"
                                })
                                .on_click(move |_, _, cx| {
                                    st_ff.update(cx, |s, cx| s.install_ffmpeg(cx));
                                }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child({
                    let mut b = Button::new("sm-bi").label(if bi_default {
                        if vi {
                            "✓ Mặc định ghép Phụ đề Song ngữ SRT: BẬT"
                        } else {
                            "✓ Default Bilingual SRT Merge: ON"
                        }
                    } else if vi {
                        "Mặc định Phụ đề Song ngữ SRT: TẮT"
                    } else {
                        "Default Bilingual SRT: OFF"
                    });
                    if bi_default {
                        b = b.primary();
                    }
                    b.on_click(move |_, _, cx| {
                        st_bi.update(cx, |s, cx| {
                            s.media.bilingual_srt_enabled = !s.media.bilingual_srt_enabled;
                            cx.notify();
                        });
                    })
                })
                .child(aether_pill(
                    &t,
                    if vi {
                        "HLS PNG-TS Unwrapper: Tự động ✓"
                    } else {
                        "HLS PNG-TS Unwrapper: Automatic ✓"
                    },
                    PillTone::Neutral,
                )),
        )
}

fn render_extension_tab(
    store_entity: &Entity<DownloaderStore>,
    fields: &SettingsFieldInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let rpc = s.rpc_status.clone();
    let port = rpc.bound_port.unwrap_or(rpc.configured_port);
    let token = s.settings.rpc_token.clone();
    let masked = truncate_middle(&token, 30);
    let st = &s.settings;
    let skip_cap = st.skip_capture_dialog;
    let standalone_cap = st.standalone_capture_window;
    let clip_pop = st.clipboard_popup_enabled;
    let auto_open_tx = st.auto_open_transfer_window_manual;
    let auto_close_tx = st.auto_close_transfer_on_complete;
    let rpc_events = s.rpc_events.clone();

    let st_cp = store_entity.clone();
    let tok_cp = token.clone();
    let st_regen = store_entity.clone();
    let st_dir = store_entity.clone();
    let st_skip = store_entity.clone();
    let st_sc = store_entity.clone();
    let st_cp_pop = store_entity.clone();
    let st_aotx = store_entity.clone();
    let st_actx = store_entity.clone();

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    "CHROME / EDGE / FIREFOX MV3 EXTENSION RPC HUB",
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(aether_pill(
                            &t,
                            if rpc.running {
                                format!("ONLINE · 127.0.0.1:{port}")
                            } else {
                                format!("OFFLINE · :{port}")
                            },
                            if rpc.running {
                                PillTone::Ok
                            } else {
                                PillTone::Danger
                            },
                        ))
                        .child(div().text_xs().text_color(t.text_muted).child("RPC Port:"))
                        .child(div().w(px(86.0)).child(Input::new(&fields.rpc_port)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Ngưỡng tự bắt (MB):" } else { "Auto-Capture Min (MB):" }),
                        )
                        .child(div().w(px(74.0)).child(Input::new(&fields.auto_capture_mb))),
                )
                // Prominent RPC bind/port conflict diagnostic banner
                .child(if let Some(ref err) = rpc.error {
                    div()
                        .p_2p5()
                        .rounded(px(8.0))
                        .bg(t.danger_bg)
                        .border_1()
                        .border_color(t.danger)
                        .text_xs()
                        .text_color(t.danger)
                        .child(if vi {
                            format!(
                                "Lỗi mở cổng RPC :{port} ({err}). Hãy đổi cổng RPC khác ở trên và nhấn 'Lưu tất cả cài đặt'."
                            )
                        } else {
                            format!(
                                "Failed to bind RPC port :{port} ({err}). Change the RPC port above and click 'Save Settings'."
                            )
                        })
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(px(8.0))
                        .bg(t.inset_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_xs()
                                .child(format!("X-Min-Token: {masked}")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1p5()
                                .child(
                                    Button::new("ext-cp")
                                        .primary()
                                        .label(if vi { "Chép Token" } else { "Copy Token" })
                                        .on_click(move |_, _, cx| {
                                            st_cp.update(cx, |s, cx| {
                                                s.copy_to_clipboard(&tok_cp, "X-Min-Token", cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("ext-regen")
                                        .label(if vi { "Tạo lại 256-bit" } else { "Regenerate" })
                                        .on_click(move |_, _, cx| {
                                            st_regen
                                                .update(cx, |s, cx| s.regenerate_rpc_token(cx));
                                        }),
                                )
                                .child(
                                    Button::new("ext-dir")
                                        .label(if vi {
                                            "Mở thư mục Extension"
                                        } else {
                                            "Open Folder"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_dir
                                                .update(cx, |s, cx| s.open_extension_folder(cx));
                                        }),
                                ),
                        ),
                )
                // Capture & Transfer Workflow Switches
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .child(toggle_pill(
                            "ext-skip-cap",
                            if vi {
                                "Bỏ qua hộp thoại Bắt link (Tải ngay)"
                            } else {
                                "Skip Capture Dialog (Quick Start)"
                            },
                            skip_cap,
                            move |_, _, cx| {
                                st_skip.update(cx, |s, cx| {
                                    s.settings.skip_capture_dialog =
                                        !s.settings.skip_capture_dialog;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "ext-std-cap",
                            if vi {
                                "Cửa sổ Bắt link độc lập"
                            } else {
                                "Standalone Capture Window"
                            },
                            standalone_cap,
                            move |_, _, cx| {
                                st_sc.update(cx, |s, cx| {
                                    s.settings.standalone_capture_window =
                                        !s.settings.standalone_capture_window;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "ext-clip-pop",
                            if vi {
                                "Hiện popup khi bắt Clipboard"
                            } else {
                                "Show Popup on Clipboard URL"
                            },
                            clip_pop,
                            move |_, _, cx| {
                                st_cp_pop.update(cx, |s, cx| {
                                    s.settings.clipboard_popup_enabled =
                                        !s.settings.clipboard_popup_enabled;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "ext-open-tx",
                            if vi {
                                "Tự mở Transfer Window khi tải"
                            } else {
                                "Auto-Open Transfer Window"
                            },
                            auto_open_tx,
                            move |_, _, cx| {
                                st_aotx.update(cx, |s, cx| {
                                    s.settings.auto_open_transfer_window_manual =
                                        !s.settings.auto_open_transfer_window_manual;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "ext-close-tx",
                            if vi {
                                "Tự đóng Transfer Window khi xong"
                            } else {
                                "Auto-Close Transfer on Complete"
                            },
                            auto_close_tx,
                            move |_, _, cx| {
                                st_actx.update(cx, |s, cx| {
                                    s.settings.auto_close_transfer_on_complete =
                                        !s.settings.auto_close_transfer_on_complete;
                                    cx.notify();
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .p_3()
                        .rounded(px(8.0))
                        .bg(t.inset_bg)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_semibold()
                                .text_xs()
                                .child(if vi {
                                    "Hướng dẫn cài Extension MV3 (Chrome / Edge / Firefox):"
                                } else {
                                    "MV3 Extension Quick Install Guide (Chrome / Edge / Firefox):"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(if vi {
                                    "1. Chrome/Edge: mở chrome://extensions → bật Developer Mode → Load unpacked → chọn thư mục browser-extension.\n2. Firefox: mở about:debugging#/runtime/this-firefox → Load Temporary Add-on → chọn browser-extension-firefox/manifest.json.\n3. Nhấn 'Chép Token' ở trên và dán vào tab Cài đặt của Extension Popup (3 Tab: Bắt Media / Đang tải / Cài đặt)."
                                } else {
                                    "1. Chrome/Edge: open chrome://extensions → enable Developer Mode → Load unpacked → pick browser-extension.\n2. Firefox: open about:debugging#/runtime/this-firefox → Load Temporary Add-on → pick browser-extension-firefox/manifest.json.\n3. Click 'Copy Token' above and paste into the MV3 Extension Settings tab."
                                }),
                        ),
                ),
        )
        // Live RPC & Intercept Activity Feed
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    if vi {
                        "NHẬT KÝ SỰ KIỆN RPC & BẮT LINK THỜI GIAN THỰC"
                    } else {
                        "LIVE RPC & INTERCEPT ACTIVITY FEED"
                    },
                ))
                .children(if rpc_events.is_empty() {
                    vec![
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(if vi {
                                "Chưa có sự kiện RPC nào được ghi nhận."
                            } else {
                                "No RPC events recorded yet."
                            })
                            .into_any_element(),
                    ]
                } else {
                    rpc_events
                        .into_iter()
                        .rev()
                        .take(10)
                        .map(|ev| {
                            div()
                                .px_2()
                                .py_1()
                                .rounded(px(5.0))
                                .bg(t.inset_bg)
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .child(truncate_end(&ev, 96))
                                .into_any_element()
                        })
                        .collect()
                }),
        )
}

fn render_system_tab(store_entity: &Entity<DownloaderStore>, cx: &App) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let cur_mode = s.theme_mode;
    let cur_pref = s.backdrop_pref;
    let st = &s.settings;
    let clip_mon = st.clipboard_monitor_enabled;
    let start_min = st.start_minimized_to_tray;
    let close_tray = st.close_to_tray;
    let launch_win = st.launch_at_startup;
    let auto_ext = st.auto_extract_archives;
    let av_scan = st.antivirus_scan_enabled;
    let auto_upd = st.auto_check_updates;
    let notif_on = st.notifications_enabled;
    let sound_on = st.completion_sound_enabled;
    let mini_on = st.show_mini_widget;
    let upd_checking = s.update_checking;
    let upd_installing = s.update_installing;
    let upd_prog = s.update_progress.clone();
    let upd_label = if let Some(ref info) = s.update_info {
        if info.available {
            format!(
                "v{} → v{} (Ed25519 Signed)",
                info.current_version,
                info.latest_version.as_deref().unwrap_or("new")
            )
        } else {
            format!("v{} · Latest verified", info.current_version)
        }
    } else if let Some(ref err) = s.update_error {
        err.clone()
    } else {
        format!("v{} · Ed25519 / SHA-256 Auto-Updater", env!("CARGO_PKG_VERSION"))
    };

    let st_lang = store_entity.clone();
    let st_clip = store_entity.clone();
    let st_min = store_entity.clone();
    let st_close = store_entity.clone();
    let st_win = store_entity.clone();
    let st_ext = store_entity.clone();
    let st_av = store_entity.clone();
    let st_aupd = store_entity.clone();
    let st_notif = store_entity.clone();
    let st_snd = store_entity.clone();
    let st_mini = store_entity.clone();
    let st_bk = store_entity.clone();
    let st_vac = store_entity.clone();
    let st_orp = store_entity.clone();
    let st_nt = store_entity.clone();
    let st_chk = store_entity.clone();
    let st_mod = store_entity.clone();

    div()
        .flex()
        .flex_col()
        .gap_3()
        // Theme & Win11 Backdrops + VI/EN
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    if vi {
                        "GIAO DIỆN MINDESIGN V4 (5 THEMEMODE · 3 WIN11 BACKDROP · VI/EN)"
                    } else {
                        "MINDESIGN V4 APPEARANCE (5 THEMEMODES · 3 WIN11 BACKDROPS · VI/EN)"
                    },
                ))
                .child(div().flex().flex_wrap().gap_1p5().children(
                    ThemeMode::ALL.into_iter().enumerate().map(|(i, m)| {
                        let se = store_entity.clone();
                        let mut b = Button::new(("sys-tm", i)).label(m.short_label());
                        if cur_mode == m {
                            b = b.primary();
                        }
                        b.on_click(move |_, win, cx| {
                            se.update(cx, |s, cx| {
                                s.theme_mode = m;
                                s.sync_window_backdrop(win, cx);
                            });
                        })
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .children(
                            [
                                BackdropPreference::Win11Acrylic,
                                BackdropPreference::Win11Mica,
                                BackdropPreference::ClearGlass,
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let se = store_entity.clone();
                                let mut b = Button::new(("sys-bd", i)).label(p.label(vi));
                                if cur_pref == p {
                                    b = b.primary();
                                }
                                b.on_click(move |_, win, cx| {
                                    se.update(cx, |s, cx| {
                                        s.backdrop_pref = p;
                                        s.sync_window_backdrop(win, cx);
                                    });
                                })
                            }),
                        )
                        .child(
                            Button::new("sys-lang")
                                .label(if vi {
                                    "Ngôn ngữ: Tiếng Việt (VI)"
                                } else {
                                    "Language: English (EN)"
                                })
                                .on_click(move |_, _, cx| {
                                    st_lang.update(cx, |s, cx| {
                                        s.is_vi = !s.is_vi;
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
        // Clipboard Monitor, Tray, Startup, Notifications & Security Switches
        .child(
            aether_card(&t)
                .child(telemetry_label(
                    &t,
                    if vi {
                        "CLIPBOARD MONITOR, SYSTEM TRAY, THÔNG BÁO & BẢO MẬT"
                    } else {
                        "CLIPBOARD MONITOR, SYSTEM TRAY, NOTIFICATIONS & SECURITY"
                    },
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .child(toggle_pill(
                            "sys-clip",
                            if vi { "Theo dõi Clipboard" } else { "Clipboard Monitor" },
                            clip_mon,
                            move |_, _, cx| {
                                st_clip.update(cx, |s, cx| {
                                    s.settings.clipboard_monitor_enabled =
                                        !s.settings.clipboard_monitor_enabled;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-min",
                            if vi { "Khởi động ẩn vào Tray" } else { "Start Minimized to Tray" },
                            start_min,
                            move |_, _, cx| {
                                st_min.update(cx, |s, cx| {
                                    s.settings.start_minimized_to_tray =
                                        !s.settings.start_minimized_to_tray;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-close",
                            if vi { "Thu xuống Tray khi đóng" } else { "Close to Tray" },
                            close_tray,
                            move |_, _, cx| {
                                st_close.update(cx, |s, cx| {
                                    s.settings.close_to_tray = !s.settings.close_to_tray;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-win",
                            if vi { "Chạy cùng Windows" } else { "Launch at Startup" },
                            launch_win,
                            move |_, _, cx| {
                                st_win.update(cx, |s, cx| {
                                    s.settings.launch_at_startup = !s.settings.launch_at_startup;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-ext",
                            if vi { "Tự giải nén .ZIP" } else { "Auto-Extract ZIP" },
                            auto_ext,
                            move |_, _, cx| {
                                st_ext.update(cx, |s, cx| {
                                    s.settings.auto_extract_archives =
                                        !s.settings.auto_extract_archives;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-av",
                            "Windows Defender",
                            av_scan,
                            move |_, _, cx| {
                                st_av.update(cx, |s, cx| {
                                    s.settings.antivirus_scan_enabled =
                                        !s.settings.antivirus_scan_enabled;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-aupd",
                            if vi { "Tự kiểm tra cập nhật" } else { "Auto Check Updates" },
                            auto_upd,
                            move |_, _, cx| {
                                st_aupd.update(cx, |s, cx| {
                                    s.settings.auto_check_updates =
                                        !s.settings.auto_check_updates;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-notif",
                            if vi { "Thông báo Windows Toast" } else { "Windows Notifications" },
                            notif_on,
                            move |_, _, cx| {
                                st_notif.update(cx, |s, cx| {
                                    s.settings.notifications_enabled =
                                        !s.settings.notifications_enabled;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-snd",
                            if vi { "Âm thanh khi hoàn tất" } else { "Completion Sound" },
                            sound_on,
                            move |_, _, cx| {
                                st_snd.update(cx, |s, cx| {
                                    s.settings.completion_sound_enabled =
                                        !s.settings.completion_sound_enabled;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_pill(
                            "sys-mini",
                            if vi { "Tự mở Dropzone nổi" } else { "Show Dropzone Widget" },
                            mini_on,
                            move |_, _, cx| {
                                st_mini.update(cx, |s, cx| {
                                    s.settings.show_mini_widget = !s.settings.show_mini_widget;
                                    cx.notify();
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .pt_1()
                        .child(
                            Button::new("sys-bk")
                                .label(if vi { "Sao lưu SQLite .db" } else { "Backup .db" })
                                .on_click(move |_, _, cx| {
                                    st_bk.update(cx, |s, cx| s.backup_db_dialog(cx));
                                }),
                        )
                        .child(Button::new("sys-vac").label("SQLite VACUUM").on_click(
                            move |_, _, cx| {
                                st_vac.update(cx, |s, cx| s.vacuum_db(cx));
                            },
                        ))
                        .child(
                            Button::new("sys-orp")
                                .label(if vi { "Dọn .minpart mồ côi" } else { "Clean Orphans" })
                                .on_click(move |_, _, cx| {
                                    st_orp.update(cx, |s, cx| s.cleanup_orphans(cx));
                                }),
                        )
                        .child(
                            Button::new("sys-nt")
                                .label(if vi {
                                    "Thử thông báo Toast"
                                } else {
                                    "Test Notification"
                                })
                                .on_click(move |_, _, cx| {
                                    st_nt.read(cx).test_notification();
                                }),
                        ),
                ),
        )
        // Ed25519 Auto-Updater Card (`updater_native`)
        .child(
            aether_card(&t)
                .child(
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
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_sm()
                                        .child("Ed25519 Auto-Updater (`updater_native`)"),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child(upd_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1p5()
                                .child(
                                    Button::new("upd-chk")
                                        .disabled(upd_checking)
                                        .label(if upd_checking {
                                            if vi { "Đang kiểm tra…" } else { "Checking…" }
                                        } else if vi {
                                            "Kiểm tra cập nhật"
                                        } else {
                                            "Check Updates"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_chk.update(cx, |s, cx| s.check_for_update(true, cx));
                                        }),
                                )
                                .child(
                                    Button::new("upd-open")
                                        .primary()
                                        .label(if vi {
                                            "Hộp thoại Cập nhật"
                                        } else {
                                            "Update Modal"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_mod.update(cx, |s, cx| {
                                                s.update_modal_open = true;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                .child(if upd_installing {
                    if let Some(p) = upd_prog {
                        aether_progress_bar(&t, (p.percent / 100.0) as f32, 6.0).into_any_element()
                    } else {
                        div().into_any_element()
                    }
                } else {
                    div().into_any_element()
                }),
        )
}

fn toggle_pill(
    id: &'static str,
    label: &str,
    active: bool,
    on_click: impl Fn(
            &minstudio_gpui::gpui_kit::ClickEvent,
            &mut minstudio_gpui::gpui_kit::Window,
            &mut App,
        ) + 'static,
) -> Button {
    let mut b = Button::new(id).label(if active {
        format!("✓ {label}")
    } else {
        label.to_string()
    });
    if active {
        b = b.primary();
    }
    b.on_click(on_click)
}
