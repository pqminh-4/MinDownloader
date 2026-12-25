//! **MinDownloader MinSetup v4** — Pure Rust GPUI Split-Hero SFX Installer & Clean Uninstaller.
//!
//! 100% Pure Rust GPUI (`minstudio_gpui::setup_shell` + `MinLogo v2.0` + `AetherButton` v4.1).
//! Zero WebView2 · Zero PowerShell interpolation · Single-UAC `ShellExecuteExW` ·
//! Synchronous NSIS uninstall (`_?=`) · Zip-Slip & Zip-Bomb safe MV3 Extension extraction.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod installer_ops;

use crate::installer_ops::{
    InstallOptions, InstallResult, InstallScope, SetupDefaults, execute_installation,
    execute_uninstall, format_gb, get_free_disk_bytes, has_embedded_payload, launch_app,
    load_setup_defaults, open_folder_safe, sanitize_install_dir,
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI, load_minstudio_fonts};
use minstudio_gpui::gpui_kit::{
    self, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px, size,
    component::{
        StyledExt,
        input::{Input, InputState},
    },
};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MinSetupAppSpec, PillTone,
    SetupInstallScope, SetupWizardStep, ThemeMode, aether_ambient_backdrop, aether_card,
    aether_pill, aether_progress_bar, aether_statusbar, aether_titlebar, aether_window_options,
    app_logo_png_bytes, apply_gpui_theme, apply_window_backdrop, render_setup_hero_panel,
    specular_top_rim,
};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

enum WorkerEvent {
    Progress {
        percent: f32,
        stage_key: String,
    },
    InstallDone(Result<InstallResult, String>),
    UninstallDone(Result<(), String>),
}

fn translate_stage(stage_key: &str, english: bool) -> String {
    match (stage_key, english) {
        ("closing_existing", false) => "Đang đóng tiến trình MinDownloader cũ...".into(),
        ("closing_existing", true) => "Stopping running MinDownloader instances...".into(),
        ("unpacking_payload", false) => "Đang giải nén gói cài đặt Pure Rust SFX...".into(),
        ("unpacking_payload", true) => "Unpacking Pure Rust SFX installer payload...".into(),
        ("installing_core", false) => {
            "Đang cài đặt MinDownloader.exe, lối tắt & khóa Registry...".into()
        }
        ("installing_core", true) => {
            "Installing MinDownloader.exe, shortcuts & Registry entries...".into()
        }
        ("extracting_extension", false) => {
            "Đang giải nén tiện ích trình duyệt Chrome / Edge / Firefox MV3...".into()
        }
        ("extracting_extension", true) => {
            "Extracting Chrome / Edge / Firefox MV3 browser extension...".into()
        }
        ("finalizing", false) => "Đang hoàn tất cấu hình khởi động cùng Windows...".into(),
        ("finalizing", true) => "Finalizing Windows startup & integration settings...".into(),
        ("completed", false) => "Cài đặt MinDownloader v4 hoàn tất!".into(),
        ("completed", true) => "MinDownloader v4 installation completed!".into(),
        (other, _) => other.to_string(),
    }
}

struct MinDownloaderSetupView {
    defaults: SetupDefaults,
    theme_mode: ThemeMode,
    backdrop_pref: BackdropPreference,
    backdrop_status: BackdropStatus,
    english: bool,
    step: SetupWizardStep,
    scope: InstallScope,
    install_dir: String,
    dir_input: Entity<InputState>,
    free_disk_bytes: u64,

    // Real Windows 11 integration toggles (100% wired to installer_ops)
    create_desktop_shortcut: bool,
    launch_at_startup: bool,
    extract_extension: bool,

    // Live install/uninstall worker state
    progress: f32,
    status_line: String,
    logs: Vec<String>,
    result: Option<InstallResult>,
    error_message: Option<String>,
    rx: Option<Receiver<WorkerEvent>>,
    folder_rx: Option<Receiver<Option<String>>>,
    disk_rx: Option<Receiver<u64>>,
    rt: Option<tokio::runtime::Runtime>,
}

impl MinDownloaderSetupView {
    fn new(
        uninstall_mode: bool,
        english: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        load_minstudio_fonts(cx);
        let theme_mode = ThemeMode::VisionGlass;
        let backdrop_pref = BackdropPreference::default();
        let backdrop_status = apply_window_backdrop(theme_mode, backdrop_pref, window);
        let t = AetherTheme::resolve(AppId::MinDownloader, theme_mode, None, backdrop_status);
        apply_gpui_theme(&t, Some(window), cx);

        let defaults = load_setup_defaults();
        let scope = defaults.existing_scope.unwrap_or(InstallScope::CurrentUser);
        let install_dir = defaults
            .existing_install_dir
            .clone()
            .unwrap_or_else(|| match scope {
                InstallScope::CurrentUser => defaults.current_user_dir.clone(),
                InstallScope::AllUsers => defaults.all_users_dir.clone(),
            });
        let launch_at_startup = defaults.existing_launch_at_startup;

        let init_dir = install_dir.clone();
        let dir_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx);
            st.set_value(init_dir, window, cx);
            st
        });

        let step = if uninstall_mode {
            SetupWizardStep::UninstallConfirm
        } else {
            SetupWizardStep::Welcome
        };

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .ok();

        // Poll worker progress, folder picker, disk-space probes, and custom path input at 60ms
        let dir_sync = dir_input.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let ok = cx.update(|window, cx| {
                    let typed_dir = dir_sync.read(cx).value().to_string();
                    let _ = this.update(cx, |view, cx| {
                        let mut dirty = false;
                        if view.step == SetupWizardStep::Welcome && view.install_dir != typed_dir {
                            view.install_dir = typed_dir;
                            view.spawn_disk_probe();
                            view.error_message = None;
                            dirty = true;
                        }
                        if view.poll_worker(window, cx) {
                            dirty = true;
                        }
                        if dirty {
                            cx.notify();
                            window.refresh();
                        }
                    });
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut view = Self {
            defaults,
            theme_mode,
            backdrop_pref,
            backdrop_status,
            english,
            step,
            scope,
            install_dir,
            dir_input,
            free_disk_bytes: 0,
            create_desktop_shortcut: true,
            launch_at_startup,
            extract_extension: true,
            progress: 0.0,
            status_line: String::new(),
            logs: Vec::new(),
            result: None,
            error_message: None,
            rx: None,
            folder_rx: None,
            disk_rx: None,
            rt,
        };
        view.spawn_disk_probe();
        view
    }

    fn spawn_disk_probe(&mut self) {
        let dir = self.install_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.disk_rx = Some(rx);
        if let Some(rt) = &self.rt {
            rt.spawn_blocking(move || {
                let _ = tx.send(get_free_disk_bytes(&dir));
            });
        } else {
            std::thread::spawn(move || {
                let _ = tx.send(get_free_disk_bytes(&dir));
            });
        }
    }

    fn theme(&self) -> AetherTheme {
        AetherTheme::resolve(
            AppId::MinDownloader,
            self.theme_mode,
            None,
            self.backdrop_status,
        )
    }

    fn setup_scope(&self) -> SetupInstallScope {
        match self.scope {
            InstallScope::CurrentUser => SetupInstallScope::CurrentUser,
            InstallScope::AllUsers => SetupInstallScope::AllUsers,
        }
    }

    fn set_install_dir(&mut self, dir: String, window: &mut Window, cx: &mut Context<Self>) {
        self.install_dir = dir.clone();
        self.spawn_disk_probe();
        self.error_message = None;
        self.dir_input.update(cx, |st, cx| {
            st.set_value(dir, window, cx);
        });
    }

    fn select_scope(&mut self, scope: InstallScope, window: &mut Window, cx: &mut Context<Self>) {
        self.scope = scope;
        let next_dir = match scope {
            InstallScope::CurrentUser => self.defaults.current_user_dir.clone(),
            InstallScope::AllUsers => self.defaults.all_users_dir.clone(),
        };
        self.set_install_dir(next_dir, window, cx);
    }

    fn poll_worker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut finished = false;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                changed = true;
                match ev {
                    WorkerEvent::Progress { percent, stage_key } => {
                        self.progress = percent.clamp(0.0, 1.0);
                        let msg = translate_stage(&stage_key, self.english);
                        self.status_line = msg.clone();
                        if self.logs.last().map(String::as_str) != Some(msg.as_str()) {
                            self.logs.push(msg);
                        }
                    }
                    WorkerEvent::InstallDone(res) => {
                        finished = true;
                        match res {
                            Ok(r) => {
                                self.progress = 1.0;
                                self.result = Some(r);
                                self.error_message = None;
                                self.step = SetupWizardStep::Complete;
                            }
                            Err(err) => {
                                self.error_message = Some(err);
                                self.step = SetupWizardStep::Welcome;
                            }
                        }
                    }
                    WorkerEvent::UninstallDone(res) => {
                        finished = true;
                        match res {
                            Ok(()) => {
                                self.progress = 1.0;
                                self.defaults = load_setup_defaults();
                                self.error_message = None;
                                self.step = SetupWizardStep::UninstallComplete;
                            }
                            Err(err) => {
                                self.error_message = Some(err);
                                self.step = SetupWizardStep::UninstallConfirm;
                            }
                        }
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }

        let mut picked_dir: Option<String> = None;
        let mut folder_done = false;
        if let Some(frx) = &self.folder_rx {
            while let Ok(chosen) = frx.try_recv() {
                folder_done = true;
                if let Some(path) = chosen {
                    picked_dir = Some(path);
                }
            }
        }
        if folder_done {
            self.folder_rx = None;
        }
        if let Some(dir) = picked_dir {
            self.set_install_dir(dir, window, cx);
            changed = true;
        }

        let mut disk_done = false;
        if let Some(drx) = &self.disk_rx {
            while let Ok(bytes) = drx.try_recv() {
                disk_done = true;
                if self.free_disk_bytes != bytes {
                    self.free_disk_bytes = bytes;
                    changed = true;
                }
            }
        }
        if disk_done {
            self.disk_rx = None;
        }
        changed
    }

    fn start_install(&mut self) {
        if self.step.is_busy() {
            return;
        }
        if let Err(err) = sanitize_install_dir(&self.install_dir) {
            self.error_message = Some(err);
            return;
        }

        self.step = SetupWizardStep::Installing;
        self.progress = 0.08;
        self.error_message = None;
        self.logs.clear();
        self.status_line = if self.english {
            "Preparing Pure Rust MinDownloader v4 installation...".into()
        } else {
            "Đang khởi tạo cài đặt MinDownloader v4 thuần Rust...".into()
        };
        self.logs.push(self.status_line.clone());

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = InstallOptions {
            scope: self.scope,
            install_dir: self.install_dir.clone(),
            create_desktop_shortcut: self.create_desktop_shortcut,
            launch_at_startup: self.launch_at_startup,
            extract_extension: self.extract_extension,
        };

        let work = move || {
            let tx_prog = tx.clone();
            let res = execute_installation(opts, move |pct, stage| {
                let _ = tx_prog.send(WorkerEvent::Progress {
                    percent: (pct as f32) / 100.0,
                    stage_key: stage.to_string(),
                });
            });
            let _ = tx.send(WorkerEvent::InstallDone(res));
        };
        if let Some(rt) = &self.rt {
            rt.spawn_blocking(work);
        } else {
            std::thread::spawn(work);
        }
    }

    fn start_uninstall(&mut self) {
        if self.step.is_busy() {
            return;
        }
        self.step = SetupWizardStep::Uninstalling;
        self.progress = 0.25;
        self.error_message = None;
        self.logs.clear();
        self.status_line = if self.english {
            "Safely removing MinDownloader binaries, shortcuts & registry keys...".into()
        } else {
            "Đang gỡ cài đặt sạch MinDownloader, lối tắt & khóa Registry...".into()
        };
        self.logs.push(self.status_line.clone());

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let work = move || {
            let res = execute_uninstall();
            let _ = tx.send(WorkerEvent::UninstallDone(res));
        };
        if let Some(rt) = &self.rt {
            rt.spawn_blocking(work);
        } else {
            std::thread::spawn(work);
        }
    }

    fn pick_install_dir_async(&mut self) {
        let initial = self.install_dir.clone();
        let title = if self.english {
            "Choose MinDownloader Install Folder"
        } else {
            "Chọn thư mục cài đặt MinDownloader"
        };
        let (tx, rx) = mpsc::channel();
        self.folder_rx = Some(rx);
        let normalize_picked = |picked: std::path::PathBuf| {
            let final_p = if picked
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.eq_ignore_ascii_case("Min Downloader"))
                .unwrap_or(false)
            {
                picked
            } else {
                picked.join("Min Downloader")
            };
            final_p.to_string_lossy().to_string()
        };
        if let Some(rt) = &self.rt {
            rt.spawn(async move {
                let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
                let init_p = std::path::PathBuf::from(&initial);
                if init_p.is_dir() {
                    dialog = dialog.set_directory(&init_p);
                } else if let Some(parent) = init_p.parent()
                    && parent.is_dir()
                {
                    dialog = dialog.set_directory(parent);
                }
                let chosen = dialog
                    .pick_folder()
                    .await
                    .map(|h| normalize_picked(h.path().to_path_buf()));
                let _ = tx.send(chosen);
            });
        } else {
            std::thread::spawn(move || {
                let mut dialog = rfd::FileDialog::new().set_title(title);
                let init_p = std::path::PathBuf::from(&initial);
                if init_p.is_dir() {
                    dialog = dialog.set_directory(&init_p);
                } else if let Some(parent) = init_p.parent()
                    && parent.is_dir()
                {
                    dialog = dialog.set_directory(parent);
                }
                let chosen = dialog.pick_folder().map(normalize_picked);
                let _ = tx.send(chosen);
            });
        }
    }

    fn checkbox_row(
        id: &'static str,
        t: &AetherTheme,
        checked: bool,
        english: bool,
        (title, subtitle): (&'static str, &'static str),
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px_2p5()
            .py_2()
            .rounded(px(8.0))
            .bg(if checked { t.accent_soft } else { t.inset_bg })
            .border_1()
            .border_color(if checked { t.accent_border } else { t.divider })
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_2p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
                cx.notify();
            }))
            .child(
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .rounded(px(4.0))
                    .bg(if checked { t.accent_from } else { t.card_bg })
                    .border_1()
                    .border_color(if checked {
                        t.accent_from
                    } else {
                        t.border_strong
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .font_bold()
                    .text_color(t.cta_ink)
                    .child(if checked { "✓" } else { "" }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(t.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .font_semibold()
                    .text_color(if checked { t.ok } else { t.text_muted })
                    .child(if checked {
                        if english { "On" } else { "Bật" }
                    } else if english {
                        "Off"
                    } else {
                        "Tắt"
                    }),
            )
    }

    fn scope_card(
        id: &'static str,
        t: &AetherTheme,
        selected: bool,
        title: &'static str,
        subtitle: &'static str,
        target_scope: InstallScope,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .px_3()
            .py_2p5()
            .rounded(px(9.0))
            .bg(if selected { t.accent_soft } else { t.card_bg })
            .border_1()
            .border_color(if selected {
                t.accent_border
            } else {
                t.border_hairline
            })
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap_0p5()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_scope(target_scope, window, cx);
                cx.notify();
            }))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(t.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(if selected {
                        t.accent_text
                    } else {
                        t.text_muted
                    })
                    .child(subtitle),
            )
    }
}

impl Render for MinDownloaderSetupView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let en = self.english;
        let ver = &self.defaults.version;
        let spec = MinSetupAppSpec::for_app(AppId::MinDownloader);
        let mut branding = spec.to_branding(en);
        branding.version = SharedString::from(format!("v{ver}"));
        branding.package_size_label = SharedString::from(if has_embedded_payload() {
            format!("~{} MB (SFX NSIS + MV3)", self.defaults.estimated_size_mb)
        } else {
            format!("~{} MB (Dev · no payload)", self.defaults.estimated_size_mb)
        });

        let hero_progress = match self.step {
            SetupWizardStep::Installing | SetupWizardStep::Uninstalling => Some(self.progress),
            SetupWizardStep::Complete | SetupWizardStep::UninstallComplete => Some(1.0),
            _ => None,
        };

        let right_panel = match self.step {
            SetupWizardStep::Welcome => {
                let cta_label = if self.defaults.existing_install_dir.is_some() {
                    if en {
                        format!("Upgrade to v{ver} →")
                    } else {
                        format!("Nâng cấp lên v{ver} →")
                    }
                } else if en {
                    "Install Now →".to_string()
                } else {
                    "Cài đặt ngay →".to_string()
                };

                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p_5()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            // Header row
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(FONT_DISPLAY)
                                            .font_bold()
                                            .text_lg()
                                            .child(if en {
                                                "Install Options"
                                            } else {
                                                "Tùy chọn Cài đặt"
                                            }),
                                    )
                                    .children(self.defaults.existing_install_dir.as_ref().map(
                                        |_| {
                                            aether_pill(
                                                &t,
                                                if en {
                                                    "Existing Install Detected"
                                                } else {
                                                    "Đã phát hiện bản hiện có"
                                                },
                                                PillTone::Accent,
                                            )
                                        },
                                    )),
                            )
                            // Install directory card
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
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(t.text_secondary)
                                                    .child(if en {
                                                        "Installation Folder"
                                                    } else {
                                                        "Thư mục cài đặt"
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.5))
                                                    .text_color(t.ok)
                                                    .child(format!(
                                                        "{}: {}",
                                                        if en { "Free" } else { "Còn trống" },
                                                        format_gb(self.free_disk_bytes)
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .font_family(FONT_MONO)
                                                    .child(Input::new(&self.dir_input)),
                                            )
                                            .child(
                                                Button::new("setup-browse")
                                                    .label(if en { "Browse…" } else { "Chọn…" })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.pick_install_dir_async();
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            )
                            // 2-Column Scope Selector (CurrentUser vs AllUsers — matching 13-minsetup.png)
                            .child(
                                div()
                                    .flex()
                                    .items_stretch()
                                    .gap_2p5()
                                    .child(Self::scope_card(
                                        "scope-user",
                                        &t,
                                        self.scope == InstallScope::CurrentUser,
                                        if en {
                                            "Current User (Recommended)"
                                        } else {
                                            "Chỉ người dùng này"
                                        },
                                        if en {
                                            "No UAC · Silent per-user updates"
                                        } else {
                                            "Không cần UAC · Cập nhật im lặng"
                                        },
                                        InstallScope::CurrentUser,
                                        cx,
                                    ))
                                    .child(Self::scope_card(
                                        "scope-machine",
                                        &t,
                                        self.scope == InstallScope::AllUsers,
                                        if en {
                                            "All Users (Program Files)"
                                        } else {
                                            "Toàn máy tính"
                                        },
                                        if en {
                                            "Program Files · Single UAC prompt"
                                        } else {
                                            "Program Files · Cần quyền Admin"
                                        },
                                        InstallScope::AllUsers,
                                        cx,
                                    )),
                            )
                            // Windows 11 Integration Toggles Card
                            .child(
                                aether_card(&t)
                                    .p_3()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(t.text_secondary)
                                            .child(if en {
                                                "Windows 11 Integrations"
                                            } else {
                                                "Tích hợp Windows 11"
                                            }),
                                    )
                                    .child(Self::checkbox_row(
                                        "chk-shortcut",
                                        &t,
                                        self.create_desktop_shortcut,
                                        en,
                                        (
                                            if en {
                                                "Create Desktop & Start Menu shortcuts"
                                            } else {
                                                "Tạo lối tắt Desktop & Start Menu"
                                            },
                                            if en {
                                                "Pin MinDownloader v4 with official MinLogo v2.0 icon."
                                            } else {
                                                "Ghim lối tắt MinDownloader v4 với biểu tượng chính thức MinLogo v2.0."
                                            },
                                        ),
                                        |this, _| {
                                            this.create_desktop_shortcut =
                                                !this.create_desktop_shortcut
                                        },
                                        cx,
                                    ))
                                    .child(Self::checkbox_row(
                                        "chk-extension",
                                        &t,
                                        self.extract_extension,
                                        en,
                                        (
                                            if en {
                                                "Bundle Chrome / Edge / Firefox MV3 Extension"
                                            } else {
                                                "Cài tiện ích mở rộng Chrome / Edge / Firefox MV3"
                                            },
                                            if en {
                                                "Extracts MV3 extension for RPC port 46890 & HLS/4K video grabbing."
                                            } else {
                                                "Giải nén tiện ích MV3 kết nối RPC cổng 46890 & bắt video HLS/4K."
                                            },
                                        ),
                                        |this, _| this.extract_extension = !this.extract_extension,
                                        cx,
                                    ))
                                    .child(Self::checkbox_row(
                                        "chk-autostart",
                                        &t,
                                        self.launch_at_startup,
                                        en,
                                        (
                                            if en {
                                                "Launch silently in System Tray with Windows"
                                            } else {
                                                "Khởi động thu gọn vào Khay hệ thống cùng Windows"
                                            },
                                            if en {
                                                "Register HKCU Run key (--autostart) for instant link capture."
                                            } else {
                                                "Đăng ký khóa HKCU Run (--autostart) sẵn sàng bắt link từ trình duyệt."
                                            },
                                        ),
                                        |this, _| this.launch_at_startup = !this.launch_at_startup,
                                        cx,
                                    )),
                            )
                            .children(self.error_message.clone().map(|err| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(t.danger_bg)
                                    .border_1()
                                    .border_color(t.danger)
                                    .text_xs()
                                    .text_color(t.danger)
                                    .child(err)
                            })),
                    )
                    // Footer actions
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Button::new("setup-to-uninst")
                                            .label(if en {
                                                "Uninstall Mode"
                                            } else {
                                                "Gỡ cài đặt sạch"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.error_message = None;
                                                this.step = SetupWizardStep::UninstallConfirm;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(if en {
                                                "Clean install · Zero bloatware"
                                            } else {
                                                "Bản cài sạch · Không phần mềm kèm"
                                            }),
                                    ),
                            )
                            .child(
                                Button::new("setup-install-now")
                                    .primary()
                                    .large()
                                    .label(cta_label)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_install();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element()
            }

            SetupWizardStep::Installing | SetupWizardStep::Uninstalling => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_lg()
                        .child(if self.step.is_uninstall_flow() {
                            if en {
                                "Clean Uninstalling MinDownloader..."
                            } else {
                                "Đang gỡ cài đặt sạch MinDownloader..."
                            }
                        } else if en {
                            "Installing MinDownloader v4..."
                        } else {
                            "Đang cài đặt MinDownloader v4..."
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.accent_text)
                        .child(self.status_line.clone()),
                )
                .child(aether_progress_bar(&t, self.progress, 8.0))
                .child(
                    aether_card(&t)
                        .p_3()
                        .bg(t.inset_bg)
                        .gap_1()
                        .children(self.logs.iter().rev().take(6).rev().map(|line| {
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(format!("› {line}"))
                        })),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(if en {
                            "Please keep this window open until system installation completes..."
                        } else {
                            "Vui lòng giữ cửa sổ mở cho đến khi tiến trình cài đặt hoàn tất..."
                        }),
                )
                .into_any_element(),

            SetupWizardStep::Complete => {
                let dir_str = self
                    .result
                    .as_ref()
                    .map(|r| r.install_dir.clone())
                    .unwrap_or_else(|| self.install_dir.clone());
                let ext_dir = self.result.as_ref().and_then(|r| r.extension_dir.clone());
                let ext_warn = self
                    .result
                    .as_ref()
                    .and_then(|r| r.extension_warning.clone());

                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p_5()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(aether_pill(
                                &t,
                                if en {
                                    "Installation Complete"
                                } else {
                                    "Cài đặt hoàn tất"
                                },
                                PillTone::Ok,
                            ))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_xl()
                                    .child(if en {
                                        format!("MinDownloader v{ver} is ready!")
                                    } else {
                                        format!("MinDownloader v{ver} đã sẵn sàng!")
                                    }),
                            )
                            .child(
                                aether_card(&t)
                                    .p_3()
                                    .bg(t.inset_bg)
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child(format!(
                                                "{}: {dir_str}",
                                                if en {
                                                    "Installed to"
                                                } else {
                                                    "Đã cài đặt tại"
                                                }
                                            )),
                                    ),
                            )
                            .children(ext_warn.map(|warn| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(t.warn_bg)
                                    .border_1()
                                    .border_color(t.warn)
                                    .text_xs()
                                    .text_color(t.warn)
                                    .child(warn)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child({
                                        let dir_open = dir_str.clone();
                                        Button::new("done-open-dir")
                                            .label(if en {
                                                "Open Install Folder"
                                            } else {
                                                "Mở thư mục cài đặt"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Err(err) = open_folder_safe(&dir_open) {
                                                    this.error_message = Some(err);
                                                    cx.notify();
                                                }
                                            }))
                                    })
                                    .children(ext_dir.map(|ext| {
                                        Button::new("done-open-ext")
                                            .label(if en {
                                                "Open MV3 Extension Folder"
                                            } else {
                                                "Mở thư mục Extension MV3"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Err(err) = open_folder_safe(&ext) {
                                                    this.error_message = Some(err);
                                                    cx.notify();
                                                }
                                            }))
                                    })),
                            )
                            .children(self.error_message.clone().map(|err| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(t.danger_bg)
                                    .border_1()
                                    .border_color(t.danger)
                                    .text_xs()
                                    .text_color(t.danger)
                                    .child(err)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("setup-close")
                                    .label(if en { "Close" } else { "Đóng" })
                                    .on_click(|_, window, _| window.remove_window()),
                            )
                            .child(
                                Button::new("setup-launch-now")
                                    .primary()
                                    .large()
                                    .label(if en {
                                        "Launch MinDownloader"
                                    } else {
                                        "Mở MinDownloader ngay"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let exe = this
                                            .result
                                            .as_ref()
                                            .map(|r| r.exe_path.clone())
                                            .unwrap_or_else(|| {
                                                std::path::Path::new(&this.install_dir)
                                                    .join("MinDownloader.exe")
                                                    .to_string_lossy()
                                                    .to_string()
                                            });
                                        match launch_app(&exe) {
                                            Ok(()) => window.remove_window(),
                                            Err(e) => {
                                                this.error_message = Some(e);
                                                cx.notify();
                                            }
                                        }
                                    })),
                            ),
                    )
                    .into_any_element()
            }

            SetupWizardStep::UninstallConfirm => {
                let detected_dir = self
                    .defaults
                    .existing_install_dir
                    .clone()
                    .unwrap_or_else(|| self.install_dir.clone());
                let has_uninstaller = self.defaults.existing_uninstaller_path.is_some();

                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p_5()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_lg()
                                    .child(if en {
                                        "Clean Uninstall MinDownloader"
                                    } else {
                                        "Gỡ cài đặt sạch MinDownloader"
                                    }),
                            )
                            .child(
                                aether_card(&t)
                                    .p_3()
                                    .bg(t.inset_bg)
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .text_xs()
                                            .child(div().text_color(t.text_muted).child(if en {
                                                "Target Folder"
                                            } else {
                                                "Thư mục mục tiêu"
                                            }))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_color(t.text_primary)
                                                    .child(detected_dir),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .text_xs()
                                            .child(div().text_color(t.text_muted).child(if en {
                                                "Removal Scope"
                                            } else {
                                                "Phạm vi dọn sạch"
                                            }))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_color(t.ok)
                                                    .child(if en {
                                                        "Binaries, Shortcuts & Registry (100%)"
                                                    } else {
                                                        "Tệp chương trình, Shortcut & Registry (100%)"
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(if en {
                                                "Manifest-safe synchronous NSIS uninstall (_?=). Downloaded files in your user folders are preserved."
                                            } else {
                                                "Gỡ đồng bộ an toàn theo manifest (_?=). Các tệp bạn đã tải xuống sẽ được giữ nguyên vẹn."
                                            }),
                                    ),
                            )
                            .children((!has_uninstaller).then(|| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(t.warn_bg)
                                    .border_1()
                                    .border_color(t.warn)
                                    .text_xs()
                                    .text_color(t.warn)
                                    .child(if en {
                                        "No existing MinDownloader uninstaller (uninstall.exe) was detected on this system."
                                    } else {
                                        "Chưa phát hiện bản cài đặt MinDownloader hiện có (uninstall.exe) trên máy này."
                                    })
                            }))
                            .children(self.error_message.clone().map(|err| {
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(t.danger_bg)
                                    .border_1()
                                    .border_color(t.danger)
                                    .text_xs()
                                    .text_color(t.danger)
                                    .child(err)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(
                                Button::new("uninst-back")
                                    .label(if en {
                                        "Back to Install"
                                    } else {
                                        "Quay lại cài đặt"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.error_message = None;
                                        this.step = SetupWizardStep::Welcome;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("uninst-confirm")
                                    .danger()
                                    .large()
                                    .disabled(!has_uninstaller)
                                    .label(if en {
                                        "Uninstall Cleanly"
                                    } else {
                                        "Gỡ cài đặt sạch"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_uninstall();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element()
            }

            SetupWizardStep::UninstallComplete => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(aether_pill(
                            &t,
                            if en {
                                "Cleanly Removed"
                            } else {
                                "Đã gỡ sạch"
                            },
                            PillTone::Ok,
                        ))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xl()
                                .child(if en {
                                    "MinDownloader has been cleanly removed."
                                } else {
                                    "Đã gỡ cài đặt sạch MinDownloader."
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(if en {
                                    "Program binaries, shortcuts, and Registry entries have been cleaned safely."
                                } else {
                                    "Các tệp chương trình, lối tắt và khóa Registry đã được dọn sạch an toàn."
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("uninst-reinstall")
                                .label(if en { "Reinstall" } else { "Cài đặt lại" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error_message = None;
                                    this.step = SetupWizardStep::Welcome;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("uninst-done-close")
                                .primary()
                                .label(if en { "Finish" } else { "Hoàn tất" })
                                .on_click(|_, window, _| window.remove_window()),
                        ),
                )
                .into_any_element(),
        };

        div()
            .relative()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .child(aether_ambient_backdrop(&t))
            .child(specular_top_rim(&t))
            .child(aether_titlebar(
                &t,
                "MinDownloader Setup",
                format!("MinSetup v{ver} GPUI"),
                div().flex().items_center().gap_1p5().child(aether_pill(
                    &t,
                    if has_embedded_payload() {
                        if en {
                            "Offline 1-File SFX"
                        } else {
                            "Cài đặt Offline · 1-File SFX"
                        }
                    } else if en {
                        "Dev Build (No Payload)"
                    } else {
                        "Bản dựng Dev (Chưa nhúng payload)"
                    },
                    if has_embedded_payload() {
                        PillTone::Ok
                    } else {
                        PillTone::Warn
                    },
                )),
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("setup-theme")
                            .label(self.theme_mode.short_label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.theme_mode = this.theme_mode.next();
                                this.backdrop_status = apply_window_backdrop(
                                    this.theme_mode,
                                    this.backdrop_pref,
                                    window,
                                );
                                let t = this.theme();
                                apply_gpui_theme(&t, Some(window), cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("setup-lang")
                            .label(if en { "EN" } else { "VI" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.english = !this.english;
                                cx.notify();
                            })),
                    ),
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .overflow_hidden()
                    .child(render_setup_hero_panel(
                        &t,
                        &branding,
                        Some(self.step),
                        Some(self.setup_scope()),
                        hero_progress,
                        en,
                    ))
                    .child(right_panel),
            )
            .child(aether_statusbar(
                &t,
                "MinSetup v4 · Pure Rust GPUI DirectX 11 · Zero WebView2 · Zero PowerShell",
                format!("MinDownloader v{ver} · {}", self.theme_mode.short_label()),
            ))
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
    assert!(
        !app_logo_png_bytes(AppId::MinDownloader).is_empty(),
        "MinLogo v2.0 PNG asset for MinDownloader must be embedded"
    );
    let spec = MinSetupAppSpec::for_app(AppId::MinDownloader);
    assert_eq!(spec.app_name, "MinDownloader");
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
    assert!(sanitize_install_dir(r"C:\Program Files\Min Downloader").is_ok());
    assert!(sanitize_install_dir(r"C:\..\Windows").is_err());
    let defaults = load_setup_defaults();
    println!(
        "MinDownloaderSetup v{} Pure Rust GPUI MinSetup v4 smoke-test OK (AppId::MinDownloader · Velocity Azure · embed_payload={} · MinLogo v2.0).",
        defaults.version,
        has_embedded_payload()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke-test") {
        attach_parent_console_for_cli();
        run_smoke_test();
        return;
    }
    let uninstall = args.iter().any(|a| a == "--uninstall");
    let english = args.iter().any(|a| a == "--en" || a == "--lang=en");

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(None, size(px(920.0), px(610.0)), cx);
            let options = aether_window_options(
                "MinDownloader Setup v4 · MinSetup GPUI",
                bounds,
                Some(size(px(820.0), px(560.0))),
                ThemeMode::VisionGlass,
            );
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MinDownloaderSetupView::new(uninstall, english, window, cx))
            })
            .detach();
        });
}
