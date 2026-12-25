//! All Pro Workstation Modals & Overlays:
//! `AddDownloadModal` (with full Advanced headers/auth/checksum/speed limit),
//! `DuplicatePromptModal`, `RefreshUrlModal`, `DeleteConfirmModal`,
//! `ChecksumModal` (6 algorithms), `UpdateModal` (Ed25519),
//! `CommandPalette (Ctrl+K)` (with task search & keyboard navigation), and `ContextMenu`.

use min_core::models::{
    ChecksumAlgorithm, DownloadCategory, DuplicateUrlPolicy, TaskPostAction, TaskStatus,
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, ThemeMode, aether_card, aether_pill, aether_progress_bar,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
        Styled, Window, div, px,
        component::{
            StyledExt,
            input::{Input, InputState},
        },
    },
};

use crate::store::{
    DeleteConfirmState, DownloaderStore, FilterView, FolderPickTarget,
};
use crate::telemetry::{
    category_label, format_bytes, format_checksum_algo, is_active_status, truncate_end,
    truncate_middle,
};

pub struct AddModalInputs {
    pub url: Entity<InputState>,
    pub file: Entity<InputState>,
    pub speed_limit: Entity<InputState>,
    pub referer: Entity<InputState>,
    pub user_agent: Entity<InputState>,
    pub cookies: Entity<InputState>,
    pub auth_user: Entity<InputState>,
    pub auth_pass: Entity<InputState>,
    pub expected_checksum: Entity<InputState>,
}

pub struct RefreshUrlInputs {
    pub url: Entity<InputState>,
    pub referer: Entity<InputState>,
    pub cookies: Entity<InputState>,
}

pub fn render_add_download_modal(
    store_entity: &Entity<DownloaderStore>,
    inputs: &AddModalInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(form) = s.add_modal.clone() else {
        return div().into_any_element();
    };
    let queues = s.queues.clone();
    let is_edit = form.editing_task_id.is_some();

    let st_close = store_entity.clone();
    let st_probe = store_entity.clone();
    let inp_u_probe = inputs.url.clone();
    let inp_ref_probe = inputs.referer.clone();
    let inp_ua_probe = inputs.user_agent.clone();
    let inp_ck_probe = inputs.cookies.clone();
    let st_dir = store_entity.clone();
    let st_now = store_entity.clone();
    let st_adv = store_entity.clone();
    let st_submit = store_entity.clone();
    let inp_u_sub = inputs.url.clone();
    let inp_f_sub = inputs.file.clone();
    let inp_spd_sub = inputs.speed_limit.clone();
    let inp_ref_sub = inputs.referer.clone();
    let inp_ua_sub = inputs.user_agent.clone();
    let inp_ck_sub = inputs.cookies.clone();
    let inp_au_sub = inputs.auth_user.clone();
    let inp_ap_sub = inputs.auth_pass.clone();
    let inp_chk_sub = inputs.expected_checksum.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(640.0))
                .max_h(px(760.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child(if is_edit {
                                    if vi {
                                        "Chỉnh sửa Thuộc tính Tác vụ"
                                    } else {
                                        "Edit Task Properties"
                                    }
                                } else if vi {
                                    "Thêm Liên kết Tải xuống Mới"
                                } else {
                                    "Add New Download"
                                }),
                        )
                        .child(Button::new("add-x").label("×").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.add_modal = None;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&inputs.url)))
                        .child(
                            Button::new("add-probe")
                                .label(if form.probing {
                                    "…"
                                } else if vi {
                                    "Dò URL"
                                } else {
                                    "Probe"
                                })
                                .on_click(move |_, _, cx| {
                                    let u = inp_u_probe.read(cx).value().to_string();
                                    let r = inp_ref_probe.read(cx).value().to_string();
                                    let ua = inp_ua_probe.read(cx).value().to_string();
                                    let ck = inp_ck_probe.read(cx).value().to_string();
                                    st_probe.update(cx, |s, cx| {
                                        if let Some(ref mut f) = s.add_modal {
                                            f.url = u.clone();
                                            f.referer = r;
                                            f.user_agent = ua;
                                            f.cookies = ck;
                                        }
                                        s.probe_url(u, cx);
                                    });
                                }),
                        ),
                )
                .child(if let Some(ref pr) = form.probe_result {
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(7.0))
                        .bg(t.inset_bg)
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(t.ok)
                        .child(format!(
                            "{} · {} · Free: {}",
                            pr.total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| "Unknown".into()),
                            if pr.resumable {
                                "Range 206 ✓"
                            } else {
                                "Single Stream"
                            },
                            pr.disk_free_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| "—".into())
                        ))
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(80.0))
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Tên tệp:" } else { "File:" }),
                        )
                        .child(div().flex_1().min_w_0().child(Input::new(&inputs.file))),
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
                                .child(truncate_middle(&form.save_dir, 48)),
                        )
                        .child(
                            Button::new("add-dir")
                                .label(if vi { "Chọn thư mục…" } else { "Browse…" })
                                .on_click(move |_, _, cx| {
                                    st_dir.read(cx).pick_folder_async(FolderPickTarget::AddModal);
                                }),
                        ),
                )
                // Category & Connections
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_1p5()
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
                                let se = store_entity.clone();
                                let mut b =
                                    Button::new(("add-cat", i)).label(category_label(cat, vi));
                                if form.category == cat {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    se.update(cx, |s, cx| {
                                        if let Some(ref mut f) = s.add_modal {
                                            f.category = cat;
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
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Số luồng:" } else { "Threads:" }),
                                )
                                .children([1u16, 4, 8, 16, 32].into_iter().enumerate().map(
                                    |(i, c)| {
                                        let se = store_entity.clone();
                                        let mut b =
                                            Button::new(("add-c", i)).label(format!("{c}x"));
                                        if form.max_connections == c {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| {
                                                if let Some(ref mut f) = s.add_modal {
                                                    f.max_connections = c;
                                                }
                                                cx.notify();
                                            });
                                        })
                                    },
                                )),
                        )
                        .child(
                            Button::new("add-adv")
                                .label(if form.show_advanced {
                                    if vi { "Ẩn nâng cao" } else { "Hide Advanced" }
                                } else if vi {
                                    "Nâng cao (Auth / Headers / Checksum)"
                                } else {
                                    "Advanced (Auth / Headers / Checksum)"
                                })
                                .on_click(move |_, _, cx| {
                                    st_adv.update(cx, |s, cx| {
                                        if let Some(ref mut f) = s.add_modal {
                                            f.show_advanced = !f.show_advanced;
                                        }
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(if form.show_advanced {
                    div()
                        .id("add-adv-scroll")
                        .max_h(px(300.0))
                        .overflow_y_scroll()
                        .p_2p5()
                        .rounded(px(8.0))
                        .bg(t.inset_bg)
                        .flex()
                        .flex_col()
                        .gap_2()
                        // Queue Picker (ALL queues, no .take(4) truncation)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_1()
                                .child(div().text_xs().text_color(t.text_muted).child("Queue:"))
                                .child({
                                    let se = store_entity.clone();
                                    let mut b = Button::new("add-qn").small().label("None");
                                    if form.queue_id.is_none() {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        se.update(cx, |s, cx| {
                                            if let Some(ref mut f) = s.add_modal {
                                                f.queue_id = None;
                                            }
                                            cx.notify();
                                        });
                                    })
                                })
                                .children(queues.into_iter().enumerate().map(|(i, q)| {
                                    let se = store_entity.clone();
                                    let qid = q.id.clone();
                                    let sel = form.queue_id.as_deref() == Some(q.id.as_str());
                                    let mut b = Button::new(("add-q", i))
                                        .small()
                                        .label(truncate_end(&q.name, 18));
                                    if sel {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        se.update(cx, |s, cx| {
                                            if let Some(ref mut f) = s.add_modal {
                                                f.queue_id = Some(qid.clone());
                                            }
                                            cx.notify();
                                        });
                                    })
                                })),
                        )
                        // Speed Limit & Post-Action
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
                                        .child(if vi { "Giới hạn (MB/s):" } else { "Limit (MB/s):" }),
                                )
                                .child(div().w(px(86.0)).child(Input::new(&inputs.speed_limit)))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_1()
                                        .children(
                                            [
                                                (TaskPostAction::None, "None"),
                                                (TaskPostAction::AutoExtract, "ZIP"),
                                                (TaskPostAction::DefenderScan, "Defender"),
                                                (TaskPostAction::AutoExtractAndScan, "ZIP+AV"),
                                            ]
                                            .into_iter()
                                            .enumerate()
                                            .map(|(i, (pa, lbl))| {
                                                let se = store_entity.clone();
                                                let mut b =
                                                    Button::new(("add-pa", i)).small().label(lbl);
                                                if form.post_action == pa {
                                                    b = b.primary();
                                                }
                                                b.on_click(move |_, _, cx| {
                                                    se.update(cx, |s, cx| {
                                                        if let Some(ref mut f) = s.add_modal {
                                                            f.post_action = pa;
                                                        }
                                                        cx.notify();
                                                    });
                                                })
                                            }),
                                        ),
                                ),
                        )
                        // Referer & User-Agent
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(div().flex_1().min_w_0().child(Input::new(&inputs.referer)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&inputs.user_agent)),
                                ),
                        )
                        // Cookies
                        .child(Input::new(&inputs.cookies))
                        // Basic Auth User / Password
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    div().flex_1().min_w_0().child(Input::new(&inputs.auth_user)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&inputs.auth_pass).mask_toggle()),
                                ),
                        )
                        // Expected Checksum + Algorithm
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div().flex().flex_wrap().gap_1().children(
                                        [
                                            ChecksumAlgorithm::Sha256,
                                            ChecksumAlgorithm::Md5,
                                            ChecksumAlgorithm::Sha1,
                                            ChecksumAlgorithm::Sha512,
                                            ChecksumAlgorithm::Blake3,
                                            ChecksumAlgorithm::Crc32,
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, algo)| {
                                            let se = store_entity.clone();
                                            let mut b = Button::new(("add-ha", i))
                                                .small()
                                                .label(format_checksum_algo(algo));
                                            if form.checksum_algo == algo {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                se.update(cx, |s, cx| {
                                                    if let Some(ref mut f) = s.add_modal {
                                                        f.checksum_algo = algo;
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                        }),
                                    ),
                                )
                                .child(Input::new(&inputs.expected_checksum)),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Footer Actions
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt_2()
                        .child(if !is_edit {
                            let mut b = Button::new("add-now").label(if form.start_immediately {
                                if vi {
                                    "✓ Tải ngay lập tức"
                                } else {
                                    "✓ Start Immediately"
                                }
                            } else if vi {
                                "Lưu tải sau"
                            } else {
                                "Queue Later"
                            });
                            if form.start_immediately {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_now.update(cx, |s, cx| {
                                    if let Some(ref mut f) = s.add_modal {
                                        f.start_immediately = !f.start_immediately;
                                    }
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("add-go")
                                .primary()
                                .label(if is_edit {
                                    if vi { "Lưu thay đổi" } else { "Save Changes" }
                                } else if vi {
                                    "▶ Bắt đầu tải xuống"
                                } else {
                                    "▶ Start Download"
                                })
                                .on_click(move |_, _, cx| {
                                    let u = inp_u_sub.read(cx).value().to_string();
                                    let fname = inp_f_sub.read(cx).value().to_string();
                                    let spd = inp_spd_sub.read(cx).value().to_string();
                                    let refr = inp_ref_sub.read(cx).value().to_string();
                                    let ua = inp_ua_sub.read(cx).value().to_string();
                                    let ck = inp_ck_sub.read(cx).value().to_string();
                                    let au = inp_au_sub.read(cx).value().to_string();
                                    let ap = inp_ap_sub.read(cx).value().to_string();
                                    let exp = inp_chk_sub.read(cx).value().to_string();
                                    st_submit.update(cx, |s, cx| {
                                        if let Some(ref mut f) = s.add_modal {
                                            f.url = u;
                                            f.file_name = fname;
                                            f.speed_limit_mb_s = spd;
                                            f.referer = refr;
                                            f.user_agent = ua;
                                            f.cookies = ck;
                                            f.auth_user = au;
                                            f.auth_pass = ap;
                                            f.expected_checksum = exp;
                                        }
                                        s.submit_add_modal(cx);
                                    });
                                }),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_duplicate_prompt_modal(
    store_entity: &Entity<DownloaderStore>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(dup) = s.duplicate_modal.clone() else {
        return div().into_any_element();
    };
    let st_res = store_entity.clone();
    let st_ren = store_entity.clone();
    let st_ovw = store_entity.clone();
    let st_can = store_entity.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(470.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.warn)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_base()
                        .text_color(t.warn)
                        .child(if vi {
                            "Phát hiện liên kết trùng lặp"
                        } else {
                            "Duplicate Download URL Detected"
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(if vi {
                            format!(
                                "Tác vụ '{}' đã tồn tại trong danh sách (ID: {}). Chọn cách xử lý:",
                                truncate_end(&dup.file_name, 40),
                                truncate_end(&dup.existing_id, 12)
                            )
                        } else {
                            format!(
                                "Task '{}' already exists (ID: {}). Choose how to proceed:",
                                truncate_end(&dup.file_name, 40),
                                truncate_end(&dup.existing_id, 12)
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_1p5()
                        .pt_2()
                        .child(
                            Button::new("dup-can")
                                .label(if vi { "Hủy" } else { "Cancel" })
                                .on_click(move |_, _, cx| {
                                    st_can.update(cx, |s, cx| s.resolve_duplicate_prompt(None, cx));
                                }),
                        )
                        .child(
                            Button::new("dup-ovw")
                                .danger()
                                .label(if vi { "Ghi đè" } else { "Overwrite" })
                                .on_click(move |_, _, cx| {
                                    st_ovw.update(cx, |s, cx| {
                                        s.resolve_duplicate_prompt(
                                            Some(DuplicateUrlPolicy::Overwrite),
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(
                            Button::new("dup-ren")
                                .label(if vi { "Tự đổi tên" } else { "Auto Rename" })
                                .on_click(move |_, _, cx| {
                                    st_ren.update(cx, |s, cx| {
                                        s.resolve_duplicate_prompt(
                                            Some(DuplicateUrlPolicy::AutoRename),
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(
                            Button::new("dup-res")
                                .primary()
                                .label(if vi { "Tiếp tục tệp cũ" } else { "Resume Existing" })
                                .on_click(move |_, _, cx| {
                                    st_res.update(cx, |s, cx| {
                                        s.resolve_duplicate_prompt(
                                            Some(DuplicateUrlPolicy::ResumeExisting),
                                            cx,
                                        );
                                    });
                                }),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_refresh_url_modal(
    store_entity: &Entity<DownloaderStore>,
    inputs: &RefreshUrlInputs,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(rf) = s.refresh_url_modal.clone() else {
        return div().into_any_element();
    };
    let st_close = store_entity.clone();
    let st_go = store_entity.clone();
    let inp_u = inputs.url.clone();
    let inp_r = inputs.referer.clone();
    let inp_c = inputs.cookies.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(540.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child(if vi {
                                    "Làm mới URL Hết hạn (Refresh Download Link)"
                                } else {
                                    "Refresh Expired Download URL"
                                }),
                        )
                        .child(Button::new("rf-x").label("×").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.refresh_url_modal = None;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_xs()
                        .text_color(t.accent_text)
                        .child(truncate_end(&rf.task_name, 58)),
                )
                .child(Input::new(&inputs.url))
                .child(Input::new(&inputs.referer))
                .child(Input::new(&inputs.cookies))
                .child(
                    div().flex().justify_end().gap_2().pt_2().child(
                        Button::new("rf-go")
                            .primary()
                            .label(if vi {
                                "▶ Cập nhật URL & Tiếp tục tải"
                            } else {
                                "▶ Update URL & Resume"
                            })
                            .on_click(move |_, _, cx| {
                                let u = inp_u.read(cx).value().to_string();
                                let r = inp_r.read(cx).value().to_string();
                                let c = inp_c.read(cx).value().to_string();
                                st_go.update(cx, |s, cx| s.submit_refresh_url(u, r, c, cx));
                            }),
                    ),
                ),
        )
        .into_any_element()
}

pub fn render_delete_confirm_modal(
    store_entity: &Entity<DownloaderStore>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(del) = s.delete_modal.clone() else {
        return div().into_any_element();
    };
    let count = del.task_ids.len();
    let st_tog = store_entity.clone();
    let st_cancel = store_entity.clone();
    let st_ok = store_entity.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(430.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.danger)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_base()
                        .text_color(t.danger)
                        .child(if vi {
                            format!("Xóa {count} tác vụ tải xuống?")
                        } else {
                            format!("Delete {count} download task(s)?")
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(if vi {
                            "Các luồng đang tải sẽ dừng an toàn và dọn tệp tạm .minpart / HLS."
                        } else {
                            "Active transfers will stop cleanly and remove temporary .minpart / HLS files."
                        }),
                )
                .child({
                    let mut b = Button::new("del-disk").label(if del.delete_files {
                        if vi {
                            "☑ Xóa luôn tệp đã tải trên ổ đĩa"
                        } else {
                            "☑ Also delete downloaded file(s) from disk"
                        }
                    } else if vi {
                        "☐ Giữ lại tệp đã tải trên ổ đĩa"
                    } else {
                        "☐ Keep downloaded file(s) on disk"
                    });
                    if del.delete_files {
                        b = b.danger();
                    }
                    b.on_click(move |_, _, cx| {
                        st_tog.update(cx, |s, cx| {
                            if let Some(ref mut d) = s.delete_modal {
                                d.delete_files = !d.delete_files;
                            }
                            cx.notify();
                        });
                    })
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .pt_2()
                        .child(
                            Button::new("del-no")
                                .label(if vi { "Hủy" } else { "Cancel" })
                                .on_click(move |_, _, cx| {
                                    st_cancel.update(cx, |s, cx| {
                                        s.delete_modal = None;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            Button::new("del-yes")
                                .danger()
                                .label(if vi { "Xác nhận xóa" } else { "Confirm Delete" })
                                .on_click(move |_, _, cx| {
                                    st_ok.update(cx, |s, cx| s.confirm_delete(cx));
                                }),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_checksum_modal(
    store_entity: &Entity<DownloaderStore>,
    expected_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(cm) = s.checksum_modal.clone() else {
        return div().into_any_element();
    };
    let st_close = store_entity.clone();
    let st_run = store_entity.clone();
    let inp_run = expected_input.clone();
    let st_cp = store_entity.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(560.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child(if vi {
                                    "Xác thực Toàn vẹn Checksum (SHA-256 / MD5 / BLAKE3)"
                                } else {
                                    "Checksum Integrity Verifier (SHA-256 / MD5 / BLAKE3)"
                                }),
                        )
                        .child(Button::new("chk-x").label("×").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.checksum_modal = None;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_xs()
                        .text_color(t.accent_text)
                        .child(truncate_end(&cm.task_name, 60)),
                )
                .child(div().flex().flex_wrap().gap_1p5().children(
                    [
                        ChecksumAlgorithm::Md5,
                        ChecksumAlgorithm::Sha1,
                        ChecksumAlgorithm::Sha256,
                        ChecksumAlgorithm::Sha512,
                        ChecksumAlgorithm::Blake3,
                        ChecksumAlgorithm::Crc32,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, algo)| {
                        let se = store_entity.clone();
                        let mut b = Button::new(("chk-a", i)).label(format_checksum_algo(algo));
                        if cm.algo == algo {
                            b = b.primary();
                        }
                        b.on_click(move |_, _, cx| {
                            se.update(cx, |s, cx| {
                                if let Some(ref mut c) = s.checksum_modal {
                                    c.algo = algo;
                                }
                                cx.notify();
                            });
                        })
                    }),
                ))
                .child(Input::new(expected_input))
                .child(if let Some(ref res) = cm.result {
                    let (lbl, tone) = match res.matched {
                        Some(true) => (
                            if vi {
                                "KHỚP CHÍNH XÁC 100% ✓"
                            } else {
                                "EXACT MATCH ✓"
                            },
                            PillTone::Ok,
                        ),
                        Some(false) => (
                            if vi {
                                "KHÔNG KHỚP (MISMATCH)!"
                            } else {
                                "MISMATCH!"
                            },
                            PillTone::Danger,
                        ),
                        None => (
                            if vi {
                                "ĐÃ TÍNH MÃ HASH"
                            } else {
                                "HASH COMPUTED"
                            },
                            PillTone::Accent,
                        ),
                    };
                    let comp = res.computed_checksum.clone();
                    div()
                        .p_3()
                        .rounded(px(8.0))
                        .bg(t.inset_bg)
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(aether_pill(&t, lbl, tone))
                                .child(Button::new("chk-cp").label("Copy Hash").on_click(
                                    move |_, _, cx| {
                                        st_cp.update(cx, |s, cx| {
                                            s.copy_to_clipboard(&comp, "Hash", cx);
                                        });
                                    },
                                )),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_primary)
                                .child(res.computed_checksum.clone()),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    div().flex().justify_end().gap_2().pt_2().child(
                        Button::new("chk-go")
                            .primary()
                            .disabled(cm.computing)
                            .label(if cm.computing {
                                if vi { "Đang băm tệp…" } else { "Hashing…" }
                            } else if vi {
                                "Tính & Xác thực"
                            } else {
                                "Compute & Verify"
                            })
                            .on_click(move |_, _, cx| {
                                let exp = inp_run.read(cx).value().to_string();
                                st_run.update(cx, |s, cx| s.run_checksum_verify(exp, cx));
                            }),
                    ),
                ),
        )
        .into_any_element()
}

pub fn render_update_modal(store_entity: &Entity<DownloaderStore>, cx: &App) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let info = s.update_info.clone();
    let checking = s.update_checking;
    let installing = s.update_installing;
    let prog = s.update_progress.clone();
    let err = s.update_error.clone();

    let st_close = store_entity.clone();
    let st_chk = store_entity.clone();
    let st_skip = store_entity.clone();
    let st_rel = store_entity.clone();
    let st_inst = store_entity.clone();

    let has_avail = info.as_ref().is_some_and(|i| i.available);

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(500.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child("MinDownloader Ed25519 Auto-Updater"),
                        )
                        .child(Button::new("upd-x").label("×").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.update_modal_open = false;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_xs()
                        .text_color(t.accent_text)
                        .child(if let Some(ref i) = info {
                            format!(
                                "Current: v{} · Latest: v{}",
                                i.current_version,
                                i.latest_version.as_deref().unwrap_or("—")
                            )
                        } else {
                            format!("Current: v{}", env!("CARGO_PKG_VERSION"))
                        }),
                )
                .child(
                    if let Some(notes) = info.as_ref().and_then(|i| i.release_notes.clone()) {
                        div()
                            .p_3()
                            .rounded(px(8.0))
                            .bg(t.inset_bg)
                            .text_xs()
                            .text_color(t.text_secondary)
                            .child(truncate_end(&notes, 320))
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    },
                )
                .child(if let Some(e) = err {
                    div()
                        .text_xs()
                        .text_color(t.danger)
                        .child(e)
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(if installing {
                    if let Some(p) = prog {
                        aether_progress_bar(&t, (p.percent / 100.0) as f32, 6.0).into_any_element()
                    } else {
                        div().into_any_element()
                    }
                } else {
                    div().into_any_element()
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .pt_2()
                        .child(Button::new("um-rel").label("GitHub Releases").on_click(
                            move |_, _, cx| {
                                st_rel.read(cx).open_release_page();
                            },
                        ))
                        .child(if has_avail {
                            Button::new("um-skip")
                                .disabled(installing)
                                .label(if vi { "Bỏ qua bản này" } else { "Skip Version" })
                                .on_click(move |_, _, cx| {
                                    st_skip.update(cx, |s, cx| s.skip_update(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("um-chk")
                                .disabled(checking || installing)
                                .label(if checking {
                                    "…"
                                } else if vi {
                                    "Kiểm tra lại"
                                } else {
                                    "Check Now"
                                })
                                .on_click(move |_, _, cx| {
                                    st_chk.update(cx, |s, cx| s.check_for_update(true, cx));
                                }),
                        )
                        .child(if has_avail {
                            Button::new("um-inst")
                                .primary()
                                .disabled(installing)
                                .label(if installing {
                                    "Installing…"
                                } else if vi {
                                    "Cài đặt (Ed25519)"
                                } else {
                                    "Install Update"
                                })
                                .on_click(move |_, _, cx| {
                                    st_inst.update(cx, |s, cx| s.install_update(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                ),
        )
        .into_any_element()
}

pub type PaletteAction = Box<
    dyn Fn(
        &mut DownloaderStore,
        &mut Window,
        &mut minstudio_gpui::gpui_kit::Context<DownloaderStore>,
    ),
>;

pub fn build_command_palette_entries(
    s: &DownloaderStore,
    query: &str,
) -> Vec<(String, &'static str, PaletteAction)> {
    let vi = s.is_vi;
    let q = query.trim().to_lowercase();
    let mut cmds: Vec<(String, &'static str, PaletteAction)> = Vec::new();

    for view in FilterView::ALL {
        cmds.push((
            format!("{} · {}", if vi { "Chuyển tới" } else { "Go to" }, view.label(vi)),
            "NAV",
            Box::new(move |s, _win, cx| {
                s.active_view = view;
                s.command_palette_open = false;
                cx.notify();
            }),
        ));
    }
    cmds.push((
        if vi {
            "Thêm liên kết tải xuống mới".into()
        } else {
            "Add New Download URL".into()
        },
        "Ctrl+N",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.open_add_modal(None, cx);
        }),
    ));
    cmds.push((
        if vi {
            "Mở Cửa sổ Bắt link (CaptureWindow)".into()
        } else {
            "Open Capture Link Window".into()
        },
        "WIN",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.request_open_capture_window(None, cx);
        }),
    ));
    cmds.push((
        if vi {
            "Mở Cửa sổ Tải riêng (TransferWindow)".into()
        } else {
            "Open Dedicated Transfer Window".into()
        },
        "WIN",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            if let Some(tid) = s.selected_task().map(|t| t.id.clone()) {
                s.request_open_transfer_window(tid);
            }
            cx.notify();
        }),
    ));
    cmds.push((
        if vi {
            "Bật / Tắt Vùng thả nổi (DropzoneWindow)".into()
        } else {
            "Toggle Floating Dropzone Window".into()
        },
        "WIN",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.request_toggle_dropzone(cx);
        }),
    ));
    cmds.push((
        if vi {
            "Ẩn / Hiện bảng Chi tiết (Inspector)".into()
        } else {
            "Toggle Inspector Panel".into()
        },
        "UI",
        Box::new(|s, _win, cx| {
            s.inspector_open = !s.inspector_open;
            s.command_palette_open = false;
            cx.notify();
        }),
    ));
    cmds.push((
        if vi {
            "Thử lại tất cả tác vụ lỗi (Retry Failed)".into()
        } else {
            "Retry All Failed Downloads".into()
        },
        "RETRY",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.retry_failed_tasks(cx);
        }),
    ));
    cmds.push((
        if vi {
            "Tiếp tục tất cả tác vụ".into()
        } else {
            "Resume All Downloads".into()
        },
        "RUN",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.resume_all(cx);
        }),
    ));
    cmds.push((
        if vi {
            "Tạm dừng / Dừng tất cả tác vụ".into()
        } else {
            "Pause / Stop All Downloads".into()
        },
        "STOP",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.pause_all(cx);
        }),
    ));
    cmds.push((
        if vi {
            "Kiểm tra cập nhật (Ed25519 Auto-Updater)".into()
        } else {
            "Check for Updates (Ed25519)".into()
        },
        "UPD",
        Box::new(|s, _win, cx| {
            s.command_palette_open = false;
            s.check_for_update(true, cx);
        }),
    ));
    for m in ThemeMode::ALL {
        cmds.push((
            format!("Theme: {}", m.short_label()),
            "UI",
            Box::new(move |s, win, cx| {
                s.theme_mode = m;
                s.command_palette_open = false;
                s.sync_window_backdrop(win, cx);
                s.save_settings(cx);
            }),
        ));
    }
    // Live task search entries inside Command Palette
    if !q.is_empty() {
        for tk in &s.real_tasks {
            if tk.file_name.to_lowercase().contains(&q) || tk.url.to_lowercase().contains(&q) {
                let tid = tk.id.clone();
                cmds.push((
                    format!("↓ {}", truncate_end(&tk.file_name, 46)),
                    "TASK",
                    Box::new(move |s, _win, cx| {
                        s.active_view = FilterView::All;
                        s.selected_task_id = Some(tid.clone());
                        s.command_palette_open = false;
                        cx.notify();
                    }),
                ));
            }
        }
    }

    cmds.into_iter()
        .filter(|(lbl, _, _)| q.is_empty() || lbl.to_lowercase().contains(&q))
        .take(12)
        .collect()
}

pub fn render_command_palette_modal(
    store_entity: &Entity<DownloaderStore>,
    cmd_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let query = cmd_input.read(cx).value().to_string();
    let filtered = build_command_palette_entries(s, &query);
    let active_idx = if filtered.is_empty() {
        0
    } else {
        s.command_palette_idx.min(filtered.len() - 1)
    };
    let st_close = store_entity.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(76.0))
        .child(
            aether_card(&t)
                .w(px(540.0))
                .p_4()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child("Command Palette (Ctrl+K · ↑↓ · Enter)"),
                        )
                        .child(Button::new("cp-x").label("Esc").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.command_palette_open = false;
                                cx.notify();
                            });
                        })),
                )
                .child(Input::new(cmd_input))
                .child(div().flex().flex_col().gap_1().children(
                    filtered.into_iter().enumerate().map(|(i, (lbl, badge, act))| {
                        let se = store_entity.clone();
                        let selected = i == active_idx;
                        div()
                            .id(("cp-row", i))
                            .px_3()
                            .py_2()
                            .rounded(px(7.0))
                            .bg(if selected { t.accent_soft } else { t.inset_bg })
                            .border_1()
                            .border_color(if selected {
                                t.accent_border
                            } else {
                                t.divider
                            })
                            .cursor_pointer()
                            .hover(|st| st.bg(t.accent_soft))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .on_click(move |_, win, cx| {
                                se.update(cx, |s, cx| act(s, win, cx));
                            })
                            .child(lbl)
                            .child(aether_pill(&t, badge, PillTone::Accent))
                    }),
                )),
        )
}

pub fn render_context_menu_modal(
    store_entity: &Entity<DownloaderStore>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let Some(tid) = s.context_menu_task_id.clone() else {
        return div().into_any_element();
    };
    let Some(tk) = s.find_task(&tid).cloned() else {
        return div().into_any_element();
    };
    let queues = s.queues.clone();
    let active = is_active_status(tk.status);
    let done = tk.status == TaskStatus::Completed;
    let is_zip = tk.file_name.to_ascii_lowercase().ends_with(".zip");

    let st_close = store_entity.clone();
    let st_r = store_entity.clone();
    let st_p = store_entity.clone();
    let st_rf = store_entity.clone();
    let st_of = store_entity.clone();
    let st_od = store_entity.clone();
    let st_chk = store_entity.clone();
    let st_pop = store_entity.clone();
    let st_prop = store_entity.clone();
    let st_av = store_entity.clone();
    let st_zip = store_entity.clone();
    let st_cp = store_entity.clone();
    let st_del = store_entity.clone();

    let id1 = tid.clone();
    let id2 = tid.clone();
    let id_rf = tid.clone();
    let id3 = tid.clone();
    let id4 = tid.clone();
    let id5 = tid.clone();
    let id6 = tid.clone();
    let tk_prop = tk.clone();
    let id_av = tid.clone();
    let id_zip = tid.clone();
    let url_cp = tk.url.clone();
    let id7 = tid.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.45))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(330.0))
                .p_3p5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xs()
                                .child(truncate_end(&tk.file_name, 28)),
                        )
                        .child(Button::new("ctx-x").label("×").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                cx.notify();
                            });
                        })),
                )
                .child(if !done {
                    Button::new("ctx-res")
                        .primary()
                        .label(if active {
                            if vi { "❚❚ Tạm dừng (Pause)" } else { "❚❚ Pause" }
                        } else if vi {
                            "▶ Tiếp tục (Resume)"
                        } else {
                            "▶ Resume"
                        })
                        .on_click(move |_, _, cx| {
                            st_r.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                if active {
                                    s.pause_task(id1.clone(), cx);
                                } else {
                                    s.resume_task(id1.clone(), cx);
                                }
                            });
                        })
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    Button::new("ctx-stop")
                        .label(if vi { "■ Dừng (Stop)" } else { "■ Stop" })
                        .on_click(move |_, _, cx| {
                            st_p.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.pause_task(id2.clone(), cx);
                            });
                        }),
                )
                .child(if !done {
                    Button::new("ctx-rf")
                        .label(if vi {
                            "↻ Làm mới URL hết hạn (Refresh Link)"
                        } else {
                            "↻ Refresh Expired URL"
                        })
                        .on_click(move |_, _, cx| {
                            st_rf.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.open_refresh_url_modal(id_rf.clone(), cx);
                            });
                        })
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    Button::new("ctx-of")
                        .label(if vi { "Mở tệp (Open File)" } else { "Open File" })
                        .on_click(move |_, _, cx| {
                            st_of.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.open_task_file(id3.clone(), cx);
                            });
                        }),
                )
                .child(
                    Button::new("ctx-od")
                        .label(if vi {
                            "Mở thư mục (Open Folder)"
                        } else {
                            "Open Folder"
                        })
                        .on_click(move |_, _, cx| {
                            st_od.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.open_task_folder(id4.clone(), cx);
                            });
                        }),
                )
                .child(
                    Button::new("ctx-chk")
                        .label("Checksum (SHA-256 / MD5)")
                        .on_click(move |_, _, cx| {
                            st_chk.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.open_checksum_modal(id5.clone(), cx);
                            });
                        }),
                )
                .child(
                    Button::new("ctx-pop")
                        .label(if vi {
                            "Mở Cửa sổ Tải riêng"
                        } else {
                            "Popout Transfer Window"
                        })
                        .on_click(move |_, _, cx| {
                            st_pop.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.request_open_transfer_window(id6.clone());
                                cx.notify();
                            });
                        }),
                )
                .child(
                    Button::new("ctx-prop")
                        .label(if vi {
                            "Thuộc tính (Properties)"
                        } else {
                            "Properties"
                        })
                        .on_click(move |_, _, cx| {
                            st_prop.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.open_edit_task_modal(&tk_prop, cx);
                            });
                        }),
                )
                // Assign Queue Strip
                .child(
                    div()
                        .p_2()
                        .rounded(px(7.0))
                        .bg(t.inset_bg)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(if vi { "Gán hàng đợi:" } else { "Assign Queue:" }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child({
                                    let se = store_entity.clone();
                                    let tid_q = tid.clone();
                                    let mut b = Button::new("ctx-qn").xsmall().label("None");
                                    if tk.queue_id.is_none() {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        se.update(cx, |s, cx| {
                                            s.context_menu_task_id = None;
                                            s.assign_task_to_queue(tid_q.clone(), None, cx);
                                        });
                                    })
                                })
                                .children(queues.into_iter().enumerate().map(|(i, q)| {
                                    let se = store_entity.clone();
                                    let tid_q = tid.clone();
                                    let qid = q.id.clone();
                                    let sel = tk.queue_id.as_deref() == Some(q.id.as_str());
                                    let mut b = Button::new(("ctx-q", i))
                                        .xsmall()
                                        .label(truncate_end(&q.name, 14));
                                    if sel {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        se.update(cx, |s, cx| {
                                            s.context_menu_task_id = None;
                                            s.assign_task_to_queue(
                                                tid_q.clone(),
                                                Some(qid.clone()),
                                                cx,
                                            );
                                        });
                                    })
                                })),
                        ),
                )
                .child(
                    Button::new("ctx-av")
                        .label(if vi {
                            "Quét Windows Defender"
                        } else {
                            "Scan Windows Defender"
                        })
                        .on_click(move |_, _, cx| {
                            st_av.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.scan_task_defender(id_av.clone(), cx);
                            });
                        }),
                )
                .child(if is_zip {
                    Button::new("ctx-zip")
                        .label(if vi {
                            "Giải nén ZIP an toàn"
                        } else {
                            "Safe Extract ZIP"
                        })
                        .on_click(move |_, _, cx| {
                            st_zip.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.extract_task_zip(id_zip.clone(), cx);
                            });
                        })
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    Button::new("ctx-cp")
                        .label(if vi { "Sao chép liên kết" } else { "Copy URL" })
                        .on_click(move |_, _, cx| {
                            st_cp.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.copy_to_clipboard(&url_cp, "URL", cx);
                            });
                        }),
                )
                .child(
                    Button::new("ctx-del")
                        .danger()
                        .label(if vi { "Xóa tác vụ…" } else { "Delete…" })
                        .on_click(move |_, _, cx| {
                            st_del.update(cx, |s, cx| {
                                s.context_menu_task_id = None;
                                s.delete_modal = Some(DeleteConfirmState {
                                    task_ids: vec![id7.clone()],
                                    delete_files: false,
                                });
                                cx.notify();
                            });
                        }),
                ),
        )
        .into_any_element()
}
