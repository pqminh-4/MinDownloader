//! Pure Rust native Windows installer backend for MinDownloader MinSetup v4.0.
//! Zero WebView2, zero PowerShell command interpolation, single-UAC `ShellExecuteExW`,
//! clean NSIS uninstall, and strict Zip-Slip + Zip-Bomb safe extraction.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_EXT_EXTRACT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_EXT_ENTRIES: usize = 512;

#[cfg(feature = "embed-payload")]
pub static NSIS_PAYLOAD: &[u8] = include_bytes!("../payload/min-downloader-nsis.exe");
#[cfg(not(feature = "embed-payload"))]
pub static NSIS_PAYLOAD: &[u8] = &[];

#[cfg(feature = "embed-payload")]
pub static EXTENSION_ZIP: &[u8] = include_bytes!("../payload/browser-extension.zip");
#[cfg(not(feature = "embed-payload"))]
pub static EXTENSION_ZIP: &[u8] = &[];

pub const fn has_embedded_payload() -> bool {
    cfg!(feature = "embed-payload")
}

pub fn get_free_disk_bytes(path_str: &str) -> u64 {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let mut probe = PathBuf::from(path_str);
        while !probe.exists() {
            if let Some(p) = probe.parent() {
                probe = p.to_path_buf();
            } else {
                break;
            }
        }
        let wide: Vec<u16> = OsStr::new(&probe)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail as *mut u64,
                &mut total_bytes as *mut u64,
                &mut total_free as *mut u64,
            )
        };
        if ok != 0 {
            return free_avail;
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = path_str;
    0
}

pub fn format_gb(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    format!("{gb:.1} GB")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallScope {
    CurrentUser,
    AllUsers,
}

#[derive(Debug, Clone)]
pub struct SetupDefaults {
    pub version: String,
    pub current_user_dir: String,
    pub all_users_dir: String,
    pub existing_install_dir: Option<String>,
    pub existing_scope: Option<InstallScope>,
    pub existing_uninstaller_path: Option<String>,
    pub existing_launch_at_startup: bool,
    pub estimated_size_mb: u32,
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub scope: InstallScope,
    pub install_dir: String,
    pub create_desktop_shortcut: bool,
    pub launch_at_startup: bool,
    pub extract_extension: bool,
}

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub install_dir: String,
    pub exe_path: String,
    pub extension_dir: Option<String>,
    pub extension_warning: Option<String>,
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn default_current_user_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
        .join("Min Downloader")
}

pub fn default_all_users_dir() -> PathBuf {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    PathBuf::from(pf).join("Min Downloader")
}

pub fn strip_win32_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path.to_path_buf()
}

/// Validates and normalizes an installation directory strictly (rejects relative paths,
/// parent traversal `..`, control characters, quotes, and shell metacharacters, while safely
/// allowing legitimate Windows username paths containing spaces, Unicode, or apostrophes).
pub fn sanitize_install_dir(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_string();
    if trimmed.is_empty() {
        return Err("Thư mục cài đặt không được để trống.".to_string());
    }
    if trimmed.chars().any(|c| {
        c.is_control() || matches!(c, '"' | '|' | '&' | '<' | '>' | '*' | '?')
    }) {
        return Err("Đường dẫn cài đặt chứa ký tự không được phép.".to_string());
    }
    let path = Path::new(&trimmed);
    if !path.is_absolute() {
        return Err("Đường dẫn cài đặt phải là đường dẫn tuyệt đối (ví dụ C:\\...).".to_string());
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Đường dẫn cài đặt không được chứa '..'.".to_string());
        }
    }
    // Prevent installing directly into a drive root like C:\
    let non_root_count = path
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if non_root_count == 0 {
        return Err("Không thể cài đặt trực tiếp vào thư mục gốc ổ đĩa.".to_string());
    }
    Ok(trimmed)
}

/// Builds the exact NSIS silent command-line arguments (`/D=` MUST be last and unquoted per NSIS spec).
pub fn build_nsis_args(opts: &InstallOptions, clean_dir: &str) -> Vec<String> {
    let mut args = vec!["/S".to_string()];
    match opts.scope {
        InstallScope::AllUsers => args.push("/AllUsers".to_string()),
        InstallScope::CurrentUser => args.push("/CurrentUser".to_string()),
    }
    if !opts.create_desktop_shortcut {
        args.push("/NODESKTOP".to_string());
    }
    if !opts.extract_extension {
        args.push("/NOEXT".to_string());
    }
    if !opts.launch_at_startup {
        args.push("/NOAUTOSTART".to_string());
    }
    args.push(format!("/D={clean_dir}"));
    args
}

/// Builds synchronous NSIS uninstall arguments (`_?=` keeps the uninstaller in-process so callers wait for completion).
pub fn build_uninstall_args(install_dir: &str) -> String {
    format!("/S _?={install_dir}")
}

#[cfg(target_os = "windows")]
fn query_registry_string_with_flags(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
    sam_desired: u32,
) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    let open_rc = unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, sam_desired, &mut hkey) };
    if open_rc != ERROR_SUCCESS {
        return None;
    }

    let mut val_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let size_rc = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if size_rc != ERROR_SUCCESS
        || byte_len == 0
        || (val_type != REG_SZ && val_type != REG_EXPAND_SZ)
    {
        unsafe { RegCloseKey(hkey) };
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut actual_len = byte_len;
    let read_rc = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut actual_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if read_rc != ERROR_SUCCESS {
        return None;
    }

    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let decoded = String::from_utf16_lossy(&buf[..end])
        .trim()
        .trim_matches('"')
        .to_string();
    (!decoded.is_empty()).then_some(decoded)
}

#[cfg(target_os = "windows")]
fn query_registry_string_utf16(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    query_registry_string_with_flags(root, subkey, value_name, KEY_READ | KEY_WOW64_64KEY)
        .or_else(|| {
            query_registry_string_with_flags(root, subkey, value_name, KEY_READ | KEY_WOW64_32KEY)
        })
}

pub fn find_installed_exe(dir: &Path) -> Option<PathBuf> {
    for name in ["MinDownloader.exe", "min-downloader.exe"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_uninstaller_exe(dir: &Path) -> Option<PathBuf> {
    for name in ["uninstall.exe", "Uninstall.exe", "unins000.exe"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn detect_existing_install() -> (Option<String>, Option<InstallScope>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        for (root, subkey, val, scope) in [
            (
                HKEY_CURRENT_USER,
                r"Software\Min Studio\Min Downloader",
                "InstallDir",
                InstallScope::CurrentUser,
            ),
            (
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                InstallScope::CurrentUser,
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"Software\Min Studio\Min Downloader",
                "InstallDir",
                InstallScope::AllUsers,
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                InstallScope::AllUsers,
            ),
        ] {
            if let Some(raw) = query_registry_string_utf16(root, subkey, val) {
                let p = PathBuf::from(&raw);
                if find_installed_exe(&p).is_some() {
                    let uninst = find_uninstaller_exe(&p).map(|u| u.to_string_lossy().to_string());
                    return (Some(p.to_string_lossy().to_string()), Some(scope), uninst);
                }
            }
        }
    }

    for (dir, scope) in [
        (default_current_user_dir(), InstallScope::CurrentUser),
        (default_all_users_dir(), InstallScope::AllUsers),
    ] {
        if find_installed_exe(&dir).is_some() {
            let uninst = find_uninstaller_exe(&dir).map(|u| u.to_string_lossy().to_string());
            return (
                Some(dir.to_string_lossy().to_string()),
                Some(scope),
                uninst,
            );
        }
    }

    (None, None, None)
}

pub fn detect_existing_startup_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
        query_registry_string_utf16(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Min Downloader",
        )
        .is_some()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn load_setup_defaults() -> SetupDefaults {
    let (existing_install_dir, existing_scope, existing_uninstaller_path) =
        detect_existing_install();
    let estimated_size_mb = if has_embedded_payload() {
        let compressed = NSIS_PAYLOAD.len().saturating_add(EXTENSION_ZIP.len()) as u64;
        // LZMA SFX expands roughly ~2.4x on disk; clamp to at least 1 MiB.
        ((compressed.saturating_mul(12) / 5).div_ceil(1024 * 1024) as u32).max(1)
    } else {
        16
    };
    SetupDefaults {
        version: env!("CARGO_PKG_VERSION").to_string(),
        current_user_dir: default_current_user_dir().to_string_lossy().to_string(),
        all_users_dir: default_all_users_dir().to_string_lossy().to_string(),
        existing_install_dir,
        existing_scope,
        existing_uninstaller_path,
        existing_launch_at_startup: detect_existing_startup_enabled(),
        estimated_size_mb,
    }
}

fn run_hidden_command(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

pub fn stop_running_instances() {
    for exe in ["MinDownloader.exe", "min-downloader.exe"] {
        let _ = run_hidden_command("taskkill", &["/IM", exe]);
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    for exe in ["MinDownloader.exe", "min-downloader.exe"] {
        let _ = run_hidden_command("taskkill", &["/IM", exe, "/F"]);
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
}

/// Runs an executable elevated with a single native Win32 UAC prompt (`ShellExecuteExW` + `"runas"`)
/// and waits synchronously for its real exit code — ZERO PowerShell!
#[cfg(target_os = "windows")]
fn run_elevated_and_wait(exe: &Path, params: &str) -> Result<u32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();
    let file_w: Vec<u16> = exe
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(Some(0)).collect();

    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpVerb = verb_w.as_ptr();
        sei.lpFile = file_w.as_ptr();
        sei.lpParameters = params_w.as_ptr();
        sei.nShow = SW_HIDE;

        if ShellExecuteExW(&mut sei) == 0 {
            let err = GetLastError();
            if err == ERROR_CANCELLED {
                return Err(
                    "Bạn đã hủy xác nhận quyền Quản trị (UAC). Chọn 'Chỉ cho tôi (Current User)' để cài không cần quyền Admin."
                        .to_string(),
                );
            }
            return Err(format!("Không thể khởi chạy tiến trình Quản trị (Win32 error {err})."));
        }

        if sei.hProcess.is_null() {
            return Err("Hệ điều hành không trả về handle tiến trình cài đặt.".to_string());
        }

        WaitForSingleObject(sei.hProcess, INFINITE);
        let mut exit_code: u32 = 0;
        GetExitCodeProcess(sei.hProcess, &mut exit_code);
        CloseHandle(sei.hProcess);
        Ok(exit_code)
    }
}

#[cfg(not(target_os = "windows"))]
fn run_elevated_and_wait(_exe: &Path, _params: &str) -> Result<u32, String> {
    Err("Elevation is only supported on Windows.".to_string())
}

/// Zip-Slip + Zip-Bomb bounded extractor for bundled MV3 `browser-extension.zip`.
pub fn extract_extension_zip_bytes(zip_bytes: &[u8], dest: &Path) -> Result<PathBuf, String> {
    if zip_bytes.is_empty() {
        return Err("Embedded browser-extension.zip payload is empty.".to_string());
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| e.to_string())?;
    if archive.len() > MAX_EXT_ENTRIES {
        return Err("Extension archive exceeds maximum allowed entry count.".to_string());
    }

    let mut total_written: u64 = 0;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = file.enclosed_name() else {
            continue;
        };
        let out_path = dest.join(&enclosed);
        if file.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let remaining = MAX_EXT_EXTRACT_BYTES.saturating_sub(total_written);
            let mut limited = file.take(remaining.saturating_add(1));
            let mut out = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut limited, &mut out).map_err(|e| e.to_string())?;
            total_written = total_written.saturating_add(copied);
            if total_written > MAX_EXT_EXTRACT_BYTES {
                let _ = fs::remove_file(&out_path);
                return Err("Extension archive exceeded 32 MiB extraction safety cap.".to_string());
            }
        }
    }
    Ok(dest.to_path_buf())
}

pub fn execute_installation(
    opts: InstallOptions,
    on_progress: impl Fn(u8, &str),
) -> Result<InstallResult, String> {
    if NSIS_PAYLOAD.is_empty() {
        return Err(
            "Bản dựng dev này chưa nhúng gói cài đặt NSIS (cần build với --features embed-payload)."
                .to_string(),
        );
    }

    let clean_dir = sanitize_install_dir(&opts.install_dir)?;

    on_progress(12, "closing_existing");
    stop_running_instances();

    on_progress(28, "unpacking_payload");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir = std::env::temp_dir().join(format!("min-dl-setup-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&temp_dir).map_err(|e| format!("Không thể tạo thư mục tạm: {e}"))?;
    let _temp_guard = TempDirGuard(temp_dir.clone());

    let temp_payload = temp_dir.join("min-downloader-nsis.exe");
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_payload)
            .map_err(|e| format!("Không thể tạo tệp cài đặt tạm: {e}"))?;
        f.write_all(NSIS_PAYLOAD)
            .map_err(|e| format!("Không thể ghi gói cài đặt: {e}"))?;
    }

    on_progress(55, "installing_core");
    let nsis_args = build_nsis_args(&opts, &clean_dir);
    let exit_code = match opts.scope {
        InstallScope::AllUsers => {
            let param_line = nsis_args.join(" ");
            run_elevated_and_wait(&temp_payload, &param_line)?
        }
        InstallScope::CurrentUser => {
            let mut cmd = Command::new(&temp_payload);
            cmd.env("__COMPAT_LAYER", "RunAsInvoker");
            for (idx, a) in nsis_args.iter().enumerate() {
                if idx + 1 == nsis_args.len() {
                    #[cfg(target_os = "windows")]
                    cmd.raw_arg(a);
                    #[cfg(not(target_os = "windows"))]
                    cmd.arg(a);
                } else {
                    cmd.arg(a);
                }
            }
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let st = cmd
                .status()
                .map_err(|e| format!("Không thể chạy tiến trình cài đặt: {e}"))?;
            st.code().unwrap_or(1) as u32
        }
    };

    if exit_code != 0 {
        return Err(format!("Quá trình cài đặt kết thúc với mã lỗi ({exit_code})."));
    }

    on_progress(82, "extracting_extension");
    let install_path = PathBuf::from(&clean_dir);
    let primary_ext_dir = install_path.join("browser-extension");
    let (extension_dir, extension_warning) = if opts.extract_extension {
        if primary_ext_dir.join("manifest.json").is_file() {
            (Some(primary_ext_dir.to_string_lossy().to_string()), None)
        } else if !EXTENSION_ZIP.is_empty() {
            match extract_extension_zip_bytes(EXTENSION_ZIP, &primary_ext_dir) {
                Ok(p) => (Some(p.to_string_lossy().to_string()), None),
                Err(_) => {
                    let fallback = default_current_user_dir().join("browser-extension");
                    match extract_extension_zip_bytes(EXTENSION_ZIP, &fallback) {
                        Ok(p) => (
                            Some(p.to_string_lossy().to_string()),
                            Some(
                                "Program Files được bảo vệ; tiện ích đã giải nén vào thư mục người dùng."
                                    .to_string(),
                            ),
                        ),
                        Err(e) => (None, Some(format!("Không thể giải nén tiện ích: {e}"))),
                    }
                }
            }
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    on_progress(95, "finalizing");
    let exe_path = find_installed_exe(&install_path)
        .unwrap_or_else(|| install_path.join("MinDownloader.exe"));

    if opts.launch_at_startup {
        let run_val = format!("\"{}\" --autostart", exe_path.to_string_lossy());
        let _ = run_hidden_command(
            "reg",
            &[
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Min Downloader",
                "/t",
                "REG_SZ",
                "/d",
                &run_val,
                "/f",
            ],
        );
    } else {
        let _ = run_hidden_command(
            "reg",
            &[
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Min Downloader",
                "/f",
            ],
        );
    }

    on_progress(100, "completed");
    Ok(InstallResult {
        install_dir: clean_dir,
        exe_path: exe_path.to_string_lossy().to_string(),
        extension_dir,
        extension_warning,
    })
}

pub fn execute_uninstall() -> Result<(), String> {
    let (install_dir_opt, scope_opt, uninst_opt) = detect_existing_install();
    let uninst_str = uninst_opt
        .ok_or_else(|| "Không tìm thấy trình gỡ cài đặt hiện có (uninstall.exe).".to_string())?;
    let install_dir = install_dir_opt
        .unwrap_or_else(|| Path::new(&uninst_str).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
    let uninst_path = PathBuf::from(&uninst_str);
    let is_all_users = scope_opt == Some(InstallScope::AllUsers);

    stop_running_instances();
    let _ = run_hidden_command(
        "reg",
        &[
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "Min Downloader",
            "/f",
        ],
    );

    let dir_p = PathBuf::from(&install_dir);
    let mut waited_async_self_delete = false;

    if is_all_users {
        // Run NSIS uninstaller elevated WITHOUT `_?=` so NSIS copies itself to %TEMP% and
        // deletes `uninstall.exe` + empty `Program Files\Min Downloader` under its own Admin token
        // with a single UAC prompt (avoiding unelevated permission failures on Program Files).
        let exit_code = run_elevated_and_wait(&uninst_path, "/S")?;
        if exit_code != 0 {
            return Err(format!("Gỡ cài đặt thất bại với mã lỗi ({exit_code})."));
        }
        waited_async_self_delete = true;
    } else {
        let params = build_uninstall_args(&install_dir);
        let mut cmd = Command::new(&uninst_path);
        // NSIS sets `RequestExecutionLevel highest`; force RunAsInvoker for CurrentUser installs
        // so standard users do not hit OS error 740 (ERROR_ELEVATION_REQUIRED).
        cmd.env("__COMPAT_LAYER", "RunAsInvoker");
        #[cfg(target_os = "windows")]
        {
            cmd.raw_arg(&params);
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(target_os = "windows"))]
        cmd.arg(&params);

        match cmd.status() {
            Ok(status) => {
                let exit_code = status.code().unwrap_or(1) as u32;
                if exit_code != 0 {
                    return Err(format!("Gỡ cài đặt thất bại với mã lỗi ({exit_code})."));
                }
            }
            Err(err) if err.raw_os_error() == Some(740) => {
                // Fallback to elevated uninstall if directory requires admin permissions.
                let exit_code = run_elevated_and_wait(&uninst_path, "/S")?;
                if exit_code != 0 {
                    return Err(format!("Gỡ cài đặt thất bại với mã lỗi ({exit_code})."));
                }
                waited_async_self_delete = true;
            }
            Err(err) => {
                return Err(format!("Không thể chạy trình gỡ cài đặt: {err}"));
            }
        }
    }

    if waited_async_self_delete {
        // Wait up to 15 seconds for NSIS's elevated temp uninstaller process to remove the payload.
        for _ in 0..60 {
            if !uninst_path.exists() && find_installed_exe(&dir_p).is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if find_installed_exe(&dir_p).is_some() {
            return Err(
                "Trình gỡ cài đặt chưa xóa xong tệp chương trình (có thể đang bị khóa)."
                    .to_string(),
            );
        }
    } else {
        // Remove the uninstaller itself after `_?=` synchronous exit (NSIS leaves uninstall.exe when _?= is used).
        let _ = fs::remove_file(&uninst_path);
        let _ = fs::remove_dir(&dir_p); // only removes if empty (manifest-safe!)
    }

    // Also clean any fallback CurrentUser extension directory extracted during an AllUsers install.
    let user_fallback_dir = default_current_user_dir();
    if is_all_users
        && user_fallback_dir != dir_p
        && find_installed_exe(&user_fallback_dir).is_none()
    {
        let _ = fs::remove_dir_all(user_fallback_dir.join("browser-extension"));
        let _ = fs::remove_dir_all(user_fallback_dir.join("browser-extension-firefox"));
        let _ = fs::remove_dir(&user_fallback_dir);
    }

    Ok(())
}

pub fn open_folder_safe(path: &str) -> Result<(), String> {
    let canonical = Path::new(path)
        .canonicalize()
        .map_err(|e| format!("Thư mục không tồn tại: {e}"))?;
    let clean = strip_win32_verbatim_prefix(&canonical);
    Command::new("explorer")
        .arg(&clean)
        .spawn()
        .map_err(|e| format!("Không thể mở thư mục: {e}"))?;
    Ok(())
}

pub fn launch_app(exe_path: &str) -> Result<(), String> {
    let p = Path::new(exe_path);
    if !p.is_file() {
        return Err(format!("Không tìm thấy tệp thực thi: {exe_path}"));
    }
    Command::new(p)
        .spawn()
        .map_err(|e| format!("Không thể khởi chạy Min Downloader: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn sanitize_install_dir_accepts_valid_and_apostrophe_paths_and_rejects_traversal() {
        assert_eq!(
            sanitize_install_dir(r#" "C:\Users\O'Connor\AppData\Local\Min Downloader\" "#).unwrap(),
            r"C:\Users\O'Connor\AppData\Local\Min Downloader"
        );
        assert!(sanitize_install_dir("").is_err());
        assert!(sanitize_install_dir(r"relative\dir").is_err());
        assert!(sanitize_install_dir(r"C:\Program Files\..\Windows").is_err());
        assert!(sanitize_install_dir(r"C:\").is_err());
        assert!(sanitize_install_dir("C:\\Bad|Path").is_err());
        assert!(sanitize_install_dir("C:\\Bad\nPath").is_err());
    }

    #[test]
    fn build_nsis_args_puts_unquoted_d_last_and_honors_flags() {
        let opts = InstallOptions {
            scope: InstallScope::AllUsers,
            install_dir: r"C:\Program Files\Min Downloader".into(),
            create_desktop_shortcut: false,
            launch_at_startup: false,
            extract_extension: false,
        };
        let args = build_nsis_args(&opts, &opts.install_dir);
        assert_eq!(args[0], "/S");
        assert_eq!(args[1], "/AllUsers");
        assert!(args.contains(&"/NODESKTOP".to_string()));
        assert!(args.contains(&"/NOEXT".to_string()));
        assert!(args.contains(&"/NOAUTOSTART".to_string()));
        assert_eq!(
            args.last().unwrap(),
            r"/D=C:\Program Files\Min Downloader"
        );
    }

    #[test]
    fn build_uninstall_args_enforces_synchronous_nsis_mode() {
        assert_eq!(
            build_uninstall_args(r"C:\Program Files\Min Downloader"),
            r"/S _?=C:\Program Files\Min Downloader"
        );
    }

    #[test]
    fn strip_verbatim_handles_local_and_unc() {
        assert_eq!(
            strip_win32_verbatim_prefix(Path::new(r"\\?\C:\Apps\Min")),
            PathBuf::from(r"C:\Apps\Min")
        );
        assert_eq!(
            strip_win32_verbatim_prefix(Path::new(r"\\?\UNC\server\share\Min")),
            PathBuf::from(r"\\server\share\Min")
        );
    }

    #[test]
    fn extract_extension_zip_skips_zip_slip_and_extracts_valid_files() {
        let mut buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default();
            zw.start_file("../evil.txt", opts).unwrap();
            zw.write_all(b"escape").unwrap();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(br#"{"version":"4.0.0"}"#).unwrap();
            zw.finish().unwrap();
        }

        let tmp = std::env::temp_dir().join(format!("min-setup-ext-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let dest = tmp.join("ext");
        extract_extension_zip_bytes(&buf, &dest).unwrap();

        assert!(dest.join("manifest.json").is_file());
        assert!(!tmp.join("evil.txt").exists());
        let _ = fs::remove_dir_all(&tmp);
    }
}
