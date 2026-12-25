//! Native Windows System Tray (`Shell_NotifyIconW`) running on a dedicated Win32 message-only thread.
//! Delivers left-click reveal and context-menu commands into `DownloaderStore` via an unbounded channel.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowMain,
    NewDownload,
    OpenMediaGrabber,
    PauseAll,
    ResumeAll,
    ToggleDropzone,
    CheckUpdate,
    ExitApp,
}

#[cfg(target_os = "windows")]
mod imp {
    use super::TrayAction;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use std::thread::JoinHandle;
    use tokio::sync::mpsc;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MF_SEPARATOR,
        MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
        WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
        WNDCLASSW,
    };

    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    const TRAY_UID: u32 = 0x4D49_4E47; // "MING"
    const CMD_SHOW: usize = 1001;
    const CMD_NEW: usize = 1002;
    const CMD_MEDIA: usize = 1003;
    const CMD_RESUME_ALL: usize = 1004;
    const CMD_PAUSE_ALL: usize = 1005;
    const CMD_DROPZONE: usize = 1006;
    const CMD_UPDATE: usize = 1007;
    const CMD_EXIT: usize = 1008;

    static TRAY_TX: OnceLock<mpsc::UnboundedSender<TrayAction>> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn emit(action: TrayAction) {
        if let Some(tx) = TRAY_TX.get() {
            let _ = tx.send(action);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY_CALLBACK => {
                let event = (lparam & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                        emit(TrayAction::ShowMain);
                    }
                    WM_RBUTTONUP => {
                        let menu = unsafe { CreatePopupMenu() };
                        if !menu.is_null() {
                            let add = |id: usize, label: &str| {
                                let w = wide(label);
                                unsafe {
                                    AppendMenuW(menu, MF_STRING, id, w.as_ptr());
                                }
                            };
                            add(CMD_SHOW, "Mở MinDownloader GPUI / Open");
                            add(CMD_NEW, "Thêm liên kết mới (Ctrl+N)");
                            add(CMD_MEDIA, "Bắt Media / Video Studio (Ctrl+M)");
                            unsafe {
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            }
                            add(CMD_RESUME_ALL, "Tiếp tục tất cả / Resume All");
                            add(CMD_PAUSE_ALL, "Tạm dừng tất cả / Pause All");
                            add(CMD_DROPZONE, "Bật/Tắt Vùng thả nổi (Dropzone)");
                            unsafe {
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            }
                            add(CMD_UPDATE, "Kiểm tra cập nhật (Ed25519)");
                            add(CMD_EXIT, "Thoát hoàn toàn / Exit");

                            let mut pt = POINT { x: 0, y: 0 };
                            unsafe {
                                GetCursorPos(&mut pt);
                                SetForegroundWindow(hwnd);
                                TrackPopupMenu(
                                    menu,
                                    TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                                    pt.x,
                                    pt.y,
                                    0,
                                    hwnd,
                                    null(),
                                );
                                DestroyMenu(menu);
                            }
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                match wparam & 0xFFFF {
                    CMD_SHOW => emit(TrayAction::ShowMain),
                    CMD_NEW => emit(TrayAction::NewDownload),
                    CMD_MEDIA => emit(TrayAction::OpenMediaGrabber),
                    CMD_RESUME_ALL => emit(TrayAction::ResumeAll),
                    CMD_PAUSE_ALL => emit(TrayAction::PauseAll),
                    CMD_DROPZONE => emit(TrayAction::ToggleDropzone),
                    CMD_UPDATE => emit(TrayAction::CheckUpdate),
                    CMD_EXIT => emit(TrayAction::ExitApp),
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                unsafe {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                unsafe {
                    PostQuitMessage(0);
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub struct TrayController {
        hwnd: isize,
        thread: Option<JoinHandle<()>>,
    }

    impl TrayController {
        pub fn start(tx: mpsc::UnboundedSender<TrayAction>) -> Option<Self> {
            let _ = TRAY_TX.set(tx);
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<isize>();

            let handle = std::thread::Builder::new()
                .name("min-gpui-tray".to_string())
                .spawn(move || unsafe {
                    let hinstance = GetModuleHandleW(null());
                    let class_name = wide("MinDownloaderGpuiTrayClass");
                    let wc = WNDCLASSW {
                        style: 0,
                        lpfnWndProc: Some(tray_wnd_proc),
                        cbClsExtra: 0,
                        cbWndExtra: 0,
                        hInstance: hinstance,
                        hIcon: null_mut(),
                        hCursor: null_mut(),
                        hbrBackground: null_mut(),
                        lpszMenuName: null(),
                        lpszClassName: class_name.as_ptr(),
                    };
                    RegisterClassW(&wc);

                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        wide("MinDownloaderGpuiTray").as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        hinstance,
                        null(),
                    );
                    if hwnd.is_null() {
                        let _ = ready_tx.send(0);
                        return;
                    }

                    let mut hicon = LoadIconW(hinstance, std::ptr::without_provenance::<u16>(1));
                    if hicon.is_null() {
                        hicon = LoadIconW(null_mut(), IDI_APPLICATION);
                    }

                    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    nid.hWnd = hwnd;
                    nid.uID = TRAY_UID;
                    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                    nid.uCallbackMessage = WM_TRAY_CALLBACK;
                    nid.hIcon = hicon;

                    let tip = wide(&format!(
                        "MinDownloader GPUI v{} — Velocity Azure",
                        env!("CARGO_PKG_VERSION")
                    ));
                    for (i, ch) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
                        nid.szTip[i] = *ch;
                    }
                    Shell_NotifyIconW(NIM_ADD, &nid);

                    let _ = ready_tx.send(hwnd as isize);

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    Shell_NotifyIconW(NIM_DELETE, &nid);
                })
                .ok()?;

            let hwnd = ready_rx.recv().ok().unwrap_or(0);
            if hwnd == 0 {
                let _ = handle.join();
                return None;
            }
            Some(Self {
                hwnd,
                thread: Some(handle),
            })
        }

        pub fn set_tooltip(&self, tip_text: &str) {
            if self.hwnd == 0 {
                return;
            }
            unsafe {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = self.hwnd as HWND;
                nid.uID = TRAY_UID;
                nid.uFlags = NIF_TIP;
                let tip = wide(tip_text);
                for (i, ch) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
                    nid.szTip[i] = *ch;
                }
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
        pub fn shutdown(&mut self) {
            if self.hwnd != 0 {
                let hwnd = self.hwnd as HWND;
                self.hwnd = 0;
                unsafe {
                    let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::TrayAction;
    use tokio::sync::mpsc;

    pub struct TrayController;

    impl TrayController {
        pub fn start(_tx: mpsc::UnboundedSender<TrayAction>) -> Option<Self> {
            Some(Self)
        }
        pub fn set_tooltip(&self, _tip_text: &str) {}
        pub fn shutdown(&mut self) {}
    }
}

pub use imp::TrayController;
