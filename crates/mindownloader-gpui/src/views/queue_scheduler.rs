//! View 6 — Queue Manager & Time-Window Scheduler wired to `min_core::scheduler`:
//! Queue list, concurrency cap, speed limit KB/s, start/stop schedule windows,
//! weekday pills, post-completion actions (`None`/`Notify`/`OpenFolder`/`Sleep`/`Shutdown`),
//! and task priority reordering.

use min_core::models::PostQueueAction;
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

use crate::store::{DownloaderStore, QueueFormState};
use crate::telemetry::{telemetry_label, truncate_end};

pub fn render_queues_view(
    store_entity: &Entity<DownloaderStore>,
    q_name_input: &Entity<InputState>,
    q_speed_input: &Entity<InputState>,
    q_start_input: &Entity<InputState>,
    q_stop_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let queues = s.queues.clone();
    let form = s.queue_form.clone();
    let tasks = s.active_tasks_source().to_vec();

    let st_new = store_entity.clone();
    let inp_new_n = q_name_input.clone();
    let inp_new_s = q_speed_input.clone();
    let inp_new_st = q_start_input.clone();
    let inp_new_en = q_stop_input.clone();
    let st_save = store_entity.clone();
    let inp_name_save = q_name_input.clone();
    let inp_spd_save = q_speed_input.clone();
    let inp_st_save = q_start_input.clone();
    let inp_en_save = q_stop_input.clone();
    let st_del = store_entity.clone();
    let st_sched = store_entity.clone();

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .gap_3()
        .overflow_hidden()
        // Left Column: Queue List
        .child(
            aether_card(&t)
                .w(px(330.0))
                .flex_shrink_0()
                .h_full()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(telemetry_label(
                            &t,
                            if vi {
                                "DANH SÁCH HÀNG ĐỢI"
                            } else {
                                "DOWNLOAD QUEUES"
                            },
                        ))
                        .child(
                            Button::new("q-new")
                                .primary()
                                .label(if vi { "+ Tạo mới" } else { "+ New" })
                                .on_click(move |_, win, cx| {
                                    st_new.update(cx, |s, cx| {
                                        s.create_new_queue(cx);
                                    });
                                    if let Some(f) = st_new.read(cx).queue_form.clone() {
                                        inp_new_n.update(cx, |i, cx| i.set_value(f.name, win, cx));
                                        inp_new_s.update(cx, |i, cx| i.set_value(f.speed_limit_kb_s, win, cx));
                                        inp_new_st.update(cx, |i, cx| i.set_value(f.start_time, win, cx));
                                        inp_new_en.update(cx, |i, cx| i.set_value(f.stop_time, win, cx));
                                    }
                                }),
                        ),
                )
                .child(
                    div()
                        .id("queues-list-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(queues.iter().cloned().enumerate().map(|(i, q)| {
                            let selected = form.as_ref().is_some_and(|f| f.id == q.id);
                            let q_sel = q.clone();
                            let qid_run = q.id.clone();
                            let running = q.is_running;
                            let st_sel = store_entity.clone();
                            let st_run = store_entity.clone();
                            let in_n = q_name_input.clone();
                            let in_s = q_speed_input.clone();
                            let in_st = q_start_input.clone();
                            let in_en = q_stop_input.clone();

                            div()
                                .id(("q-card", i))
                                .p_2p5()
                                .rounded(px(8.0))
                                .bg(if selected { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if selected { t.accent_border } else { t.divider })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .id(("q-pick", i))
                                        .flex_1()
                                        .min_w_0()
                                        .cursor_pointer()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .on_click(move |_, win, cx| {
                                            let qf = QueueFormState::from_queue(&q_sel);
                                            in_n.update(cx, |i, cx| i.set_value(qf.name.clone(), win, cx));
                                            in_s.update(cx, |i, cx| {
                                                i.set_value(qf.speed_limit_kb_s.clone(), win, cx)
                                            });
                                            in_st.update(cx, |i, cx| {
                                                i.set_value(qf.start_time.clone(), win, cx)
                                            });
                                            in_en.update(cx, |i, cx| {
                                                i.set_value(qf.stop_time.clone(), win, cx)
                                            });
                                            st_sel.update(cx, |s, cx| {
                                                s.queue_form = Some(qf);
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .child(truncate_end(&q.name, 22)),
                                                )
                                                .child(aether_pill(
                                                    &t,
                                                    if running {
                                                        if vi { "ĐANG CHẠY" } else { "RUNNING" }
                                                    } else if vi {
                                                        "DỪNG"
                                                    } else {
                                                        "IDLE"
                                                    },
                                                    if running {
                                                        PillTone::Ok
                                                    } else {
                                                        PillTone::Neutral
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(9.8))
                                                .text_color(t.text_muted)
                                                .child(format!(
                                                    "{} tasks · max {}x · {}",
                                                    q.task_ids.len(),
                                                    q.max_concurrent,
                                                    if q.enabled_schedule {
                                                        format!(
                                                            "{}-{}",
                                                            q.start_time.as_deref().unwrap_or("00:00"),
                                                            q.stop_time.as_deref().unwrap_or("06:00")
                                                        )
                                                    } else if vi {
                                                        "Thủ công".into()
                                                    } else {
                                                        "Manual".into()
                                                    }
                                                )),
                                        ),
                                )
                                .child(
                                    Button::new(("q-tog", i))
                                        .label(if running { "■" } else { "▶" })
                                        .on_click(move |_, _, cx| {
                                            st_run.update(cx, |s, cx| {
                                                s.toggle_queue_running(qid_run.clone(), !running, cx);
                                            });
                                        }),
                                )
                        })),
                ),
        )
        // Right Column: Queue & Scheduler Editor
        .child(
            aether_card(&t)
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(if let Some(f) = form {
                    let cur_q = queues.iter().find(|q| q.id == f.id).cloned();
                    let fid_del = f.id.clone();
                    let can_delete = f.id != "main-queue";
                    let day_labels = if vi {
                        ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
                    } else {
                        ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
                    };

                    div()
                        .id("queue-editor-scroll")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child(if vi {
                                    "Cấu hình Hàng đợi & Lịch tự động (`min_core::scheduler`)"
                                } else {
                                    "Queue & Scheduler Configuration (`min_core::scheduler`)"
                                }),
                        )
                        // Queue Name + Speed Limit KB/s
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_muted)
                                                .child(if vi { "Tên hàng đợi" } else { "Queue Name" }),
                                        )
                                        .child(Input::new(q_name_input)),
                                )
                                .child(
                                    div()
                                        .w(px(170.0))
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_muted)
                                                .child(if vi {
                                                    "Giới hạn tốc độ (KB/s)"
                                                } else {
                                                    "Speed Limit (KB/s)"
                                                }),
                                        )
                                        .child(Input::new(q_speed_input)),
                                ),
                        )
                        // Concurrency Cap
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child(if vi {
                                            "Số tệp tải đồng thời tối đa (Concurrency Cap):"
                                        } else {
                                            "Max Concurrent Downloads:"
                                        }),
                                )
                                .child(div().flex().gap_1().children(
                                    [1u16, 2, 4, 8, 16].into_iter().enumerate().map(|(i, n)| {
                                        let st = store_entity.clone();
                                        let mut b = Button::new(("q-conc", i)).label(format!("{n}"));
                                        if f.max_concurrent == n {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(ref mut qf) = s.queue_form {
                                                    qf.max_concurrent = n;
                                                }
                                                cx.notify();
                                            });
                                        })
                                    }),
                                )),
                        )
                        // Auto-Schedule Window (Start/Stop HH:MM + Weekdays)
                        .child(
                            aether_card(&t)
                                .bg(t.inset_bg)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(telemetry_label(
                                            &t,
                                            if vi {
                                                "KHUNG GIỜ LẬP LỊCH TỰ ĐỘNG"
                                            } else {
                                                "AUTO-SCHEDULE TIME WINDOW"
                                            },
                                        ))
                                        .child({
                                            let mut b = Button::new("q-sched-tog").label(
                                                if f.enabled_schedule {
                                                    if vi { "✓ Đang bật lịch" } else { "✓ Schedule ON" }
                                                } else if vi {
                                                    "Lịch: Tắt"
                                                } else {
                                                    "Schedule: OFF"
                                                },
                                            );
                                            if f.enabled_schedule {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_sched.update(cx, |s, cx| {
                                                    if let Some(ref mut qf) = s.queue_form {
                                                        qf.enabled_schedule = !qf.enabled_schedule;
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                        }),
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
                                                .child(if vi { "Bắt đầu (HH:MM):" } else { "Start:" }),
                                        )
                                        .child(div().w(px(90.0)).child(Input::new(q_start_input)))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(t.text_muted)
                                                .child(if vi { "Dừng (HH:MM):" } else { "Stop:" }),
                                        )
                                        .child(div().w(px(90.0)).child(Input::new(q_stop_input))),
                                )
                                .child(div().flex().gap_1p5().flex_wrap().children(
                                    day_labels.into_iter().enumerate().map(|(idx, lbl)| {
                                        let on = f.active_days[idx];
                                        let st = store_entity.clone();
                                        let mut b = Button::new(("q-day", idx)).label(lbl);
                                        if on {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(ref mut qf) = s.queue_form {
                                                    qf.active_days[idx] = !qf.active_days[idx];
                                                }
                                                cx.notify();
                                            });
                                        })
                                    }),
                                )),
                        )
                        // Post-Completion Action (None / Notify / OpenFolder / Sleep / Shutdown)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(telemetry_label(
                                    &t,
                                    if vi {
                                        "HÀNH ĐỘNG SAU KHI HOÀN TẤT HÀNG ĐỢI"
                                    } else {
                                        "POST-COMPLETION ACTION"
                                    },
                                ))
                                .child(div().flex().gap_1p5().flex_wrap().children(
                                    [
                                        (PostQueueAction::None, if vi { "Không" } else { "None" }),
                                        (PostQueueAction::Notify, if vi { "Thông báo" } else { "Notify" }),
                                        (
                                            PostQueueAction::OpenFolder,
                                            if vi { "Mở thư mục" } else { "Open Folder" },
                                        ),
                                        (PostQueueAction::Sleep, if vi { "Ngủ (Sleep)" } else { "Sleep" }),
                                        (
                                            PostQueueAction::Shutdown,
                                            if vi { "Tắt máy (Shutdown)" } else { "Shutdown" },
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (pa, lbl))| {
                                        let st = store_entity.clone();
                                        let mut b = Button::new(("q-pa", i)).label(lbl);
                                        if f.post_action == pa {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(ref mut qf) = s.queue_form {
                                                    qf.post_action = pa;
                                                }
                                                cx.notify();
                                            });
                                        })
                                    }),
                                )),
                        )
                        // Assigned Tasks List (with Priority Reorder ↑↓ & Detach ×)
                        .child(
                            aether_card(&t)
                                .bg(t.inset_bg)
                                .child(telemetry_label(
                                    &t,
                                    if vi {
                                        "TÁC VỤ TRONG HÀNG ĐỢI (ƯU TIÊN ↑↓)"
                                    } else {
                                        "ASSIGNED QUEUE TASKS (PRIORITY ↑↓)"
                                    },
                                ))
                                .child(if let Some(q) = cur_q.filter(|q| !q.task_ids.is_empty()) {
                                    let q_len = q.task_ids.len();
                                    let qid_base = q.id.clone();
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .children(q.task_ids.iter().enumerate().map(|(i, tid)| {
                                            let fname = tasks
                                                .iter()
                                                .find(|tk| &tk.id == tid)
                                                .map(|tk| tk.file_name.as_str())
                                                .unwrap_or(tid.as_str());
                                            let st_up = store_entity.clone();
                                            let st_dn = store_entity.clone();
                                            let st_rm = store_entity.clone();
                                            let qid_up = qid_base.clone();
                                            let qid_dn = qid_base.clone();
                                            let tid_rm = tid.clone();
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(t.card_bg)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_xs()
                                                        .child(format!(
                                                            "#{}  {}",
                                                            i + 1,
                                                            truncate_end(fname, 40)
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            Button::new(("qt-up", i))
                                                                .xsmall()
                                                                .disabled(i == 0)
                                                                .label("↑")
                                                                .on_click(move |_, _, cx| {
                                                                    st_up.update(cx, |s, cx| {
                                                                        s.reorder_queue_task(
                                                                            qid_up.clone(),
                                                                            i,
                                                                            -1,
                                                                            cx,
                                                                        );
                                                                    });
                                                                }),
                                                        )
                                                        .child(
                                                            Button::new(("qt-dn", i))
                                                                .xsmall()
                                                                .disabled(i + 1 >= q_len)
                                                                .label("↓")
                                                                .on_click(move |_, _, cx| {
                                                                    st_dn.update(cx, |s, cx| {
                                                                        s.reorder_queue_task(
                                                                            qid_dn.clone(),
                                                                            i,
                                                                            1,
                                                                            cx,
                                                                        );
                                                                    });
                                                                }),
                                                        )
                                                        .child(
                                                            Button::new(("qt-rm", i))
                                                                .xsmall()
                                                                .danger()
                                                                .label("×")
                                                                .on_click(move |_, _, cx| {
                                                                    st_rm.update(cx, |s, cx| {
                                                                        s.assign_task_to_queue(
                                                                            tid_rm.clone(),
                                                                            None,
                                                                            cx,
                                                                        );
                                                                    });
                                                                }),
                                                        ),
                                                )
                                        }))
                                        .into_any_element()
                                } else {
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if vi {
                                            "Chưa có tác vụ nào gán vào hàng đợi này."
                                        } else {
                                            "No tasks assigned to this queue yet."
                                        })
                                        .into_any_element()
                                }),
                        )
                        // Save / Delete Actions
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("q-save")
                                        .primary()
                                        .label(if vi { "Lưu cấu hình hàng đợi" } else { "Save Queue" })
                                        .on_click(move |_, _, cx| {
                                            let n = inp_name_save.read(cx).value().to_string();
                                            let spd = inp_spd_save.read(cx).value().to_string();
                                            let st_t = inp_st_save.read(cx).value().to_string();
                                            let en_t = inp_en_save.read(cx).value().to_string();
                                            st_save.update(cx, |s, cx| {
                                                if let Some(ref mut qf) = s.queue_form {
                                                    qf.name = n;
                                                    qf.speed_limit_kb_s = spd;
                                                    qf.start_time = st_t;
                                                    qf.stop_time = en_t;
                                                }
                                                s.save_current_queue(cx);
                                            });
                                        }),
                                )
                                .child(if can_delete {
                                    Button::new("q-del")
                                        .danger()
                                        .label(if vi { "Xóa hàng đợi" } else { "Delete Queue" })
                                        .on_click(move |_, _, cx| {
                                            st_del.update(cx, |s, cx| {
                                                s.delete_queue(fid_del.clone(), cx);
                                            });
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        )
                        .into_any_element()
                } else {
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Chọn hoặc tạo một hàng đợi mới bên trái."
                        } else {
                            "Select or create a queue on the left."
                        })
                        .into_any_element()
                }),
        )
}
