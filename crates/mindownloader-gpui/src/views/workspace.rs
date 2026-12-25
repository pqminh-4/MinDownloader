//! Main Downloads Workspace Table (sortable columns including Date, per-row checkboxes,
//! right-click Context Menu, inline Quick URL bar, Velocity Azure `RowProgressOverlay`,
//! optional inline search/filter strip, and ONE single bottom `SegmentRibbon`),
//! plus Right Inspector (`286px`: `SpeedometerArc`, 60s `SpeedSparkline`, selected file details
//! with full connection logs, and full-width `Mở Transfer Window riêng` CTA).

use min_core::models::{PostQueueAction, TaskStatus};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill, aether_progress_bar,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
        StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, px, relative,
        component::{
            StyledExt,
            input::{Input, InputState},
        },
    },
};

use crate::store::{DeleteConfirmState, DownloaderStore, FilterView, SortColumn, StatusFilter};
use crate::telemetry::{
    ThroughputStats, category_short_tag, extract_host, format_bytes, format_checksum_algo,
    format_eta, format_integrity_status, format_speed_compact, format_timestamp_short,
    infer_protocol, is_active_status, is_single_stream_or_hls, render_segment_ribbon,
    render_speed_sparkline, render_speedometer_arc, task_progress_ratio, truncate_end,
    truncate_middle,
};

pub fn render_downloads_workspace(
    store_entity: &Entity<DownloaderStore>,
    search_input: &Entity<InputState>,
    quick_url_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;

    let visible: Vec<_> = s.visible_tasks().into_iter().cloned().collect();
    let total_tasks_len = s.real_tasks.len();
    let selected_id = s.selected_task_id.clone();
    let selected_task = s.selected_task().cloned();
    let checked = s.checked_ids.clone();
    let status_filter = s.status_filter;
    let sort_col = s.sort_col;
    let sort_asc = s.sort_asc;
    let search_bar_open = s.search_bar_open
        || !s.search_query.trim().is_empty()
        || status_filter != StatusFilter::All
        || !checked.is_empty();
    let power_cd = s.power_countdown.clone();
    let checked_count = checked.len();
    let quick_probing = s.quick_probing;
    let quick_probe = s.quick_probe_result.clone();
    let all_visible_checked =
        !visible.is_empty() && visible.iter().all(|tk| checked.contains(&tk.id));
    let visible_ids: Vec<String> = visible.iter().map(|tk| tk.id.clone()).collect();
    let queue_names: Vec<(String, String)> = s
        .queues
        .iter()
        .map(|q| (q.id.clone(), q.name.clone()))
        .collect();

    let st_cancel_pwr = store_entity.clone();
    let st_tog_search = store_entity.clone();
    let st_close_search = store_entity.clone();
    let inp_clear = search_input.clone();
    let st_clear_done = store_entity.clone();
    let st_bulk_resume = store_entity.clone();
    let st_bulk_pause = store_entity.clone();
    let st_bulk_del = store_entity.clone();
    let st_chk_all = store_entity.clone();
    let st_q_paste = store_entity.clone();
    let inp_q_paste = quick_url_input.clone();
    let st_q_probe = store_entity.clone();
    let inp_q_probe = quick_url_input.clone();
    let st_q_go = store_entity.clone();
    let inp_q_go = quick_url_input.clone();
    let st_empty_add = store_entity.clone();
    let st_empty_paste = store_entity.clone();
    let st_empty_media = store_entity.clone();

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_2p5()
        .overflow_hidden()
        // Optional 60s Power Countdown Banner
        .child(
            if let Some(pc) = power_cd.filter(|p| !p.cancelled && p.remaining_seconds > 0) {
                let act_lbl = match pc.action {
                    PostQueueAction::Shutdown => {
                        if vi {
                            "TẮT MÁY"
                        } else {
                            "SHUTDOWN"
                        }
                    }
                    PostQueueAction::Sleep => {
                        if vi {
                            "NGỦ ĐÔNG"
                        } else {
                            "SLEEP"
                        }
                    }
                    _ => "ACTION",
                };
                div()
                    .px_3()
                    .py_2()
                    .rounded(px(9.0))
                    .bg(t.warn_bg)
                    .border_1()
                    .border_color(t.warn)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(t.warn)
                            .child(format!(
                                "{} {}s — {act_lbl}",
                                if vi {
                                    "Tự động thực thi sau"
                                } else {
                                    "Scheduled action in"
                                },
                                pc.remaining_seconds
                            )),
                    )
                    .child(
                        Button::new("cancel-pwr")
                            .danger()
                            .label(if vi { "Hủy ngay" } else { "Cancel Now" })
                            .on_click(move |_, _, cx| {
                                st_cancel_pwr.update(cx, |s, cx| s.cancel_power_countdown(cx));
                            }),
                    )
                    .into_any_element()
            } else {
                div().into_any_element()
            },
        )
        // Compact 1-Line Quick URL Bar (Direct Paste / Probe / Instant Download)
        .child(
            aether_card(&t)
                .p_2()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().flex_1().min_w_0().child(Input::new(quick_url_input)))
                        .child(
                            Button::new("qk-paste")
                                .small()
                                .label(if vi { "Dán" } else { "Paste" })
                                .on_click(move |_, win, cx| {
                                    if let Some(txt) = st_q_paste.read(cx).paste_from_clipboard() {
                                        inp_q_paste.update(cx, |st, cx| {
                                            st.set_value(txt.clone(), win, cx)
                                        });
                                        st_q_paste.update(cx, |s, cx| {
                                            s.quick_url = txt;
                                            cx.notify();
                                        });
                                    }
                                }),
                        )
                        .child(
                            Button::new("qk-probe")
                                .small()
                                .label(if quick_probing {
                                    "…"
                                } else if vi {
                                    "Dò URL"
                                } else {
                                    "Probe"
                                })
                                .on_click(move |_, _, cx| {
                                    let u = inp_q_probe.read(cx).value().to_string();
                                    st_q_probe.update(cx, |s, cx| {
                                        s.quick_url = u.clone();
                                        s.probe_url(u, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("qk-go")
                                .small()
                                .primary()
                                .label(if vi { "↓ Tải nhanh" } else { "↓ Quick Download" })
                                .on_click(move |_, win, cx| {
                                    let u = inp_q_go.read(cx).value().to_string();
                                    st_q_go.update(cx, |s, cx| {
                                        s.quick_url = u.clone();
                                        s.quick_add_download(u, cx);
                                    });
                                    inp_q_go.update(cx, |st, cx| st.set_value("", win, cx));
                                }),
                        ),
                )
                .child(if let Some(ref pr) = quick_probe {
                    div()
                        .px_2()
                        .py_1()
                        .rounded(px(6.0))
                        .bg(t.inset_bg)
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(t.ok)
                        .child(format!(
                            "{} · {} · {}",
                            truncate_end(&pr.suggested_file_name, 42),
                            pr.total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| "Unknown".into()),
                            if pr.resumable {
                                "Range 206 ✓"
                            } else {
                                "Single Stream"
                            }
                        ))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        // Main Transfer Table Container
        .child(
            aether_card(&t)
                .flex_1()
                .min_w_0()
                .p_0()
                .gap_0()
                .overflow_hidden()
                // Optional Sleek 1-Line Inline Search & Status Filter Strip
                .child(if search_bar_open {
                    div()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .bg(t.inset_bg)
                        .border_b_1()
                        .border_color(t.divider)
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_wrap()
                        .child(div().w(px(196.0)).child(Input::new(search_input)))
                        .child(div().flex().items_center().gap_1().children(
                            StatusFilter::ALL.into_iter().enumerate().map(|(i, sf)| {
                                let st = store_entity.clone();
                                let mut b = Button::new(("sf", i)).small().label(sf.label(vi));
                                if status_filter == sf {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| {
                                        s.status_filter = sf;
                                        cx.notify();
                                    });
                                })
                            }),
                        ))
                        .child(if checked_count > 0 {
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(aether_pill(
                                    &t,
                                    format!("{checked_count}"),
                                    PillTone::Accent,
                                ))
                                .child(
                                    Button::new("blk-res")
                                        .small()
                                        .label(if vi { "Tiếp tục" } else { "Resume" })
                                        .on_click(move |_, _, cx| {
                                            st_bulk_resume.update(cx, |s, cx| {
                                                let ids: Vec<String> =
                                                    s.checked_ids.iter().cloned().collect();
                                                for id in ids {
                                                    s.resume_task(id, cx);
                                                }
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("blk-pau")
                                        .small()
                                        .label(if vi { "Tạm dừng" } else { "Pause" })
                                        .on_click(move |_, _, cx| {
                                            st_bulk_pause.update(cx, |s, cx| {
                                                let ids: Vec<String> =
                                                    s.checked_ids.iter().cloned().collect();
                                                for id in ids {
                                                    s.pause_task(id, cx);
                                                }
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("blk-del")
                                        .small()
                                        .danger()
                                        .label(if vi { "Xóa" } else { "Delete" })
                                        .on_click(move |_, _, cx| {
                                            st_bulk_del.update(cx, |s, cx| {
                                                let ids: Vec<String> =
                                                    s.checked_ids.iter().cloned().collect();
                                                if !ids.is_empty() {
                                                    s.delete_modal = Some(DeleteConfirmState {
                                                        task_ids: ids,
                                                        delete_files: false,
                                                    });
                                                    cx.notify();
                                                }
                                            });
                                        }),
                                )
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            div()
                                .ml_auto()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("clear-done")
                                        .small()
                                        .label(if vi { "Dọn hoàn tất" } else { "Clear Done" })
                                        .on_click(move |_, _, cx| {
                                            st_clear_done.update(cx, |s, cx| s.clear_completed(cx));
                                        }),
                                )
                                .child(Button::new("close-srch").small().label("×").on_click(
                                    move |_, win, cx| {
                                        inp_clear.update(cx, |st, cx| st.set_value("", win, cx));
                                        st_close_search.update(cx, |s, cx| {
                                            s.search_bar_open = false;
                                            s.search_query.clear();
                                            s.status_filter = StatusFilter::All;
                                            s.checked_ids.clear();
                                            cx.notify();
                                        });
                                    },
                                )),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Sleek Sortable Table Header Row (with Select-All + All 6 SortColumns including Date)
                .child(
                    div()
                        .w_full()
                        .px_3()
                        .py_2()
                        .bg(t.toolbar_bg)
                        .border_b_1()
                        .border_color(t.divider)
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .text_size(px(11.0))
                        .font_medium()
                        .text_color(t.text_muted)
                        .child(
                            div()
                                .id("hdr-chk-all")
                                .w(px(20.0))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .text_color(if all_visible_checked {
                                    t.accent_text
                                } else {
                                    t.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    st_chk_all.update(cx, |s, cx| {
                                        if all_visible_checked {
                                            s.checked_ids.clear();
                                        } else {
                                            for id in &visible_ids {
                                                s.checked_ids.insert(id.clone());
                                            }
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(if all_visible_checked { "☑" } else { "☐" }),
                        )
                        .children(SortColumn::ALL.into_iter().map(|col| {
                            let (lbl, width) = match col {
                                SortColumn::Name => (
                                    if vi {
                                        "Tên tệp & Trạng thái"
                                    } else {
                                        "File Name & Status"
                                    },
                                    None,
                                ),
                                SortColumn::Size => (SortColumn::Size.label(vi), Some(78.0)),
                                SortColumn::Progress => (
                                    if vi { "Tiến trình" } else { "Progress" },
                                    Some(112.0),
                                ),
                                SortColumn::Speed => (SortColumn::Speed.label(vi), Some(82.0)),
                                SortColumn::Eta => (
                                    if vi { "Còn lại" } else { "ETA" },
                                    Some(52.0),
                                ),
                                SortColumn::Date => (SortColumn::Date.label(vi), Some(74.0)),
                            };
                            sort_col_header(store_entity, col, lbl, sort_col, sort_asc, &t, width)
                        }))
                        .child(
                            div()
                                .w(px(26.0))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .child(
                                    Button::new("hdr-srch-tog")
                                        .xsmall()
                                        .ghost()
                                        .label("⌕")
                                        .on_click(move |_, _, cx| {
                                            st_tog_search.update(cx, |s, cx| {
                                                s.search_bar_open = !s.search_bar_open;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                // Clean Scrollable Rows List
                .child(
                    div()
                        .id("downloads-table-scroll")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(if visible.is_empty() {
                            if total_tasks_len == 0 {
                                vec![
                                    div()
                                        .flex_1()
                                        .p_8()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap_3()
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .font_bold()
                                                .text_base()
                                                .text_color(t.text_primary)
                                                .child(if vi {
                                                    "Sẵn sàng tăng tốc tải xuống 32 luồng"
                                                } else {
                                                    "Ready for 32-Stream Accelerated Downloads"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_muted)
                                                .child(if vi {
                                                    "Dán liên kết vào ô Tải nhanh ở trên, kéo-thả tệp .txt/.ef2/.url hoặc cài Extension MV3."
                                                } else {
                                                    "Paste a URL above, drag & drop .txt/.ef2/.url files, or capture directly via the MV3 Extension."
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Button::new("empty-add")
                                                        .primary()
                                                        .label(if vi {
                                                            "+ Thêm liên kết (Ctrl+N)"
                                                        } else {
                                                            "+ Add URL (Ctrl+N)"
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            st_empty_add.update(cx, |s, cx| {
                                                                s.open_add_modal(None, cx);
                                                            });
                                                        }),
                                                )
                                                .child(
                                                    Button::new("empty-paste")
                                                        .label(if vi {
                                                            "Dán từ Clipboard"
                                                        } else {
                                                            "Capture Clipboard"
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            st_empty_paste.update(cx, |s, cx| {
                                                                s.capture_from_clipboard_dropzone(
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                )
                                                .child(
                                                    Button::new("empty-media")
                                                        .label(if vi {
                                                            "Mở Bắt Media / HLS"
                                                        } else {
                                                            "Open MediaGrabber"
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            st_empty_media.update(cx, |s, cx| {
                                                                s.active_view =
                                                                    FilterView::MediaGrabber;
                                                                cx.notify();
                                                            });
                                                        }),
                                                ),
                                        )
                                        .into_any_element(),
                                ]
                            } else {
                                vec![
                                    div()
                                        .p_8()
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
                                                    "Không có tác vụ nào khớp bộ lọc hiện tại"
                                                } else {
                                                    "No tasks match the current filter"
                                                }),
                                        )
                                        .into_any_element(),
                                ]
                            }
                        } else {
                            visible
                                .into_iter()
                                .enumerate()
                                .map(|(idx, tk)| {
                                    let is_sel = selected_id.as_deref() == Some(tk.id.as_str());
                                    let is_chk = checked.contains(&tk.id);
                                    let ratio = task_progress_ratio(&tk);
                                    let active = is_active_status(tk.status);
                                    let done = tk.status == TaskStatus::Completed;

                                    let id_chk = tk.id.clone();
                                    let id_sel = tk.id.clone();
                                    let id_rclick = tk.id.clone();
                                    let id_ctx = tk.id.clone();
                                    let st_chk = store_entity.clone();
                                    let st_sel = store_entity.clone();
                                    let st_rclick = store_entity.clone();
                                    let st_ctx = store_entity.clone();

                                    let size_str = match tk.total_bytes {
                                        Some(tot) => format_bytes(tot),
                                        None => format_bytes(tk.downloaded_bytes),
                                    };
                                    let pct_str = format!("{:.0}%", ratio * 100.0);
                                    let (spd_str, spd_col) = if done {
                                        (
                                            if vi { "Xong" } else { "Done" }.to_string(),
                                            t.ok,
                                        )
                                    } else if active {
                                        (format_speed_compact(tk.speed_bps), t.accent_text)
                                    } else if tk.status == TaskStatus::Paused {
                                        (
                                            if vi { "Tạm dừng" } else { "Paused" }.to_string(),
                                            t.text_muted,
                                        )
                                    } else if tk.status == TaskStatus::Queued {
                                        (
                                            if vi { "Đang chờ" } else { "Queued" }.to_string(),
                                            t.text_secondary,
                                        )
                                    } else if tk.status == TaskStatus::Failed {
                                        (
                                            if vi { "Lỗi" } else { "Failed" }.to_string(),
                                            t.danger,
                                        )
                                    } else {
                                        ("—".to_string(), t.text_muted)
                                    };
                                    let eta_str = if done {
                                        "00:00".to_string()
                                    } else {
                                        format_eta(tk.eta_seconds, tk.status, vi)
                                    };
                                    let date_str = format_timestamp_short(tk.created_at_ms);
                                    let cat_tag = category_short_tag(tk.category);
                                    let q_name = tk.queue_id.as_deref().and_then(|qid| {
                                        queue_names
                                            .iter()
                                            .find(|(id, _)| id == qid)
                                            .map(|(_, n)| n.as_str())
                                    });
                                    let subtitle = task_subtitle(&tk, q_name, vi);

                                    div()
                                        .id(("dl-row", idx))
                                        .relative()
                                        .w_full()
                                        .px_3()
                                        .py_2p5()
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .bg(if is_sel {
                                            t.accent_soft
                                        } else {
                                            t.card_bg.opacity(0.0)
                                        })
                                        .border_b_1()
                                        .border_color(if is_sel {
                                            t.accent_border
                                        } else {
                                            t.divider
                                        })
                                        .hover(|st| {
                                            st.bg(if is_sel {
                                                t.accent_soft
                                            } else {
                                                t.card_hover_bg
                                            })
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_sel.update(cx, |s, cx| {
                                                s.selected_task_id = Some(id_sel.clone());
                                                if s.inspector_logs_tab {
                                                    s.fetch_full_task_logs(id_sel.clone(), cx);
                                                }
                                                cx.notify();
                                            });
                                        })
                                        .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                                            st_rclick.update(cx, |s, cx| {
                                                s.selected_task_id = Some(id_rclick.clone());
                                                s.context_menu_task_id = Some(id_rclick.clone());
                                                cx.notify();
                                            });
                                        })
                                        // Subtle Velocity Azure RowProgressOverlay
                                        .child(if active && ratio > 0.005 {
                                            div()
                                                .absolute()
                                                .top_0()
                                                .left_0()
                                                .bottom_0()
                                                .w(relative(ratio))
                                                .bg(linear_gradient(
                                                    90.0,
                                                    linear_color_stop(
                                                        t.accent_from.opacity(0.11),
                                                        0.0,
                                                    ),
                                                    linear_color_stop(
                                                        t.accent_to.opacity(0.06),
                                                        1.0,
                                                    ),
                                                ))
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        // Row Foreground Columns
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .flex()
                                                .items_center()
                                                .gap_2p5()
                                                // Checkbox
                                                .child(
                                                    div()
                                                        .id(("row-chk", idx))
                                                        .w(px(20.0))
                                                        .flex_shrink_0()
                                                        .cursor_pointer()
                                                        .text_xs()
                                                        .text_color(if is_chk {
                                                            t.accent_text
                                                        } else {
                                                            t.text_muted
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            st_chk.update(cx, |s, cx| {
                                                                if !s.checked_ids.remove(&id_chk) {
                                                                    s.checked_ids
                                                                        .insert(id_chk.clone());
                                                                }
                                                                cx.notify();
                                                            });
                                                        })
                                                        .child(if is_chk { "☑" } else { "☐" }),
                                                )
                                                // File Name + Category Tag + Compact Status Subtitle
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_0p5()
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(
                                                                    div()
                                                                        .px_1()
                                                                        .rounded(px(4.0))
                                                                        .bg(t.inset_bg)
                                                                        .font_family(FONT_MONO)
                                                                        .text_size(px(9.0))
                                                                        .text_color(t.accent_text)
                                                                        .child(cat_tag),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(px(12.5))
                                                                        .font_semibold()
                                                                        .text_color(t.text_primary)
                                                                        .child(truncate_end(
                                                                            &tk.file_name,
                                                                            38,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .text_color(
                                                                    if tk.status
                                                                        == TaskStatus::Failed
                                                                    {
                                                                        t.danger
                                                                    } else {
                                                                        t.text_muted
                                                                    },
                                                                )
                                                                .child(subtitle),
                                                        ),
                                                )
                                                // Size
                                                .child(
                                                    div()
                                                        .w(px(78.0))
                                                        .flex_shrink_0()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_secondary)
                                                        .child(size_str),
                                                )
                                                // Progress Bar + %
                                                .child(
                                                    div()
                                                        .w(px(112.0))
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(aether_progress_bar(&t, ratio, 5.0))
                                                        .child(
                                                            div()
                                                                .font_family(FONT_MONO)
                                                                .text_size(px(10.0))
                                                                .text_color(if done {
                                                                    t.ok
                                                                } else {
                                                                    t.text_muted
                                                                })
                                                                .child(pct_str),
                                                        ),
                                                )
                                                // Speed / Status
                                                .child(
                                                    div()
                                                        .w(px(82.0))
                                                        .flex_shrink_0()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(11.0))
                                                        .font_semibold()
                                                        .text_color(spd_col)
                                                        .child(spd_str),
                                                )
                                                // ETA
                                                .child(
                                                    div()
                                                        .w(px(52.0))
                                                        .flex_shrink_0()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(10.5))
                                                        .text_color(t.text_muted)
                                                        .child(eta_str),
                                                )
                                                // Date Added
                                                .child(
                                                    div()
                                                        .w(px(74.0))
                                                        .flex_shrink_0()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(10.0))
                                                        .text_color(t.text_muted)
                                                        .child(date_str),
                                                )
                                                // Context Menu Trigger
                                                .child(
                                                    div()
                                                        .w(px(26.0))
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .justify_end()
                                                        .child(
                                                            Button::new(("row-ctx", idx))
                                                                .xsmall()
                                                                .ghost()
                                                                .label("⋯")
                                                                .on_click(move |_, _, cx| {
                                                                    cx.stop_propagation();
                                                                    st_ctx.update(cx, |s, cx| {
                                                                        s.context_menu_task_id =
                                                                            Some(id_ctx.clone());
                                                                        cx.notify();
                                                                    });
                                                                }),
                                                        ),
                                                ),
                                        )
                                        .into_any_element()
                                })
                                .collect()
                        }),
                ),
        )
        // ONE Single Crisp Multi-Segment Ribbon Docked Below the Center Table
        .child(if let Some(ref tk) = selected_task {
            let pct = task_progress_ratio(tk) * 100.0;
            let spd = tk.speed_bps;
            let seg_title = if is_single_stream_or_hls(tk) {
                if vi {
                    format!(
                        "Segment Ribbon · {} (Luồng hợp nhất)",
                        truncate_end(&tk.file_name, 34)
                    )
                } else {
                    format!(
                        "Segment Ribbon · {} (Unified Stream)",
                        truncate_end(&tk.file_name, 34)
                    )
                }
            } else if vi {
                format!(
                    "Segment Ribbon · {} ({} Phân đoạn song song)",
                    truncate_end(&tk.file_name, 32),
                    tk.max_connections.max(1)
                )
            } else {
                format!(
                    "Segment Ribbon · {} ({} Parallel Segments)",
                    truncate_end(&tk.file_name, 32),
                    tk.max_connections.max(1)
                )
            };

            aether_card(&t)
                .p_3()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_semibold()
                                .text_color(t.text_primary)
                                .child(seg_title),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .font_semibold()
                                .text_color(t.accent_text)
                                .child(format!("{pct:.1}% · {}", format_speed_compact(spd))),
                        ),
                )
                .child(render_segment_ribbon(t, Some(tk), 24.0))
                .into_any_element()
        } else {
            div().into_any_element()
        })
}

fn task_subtitle(
    tk: &min_core::models::DownloadTaskSnapshot,
    queue_name: Option<&str>,
    vi: bool,
) -> String {
    if tk.status == TaskStatus::Failed {
        if let Some(ref err) = tk.error_message {
            return truncate_end(err, 58);
        }
        return if vi {
            "Tải thất bại — nhấn Chuột phải → Làm mới URL hoặc Thử lại".to_string()
        } else {
            "Download failed — Right-click → Refresh URL or Retry".to_string()
        };
    }
    if tk.status == TaskStatus::Completed {
        if let Some(verified) = tk.checksum_verified {
            let algo = tk
                .checksum_algo
                .map(format_checksum_algo)
                .unwrap_or("SHA-256");
            return if verified {
                if vi {
                    format!("Hoàn tất · {algo} Khớp ✓")
                } else {
                    format!("Completed · {algo} Verified ✓")
                }
            } else if vi {
                format!("Hoàn tất · {algo} KHÔNG KHỚP!")
            } else {
                format!("Completed · {algo} MISMATCH!")
            };
        }
        return if vi {
            format!("Hoàn tất · {} luồng", tk.max_connections.max(1))
        } else {
            format!("Completed · {} streams", tk.max_connections.max(1))
        };
    }
    if tk.status == TaskStatus::Paused {
        return if vi {
            if tk.resumable {
                "Tạm dừng · Hỗ trợ Resume".to_string()
            } else {
                "Tạm dừng · Đơn luồng".to_string()
            }
        } else if tk.resumable {
            "Paused · Resume Supported".to_string()
        } else {
            "Paused · Single Stream".to_string()
        };
    }
    if tk.status == TaskStatus::Queued {
        let q = queue_name.unwrap_or(if vi { "Hàng đợi" } else { "Queue" });
        return if vi {
            format!("{q} · Đang chờ lịch")
        } else {
            format!("{q} · Queued")
        };
    }
    if tk.is_media_stream {
        return if tk.embed_subtitles {
            if vi {
                "HLS / Media · Có phụ đề SRT".to_string()
            } else {
                "HLS / Media · With Subtitles".to_string()
            }
        } else if tk.audio_only {
            "Media · Audio Only".to_string()
        } else {
            "HLS / Media Stream".to_string()
        };
    }
    let ext = tk
        .file_name
        .rsplit('.')
        .next()
        .unwrap_or("BIN")
        .to_ascii_uppercase();
    if vi {
        format!(
            "{ext} · {}/{} luồng",
            tk.active_connections,
            tk.max_connections.max(1)
        )
    } else {
        format!(
            "{ext} · {}/{} streams",
            tk.active_connections,
            tk.max_connections.max(1)
        )
    }
}

fn sort_col_header(
    store_entity: &Entity<DownloaderStore>,
    col: SortColumn,
    label_text: &str,
    active_col: SortColumn,
    asc: bool,
    t: &minstudio_gpui::AetherTheme,
    fixed_w: Option<f32>,
) -> impl IntoElement {
    let st = store_entity.clone();
    let is_active = active_col == col;
    let arrow = if is_active {
        if asc { " ↑" } else { " ↓" }
    } else {
        ""
    };
    let label = format!("{label_text}{arrow}");
    let mut el = div()
        .id(("sort-col", col as usize))
        .cursor_pointer()
        .text_color(if is_active {
            t.accent_text
        } else {
            t.text_muted
        })
        .on_click(move |_, _, cx| {
            st.update(cx, |s, cx| s.set_sort(col, cx));
        })
        .child(label);
    if let Some(w) = fixed_w {
        el = el.w(px(w)).flex_shrink_0();
    } else {
        el = el.flex_1().min_w_0();
    }
    el
}

/// Right Inspector Panel (`286px`):
/// 1. `Đồng hồ Gigabit+` (`Live` / `Idle` + thick cyan-violet `SpeedometerArc`)
/// 2. `Biểu đồ Tốc độ 60 giây` (`SpeedSparkline` + real Avg throughput)
/// 3. `Chi tiết Tệp đang chọn` (Host, Resume 206, Checksum, Added, Save Path, Defender/Error + Logs)
/// 4. Bottom full-width CTA: `Mở Transfer Window riêng`
pub fn render_slide_inspector(store_entity: &Entity<DownloaderStore>, cx: &App) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let selected = s.selected_task().cloned();
    let show_logs = s.inspector_logs_tab;
    let is_live = s.active_task_count > 0;
    let throughput = s.global_throughput();
    let samples = s.global_speed_sampler.as_vec();
    let spark_series = ThroughputStats::normalized_series(&samples, throughput.peak_bps);
    let logs = selected
        .as_ref()
        .and_then(|tk| s.task_logs.get(&tk.id))
        .cloned()
        .unwrap_or_default();

    let st_logs_tog = store_entity.clone();
    let st_pop_bottom = store_entity.clone();
    let bottom_tid = selected.as_ref().map(|tk| tk.id.clone());
    let logs_tid = selected.as_ref().map(|tk| tk.id.clone());

    div()
        .id("slide-inspector-scroll")
        .w(px(286.0))
        .h_full()
        .flex_shrink_0()
        .bg(t.inspector_bg)
        .border_l_1()
        .border_color(t.divider)
        .p_3()
        .flex()
        .flex_col()
        .gap_2p5()
        .overflow_y_scroll()
        // 1. Đồng hồ Gigabit+
        .child(
            aether_card(&t)
                .p_3()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(12.0))
                                .font_bold()
                                .text_color(t.text_primary)
                                .child(if vi {
                                    "Đồng hồ Gigabit+"
                                } else {
                                    "Gigabit+ Gauge"
                                }),
                        )
                        .child(aether_pill(
                            &t,
                            if is_live {
                                "Live"
                            } else if vi {
                                "Sẵn sàng"
                            } else {
                                "Idle"
                            },
                            if is_live {
                                PillTone::Ok
                            } else {
                                PillTone::Neutral
                            },
                        )),
                )
                .child(render_speedometer_arc(
                    t,
                    throughput.current_bps,
                    throughput.peak_bps,
                    126.0,
                    vi,
                )),
        )
        // 2. Biểu đồ Tốc độ 60 giây (SpeedSparkline)
        .child(
            aether_card(&t)
                .p_3()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(12.0))
                                .font_bold()
                                .text_color(t.text_primary)
                                .child(if vi {
                                    "Biểu đồ Tốc độ 60 giây"
                                } else {
                                    "60s Speed History"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .font_semibold()
                                .text_color(if throughput.avg_bps > 0 {
                                    t.ok
                                } else {
                                    t.text_muted
                                })
                                .child(if throughput.avg_bps > 0 {
                                    format!("Avg {}", format_speed_compact(throughput.avg_bps))
                                } else if vi {
                                    "Sẵn sàng".to_string()
                                } else {
                                    "Idle".to_string()
                                }),
                        ),
                )
                .child(
                    div()
                        .rounded(px(7.0))
                        .bg(t.inset_bg)
                        .p_1p5()
                        .child(render_speed_sparkline(t, spark_series, 58.0)),
                ),
        )
        // 3. Chi tiết Tệp đang chọn
        .child(
            aether_card(&t)
                .p_3()
                .gap_2()
                .flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(12.0))
                                .font_bold()
                                .text_color(t.text_primary)
                                .child(if show_logs {
                                    if vi {
                                        "Nhật ký Kết nối"
                                    } else {
                                        "Connection Logs"
                                    }
                                } else if vi {
                                    "Chi tiết Tệp đang chọn"
                                } else {
                                    "Selected File Details"
                                }),
                        )
                        .child(
                            Button::new("ins-log-tog")
                                .xsmall()
                                .ghost()
                                .label(if show_logs {
                                    if vi { "Chi tiết" } else { "Details" }
                                } else if vi {
                                    "Nhật ký"
                                } else {
                                    "Logs"
                                })
                                .on_click(move |_, _, cx| {
                                    st_logs_tog.update(cx, |s, cx| {
                                        s.inspector_logs_tab = !s.inspector_logs_tab;
                                        if s.inspector_logs_tab
                                            && let Some(ref tid) = logs_tid
                                        {
                                            s.fetch_full_task_logs(tid.clone(), cx);
                                        }
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(if show_logs {
                    div()
                        .id("ins-logs-list")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(if logs.is_empty() {
                            vec![
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "Chưa có nhật ký kết nối."
                                    } else {
                                        "No connection logs yet."
                                    })
                                    .into_any_element(),
                            ]
                        } else {
                            logs.into_iter()
                                .rev()
                                .take(50)
                                .map(|e| {
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(5.0))
                                        .bg(t.inset_bg)
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(match e.level.as_str() {
                                            "error" => t.danger,
                                            "warn" => t.warn,
                                            _ => t.text_secondary,
                                        })
                                        .child(format!("[S{:02}] {}", e.segment_index, e.message))
                                        .into_any_element()
                                })
                                .collect()
                        })
                        .into_any_element()
                } else if let Some(tk) = selected {
                    let (integrity_txt, integrity_tone) = format_integrity_status(&tk, vi);
                    let host = extract_host(&tk.url);
                    let done = tk.status == TaskStatus::Completed;
                    let active = is_active_status(tk.status);

                    let st_open = store_entity.clone();
                    let st_dir = store_entity.clone();
                    let st_hash = store_entity.clone();
                    let st_ctx = store_entity.clone();
                    let id_open = tk.id.clone();
                    let id_dir = tk.id.clone();
                    let id_hash = tk.id.clone();
                    let id_ctx = tk.id.clone();

                    let hash_color = match integrity_tone {
                        PillTone::Ok => t.ok,
                        PillTone::Danger => t.danger,
                        PillTone::Accent => t.accent_text,
                        _ => t.text_secondary,
                    };

                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(meta_row(
                            &t,
                            if vi { "Máy chủ" } else { "Host" },
                            truncate_end(&host, 22),
                            t.text_primary,
                        ))
                        .child(meta_row(
                            &t,
                            if vi { "Hỗ trợ Resume" } else { "Resume 206" },
                            if tk.resumable {
                                if vi {
                                    "Range 206 · Có".into()
                                } else {
                                    "Range 206 · Yes".into()
                                }
                            } else {
                                infer_protocol(&tk).into()
                            },
                            if tk.resumable { t.ok } else { t.text_secondary },
                        ))
                        .child(meta_row(
                            &t,
                            if vi { "Xác thực Hash" } else { "Integrity" },
                            if integrity_tone == PillTone::Neutral
                                && !done
                                && tk.expected_checksum.is_some()
                            {
                                if vi {
                                    "Tự động sau tải".into()
                                } else {
                                    "Auto after done".into()
                                }
                            } else {
                                integrity_txt
                            },
                            hash_color,
                        ))
                        .child(meta_row(
                            &t,
                            if vi { "Ngày thêm" } else { "Added" },
                            format_timestamp_short(tk.created_at_ms),
                            t.text_secondary,
                        ))
                        .child(meta_row(
                            &t,
                            if vi { "Lưu tại" } else { "Save Path" },
                            truncate_middle(&tk.save_dir, 22),
                            t.accent_text,
                        ))
                        .child(if let Some(ref av) = tk.av_scan_status {
                            meta_row(&t, "Defender", truncate_end(av, 22), t.ok).into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if let Some(ref ex) = tk.extracted_dir {
                            meta_row(
                                &t,
                                if vi { "Giải nén" } else { "Extracted" },
                                truncate_middle(ex, 22),
                                t.accent_text,
                            )
                            .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if let Some(ref err) = tk.error_message {
                            div()
                                .mt_1()
                                .p_2()
                                .rounded(px(6.0))
                                .bg(t.danger_bg)
                                .text_size(px(10.0))
                                .text_color(t.danger)
                                .child(truncate_end(err, 90))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        // Compact Row Actions: Mở tệp | Thư mục | SHA-256 | ⋯
                        .child(
                            div()
                                .pt_2()
                                .flex()
                                .items_center()
                                .gap_1()
                                .flex_wrap()
                                .child(
                                    Button::new("ins-open")
                                        .small()
                                        .label(if done {
                                            if vi { "Mở tệp" } else { "Open File" }
                                        } else if active {
                                            if vi { "Tạm dừng" } else { "Pause" }
                                        } else if vi {
                                            "Tiếp tục"
                                        } else {
                                            "Resume"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_open.update(cx, |s, cx| {
                                                if done {
                                                    s.open_task_file(id_open.clone(), cx);
                                                } else if active {
                                                    s.pause_task(id_open.clone(), cx);
                                                } else {
                                                    s.resume_task(id_open.clone(), cx);
                                                }
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("ins-dir")
                                        .small()
                                        .label(if vi { "Thư mục" } else { "Folder" })
                                        .on_click(move |_, _, cx| {
                                            st_dir.update(cx, |s, cx| {
                                                s.open_task_folder(id_dir.clone(), cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("ins-hash")
                                        .small()
                                        .label("SHA-256")
                                        .on_click(move |_, _, cx| {
                                            st_hash.update(cx, |s, cx| {
                                                s.open_checksum_modal(id_hash.clone(), cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("ins-more")
                                        .small()
                                        .label("⋯")
                                        .on_click(move |_, _, cx| {
                                            st_ctx.update(cx, |s, cx| {
                                                s.context_menu_task_id = Some(id_ctx.clone());
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .into_any_element()
                } else {
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Chọn một tệp tải để xem chi tiết."
                        } else {
                            "Select a download to inspect details."
                        })
                        .into_any_element()
                }),
        )
        // 4. Bottom Full-Width CTA: Mở Transfer Window riêng
        .child(
            Button::new("ins-open-transfer-win")
                .w_full()
                .large()
                .disabled(bottom_tid.is_none())
                .label(if vi {
                    "Mở Transfer Window riêng"
                } else {
                    "Open Transfer Window"
                })
                .on_click(move |_, _, cx| {
                    if let Some(ref tid) = bottom_tid {
                        st_pop_bottom.update(cx, |s, cx| {
                            s.request_open_transfer_window(tid.clone());
                            cx.notify();
                        });
                    }
                }),
        )
}

fn meta_row(
    t: &minstudio_gpui::AetherTheme,
    key: &str,
    val: String,
    val_color: minstudio_gpui::gpui_kit::Hsla,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(key.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.5))
                .font_medium()
                .text_color(val_color)
                .child(val),
        )
}
