//! MinDownloader v4 — Pure Rust GPUI 120 FPS Download Accelerator (`crates/mindownloader-gpui`)
//!
//! MinDesign v4 **Aether Studio Pro** · Velocity Azure (`#0EA5E9 -> #A855F7`), `ThemeMode::VisionGlass`
//! default, all 5 `ThemeMode`s + 3 Win11 Backdrops + VI/EN i18n.
//!
//! Features:
//! - Win32 Single-Instance Guard + Activation Wake (prevents RPC port `46890` `os error 10048`)
//! - 7 Persistent Labeled Navigation Views (`FilterView`) + all 6 Auto Categories
//! - 5 Explicit Settings Subtabs (`Engine`, `Categories`, `Media`, `Extension`, `System`)
//! - Live Slide Inspector with GPUI `canvas` `SpeedometerArc`, `SpeedSparkline` (60s), `SegmentRibbon`
//! - All 4 Independent Windows (`Main`, `CaptureWindow`, `TransferWindow`, `DropzoneWindow`)
//! - Full Modals (`AddDownload`, `DuplicatePrompt`, `RefreshUrl`, `DeleteConfirm`, `Checksum`, `Update`, `CommandPalette`, `ContextMenu`)
//! - Live `min_core::runtime::CoreRuntime` (SQLite WAL, 32-stream Engine, MediaEngine, Scheduler, MV3 RPC, Clipboard, Tray, `ITaskbarList3`)

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;
mod telemetry;
mod tray;
mod views;
mod windows;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use min_core::models::{DownloadCategory, TaskStatus};
use min_core::win_native::{
    SingleInstanceGuard, TaskbarProgressState, hide_window_hwnd, set_window_taskbar_progress,
    show_and_focus_hwnd,
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, ThemeMode, aether_ambient_backdrop, aether_nav_item, aether_pill, aether_statusbar,
    aether_titlebar, aether_toolbar, aether_window_options, apply_gpui_theme,
    apply_window_backdrop, load_minstudio_fonts, specular_top_rim, window_hwnd,
    fonts::FONT_UI,
    gpui_kit::{
        self, AnyWindowHandle, AppContext, Bounds, Context, Entity, ExternalPaths, FocusHandle,
        InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, SharedString,
        StatefulInteractiveElement, Styled, Subscription, Window, div, px, size,
        component::{
            StyledExt,
            input::{InputState, TextareaState},
        },
    },
};

use crate::store::{
    AsyncEvent, DeleteConfirmState, DownloaderStore, FilterView, PendingWindowRequest,
    SettingsTab, WindowRole,
};
use crate::telemetry::{format_speed_compact, is_active_status};
use crate::views::{
    batch_view::render_batch_view,
    media_grabber::render_media_grabber_view,
    modals::{
        AddModalInputs, RefreshUrlInputs, build_command_palette_entries,
        render_add_download_modal, render_checksum_modal, render_command_palette_modal,
        render_context_menu_modal, render_delete_confirm_modal, render_duplicate_prompt_modal,
        render_refresh_url_modal, render_update_modal,
    },
    queue_scheduler::render_queues_view,
    settings_view::{SettingsFieldInputs, render_settings_view},
    workspace::{render_downloads_workspace, render_slide_inspector},
};
use crate::windows::{open_capture_window, open_dropzone_window, open_transfer_window};

const SINGLE_INSTANCE_MUTEX: &str = "Local\\MinDownloader_SingleInstance_Mutex";
const SINGLE_INSTANCE_EVENT: &str = "Local\\MinDownloader_Activate_Event";

struct MinDownloaderMainView {
    store: Entity<DownloaderStore>,
    focus_handle: FocusHandle,
    _instance_guard: Option<SingleInstanceGuard>,
    search_input: Entity<InputState>,
    quick_url_input: Entity<InputState>,
    media_url_input: Entity<InputState>,
    media_ref_input: Entity<InputState>,
    media_cookie_input: Entity<InputState>,
    batch_pattern_input: Entity<TextareaState>,
    batch_ref_input: Entity<InputState>,
    batch_cookie_input: Entity<InputState>,
    q_name_input: Entity<InputState>,
    q_speed_input: Entity<InputState>,
    q_start_input: Entity<InputState>,
    q_stop_input: Entity<InputState>,
    settings_fields: SettingsFieldInputs,
    add_inputs: AddModalInputs,
    refresh_inputs: RefreshUrlInputs,
    checksum_expected_input: Entity<InputState>,
    cmd_input: Entity<InputState>,
    last_modal_sync_rev: u64,
    last_media_sync_rev: u64,
    _subs: Vec<Subscription>,
}

impl MinDownloaderMainView {
    fn new(
        store: Entity<DownloaderStore>,
        instance_guard: Option<SingleInstanceGuard>,
        start_hidden: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        load_minstudio_fonts(cx);
        let focus_handle = cx.focus_handle();
        let main_hwnd = window_hwnd(window);

        let (init_qf, init_si, init_modal_rev, init_media_rev, show_dropzone_on_boot) = {
            store.update(cx, |s, cx| {
                s.backdrop_status = apply_window_backdrop(s.theme_mode, s.backdrop_pref, window);
                let t = s.theme();
                apply_gpui_theme(&t, Some(window), cx);
            });
            let s = store.read(cx);
            (
                s.queue_form.clone(),
                s.settings_inputs.clone(),
                s.modal_sync_rev,
                s.media.sync_rev,
                s.settings.show_mini_widget,
            )
        };

        // Close-to-Tray + Graceful Shutdown on OS window close
        let st_close = store.clone();
        window.on_window_should_close(cx, move |win, cx| {
            let (shutting_down, close_to_tray) = {
                let s = st_close.read(cx);
                (s.shutting_down, s.settings.close_to_tray)
            };
            if shutting_down {
                return true;
            }
            if close_to_tray {
                if let Some(hwnd) = window_hwnd(win) {
                    hide_window_hwnd(hwnd);
                }
                return false;
            }
            st_close.update(cx, |s, cx| s.request_graceful_exit(cx));
            false
        });

        if start_hidden
            && let Some(hwnd) = main_hwnd
        {
            hide_window_hwnd(hwnd);
        }

        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Tìm tên tệp hoặc URL…"));
        let quick_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Dán liên kết tải nhanh (HTTP / HTTPS / YouTube / HLS .m3u8)…")
        });
        let media_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://youtube.com/... hoặc URL trang web / luồng .m3u8")
        });
        let media_ref_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Referer (tuỳ chọn)"));
        let media_cookie_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Cookies: session=...; token=...")
        });
        let batch_pattern_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("https://cdn.example.com/file_[01..20].zip\n(Mỗi dòng 1 URL hoặc dãy wildcard [01..20], [a..z])")
                .rows(3)
        });
        let batch_ref_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Referer chung (tuỳ chọn)"));
        let batch_cookie_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Cookies chung (tuỳ chọn)"));

        let q_name_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("Tên hàng đợi");
            if let Some(ref f) = init_qf {
                st.set_value(f.name.clone(), window, cx);
            }
            st
        });
        let q_speed_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("0 = Không giới hạn");
            if let Some(ref f) = init_qf {
                st.set_value(f.speed_limit_kb_s.clone(), window, cx);
            }
            st
        });
        let q_start_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("00:00");
            st.set_value(
                init_qf
                    .as_ref()
                    .map(|f| f.start_time.clone())
                    .unwrap_or_else(|| "00:00".into()),
                window,
                cx,
            );
            st
        });
        let q_stop_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("06:00");
            st.set_value(
                init_qf
                    .as_ref()
                    .map(|f| f.stop_time.clone())
                    .unwrap_or_else(|| "06:00".into()),
                window,
                cx,
            );
            st
        });

        let cat_order = [
            DownloadCategory::Compressed,
            DownloadCategory::Programs,
            DownloadCategory::Video,
            DownloadCategory::Music,
            DownloadCategory::Documents,
            DownloadCategory::Other,
        ];
        let cat_exts: Vec<(DownloadCategory, Entity<InputState>)> = cat_order
            .into_iter()
            .map(|cat| {
                let init_val = init_si
                    .category_exts
                    .get(&cat)
                    .cloned()
                    .unwrap_or_default();
                let inp = cx.new(|cx| {
                    let mut st = InputState::new(window, cx).placeholder("zip, rar, 7z...");
                    st.set_value(init_val, window, cx);
                    st
                });
                (cat, inp)
            })
            .collect();

        let settings_fields = SettingsFieldInputs {
            global_limit: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("MB/s");
                st.set_value(init_si.global_limit_mb_s.clone(), window, cx);
                st
            }),
            min_split_mb: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("2.0");
                st.set_value(init_si.min_split_mb.clone(), window, cx);
                st
            }),
            retries: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("8");
                st.set_value(init_si.max_retries.clone(), window, cx);
                st
            }),
            connect_timeout: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("15");
                st.set_value(init_si.connect_timeout.clone(), window, cx);
                st
            }),
            read_timeout: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("30");
                st.set_value(init_si.read_timeout.clone(), window, cx);
                st
            }),
            default_ua: cx.new(|cx| {
                let mut st =
                    InputState::new(window, cx).placeholder("User-Agent mặc định (tuỳ chọn)");
                st.set_value(init_si.default_ua.clone(), window, cx);
                st
            }),
            bw_start: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("09:00");
                st.set_value(init_si.bw_start.clone(), window, cx);
                st
            }),
            bw_stop: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("18:00");
                st.set_value(init_si.bw_stop.clone(), window, cx);
                st
            }),
            bw_limit: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("5.0");
                st.set_value(init_si.bw_limit_mb_s.clone(), window, cx);
                st
            }),
            proxy_host: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("Proxy Host (127.0.0.1)");
                st.set_value(init_si.proxy_host.clone(), window, cx);
                st
            }),
            proxy_port: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("8080");
                st.set_value(init_si.proxy_port.clone(), window, cx);
                st
            }),
            proxy_user: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("Proxy Username (tuỳ chọn)");
                st.set_value(init_si.proxy_user.clone(), window, cx);
                st
            }),
            proxy_pass: cx.new(|cx| {
                let mut st = InputState::new(window, cx)
                    .placeholder("Proxy Password (DPAPI)")
                    .masked(true);
                st.set_value(init_si.proxy_pass.clone(), window, cx);
                st
            }),
            proxy_bypass: cx.new(|cx| {
                let mut st = InputState::new(window, cx)
                    .placeholder("Bypass hosts (localhost, 127.0.0.1, *.local)");
                st.set_value(init_si.proxy_bypass.clone(), window, cx);
                st
            }),
            site_domain: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Tên miền (vd: files.example.com)")
            }),
            site_user: cx.new(|cx| InputState::new(window, cx).placeholder("Username")),
            site_pass: cx
                .new(|cx| InputState::new(window, cx).placeholder("Password").masked(true)),
            rpc_port: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("46890");
                st.set_value(init_si.rpc_port.clone(), window, cx);
                st
            }),
            auto_capture_mb: cx.new(|cx| {
                let mut st = InputState::new(window, cx).placeholder("1.0");
                st.set_value(init_si.auto_capture_mb.clone(), window, cx);
                st
            }),
            cat_exts,
        };

        let add_inputs = AddModalInputs {
            url: cx.new(|cx| InputState::new(window, cx).placeholder("https://...")),
            file: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Để trống để tự đặt tên tệp")
            }),
            speed_limit: cx.new(|cx| InputState::new(window, cx).placeholder("0 = MAX")),
            referer: cx.new(|cx| InputState::new(window, cx).placeholder("Referer (tuỳ chọn)")),
            user_agent: cx
                .new(|cx| InputState::new(window, cx).placeholder("User-Agent (tuỳ chọn)")),
            cookies: cx.new(|cx| InputState::new(window, cx).placeholder("Cookies (tuỳ chọn)")),
            auth_user: cx.new(|cx| InputState::new(window, cx).placeholder("Basic Auth User")),
            auth_pass: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Basic Auth Password")
                    .masked(true)
            }),
            expected_checksum: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Mã hash kỳ vọng (sha256:... / hex)")
            }),
        };

        let refresh_inputs = RefreshUrlInputs {
            url: cx.new(|cx| InputState::new(window, cx).placeholder("URL tải mới…")),
            referer: cx.new(|cx| InputState::new(window, cx).placeholder("Referer mới (tuỳ chọn)")),
            cookies: cx.new(|cx| InputState::new(window, cx).placeholder("Cookies mới (tuỳ chọn)")),
        };

        let checksum_expected_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Dán mã SHA-256 / MD5 / BLAKE3 để so khớp…")
        });
        let cmd_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Gõ tên lệnh, giao diện hoặc tên tệp tải…")
        });

        let sub_store = cx.observe(&store, |_, _, cx| cx.notify());
        let st_cmd_obs = store.clone();
        let sub_cmd = cx.observe(&cmd_input, move |_, _, cx| {
            st_cmd_obs.update(cx, |s, cx| {
                s.command_palette_idx = 0;
                cx.notify();
            });
        });

        // Multi-window handle tracking (deduplicates TransferWindow & truly toggles Dropzone)
        let dropzone_handle: Rc<RefCell<Option<AnyWindowHandle>>> = Rc::new(RefCell::new(None));
        let transfer_handles: Rc<RefCell<HashMap<String, AnyWindowHandle>>> =
            Rc::new(RefCell::new(HashMap::new()));

        if show_dropzone_on_boot {
            store.update(cx, |s, _| {
                s.pending_windows.push(PendingWindowRequest::ToggleDropzone);
            });
        }

        // 100ms reactive telemetry, event-drain, taskbar progress & multi-window manager loop
        let store_tick = store.clone();
        let search_sync = search_input.clone();
        let dz_ref = Rc::clone(&dropzone_handle);
        let tx_ref = Rc::clone(&transfer_handles);
        cx.spawn_in(window, async move |_this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let ok = cx.update(|window, cx| {
                    let q_val = search_sync.read(cx).value().to_string();
                    let (pending, tb_state) = store_tick.update(cx, |s, cx| {
                        if s.search_query != q_val {
                            s.search_query = q_val;
                            cx.notify();
                        }
                        s.tick(cx);

                        // Compute Windows ITaskbarList3 progress for Main window
                        let mut active_done: u64 = 0;
                        let mut active_total: u64 = 0;
                        let mut any_active = false;
                        let mut any_indeterminate = false;
                        let mut any_failed = false;
                        let mut any_paused = false;
                        for tk in &s.real_tasks {
                            if is_active_status(tk.status) {
                                any_active = true;
                                if let Some(tot) = tk.total_bytes.filter(|&v| v > 0) {
                                    active_done =
                                        active_done.saturating_add(tk.downloaded_bytes.min(tot));
                                    active_total = active_total.saturating_add(tot);
                                } else {
                                    any_indeterminate = true;
                                }
                            } else if tk.status == TaskStatus::Failed {
                                any_failed = true;
                            } else if tk.status == TaskStatus::Paused {
                                any_paused = true;
                            }
                        }
                        let tb = if any_active {
                            if active_total > 0 {
                                (TaskbarProgressState::Normal, active_done, active_total)
                            } else if any_indeterminate {
                                (TaskbarProgressState::Indeterminate, 0, 0)
                            } else {
                                (TaskbarProgressState::NoProgress, 0, 0)
                            }
                        } else if any_failed {
                            (TaskbarProgressState::Error, 100, 100)
                        } else if any_paused {
                            (TaskbarProgressState::Paused, 50, 100)
                        } else {
                            (TaskbarProgressState::NoProgress, 0, 0)
                        };

                        (std::mem::take(&mut s.pending_windows), tb)
                    });

                    if let Some(hwnd) = window_hwnd(window) {
                        set_window_taskbar_progress(hwnd, tb_state.0, tb_state.1, tb_state.2);
                    }

                    for req in pending {
                        match req {
                            PendingWindowRequest::FocusMain => {
                                if let Some(hwnd) = window_hwnd(window) {
                                    show_and_focus_hwnd(hwnd);
                                }
                                window.activate_window();
                            }
                            PendingWindowRequest::OpenCapture(cid) => {
                                open_capture_window(store_tick.clone(), cid, cx).detach();
                            }
                            PendingWindowRequest::OpenTransfer(tid) => {
                                // Focus existing TransferWindow if already open (deduplication!)
                                let existing = tx_ref.borrow().get(&tid).copied();
                                let focused = existing.is_some_and(|h| {
                                    h.update(cx, |_, win, _| {
                                        if let Some(hwnd) = window_hwnd(win) {
                                            show_and_focus_hwnd(hwnd);
                                        }
                                        win.activate_window();
                                    })
                                    .is_ok()
                                });
                                if !focused {
                                    let task = open_transfer_window(
                                        store_tick.clone(),
                                        tid.clone(),
                                        cx,
                                    );
                                    let tx_map = Rc::clone(&tx_ref);
                                    cx.spawn(async move |_async_cx| {
                                        if let Ok((handle, _)) = task.await {
                                            tx_map.borrow_mut().insert(tid, handle);
                                        }
                                    })
                                    .detach();
                                }
                            }
                            PendingWindowRequest::CloseTransfer(tid) => {
                                if let Some(h) = tx_ref.borrow_mut().remove(&tid) {
                                    let _ = h.update(cx, |_, win, _| {
                                        win.remove_window();
                                    });
                                }
                            }
                            PendingWindowRequest::ToggleDropzone => {
                                let existing = dz_ref.borrow_mut().take();
                                let closed = existing.is_some_and(|h| {
                                    h.update(cx, |_, win, _| {
                                        win.remove_window();
                                    })
                                    .is_ok()
                                });
                                if closed {
                                    store_tick.update(cx, |s, cx| {
                                        s.dropzone_open = false;
                                        cx.notify();
                                    });
                                } else {
                                    store_tick.update(cx, |s, cx| {
                                        s.dropzone_open = true;
                                        cx.notify();
                                    });
                                    let task = open_dropzone_window(store_tick.clone(), cx);
                                    let dz_slot = Rc::clone(&dz_ref);
                                    cx.spawn(async move |_async_cx| {
                                        if let Ok((handle, _)) = task.await {
                                            *dz_slot.borrow_mut() = Some(handle);
                                        }
                                    })
                                    .detach();
                                }
                            }
                            PendingWindowRequest::SyncThemeAllWindows => {
                                // Secondary windows observe `store` and re-apply backdrop automatically.
                            }
                            PendingWindowRequest::QuitApp => {
                                cx.quit();
                            }
                        }
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            store,
            focus_handle,
            _instance_guard: instance_guard,
            search_input,
            quick_url_input,
            media_url_input,
            media_ref_input,
            media_cookie_input,
            batch_pattern_input,
            batch_ref_input,
            batch_cookie_input,
            q_name_input,
            q_speed_input,
            q_start_input,
            q_stop_input,
            settings_fields,
            add_inputs,
            refresh_inputs,
            checksum_expected_input,
            cmd_input,
            last_modal_sync_rev: init_modal_rev,
            last_media_sync_rev: init_media_rev,
            _subs: vec![sub_store, sub_cmd],
        }
    }

    fn sync_pending_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (modal_rev, media_rev) = {
            let s = self.store.read(cx);
            (s.modal_sync_rev, s.media.sync_rev)
        };

        if modal_rev != self.last_modal_sync_rev {
            self.last_modal_sync_rev = modal_rev;
            let (add_m, chk_m, rf_m, qf, si) = {
                let s = self.store.read(cx);
                (
                    s.add_modal.clone(),
                    s.checksum_modal.clone(),
                    s.refresh_url_modal.clone(),
                    s.queue_form.clone(),
                    s.settings_inputs.clone(),
                )
            };

            if let Some(f) = add_m {
                self.add_inputs
                    .url
                    .update(cx, |i, cx| i.set_value(f.url, window, cx));
                self.add_inputs
                    .file
                    .update(cx, |i, cx| i.set_value(f.file_name, window, cx));
                self.add_inputs
                    .speed_limit
                    .update(cx, |i, cx| i.set_value(f.speed_limit_mb_s, window, cx));
                self.add_inputs
                    .referer
                    .update(cx, |i, cx| i.set_value(f.referer, window, cx));
                self.add_inputs
                    .user_agent
                    .update(cx, |i, cx| i.set_value(f.user_agent, window, cx));
                self.add_inputs
                    .cookies
                    .update(cx, |i, cx| i.set_value(f.cookies, window, cx));
                self.add_inputs
                    .auth_user
                    .update(cx, |i, cx| i.set_value(f.auth_user, window, cx));
                self.add_inputs
                    .auth_pass
                    .update(cx, |i, cx| i.set_value(f.auth_pass, window, cx));
                self.add_inputs
                    .expected_checksum
                    .update(cx, |i, cx| i.set_value(f.expected_checksum, window, cx));
            }
            if let Some(cm) = chk_m {
                self.checksum_expected_input
                    .update(cx, |i, cx| i.set_value(cm.expected_input, window, cx));
            }
            if let Some(rf) = rf_m {
                self.refresh_inputs
                    .url
                    .update(cx, |i, cx| i.set_value(rf.new_url, window, cx));
                self.refresh_inputs
                    .referer
                    .update(cx, |i, cx| i.set_value(rf.referer, window, cx));
                self.refresh_inputs
                    .cookies
                    .update(cx, |i, cx| i.set_value(rf.cookies, window, cx));
            }
            if let Some(f) = qf {
                self.q_name_input
                    .update(cx, |i, cx| i.set_value(f.name, window, cx));
                self.q_speed_input
                    .update(cx, |i, cx| i.set_value(f.speed_limit_kb_s, window, cx));
                self.q_start_input
                    .update(cx, |i, cx| i.set_value(f.start_time, window, cx));
                self.q_stop_input
                    .update(cx, |i, cx| i.set_value(f.stop_time, window, cx));
            }
            self.settings_fields
                .global_limit
                .update(cx, |i, cx| i.set_value(si.global_limit_mb_s, window, cx));
            self.settings_fields
                .min_split_mb
                .update(cx, |i, cx| i.set_value(si.min_split_mb, window, cx));
            self.settings_fields
                .retries
                .update(cx, |i, cx| i.set_value(si.max_retries, window, cx));
            self.settings_fields
                .connect_timeout
                .update(cx, |i, cx| i.set_value(si.connect_timeout, window, cx));
            self.settings_fields
                .read_timeout
                .update(cx, |i, cx| i.set_value(si.read_timeout, window, cx));
            self.settings_fields
                .default_ua
                .update(cx, |i, cx| i.set_value(si.default_ua, window, cx));
            self.settings_fields
                .bw_start
                .update(cx, |i, cx| i.set_value(si.bw_start, window, cx));
            self.settings_fields
                .bw_stop
                .update(cx, |i, cx| i.set_value(si.bw_stop, window, cx));
            self.settings_fields
                .bw_limit
                .update(cx, |i, cx| i.set_value(si.bw_limit_mb_s, window, cx));
            self.settings_fields
                .proxy_host
                .update(cx, |i, cx| i.set_value(si.proxy_host, window, cx));
            self.settings_fields
                .proxy_port
                .update(cx, |i, cx| i.set_value(si.proxy_port, window, cx));
            self.settings_fields
                .proxy_user
                .update(cx, |i, cx| i.set_value(si.proxy_user, window, cx));
            self.settings_fields
                .proxy_pass
                .update(cx, |i, cx| i.set_value(si.proxy_pass, window, cx));
            self.settings_fields
                .proxy_bypass
                .update(cx, |i, cx| i.set_value(si.proxy_bypass, window, cx));
            self.settings_fields
                .site_domain
                .update(cx, |i, cx| i.set_value(si.site_domain, window, cx));
            self.settings_fields
                .site_user
                .update(cx, |i, cx| i.set_value(si.site_user, window, cx));
            self.settings_fields
                .site_pass
                .update(cx, |i, cx| i.set_value(si.site_pass, window, cx));
            self.settings_fields
                .rpc_port
                .update(cx, |i, cx| i.set_value(si.rpc_port, window, cx));
            self.settings_fields
                .auto_capture_mb
                .update(cx, |i, cx| i.set_value(si.auto_capture_mb, window, cx));
            for (cat, inp) in &self.settings_fields.cat_exts {
                if let Some(exts) = si.category_exts.get(cat) {
                    let val = exts.clone();
                    inp.update(cx, |i, cx| i.set_value(val, window, cx));
                }
            }
        }

        if media_rev != self.last_media_sync_rev {
            self.last_media_sync_rev = media_rev;
            let (u, r, ck) = {
                let s = self.store.read(cx);
                (
                    s.media.url.clone(),
                    s.media.referer.clone(),
                    s.media.cookies.clone(),
                )
            };
            self.media_url_input
                .update(cx, |i, cx| i.set_value(u, window, cx));
            self.media_ref_input
                .update(cx, |i, cx| i.set_value(r, window, cx));
            self.media_cookie_input
                .update(cx, |i, cx| i.set_value(ck, window, cx));
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;

        if ctrl {
            match key {
                "k" => {
                    let opening = self.store.update(cx, |s, cx| {
                        s.command_palette_open = !s.command_palette_open;
                        s.command_palette_idx = 0;
                        cx.notify();
                        s.command_palette_open
                    });
                    if opening {
                        self.cmd_input.update(cx, |i, cx| {
                            i.set_value("", window, cx);
                            i.focus(window, cx);
                        });
                    }
                    return;
                }
                "n" => {
                    self.store.update(cx, |s, cx| s.open_add_modal(None, cx));
                    self.add_inputs.url.update(cx, |i, cx| i.focus(window, cx));
                    return;
                }
                "m" => {
                    self.store.update(cx, |s, cx| {
                        s.active_view = FilterView::MediaGrabber;
                        cx.notify();
                    });
                    return;
                }
                "b" => {
                    self.store.update(cx, |s, cx| {
                        s.active_view = FilterView::Batch;
                        cx.notify();
                    });
                    return;
                }
                "q" => {
                    self.store.update(cx, |s, cx| {
                        s.active_view = FilterView::Queues;
                        cx.notify();
                    });
                    return;
                }
                "," => {
                    self.store.update(cx, |s, cx| {
                        s.active_view = FilterView::Settings;
                        cx.notify();
                    });
                    return;
                }
                "f" => {
                    self.store.update(cx, |s, cx| {
                        if !s.active_view.is_table_view() {
                            s.active_view = FilterView::All;
                        }
                        s.search_bar_open = true;
                        cx.notify();
                    });
                    self.search_input.update(cx, |i, cx| i.focus(window, cx));
                    return;
                }
                "a" if self.focus_handle.is_focused(window) => {
                    self.store.update(cx, |s, cx| {
                        if s.active_view.is_table_view() {
                            let ids: Vec<String> =
                                s.visible_tasks().into_iter().map(|t| t.id.clone()).collect();
                            if s.checked_ids.len() == ids.len() && !ids.is_empty() {
                                s.checked_ids.clear();
                            } else {
                                s.checked_ids = ids.into_iter().collect();
                            }
                            cx.notify();
                        }
                    });
                    return;
                }
                _ => {}
            }
        }

        // Command Palette keyboard navigation (Up / Down / Enter)
        if self.store.read(cx).command_palette_open {
            match key {
                "up" => {
                    self.store.update(cx, |s, cx| {
                        s.command_palette_idx = s.command_palette_idx.saturating_sub(1);
                        cx.notify();
                    });
                    return;
                }
                "down" => {
                    let q = self.cmd_input.read(cx).value().to_string();
                    let len = build_command_palette_entries(self.store.read(cx), &q).len();
                    self.store.update(cx, |s, cx| {
                        if len > 0 {
                            s.command_palette_idx = (s.command_palette_idx + 1).min(len - 1);
                        }
                        cx.notify();
                    });
                    return;
                }
                "enter" => {
                    let q = self.cmd_input.read(cx).value().to_string();
                    let idx = self.store.read(cx).command_palette_idx;
                    let entries = build_command_palette_entries(self.store.read(cx), &q);
                    if let Some((_, _, act)) = entries.into_iter().nth(idx) {
                        self.store.update(cx, |s, cx| act(s, window, cx));
                    }
                    return;
                }
                _ => {}
            }
        }

        if key == "escape" {
            self.store.update(cx, |s, cx| {
                s.command_palette_open = false;
                s.add_modal = None;
                s.duplicate_modal = None;
                s.refresh_url_modal = None;
                s.delete_modal = None;
                s.checksum_modal = None;
                s.update_modal_open = false;
                s.context_menu_task_id = None;
                cx.notify();
            });
            return;
        }

        // Table-level shortcuts only when root container is focused (never hijack text inputs!)
        if self.focus_handle.is_focused(window) {
            let (in_table, has_modal) = {
                let s = self.store.read(cx);
                (
                    s.active_view.is_table_view(),
                    s.add_modal.is_some()
                        || s.duplicate_modal.is_some()
                        || s.refresh_url_modal.is_some()
                        || s.delete_modal.is_some()
                        || s.checksum_modal.is_some()
                        || s.update_modal_open
                        || s.command_palette_open
                        || s.context_menu_task_id.is_some(),
                )
            };
            if in_table && !has_modal {
                match key {
                    "space" => {
                        self.store.update(cx, |s, cx| {
                            if let Some(tk) = s.selected_task().cloned() {
                                if is_active_status(tk.status) {
                                    s.pause_task(tk.id, cx);
                                } else if tk.status != TaskStatus::Completed {
                                    s.resume_task(tk.id, cx);
                                }
                            }
                        });
                    }
                    "delete" => {
                        self.store.update(cx, |s, cx| {
                            let ids: Vec<String> = if !s.checked_ids.is_empty() {
                                s.checked_ids.iter().cloned().collect()
                            } else if let Some(tk) = s.selected_task() {
                                vec![tk.id.clone()]
                            } else {
                                Vec::new()
                            };
                            if !ids.is_empty() {
                                s.delete_modal = Some(DeleteConfirmState {
                                    task_ids: ids,
                                    delete_files: false,
                                });
                                cx.notify();
                            }
                        });
                    }
                    "enter" => {
                        self.store.update(cx, |s, cx| {
                            if let Some(tk) = s.selected_task().cloned() {
                                if tk.status == TaskStatus::Completed {
                                    s.open_task_file(tk.id, cx);
                                } else {
                                    s.request_open_transfer_window(tk.id);
                                    cx.notify();
                                }
                            }
                        });
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Render for MinDownloaderMainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_pending_inputs(window, cx);

        let s = self.store.read(cx);
        let t = s.theme();
        let vi = s.is_vi;
        let active_view = s.active_view;
        let inspector_open = s.inspector_open && active_view.is_table_view();
        let tasks = s.active_tasks_source();
        let count_all = tasks.len();
        let count_active = tasks.iter().filter(|tk| is_active_status(tk.status)).count();
        let count_done = tasks
            .iter()
            .filter(|tk| tk.status == TaskStatus::Completed)
            .count();
        let count_failed = s.failed_task_count();
        let count_queues = s.queues.len();
        let cat_counts = s.category_counts_all();
        let cat_filter = s.category_filter;
        let rpc_ok = s.rpc_status.running;
        let rpc_err = s.rpc_status.error.clone();
        let rpc_port = s
            .rpc_status
            .bound_port
            .unwrap_or(s.rpc_status.configured_port);
        let total_speed = s.total_speed_bps;
        let clip_on = s.settings.clipboard_monitor_enabled;
        let close_tray = s.settings.close_to_tray;
        let speed_limit_lbl = if s.settings.speed_limiter_enabled {
            if let Some(bps) = s.settings.global_speed_limit_bps {
                format!(
                    "{}: {}",
                    if vi { "Giới hạn" } else { "Limit" },
                    format_speed_compact(bps)
                )
            } else if vi {
                "Giới hạn: Không giới hạn".to_string()
            } else {
                "Limit: Unlimited".to_string()
            }
        } else if vi {
            "Giới hạn: Không giới hạn".to_string()
        } else {
            "Limit: Unlimited".to_string()
        };
        let theme_short = s.theme_mode.short_label();
        let disk_free = s.disk_free_label();
        let toast = s.toast.clone();
        let has_add_modal = s.add_modal.is_some();
        let has_dup_modal = s.duplicate_modal.is_some();
        let has_rf_modal = s.refresh_url_modal.is_some();
        let has_del_modal = s.delete_modal.is_some();
        let has_chk_modal = s.checksum_modal.is_some();
        let has_upd_modal = s.update_modal_open;
        let has_cmd_modal = s.command_palette_open;
        let has_ctx_modal = s.context_menu_task_id.is_some();
        let sel_task_id = s.selected_task().map(|tk| tk.id.clone());

        let st_drop = self.store.clone();
        let st_rpc_jump = self.store.clone();
        let st_cmd_tb = self.store.clone();
        let inp_cmd_tb = self.cmd_input.clone();
        let st_dz_tb = self.store.clone();
        let st_add_tb = self.store.clone();
        let st_res = self.store.clone();
        let st_pau = self.store.clone();
        let st_stop_all = self.store.clone();
        let st_retry_fail = self.store.clone();
        let st_del_tb = self.store.clone();
        let st_sha_tb = self.store.clone();
        let st_dir_tb = self.store.clone();
        let st_lim = self.store.clone();
        let st_clip = self.store.clone();
        let st_cap = self.store.clone();
        let st_tray = self.store.clone();
        let st_ins = self.store.clone();
        let st_toast = self.store.clone();

        let center_view = match active_view {
            FilterView::All | FilterView::Active | FilterView::Completed => {
                render_downloads_workspace(
                    &self.store,
                    &self.search_input,
                    &self.quick_url_input,
                    cx,
                )
                .into_any_element()
            }
            FilterView::MediaGrabber => render_media_grabber_view(
                &self.store,
                &self.media_url_input,
                &self.media_ref_input,
                &self.media_cookie_input,
                cx,
            )
            .into_any_element(),
            FilterView::Batch => render_batch_view(
                &self.store,
                &self.batch_pattern_input,
                &self.batch_ref_input,
                &self.batch_cookie_input,
                cx,
            )
            .into_any_element(),
            FilterView::Queues => render_queues_view(
                &self.store,
                &self.q_name_input,
                &self.q_speed_input,
                &self.q_start_input,
                &self.q_stop_input,
                cx,
            )
            .into_any_element(),
            FilterView::Settings => {
                render_settings_view(&self.store, &self.settings_fields, cx).into_any_element()
            }
        };

        div()
            .relative()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop(move |paths: &ExternalPaths, _win, cx| {
                let list = paths.paths().to_vec();
                st_drop.update(cx, |s, cx| s.import_dropped_paths(list, cx));
            })
            // 0. Aether Studio Pro Ambient Signature Aurora Wash
            .child(aether_ambient_backdrop(&t))
            // 1. Top 1.5px Aether Studio Pro Luminous Specular Rim
            .child(specular_top_rim(&t))
            // 2. Borderless Aether Titlebar
            .child(aether_titlebar(
                &t,
                "MinDownloader",
                "v4.0 GPUI",
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(aether_pill(
                        &t,
                        format!("↓ {}", format_speed_compact(total_speed)),
                        if total_speed > 0 {
                            PillTone::Ok
                        } else {
                            PillTone::Neutral
                        },
                    ))
                    .child(
                        div()
                            .id("tb-rpc-pill")
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                st_rpc_jump.update(cx, |s, cx| {
                                    s.active_view = FilterView::Settings;
                                    s.settings_tab = SettingsTab::Extension;
                                    cx.notify();
                                });
                            })
                            .child(aether_pill(
                                &t,
                                if rpc_ok {
                                    if vi {
                                        format!("RPC Extension: Đã nối (:{rpc_port})")
                                    } else {
                                        format!("RPC Extension: :{rpc_port}")
                                    }
                                } else if rpc_err.is_some() {
                                    if vi {
                                        format!("RPC Lỗi cổng :{rpc_port} !")
                                    } else {
                                        format!("RPC Port Error :{rpc_port} !")
                                    }
                                } else if vi {
                                    format!("RPC Extension: Đang khởi tạo :{rpc_port}")
                                } else {
                                    format!("RPC Extension: Starting :{rpc_port}")
                                },
                                if rpc_ok {
                                    PillTone::Ok
                                } else if rpc_err.is_some() {
                                    PillTone::Danger
                                } else {
                                    PillTone::Warn
                                },
                            )),
                    ),
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("tb-cmd")
                            .label(if vi {
                                "Tìm tệp tải & Lệnh...  Ctrl+K"
                            } else {
                                "Search downloads & commands...  Ctrl+K"
                            })
                            .on_click(move |_, win, cx| {
                                let open_now = st_cmd_tb.update(cx, |s, cx| {
                                    s.command_palette_open = !s.command_palette_open;
                                    s.command_palette_idx = 0;
                                    cx.notify();
                                    s.command_palette_open
                                });
                                if open_now {
                                    inp_cmd_tb.update(cx, |i, cx| {
                                        i.set_value("", win, cx);
                                        i.focus(win, cx);
                                    });
                                }
                            }),
                    )
                    .child(Button::new("tb-dz").label("Dropzone").on_click(
                        move |_, _, cx| {
                            st_dz_tb.update(cx, |s, cx| s.request_toggle_dropzone(cx));
                        },
                    ))
                    .child(
                        Button::new("tb-add")
                            .primary()
                            .label(if vi { "+ Thêm URL" } else { "+ Add URL" })
                            .on_click(move |_, _, cx| {
                                st_add_tb.update(cx, |s, cx| s.open_add_modal(None, cx));
                            }),
                    ),
            ))
            // 3. Workstation Toolbar
            .child(
                aether_toolbar(&t)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("act-res")
                                    .primary()
                                    .label(if vi { "Tiếp tục" } else { "Resume" })
                                    .on_click({
                                        let sid = sel_task_id.clone();
                                        move |_, _, cx| {
                                            st_res.update(cx, |s, cx| {
                                                if let Some(ref id) = sid {
                                                    s.resume_task(id.clone(), cx);
                                                } else {
                                                    s.resume_all(cx);
                                                }
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new("act-pau")
                                    .label(if vi { "Tạm dừng" } else { "Pause" })
                                    .on_click({
                                        let sid = sel_task_id.clone();
                                        move |_, _, cx| {
                                            st_pau.update(cx, |s, cx| {
                                                if let Some(ref id) = sid {
                                                    s.pause_task(id.clone(), cx);
                                                } else {
                                                    s.pause_all(cx);
                                                }
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new("act-stopall")
                                    .label(if vi { "Dừng hết" } else { "Stop All" })
                                    .on_click(move |_, _, cx| {
                                        st_stop_all.update(cx, |s, cx| s.pause_all(cx));
                                    }),
                            )
                            .child(if count_failed > 0 {
                                Button::new("act-retry-fail")
                                    .warning()
                                    .label(if vi {
                                        format!("Thử lại lỗi ({count_failed})")
                                    } else {
                                        format!("Retry Failed ({count_failed})")
                                    })
                                    .on_click(move |_, _, cx| {
                                        st_retry_fail
                                            .update(cx, |s, cx| s.retry_failed_tasks(cx));
                                    })
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            })
                            .child(
                                Button::new("act-del")
                                    .label(if vi { "Xóa" } else { "Delete" })
                                    .on_click({
                                        let sid = sel_task_id.clone();
                                        move |_, _, cx| {
                                            st_del_tb.update(cx, |s, cx| {
                                                let ids: Vec<String> = if !s.checked_ids.is_empty()
                                                {
                                                    s.checked_ids.iter().cloned().collect()
                                                } else if let Some(ref id) = sid {
                                                    vec![id.clone()]
                                                } else {
                                                    Vec::new()
                                                };
                                                if !ids.is_empty() {
                                                    s.delete_modal = Some(DeleteConfirmState {
                                                        task_ids: ids,
                                                        delete_files: false,
                                                    });
                                                    cx.notify();
                                                }
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new("act-sha")
                                    .label(if vi {
                                        "Kiểm tra SHA-256"
                                    } else {
                                        "Verify SHA-256"
                                    })
                                    .on_click({
                                        let sid = sel_task_id.clone();
                                        move |_, _, cx| {
                                            if let Some(ref id) = sid {
                                                st_sha_tb.update(cx, |s, cx| {
                                                    s.open_checksum_modal(id.clone(), cx);
                                                });
                                            }
                                        }
                                    }),
                            )
                            .child(
                                Button::new("act-dir")
                                    .label(if vi { "Mở thư mục" } else { "Open Folder" })
                                    .on_click({
                                        let sid = sel_task_id.clone();
                                        move |_, _, cx| {
                                            if let Some(ref id) = sid {
                                                st_dir_tb.update(cx, |s, cx| {
                                                    s.open_task_folder(id.clone(), cx);
                                                });
                                            }
                                        }
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("act-limit")
                                    .label(speed_limit_lbl)
                                    .on_click(move |_, _, cx| {
                                        st_lim.update(cx, |s, cx| {
                                            s.cycle_global_speed_limit(cx);
                                        });
                                    }),
                            )
                            .child({
                                let mut b = Button::new("act-clip").label(if vi {
                                    "Tự bắt Clipboard"
                                } else {
                                    "Auto Clipboard"
                                });
                                if clip_on {
                                    b = b.primary().outline();
                                }
                                b.on_click(move |_, _, cx| {
                                    st_clip.update(cx, |s, cx| {
                                        s.settings.clipboard_monitor_enabled =
                                            !s.settings.clipboard_monitor_enabled;
                                        s.save_settings(cx);
                                    });
                                })
                            })
                            .child(
                                Button::new("act-cap")
                                    .label(if vi {
                                        "Cửa sổ Bắt link"
                                    } else {
                                        "Capture Link"
                                    })
                                    .on_click(move |_, _, cx| {
                                        st_cap.update(cx, |s, cx| {
                                            s.request_open_capture_window(None, cx);
                                        });
                                    }),
                            )
                            .child({
                                let mut b = Button::new("act-tray").label(if vi {
                                    "Khay hệ thống"
                                } else {
                                    "System Tray"
                                });
                                if close_tray {
                                    b = b.primary().outline();
                                }
                                b.on_click(move |_, _, cx| {
                                    st_tray.update(cx, |s, cx| {
                                        s.settings.close_to_tray = !s.settings.close_to_tray;
                                        s.save_settings(cx);
                                    });
                                })
                            })
                            .child({
                                let mut b = Button::new("act-ins").label(if vi {
                                    "Chi tiết"
                                } else {
                                    "Inspector"
                                });
                                if inspector_open {
                                    b = b.primary().outline();
                                }
                                b.on_click(move |_, _, cx| {
                                    st_ins.update(cx, |s, cx| {
                                        s.inspector_open = !s.inspector_open;
                                        cx.notify();
                                    });
                                })
                            }),
                    ),
            )
            // 4. Main 3-Pane Body (Sidebar: 7 Views + 6 Auto Categories | Center Stage | 286px Inspector)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .overflow_hidden()
                    // Left Persistent Sidebar
                    .child(
                        div()
                            .id("left-sidebar-scroll")
                            .w(px(214.0))
                            .h_full()
                            .flex_shrink_0()
                            .overflow_y_scroll()
                            .bg(t.rail_bg)
                            .border_r_1()
                            .border_color(t.divider)
                            .p_2p5()
                            .flex()
                            .flex_col()
                            .gap_1()
                            // Upper Group: 7 KHÔNG GIAN (FILTERVIEW)
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_size(px(10.0))
                                    .font_bold()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "7 KHÔNG GIAN (FILTERVIEW)"
                                    } else {
                                        "7 WORKSPACES (FILTERVIEW)"
                                    }),
                            )
                            .children(FilterView::ALL.into_iter().enumerate().map(|(i, view)| {
                                let se = self.store.clone();
                                let badge = match view {
                                    FilterView::All => {
                                        Some(SharedString::from(format!("{count_all}")))
                                    }
                                    FilterView::Active => {
                                        Some(SharedString::from(format!("{count_active}")))
                                    }
                                    FilterView::Completed => {
                                        Some(SharedString::from(format!("{count_done}")))
                                    }
                                    FilterView::MediaGrabber => Some(SharedString::from("HLS")),
                                    FilterView::Batch => Some(SharedString::from("URL")),
                                    FilterView::Queues => {
                                        Some(SharedString::from(format!("{count_queues}")))
                                    }
                                    FilterView::Settings => Some(SharedString::from("RPC")),
                                };
                                let is_active = active_view == view
                                    && !(view.is_table_view() && cat_filter.is_some());
                                aether_nav_item(
                                    ("nav-v", i),
                                    &t,
                                    view.label(vi),
                                    badge,
                                    is_active,
                                )
                                .on_click(move |_, _, cx| {
                                    se.update(cx, |s, cx| {
                                        s.active_view = view;
                                        if view.is_table_view() {
                                            s.category_filter = None;
                                        }
                                        cx.notify();
                                    });
                                })
                            }))
                            // Lower Group: PHÂN LOẠI TỰ ĐỘNG (All 6 min-core categories accurately labeled!)
                            .child(
                                div()
                                    .mt_3()
                                    .px_2()
                                    .py_1()
                                    .text_size(px(10.0))
                                    .font_bold()
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "PHÂN LOẠI TỰ ĐỘNG"
                                    } else {
                                        "AUTO CATEGORIES"
                                    }),
                            )
                            .children(cat_counts.into_iter().enumerate().map(|(idx, (cat, cnt))| {
                                let se = self.store.clone();
                                let lbl = match (cat, vi) {
                                    (DownloadCategory::Video, true) => "Video & Phim 4K",
                                    (DownloadCategory::Video, false) => "Video & 4K Media",
                                    (DownloadCategory::Compressed, true) => "Tệp nén (ZIP/RAR)",
                                    (DownloadCategory::Compressed, false) => "Archives (ZIP/RAR)",
                                    (DownloadCategory::Programs, true) => "Phần mềm & ISO",
                                    (DownloadCategory::Programs, false) => "Programs & ISO",
                                    (DownloadCategory::Music, true) => "Âm nhạc & Audio",
                                    (DownloadCategory::Music, false) => "Music & Audio",
                                    (DownloadCategory::Documents, true) => "Tài liệu (PDF/DOC)",
                                    (DownloadCategory::Documents, false) => "Documents (PDF/DOC)",
                                    (DownloadCategory::Other, true) => "Tệp khác",
                                    (DownloadCategory::Other, false) => "Other Files",
                                };
                                aether_nav_item(
                                    ("cat-side", idx),
                                    &t,
                                    lbl,
                                    Some(SharedString::from(format!("{cnt}"))),
                                    cat_filter == Some(cat),
                                )
                                .on_click(move |_, _, cx| {
                                    se.update(cx, |s, cx| {
                                        s.toggle_sidebar_category(Some(cat), cx);
                                    });
                                })
                            })),
                    )
                    // Center Workspace Container
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(t.stage_bg)
                            .p_3()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(center_view),
                    )
                    // Right Inspector (286px)
                    .child(if inspector_open {
                        render_slide_inspector(&self.store, cx).into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            )
            // 5. Bottom Telemetry Statusbar
            .child(aether_statusbar(
                &t,
                if vi {
                    format!(
                        "Engine min-core Rust · {count_active} đang tải · MV3 Extension {} (127.0.0.1:{rpc_port})",
                        if rpc_ok {
                            "Đã nối"
                        } else if rpc_err.is_some() {
                            "Lỗi cổng"
                        } else {
                            "Đang mở"
                        }
                    )
                } else {
                    format!(
                        "Engine min-core Rust · {count_active} active · MV3 Extension {} (127.0.0.1:{rpc_port})",
                        if rpc_ok {
                            "Connected"
                        } else if rpc_err.is_some() {
                            "Port Error"
                        } else {
                            "Starting"
                        }
                    )
                },
                format!("SQLite WAL · {disk_free} · Ed25519 · {theme_short} · v4.0 GPUI"),
            ))
            // 6. Floating Toast Banner
            .child(if let Some((msg, is_err)) = toast {
                div()
                    .id("dl-toast")
                    .absolute()
                    .bottom(px(42.0))
                    .right(px(18.0))
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .bg(if is_err { t.danger_bg } else { t.ok_bg })
                    .border_1()
                    .border_color(if is_err { t.danger } else { t.ok })
                    .text_xs()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        st_toast.update(cx, |s, cx| {
                            s.toast = None;
                            cx.notify();
                        });
                    })
                    .child(msg)
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            // 7. Modals & Overlays
            .child(if has_add_modal {
                render_add_download_modal(&self.store, &self.add_inputs, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_dup_modal {
                render_duplicate_prompt_modal(&self.store, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_rf_modal {
                render_refresh_url_modal(&self.store, &self.refresh_inputs, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_del_modal {
                render_delete_confirm_modal(&self.store, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_chk_modal {
                render_checksum_modal(&self.store, &self.checksum_expected_input, cx)
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_upd_modal {
                render_update_modal(&self.store, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_cmd_modal {
                render_command_palette_modal(&self.store, &self.cmd_input, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(if has_ctx_modal {
                render_context_menu_modal(&self.store, cx).into_any_element()
            } else {
                div().into_any_element()
            })
    }
}

fn attach_parent_console_for_cli() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn run_smoke_test() {
    use crate::store::SettingsTab;
    use crate::telemetry::SpeedHistorySampler;
    use minstudio_gpui::{AetherTheme, AppId, BackdropStatus, app_logo_png_bytes};
    use std::collections::HashSet;

    for mode in ThemeMode::ALL {
        let status = if mode.is_translucent() {
            BackdropStatus::AcrylicActive
        } else {
            BackdropStatus::Disabled
        };
        let t = AetherTheme::resolve(AppId::MinDownloader, mode, None, status);
        assert_eq!(t.app_id, AppId::MinDownloader);
        assert!(t.cta_ink.a >= 0.99);
    }
    assert!(
        !app_logo_png_bytes(AppId::MinDownloader).is_empty(),
        "MinLogo v2.0 PNG asset for MinDownloader must be embedded"
    );
    assert_eq!(FilterView::ALL.len(), 7);
    assert_eq!(SettingsTab::ALL.len(), 5);

    let roles = [
        WindowRole::Main,
        WindowRole::CaptureWindow("cap-smoke".into()),
        WindowRole::TransferWindow("tx-smoke".into()),
        WindowRole::DropzoneWindow,
    ];
    let titles: HashSet<String> = roles.iter().map(|r| r.title(true)).collect();
    assert_eq!(titles.len(), 4);

    let mut sampler = SpeedHistorySampler::new(60);
    sampler.record(10_000_000, std::time::Instant::now());
    assert_eq!(sampler.as_vec().len(), 60);

    let defaults = min_core::models::AppSettings::default();
    assert_eq!(defaults.rpc_port, 46890);

    println!(
        "MinDownloader v{} Pure Rust GPUI smoke-test OK: AppId::MinDownloader (Velocity Azure) x {} modes · 7 Views · 5 Settings Tabs · 4 IDM Windows · MV3 RPC :{} + SingleInstance + MinLogo v2.0.",
        env!("CARGO_PKG_VERSION"),
        ThemeMode::ALL.len(),
        defaults.rpc_port,
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke-test") {
        attach_parent_console_for_cli();
        run_smoke_test();
        return;
    }

    let is_autostart = args.iter().any(|a| a == min_core::win_native::AUTOSTART_ARG);
    let explicit_hidden = args
        .iter()
        .any(|a| matches!(a.as_str(), "--minimized" | "--hidden" | "--tray"));

    // Acquire Win32 Single-Instance Mutex BEFORE booting GPUI or binding RPC port 46890!
    // If another instance is already running, it wakes/focuses that window and exits cleanly.
    let instance_guard = match SingleInstanceGuard::acquire(
        SINGLE_INSTANCE_MUTEX,
        SINGLE_INSTANCE_EVENT,
        "MinDownloader",
        is_autostart || explicit_hidden,
    ) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => return,
        Err(err) => {
            tracing::warn!("SingleInstanceGuard acquire warning: {err}");
            None
        }
    };

    let _ = tracing_subscriber::fmt()
        .with_env_filter("mindownloader_gpui=info,min_core=info")
        .try_init();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let store = cx.new(|_| DownloaderStore::new());
            let mut guard = instance_guard;
            if let Some(ref mut g) = guard {
                let wake_tx = store.read(cx).event_sender();
                g.start_activation_listener(move || {
                    let _ = wake_tx.send(AsyncEvent::ShowMainWindow);
                });
            }
            let (title, start_hidden, theme_mode) = {
                let s = store.read(cx);
                let hidden = explicit_hidden || (is_autostart && s.settings.start_minimized_to_tray);
                (WindowRole::Main.title(s.is_vi), hidden, s.theme_mode)
            };
            let bounds = Bounds::centered(None, size(px(1380.0), px(860.0)), cx);
            let options = aether_window_options(
                title,
                bounds,
                Some(size(px(1020.0), px(660.0))),
                theme_mode,
            );
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MinDownloaderMainView::new(store, guard, start_hidden, window, cx))
            })
            .detach();
        });
}
