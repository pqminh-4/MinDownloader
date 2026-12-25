//! Independent Window 3 (`WindowRole::TransferWindow`):
//! IDM-style dedicated per-file transfer monitor window sharing `Entity<DownloaderStore>` live.
//! Features Pin-on-Top, Windows `ITaskbarList3` taskbar progress, live `SpeedometerArc`,
//! 60s `SpeedSparkline`, `SegmentRibbon`, live thread count & speed limiter controls,
//! auto-open/auto-close on completion, and full collapsible connection logs.

use min_core::models::TaskStatus;
use min_core::win_native::{TaskbarProgressState, set_window_taskbar_progress};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    BackdropPreference, ThemeMode, aether_card, aether_pill, aether_titlebar, apply_gpui_theme,
    apply_window_backdrop, popup_window_options, set_window_topmost, specular_top_rim, window_hwnd,
    fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI},
    gpui_kit::{
        self, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, InteractiveElement,
        IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task,
        Window, div, px, size,
        component::StyledExt,
    },
};

use crate::store::{DeleteConfirmState, DownloaderStore, PendingWindowRequest, WindowRole};
use crate::telemetry::{
    ThroughputStats, format_bytes, format_eta, format_speed_compact, is_active_status,
    is_single_stream_or_hls, render_segment_ribbon, render_speed_sparkline, render_speedometer_arc,
    task_progress_ratio, task_status_badge, telemetry_label, truncate_end,
};

pub struct TransferMonitorView {
    store: Entity<DownloaderStore>,
    task_id: String,
    last_theme: (ThemeMode, BackdropPreference),
    _sub: Subscription,
}

impl TransferMonitorView {
    pub fn new(
        store: Entity<DownloaderStore>,
        task_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mode, pref, pinned) = {
            let s = store.read(cx);
            let p = s
                .transfer_monitors
                .get(&task_id)
                .is_some_and(|m| m.pinned_on_top);
            (s.theme_mode, s.backdrop_pref, p)
        };
        let _ = apply_window_backdrop(mode, pref, window);
        set_window_topmost(window, pinned);

        let st_close = store.clone();
        let tid_close = task_id.clone();
        window.on_window_should_close(cx, move |_win, cx| {
            st_close.update(cx, |s, _| {
                s.transfer_monitors.remove(&tid_close);
            });
            true
        });

        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            task_id,
            last_theme: (mode, pref),
            _sub: sub,
        }
    }
}

impl Render for TransferMonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, vi, mode, pref, task, mon, logs) = {
            let s = self.store.read(cx);
            (
                s.theme(),
                s.is_vi,
                s.theme_mode,
                s.backdrop_pref,
                s.find_task(&self.task_id).cloned(),
                s.transfer_monitors.get(&self.task_id).cloned(),
                s.task_logs.get(&self.task_id).cloned().unwrap_or_default(),
            )
        };

        if self.last_theme != (mode, pref) {
            self.last_theme = (mode, pref);
            let _ = apply_window_backdrop(mode, pref, window);
            apply_gpui_theme(&t, Some(window), cx);
        }

        // Sync Windows ITaskbarList3 progress bar for this dedicated Transfer window
        if let Some(hwnd) = window_hwnd(window) {
            if let Some(ref tk) = task {
                let (tb_state, done, tot) = match tk.status {
                    TaskStatus::Downloading | TaskStatus::MergingMedia | TaskStatus::VerifyingChecksum => {
                        if let Some(total) = tk.total_bytes.filter(|&v| v > 0) {
                            (TaskbarProgressState::Normal, tk.downloaded_bytes.min(total), total)
                        } else {
                            (TaskbarProgressState::Indeterminate, 0, 0)
                        }
                    }
                    TaskStatus::Probing => (TaskbarProgressState::Indeterminate, 0, 0),
                    TaskStatus::Paused | TaskStatus::Queued => {
                        let total = tk.total_bytes.unwrap_or(100).max(1);
                        (TaskbarProgressState::Paused, tk.downloaded_bytes.min(total), total)
                    }
                    TaskStatus::Failed => (TaskbarProgressState::Error, 100, 100),
                    TaskStatus::Completed => (TaskbarProgressState::NoProgress, 0, 0),
                };
                set_window_taskbar_progress(hwnd, tb_state, done, tot);
            } else {
                set_window_taskbar_progress(hwnd, TaskbarProgressState::NoProgress, 0, 0);
            }
        }

        let pinned = mon.as_ref().is_some_and(|m| m.pinned_on_top);
        let show_logs = mon.as_ref().is_some_and(|m| m.show_logs);

        let st_pin = self.store.clone();
        let tid_pin = self.task_id.clone();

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
                task.as_ref()
                    .map(|tk| truncate_end(&tk.file_name, 30))
                    .unwrap_or_else(|| "Transfer Monitor".into()),
                "Transfer UI",
                div(),
                Button::new("tx-pin")
                    .label(if pinned {
                        if vi { "Đã ghim" } else { "Pinned" }
                    } else if vi {
                        "Ghim trên cùng"
                    } else {
                        "Pin Top"
                    })
                    .on_click(move |_, win, cx| {
                        st_pin.update(cx, |s, cx| {
                            if let Some(m) = s.transfer_monitors.get_mut(&tid_pin) {
                                m.pinned_on_top = !m.pinned_on_top;
                                set_window_topmost(win, m.pinned_on_top);
                            }
                            cx.notify();
                        });
                    }),
            ))
            .child(if let Some(tk) = task {
                let pct = task_progress_ratio(&tk);
                let (badge_txt, badge_tone) = task_status_badge(&tk, vi);
                let active = is_active_status(tk.status);
                let done = tk.status == TaskStatus::Completed;
                let samples = mon
                    .as_ref()
                    .map(|m| m.speed_sampler.as_vec())
                    .unwrap_or_else(|| vec![tk.speed_bps; 60]);
                let peak = mon.as_ref().map(|m| m.peak_bps).unwrap_or(tk.speed_bps);
                let stats = ThroughputStats::compute(tk.speed_bps, peak, &samples);
                let series = ThroughputStats::normalized_series(&samples, stats.peak_bps);

                let st_logs = self.store.clone();
                let tid_logs = tk.id.clone();
                let st_dir = self.store.clone();
                let tid_dir = tk.id.clone();
                let st_prim = self.store.clone();
                let tid_prim = tk.id.clone();
                let st_cancel = self.store.clone();
                let tid_cancel = tk.id.clone();
                let st_close_btn = self.store.clone();
                let tid_close_btn = tk.id.clone();

                div()
                    .flex_1()
                    .min_w_0()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .overflow_hidden()
                    // Status Header + Progress %
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(aether_pill(&t, badge_txt, badge_tone))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child(format!(
                                                "{} / {}",
                                                format_bytes(tk.downloaded_bytes),
                                                tk.total_bytes
                                                    .map(format_bytes)
                                                    .unwrap_or_else(|| "?".into())
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_lg()
                                    .text_color(t.accent_text)
                                    .child(format!("{:.1}%", pct * 100.0)),
                            ),
                    )
                    // Side-by-Side SpeedometerArc + 60s SpeedSparkline
                    .child(
                        div()
                            .flex()
                            .gap_2p5()
                            .child(
                                aether_card(&t)
                                    .w(px(176.0))
                                    .flex_shrink_0()
                                    .p_2()
                                    .bg(t.inset_bg)
                                    .child(render_speedometer_arc(
                                        t,
                                        tk.speed_bps,
                                        stats.peak_bps,
                                        112.0,
                                        vi,
                                    )),
                            )
                            .child(
                                aether_card(&t)
                                    .flex_1()
                                    .min_w_0()
                                    .p_2()
                                    .bg(t.inset_bg)
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .child(telemetry_label(&t, "60S SPARKLINE"))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(9.5))
                                                    .text_color(t.ok)
                                                    .child(format!(
                                                        "ETA {} · {}/{}x",
                                                        format_eta(tk.eta_seconds, tk.status, vi),
                                                        tk.active_connections,
                                                        tk.max_connections
                                                    )),
                                            ),
                                    )
                                    .child(render_speed_sparkline(t, series, 84.0)),
                            ),
                    )
                    // SegmentRibbon Card
                    .child(
                        aether_card(&t)
                            .p_2()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(telemetry_label(
                                        &t,
                                        if is_single_stream_or_hls(&tk) {
                                            "SINGLE-STREAM / HLS PIPELINE"
                                        } else {
                                            "32-SEGMENT BYTE RIBBON"
                                        },
                                    ))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(9.5))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "Peak {}",
                                                format_speed_compact(stats.peak_bps)
                                            )),
                                    ),
                            )
                            .child(render_segment_ribbon(t, Some(&tk), 18.0)),
                    )
                    // Auto-Completion Switches + Live Threads Selector
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_wrap()
                                    .child({
                                        let se = self.store.clone();
                                        let tid = tk.id.clone();
                                        let on = mon.as_ref().is_some_and(|m| m.auto_open_file);
                                        let mut b = Button::new("tx-aof").small().label(if on {
                                            if vi { "✓ Mở tệp" } else { "✓ Open File" }
                                        } else if vi {
                                            "Mở tệp"
                                        } else {
                                            "Open File"
                                        });
                                        if on {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| {
                                                if let Some(m) = s.transfer_monitors.get_mut(&tid) {
                                                    m.auto_open_file = !m.auto_open_file;
                                                }
                                                cx.notify();
                                            });
                                        })
                                    })
                                    .child({
                                        let se = self.store.clone();
                                        let tid = tk.id.clone();
                                        let on = mon.as_ref().is_some_and(|m| m.auto_open_folder);
                                        let mut b = Button::new("tx-aod").small().label(if on {
                                            if vi { "✓ Thư mục" } else { "✓ Folder" }
                                        } else if vi {
                                            "Thư mục"
                                        } else {
                                            "Folder"
                                        });
                                        if on {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| {
                                                if let Some(m) = s.transfer_monitors.get_mut(&tid) {
                                                    m.auto_open_folder = !m.auto_open_folder;
                                                }
                                                cx.notify();
                                            });
                                        })
                                    })
                                    .child({
                                        let se = self.store.clone();
                                        let tid = tk.id.clone();
                                        let on =
                                            mon.as_ref().is_some_and(|m| m.auto_close_on_complete);
                                        let mut b = Button::new("tx-aoc").small().label(if on {
                                            if vi { "✓ Tự đóng" } else { "✓ Auto Close" }
                                        } else if vi {
                                            "Tự đóng"
                                        } else {
                                            "Auto Close"
                                        });
                                        if on {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            se.update(cx, |s, cx| {
                                                if let Some(m) = s.transfer_monitors.get_mut(&tid) {
                                                    m.auto_close_on_complete =
                                                        !m.auto_close_on_complete;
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
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(if vi { "Luồng:" } else { "Conn:" }),
                                    )
                                    .children([4u16, 8, 16, 32].into_iter().enumerate().map(
                                        |(i, n)| {
                                            let se = self.store.clone();
                                            let tid = tk.id.clone();
                                            let mut b = Button::new(("tx-conn", i))
                                                .small()
                                                .label(format!("{n}x"));
                                            if tk.max_connections == n {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                se.update(cx, |s, cx| {
                                                    s.set_task_max_connections(tid.clone(), n, cx);
                                                });
                                            })
                                        },
                                    )),
                            ),
                    )
                    // Per-Task Speed Limiter Presets + Logs Toggle
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(t.text_muted)
                                            .child(if vi { "Giới hạn:" } else { "Limit:" }),
                                    )
                                    .children(
                                        [
                                            (None, "MAX"),
                                            (Some(1024 * 1024), "1 MB/s"),
                                            (Some(5 * 1024 * 1024), "5 MB/s"),
                                            (Some(15 * 1024 * 1024), "15 MB/s"),
                                            (Some(50 * 1024 * 1024), "50 MB/s"),
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, (bps, lbl))| {
                                            let se = self.store.clone();
                                            let tid = tk.id.clone();
                                            let mut b =
                                                Button::new(("tx-lim", i)).small().label(lbl);
                                            if tk.speed_limit_bps == bps {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                se.update(cx, |s, cx| {
                                                    s.set_task_speed_limit(tid.clone(), bps, cx);
                                                });
                                            })
                                        }),
                                    ),
                            )
                            .child({
                                let mut b = Button::new("tx-log-tog").small().label("Logs");
                                if show_logs {
                                    b = b.primary();
                                }
                                b.on_click(move |_, _, cx| {
                                    st_logs.update(cx, |s, cx| {
                                        let mut open_now = false;
                                        if let Some(m) = s.transfer_monitors.get_mut(&tid_logs) {
                                            m.show_logs = !m.show_logs;
                                            open_now = m.show_logs;
                                        }
                                        if open_now {
                                            s.fetch_full_task_logs(tid_logs.clone(), cx);
                                        }
                                        cx.notify();
                                    });
                                })
                            }),
                    )
                    // Optional Collapsible Logs
                    .child(if show_logs {
                        div()
                            .id("tx-logs-scroll")
                            .h(px(74.0))
                            .p_2()
                            .rounded(px(7.0))
                            .bg(t.inset_bg)
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .children(logs.into_iter().rev().take(40).map(|e| {
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .child(format!("[S{:02}] {}", e.segment_index, e.message))
                            }))
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    })
                    // Footer Controls: Open Folder | Pause/Resume | Cancel/Delete | Close
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                Button::new("tx-dir")
                                    .label(if vi { "Mở thư mục" } else { "Open Folder" })
                                    .on_click(move |_, _, cx| {
                                        st_dir.update(cx, |s, cx| {
                                            s.open_task_folder(tid_dir.clone(), cx);
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("tx-prim")
                                            .primary()
                                            .label(if done {
                                                if vi { "Mở tệp" } else { "Open File" }
                                            } else if active {
                                                if vi { "❚❚ Tạm dừng" } else { "❚❚ Pause" }
                                            } else if vi {
                                                "▶ Tiếp tục"
                                            } else {
                                                "▶ Resume"
                                            })
                                            .on_click(move |_, _, cx| {
                                                st_prim.update(cx, |s, cx| {
                                                    if done {
                                                        s.open_task_file(tid_prim.clone(), cx);
                                                    } else if active {
                                                        s.pause_task(tid_prim.clone(), cx);
                                                    } else {
                                                        s.resume_task(tid_prim.clone(), cx);
                                                    }
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("tx-cancel")
                                            .danger()
                                            .label(if vi { "Hủy tải" } else { "Cancel" })
                                            .on_click(move |_, win, cx| {
                                                st_cancel.update(cx, |s, cx| {
                                                    s.transfer_monitors.remove(&tid_cancel);
                                                    s.delete_modal = Some(DeleteConfirmState {
                                                        task_ids: vec![tid_cancel.clone()],
                                                        delete_files: false,
                                                    });
                                                    s.pending_windows
                                                        .push(PendingWindowRequest::FocusMain);
                                                    cx.notify();
                                                });
                                                win.remove_window();
                                            }),
                                    )
                                    .child(
                                        Button::new("tx-close")
                                            .label(if vi { "Đóng" } else { "Close" })
                                            .on_click(move |_, win, cx| {
                                                st_close_btn.update(cx, |s, _| {
                                                    s.transfer_monitors.remove(&tid_close_btn);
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
                    .text_xs()
                    .text_color(t.text_muted)
                    .child(if vi {
                        "Tác vụ không còn tồn tại."
                    } else {
                        "Task no longer exists."
                    })
                    .into_any_element()
            })
    }
}

pub fn open_transfer_window(
    store: Entity<DownloaderStore>,
    task_id: String,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<TransferMonitorView>)>> {
    let title = WindowRole::TransferWindow(task_id.clone()).title(store.read(cx).is_vi);
    let bounds = Bounds::centered(None, size(px(580.0), px(450.0)), cx);
    let options = popup_window_options(Some(title.into()), bounds, false);
    gpui_kit::open_window(options, cx, move |win, cx| {
        cx.new(|cx| TransferMonitorView::new(store, task_id, win, cx))
    })
}
