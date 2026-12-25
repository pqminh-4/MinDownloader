//! View 5 — Batch Wildcard Downloader (`[01..20]`, `[01-20]`, `[a..z]`, multi-URL list)
//! + Referer/Cookies + Folder & Category Picker + Async `.txt / .ef2 / .json` Import/Export.

use min_core::models::DownloadCategory;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
        Styled, div, px,
        component::{
            StyledExt,
            input::{Input, InputState, Textarea, TextareaState},
        },
    },
};

use crate::store::{DownloaderStore, FolderPickTarget};
use crate::telemetry::{category_label, telemetry_label, truncate_end, truncate_middle};

pub fn render_batch_view(
    store_entity: &Entity<DownloaderStore>,
    batch_pattern_input: &Entity<TextareaState>,
    batch_ref_input: &Entity<InputState>,
    batch_cookie_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let b = &s.batch;
    let items = b.items.clone();
    let selected_count = items.iter().filter(|r| r.selected).count();
    let save_dir = b.save_dir.clone();
    let cat = b.category;
    let start_now = b.start_immediately;

    let st_imp = store_entity.clone();
    let st_exp_txt = store_entity.clone();
    let st_exp_ef2 = store_entity.clone();
    let st_exp_json = store_entity.clone();
    let st_expand = store_entity.clone();
    let inp_expand = batch_pattern_input.clone();
    let inp_ref_exp = batch_ref_input.clone();
    let inp_ck_exp = batch_cookie_input.clone();
    let st_all = store_entity.clone();
    let st_none = store_entity.clone();
    let st_dir = store_entity.clone();
    let st_now = store_entity.clone();
    let st_go = store_entity.clone();
    let inp_pat_go = batch_pattern_input.clone();
    let inp_ref_go = batch_ref_input.clone();
    let inp_ck_go = batch_cookie_input.clone();

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_hidden()
        // Header + Import/Export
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
                                        "Tải hàng loạt & Sinh dãy Wildcard"
                                    } else {
                                        "Batch Multi-URL & Wildcard Generator"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "Hỗ trợ dãy số [01..20], [001-100:2], ký tự [a..z], nhiều dòng URL và nhập/xuất .txt / .ef2 / .json"
                                    } else {
                                        "Supports numeric ranges [01..20], [001-100:2], alpha [a..z], multi-URL lines & .txt / .ef2 / .json"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1p5()
                            .child(
                                Button::new("bat-imp")
                                    .label(if vi { "Nhập .txt/.ef2" } else { "Import" })
                                    .on_click(move |_, _, cx| {
                                        st_imp.update(cx, |s, cx| s.import_links_from_dialog(cx));
                                    }),
                            )
                            .child(Button::new("bat-txt").label("Export .TXT").on_click(
                                move |_, _, cx| {
                                    st_exp_txt
                                        .update(cx, |s, cx| s.export_links_to_dialog("txt", cx));
                                },
                            ))
                            .child(Button::new("bat-ef2").label("Export .EF2").on_click(
                                move |_, _, cx| {
                                    st_exp_ef2
                                        .update(cx, |s, cx| s.export_links_to_dialog("ef2", cx));
                                },
                            ))
                            .child(Button::new("bat-json").label("Export .JSON").on_click(
                                move |_, _, cx| {
                                    st_exp_json
                                        .update(cx, |s, cx| s.export_links_to_dialog("json", cx));
                                },
                            )),
                    ),
            ),
        )
        // Multi-Line Pattern Input + Referer/Cookies + Category Picker
        .child(
            aether_card(&t)
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Textarea::new(batch_pattern_input).h(px(74.0))),
                        )
                        .child(
                            Button::new("bat-expand")
                                .primary()
                                .label(if vi {
                                    "Mở rộng xem trước"
                                } else {
                                    "Expand Preview"
                                })
                                .on_click(move |_, _, cx| {
                                    let pat = inp_expand.read(cx).value().to_string();
                                    let r = inp_ref_exp.read(cx).value().to_string();
                                    let ck = inp_ck_exp.read(cx).value().to_string();
                                    st_expand.update(cx, |s, cx| {
                                        s.batch.referer = r;
                                        s.batch.cookies = ck;
                                        s.expand_batch_preview(pat, cx);
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(batch_ref_input)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(batch_cookie_input)),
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
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Danh mục:" } else { "Category:" }),
                                )
                                .children(
                                    [
                                        DownloadCategory::Compressed,
                                        DownloadCategory::Video,
                                        DownloadCategory::Music,
                                        DownloadCategory::Documents,
                                        DownloadCategory::Programs,
                                        DownloadCategory::Other,
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, c)| {
                                        let st = store_entity.clone();
                                        let mut btn = Button::new(("bat-cat", i))
                                            .label(category_label(c, vi));
                                        if cat == c {
                                            btn = btn.primary();
                                        }
                                        btn.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.batch.category = c;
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
                                .gap_1p5()
                                .child(aether_pill(
                                    &t,
                                    format!("{selected_count}/{}", items.len()),
                                    PillTone::Accent,
                                ))
                                .child(
                                    Button::new("bat-all")
                                        .label(if vi { "Chọn hết" } else { "All" })
                                        .on_click(move |_, _, cx| {
                                            st_all.update(cx, |s, cx| {
                                                for it in &mut s.batch.items {
                                                    it.selected = true;
                                                }
                                                cx.notify();
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("bat-none")
                                        .label(if vi { "Bỏ chọn" } else { "None" })
                                        .on_click(move |_, _, cx| {
                                            st_none.update(cx, |s, cx| {
                                                for it in &mut s.batch.items {
                                                    it.selected = false;
                                                }
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                ),
        )
        // Expanded Preview Checklist
        .child(
            aether_card(&t)
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(telemetry_label(
                    &t,
                    if vi {
                        "DANH SÁCH XEM TRƯỚC ĐÃ MỞ RỘNG"
                    } else {
                        "EXPANDED URL PREVIEW LIST"
                    },
                ))
                .child(
                    div()
                        .id("batch-preview-scroll")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(if items.is_empty() {
                            vec![
                                div()
                                    .p_6()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "Nhập nhiều dòng URL hoặc mẫu [01..20] ở trên rồi nhấn Mở rộng xem trước."
                                    } else {
                                        "Paste multiple URLs or wildcard patterns like [01..20] above, then click Expand Preview."
                                    })
                                    .into_any_element(),
                            ]
                        } else {
                            items
                                .into_iter()
                                .enumerate()
                                .map(|(idx, row)| {
                                    let st = store_entity.clone();
                                    div()
                                        .id(("bat-row", idx))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(7.0))
                                        .cursor_pointer()
                                        .bg(if row.selected {
                                            t.accent_soft
                                        } else {
                                            t.inset_bg
                                        })
                                        .border_1()
                                        .border_color(if row.selected {
                                            t.accent_border
                                        } else {
                                            t.divider
                                        })
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(it) = s.batch.items.get_mut(idx) {
                                                    it.selected = !it.selected;
                                                }
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(if row.selected {
                                                    t.accent_text
                                                } else {
                                                    t.text_muted
                                                })
                                                .child(if row.selected { "☑" } else { "☐" }),
                                        )
                                        .child(
                                            div()
                                                .w(px(210.0))
                                                .flex_shrink_0()
                                                .text_xs()
                                                .font_semibold()
                                                .child(truncate_end(
                                                    &row.item.suggested_file_name,
                                                    30,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(t.text_secondary)
                                                .child(truncate_middle(&row.item.url, 68)),
                                        )
                                        .into_any_element()
                                })
                                .collect()
                        }),
                ),
        )
        // Footer Save Path + Start Batch CTA
        .child(
            aether_card(&t).p_2p5().child(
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
                            .gap_2()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child(truncate_middle(&save_dir, 46)),
                            )
                            .child(
                                Button::new("bat-dir")
                                    .label(if vi { "Chọn thư mục" } else { "Folder" })
                                    .on_click(move |_, _, cx| {
                                        st_dir.read(cx).pick_folder_async(FolderPickTarget::Batch);
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child({
                                let mut b = Button::new("bat-now").label(if start_now {
                                    if vi {
                                        "✓ Tải ngay"
                                    } else {
                                        "✓ Start Immediately"
                                    }
                                } else if vi {
                                    "Lưu hàng chờ"
                                } else {
                                    "Queue Paused"
                                });
                                if start_now {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    st_now.update(cx, |s, cx| {
                                        s.batch.start_immediately = !s.batch.start_immediately;
                                        cx.notify();
                                    });
                                })
                            })
                            .child(
                                Button::new("bat-go")
                                    .primary()
                                    .label(if vi {
                                        format!("▶ Bắt đầu tải hàng loạt ({selected_count})")
                                    } else {
                                        format!("▶ Start Batch ({selected_count})")
                                    })
                                    .on_click(move |_, _, cx| {
                                        let pat = inp_pat_go.read(cx).value().to_string();
                                        let r = inp_ref_go.read(cx).value().to_string();
                                        let ck = inp_ck_go.read(cx).value().to_string();
                                        st_go.update(cx, |s, cx| {
                                            s.batch.referer = r;
                                            s.batch.cookies = ck;
                                            s.submit_batch_selected(Some(pat), cx);
                                        });
                                    }),
                            ),
                    ),
            ),
        )
}
