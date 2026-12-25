//! Windows 11 Native DWM Backdrop, Rounded Corners, Topmost & Overlay Helpers for GPUI 0.3.

use gpui_kit::{
    Bounds, Pixels, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, component::TitleBar,
};
use minstudio_tokens::ThemeMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropPreference {
    /// Windows 11 Acrylic blurred glass (default for Aether Studio Pro).
    #[default]
    Win11Acrylic,
    /// Windows 11 Mica desktop-tinted backdrop.
    Win11Mica,
    /// Crystal-clear 0-blur see-through glass.
    ClearGlass,
}

impl BackdropPreference {
    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Win11Acrylic => "Win11 Acrylic (Kính mờ)",
            Self::Win11Mica => "Win11 Mica (Sâu mềm)",
            Self::ClearGlass => "Xuyên rõ (0-Blur)",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Win11Acrylic => "Win11 Acrylic (Frosted Glass)",
            Self::Win11Mica => "Win11 Mica (Soft Depth)",
            Self::ClearGlass => "Clear Glass (0-Blur)",
        }
    }

    pub const fn label(self, is_vi: bool) -> &'static str {
        if is_vi {
            self.label_vi()
        } else {
            self.label_en()
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Win11Acrylic => Self::Win11Mica,
            Self::Win11Mica => Self::ClearGlass,
            Self::ClearGlass => Self::Win11Acrylic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropStatus {
    #[default]
    Disabled,
    AcrylicActive,
    MicaActive,
    ClearGlassActive,
    OpaqueFallback,
}

impl BackdropStatus {
    pub const fn is_translucent_active(self) -> bool {
        matches!(
            self,
            Self::AcrylicActive | Self::MicaActive | Self::ClearGlassActive
        )
    }
}

/// Checks Windows `EnableTransparency` registry setting so translucent themes degrade cleanly.
pub fn windows_transparency_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
            RegOpenKeyExW,
        };
        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
                .encode_utf16()
                .collect();
        let value: Vec<u16> = "EnableTransparency\0".encode_utf16().collect();
        unsafe {
            let mut hkey = core::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) == 0 {
                let mut data: u32 = 1;
                let mut size = core::mem::size_of::<u32>() as u32;
                let rc = RegGetValueW(
                    hkey,
                    core::ptr::null(),
                    value.as_ptr(),
                    RRF_RT_REG_DWORD,
                    core::ptr::null_mut(),
                    &mut data as *mut u32 as *mut _,
                    &mut size,
                );
                RegCloseKey(hkey);
                if rc == 0 {
                    return data != 0;
                }
            }
        }
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Applies Aether Studio Pro backdrop & Win11 dark/rounded DWM attributes live to a GPUI window.
pub fn apply_window_backdrop(
    mode: ThemeMode,
    pref: BackdropPreference,
    window: &mut Window,
) -> BackdropStatus {
    let transparency_ok = windows_transparency_enabled();
    let (appearance, status) = if !mode.is_translucent() {
        (WindowBackgroundAppearance::Opaque, BackdropStatus::Disabled)
    } else if !transparency_ok {
        (
            WindowBackgroundAppearance::Opaque,
            BackdropStatus::OpaqueFallback,
        )
    } else {
        match pref {
            BackdropPreference::Win11Acrylic => (
                WindowBackgroundAppearance::Blurred,
                BackdropStatus::AcrylicActive,
            ),
            BackdropPreference::Win11Mica => (
                WindowBackgroundAppearance::MicaBackdrop,
                BackdropStatus::MicaActive,
            ),
            BackdropPreference::ClearGlass => (
                WindowBackgroundAppearance::Transparent,
                BackdropStatus::ClearGlassActive,
            ),
        }
    };

    window.set_background_appearance(appearance);
    apply_win11_dwm_polish(window, mode.is_dark());
    status
}

/// Returns the raw native Win32 HWND (`isize`) for Windows interop (focus, hide-to-tray, ITaskbarList3).
pub fn window_hwnd(window: &Window) -> Option<isize> {
    #[cfg(target_os = "windows")]
    {
        win32_hwnd(window).map(|h| h as isize)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}

#[cfg(target_os = "windows")]
fn win32_hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => {
            Some(h.hwnd.get() as *mut core::ffi::c_void as windows_sys::Win32::Foundation::HWND)
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn apply_win11_dwm_polish(window: &Window, is_dark: bool) {
    use core::ffi::c_void;
    use windows_sys::Win32::Foundation::BOOL;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };

    let Some(hwnd) = win32_hwnd(window) else {
        return;
    };
    unsafe {
        let dark_val: BOOL = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_val as *const BOOL as *const c_void,
            core::mem::size_of::<BOOL>() as u32,
        );
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const c_void,
            core::mem::size_of_val(&round) as u32,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_win11_dwm_polish(_window: &Window, _is_dark: bool) {}

/// Toggles Windows `HWND_TOPMOST` (for Mini-Player, PinWindow, RecorderHud, Edge Shelf, MinKey HUD).
pub fn set_window_topmost(window: &Window, topmost: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(
                    hwnd,
                    insert_after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, topmost);
    }
}

/// Toggles click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) for HUD / Overlay windows.
pub fn set_window_click_through(window: &Window, enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if enabled {
                    ex |= (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
                } else {
                    ex &= !(WS_EX_TRANSPARENT as isize);
                }
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, enabled);
    }
}

/// Standard Aether Studio Pro main window options (custom borderless titlebar + Win11 glass).
pub fn aether_window_options(
    title: impl Into<gpui_kit::SharedString>,
    bounds: Bounds<Pixels>,
    min_size: Option<gpui_kit::Size<Pixels>>,
    mode: ThemeMode,
) -> WindowOptions {
    let window_background = if mode.is_translucent() && windows_transparency_enabled() {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Opaque
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: min_size,
        window_background,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// Floating always-on-top PopUp / Overlay window options.
pub fn popup_window_options(
    title: Option<gpui_kit::SharedString>,
    bounds: Bounds<Pixels>,
    transparent_overlay: bool,
) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        kind: WindowKind::PopUp,
        window_background: if transparent_overlay {
            WindowBackgroundAppearance::Transparent
        } else if windows_transparency_enabled() {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        },
        titlebar: title.map(|t| TitlebarOptions {
            title: Some(t),
            appears_transparent: true,
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}
