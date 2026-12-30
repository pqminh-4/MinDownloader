#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewWindow, WindowEvent};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

include!(concat!(env!("OUT_DIR"), "/payloads.rs"));

#[cfg(target_os = "windows")]
const GRACEFUL_EXIT_EVENT_NAME: &str = "Local\\MinDownloader_GracefulExit_v1";

struct InstallerSessionState {
    last_result: Mutex<Option<InstallResult>>,
    is_installing: AtomicBool,
}

struct ResetBoolGuard<'a>(&'a AtomicBool);
impl Drop for ResetBoolGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupDefaults {
    version: String,
    current_user_dir: String,
    all_users_dir: String,
    existing_install_dir: Option<String>,
    existing_install_mode: Option<String>,
    existing_launch_at_startup: bool,
    existing_uninstaller_path: Option<String>,
    estimated_size_mb: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallOptions {
    install_mode: String, // "currentUser" | "allUsers"
    install_dir: String,
    create_desktop_shortcut: bool,
    launch_at_startup: bool,
    extract_extension: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallProgressEvent {
    percent: u8,
    stage: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallResult {
    install_dir: String,
    exe_path: String,
    extension_dir: Option<String>,
    extension_warning: Option<String>,
}

fn emit_progress(app: &AppHandle, percent: u8, stage: &str) {
    let _ = app.emit(
        "setup://progress",
        InstallProgressEvent {
            percent,
            stage: stage.to_string(),
        },
    );
}

fn default_current_user_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
        .join("Min Downloader")
}

fn default_all_users_dir() -> PathBuf {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    PathBuf::from(pf).join("Min Downloader")
}

/// Strips Windows `\\?\` / `\\?\UNC\` verbatim prefix from `Path::canonicalize()` before passing to `explorer.exe` (fixes C-13).
fn strip_win32_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path.to_path_buf()
}

/// Native Win32 UTF-16 Registry query (replaces `reg.exe` stdout parsing that broke on non-ASCII paths — fixes H-22).
#[cfg(target_os = "windows")]
fn query_registry_string_utf16(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    let open_rc = unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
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
    let decoded = String::from_utf16_lossy(&buf[..end]).trim().trim_matches('"').to_string();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn find_installed_exe(dir: &Path) -> Option<PathBuf> {
    let primary = dir.join("min-downloader.exe");
    if primary.is_file() {
        return Some(primary);
    }
    let legacy_avalonia = dir.join("MinDownloader.exe");
    if legacy_avalonia.is_file() {
        return Some(legacy_avalonia);
    }
    None
}

fn find_uninstaller_exe(dir: &Path) -> Option<PathBuf> {
    for name in ["uninstall.exe", "Uninstall.exe", "unins000.exe"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn detect_existing_install() -> (Option<String>, Option<String>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        for (root, subkey, val, mode) in [
            (
                HKEY_CURRENT_USER,
                r"Software\Min Studio\Min Downloader",
                "InstallDir",
                "currentUser",
            ),
            (
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                "currentUser",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"Software\Min Studio\Min Downloader",
                "InstallDir",
                "allUsers",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                "allUsers",
            ),
        ] {
            if let Some(raw) = query_registry_string_utf16(root, subkey, val) {
                let p = PathBuf::from(&raw);
                if find_installed_exe(&p).is_some() {
                    let uninst = find_uninstaller_exe(&p).map(|u| u.to_string_lossy().to_string());
                    return (
                        Some(p.to_string_lossy().to_string()),
                        Some(mode.to_string()),
                        uninst,
                    );
                }
            }
        }
    }

    let cur = default_current_user_dir();
    if find_installed_exe(&cur).is_some() {
        let uninst = find_uninstaller_exe(&cur).map(|u| u.to_string_lossy().to_string());
        return (
            Some(cur.to_string_lossy().to_string()),
            Some("currentUser".to_string()),
            uninst,
        );
    }

    let all = default_all_users_dir();
    if find_installed_exe(&all).is_some() {
        let uninst = find_uninstaller_exe(&all).map(|u| u.to_string_lossy().to_string());
        return (
            Some(all.to_string_lossy().to_string()),
            Some("allUsers".to_string()),
            uninst,
        );
    }

    (None, None, None)
}

fn detect_existing_startup_enabled() -> bool {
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

fn sanitize_install_dir(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_string();
    if trimmed.is_empty() {
        return Err("Thư mục cài đặt không hợp lệ.".to_string());
    }
    if trimmed.contains('"')
        || trimmed.contains('\r')
        || trimmed.contains('\n')
        || trimmed.contains('\0')
    {
        return Err("Đường dẫn cài đặt chứa ký tự không được phép.".to_string());
    }
    let path = Path::new(&trimmed);
    if !path.is_absolute() {
        return Err("Đường dẫn cài đặt phải là đường dẫn tuyệt đối (ví dụ C:\\...).".to_string());
    }
    Ok(trimmed)
}

fn apply_glass_effects(window: &WebviewWindow, dark: bool) {
    if let Ok(icon) = Image::from_bytes(include_bytes!("../icons/128x128@2x.png")) {
        let _ = window.set_icon(icon);
    }
    let _ = window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
    #[cfg(target_os = "windows")]
    {
        let effects = EffectsBuilder::new()
            .effects([Effect::Mica, Effect::Acrylic])
            .build();
        let _ = window.set_effects(effects);
    }
}

fn extract_extension_zip_direct(dest: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let reader = Cursor::new(EXTENSION_ZIP);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = file.enclosed_name() else {
            continue;
        };
        let out_path = dest.join(enclosed);
        if file.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(dest.to_path_buf())
}

fn run_hidden_command(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ElevatedInstallParams {
    payload: String,
    install_dir: String,
    ext_zip: String,
    extract_ext: bool,
    remove_desktop: bool,
}

const ELEVATED_INSTALL_PS1: &str = "\
$ErrorActionPreference = 'Stop'\r\n\
$cfgPath = Join-Path $PSScriptRoot 'install-params.json'\r\n\
$cfg = Get-Content -LiteralPath $cfgPath -Raw -Encoding UTF8 | ConvertFrom-Json\r\n\
$argLine = '/S /AllUsers /D=' + $cfg.installDir\r\n\
$proc = Start-Process -FilePath $cfg.payload -ArgumentList $argLine -Wait -PassThru\r\n\
if ($proc.ExitCode -ne 0) { exit $proc.ExitCode }\r\n\
if ($cfg.removeDesktop) {\r\n\
    $pubDesk = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'Min Downloader.lnk'\r\n\
    if (Test-Path -LiteralPath $pubDesk) {\r\n\
        Remove-Item -LiteralPath $pubDesk -Force -ErrorAction SilentlyContinue\r\n\
    }\r\n\
}\r\n\
if ($cfg.extractExt) {\r\n\
    $extDest = Join-Path $cfg.installDir 'browser-extension'\r\n\
    [System.IO.Directory]::CreateDirectory($extDest) | Out-Null\r\n\
    Expand-Archive -LiteralPath $cfg.extZip -DestinationPath $extDest -Force\r\n\
} else {\r\n\
    $extDest = Join-Path $cfg.installDir 'browser-extension'\r\n\
    if (Test-Path -LiteralPath $extDest) {\r\n\
        Remove-Item -LiteralPath $extDest -Recurse -Force -ErrorAction SilentlyContinue\r\n\
    }\r\n\
}\r\n\
exit 0\r\n";

fn write_elevated_install_files(
    temp_dir: &Path,
    params: &ElevatedInstallParams,
) -> Result<(PathBuf, PathBuf), String> {
    let params_path = temp_dir.join("install-params.json");
    let json = serde_json::to_string_pretty(params)
        .map_err(|e| format!("Không thể tạo cấu hình cài đặt tạm: {e}"))?;
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&params_path)
            .map_err(|e| format!("Không thể ghi cấu hình cài đặt tạm: {e}"))?;
        f.write_all(json.as_bytes())
            .map_err(|e| format!("Không thể lưu cấu hình cài đặt tạm: {e}"))?;
    }

    let script_path = temp_dir.join("elevated-install.ps1");
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&script_path)
            .map_err(|e| format!("Không thể tạo kịch bản nâng quyền tạm: {e}"))?;
        f.write_all(ELEVATED_INSTALL_PS1.as_bytes())
            .map_err(|e| format!("Không thể ghi kịch bản nâng quyền tạm: {e}"))?;
    }

    Ok((script_path, params_path))
}

#[cfg(target_os = "windows")]
fn signal_graceful_exit_event() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};

    let wide: Vec<u16> = GRACEFUL_EXIT_EVENT_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr());
        if h.is_null() {
            return false;
        }
        let ok = SetEvent(h) != 0;
        CloseHandle(h);
        ok
    }
}

fn is_process_running(exe_name: &str) -> bool {
    let mut cmd = Command::new("tasklist");
    cmd.args(["/FI", &format!("IMAGENAME eq {exe_name}"), "/NH"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            stdout.contains(&exe_name.to_ascii_lowercase())
        }
        Err(_) => false,
    }
}

fn stop_running_instances() {
    // Prefer cooperative Win32 named event so Min Downloader flushes SQLite WAL,
    // pauses segments, and shuts down cleanly before we ever fall back to taskkill (P1-02).
    #[cfg(target_os = "windows")]
    {
        if signal_graceful_exit_event() {
            for _ in 0..15 {
                if !is_process_running("min-downloader.exe") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }

    let still_running =
        is_process_running("min-downloader.exe") || is_process_running("MinDownloader.exe");
    if !still_running {
        return;
    }

    for exe in ["min-downloader.exe", "MinDownloader.exe"] {
        let _ = run_hidden_command("taskkill", &["/IM", exe]);
    }
    std::thread::sleep(std::time::Duration::from_millis(450));
    for exe in ["min-downloader.exe", "MinDownloader.exe"] {
        if is_process_running(exe) {
            let _ = run_hidden_command("taskkill", &["/IM", exe, "/F"]);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
}

#[tauri::command]
fn get_setup_defaults() -> SetupDefaults {
    let (existing_install_dir, existing_install_mode, existing_uninstaller_path) =
        detect_existing_install();
    SetupDefaults {
        version: env!("CARGO_PKG_VERSION").to_string(),
        current_user_dir: default_current_user_dir().to_string_lossy().to_string(),
        all_users_dir: default_all_users_dir().to_string_lossy().to_string(),
        existing_install_dir,
        existing_install_mode,
        existing_launch_at_startup: detect_existing_startup_enabled(),
        existing_uninstaller_path,
        estimated_size_mb: 32,
    }
}

#[tauri::command]
fn set_setup_theme(window: WebviewWindow, dark: bool) {
    apply_glass_effects(&window, dark);
}

#[tauri::command]
async fn pick_install_folder(initial_dir: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        const PS_SCRIPT: &str = "\
            [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
            Add-Type -AssemblyName System.Windows.Forms; \
            $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; \
            $dlg.Description = 'Min Downloader — Install Directory'; \
            $dlg.ShowNewFolderButton = $true; \
            $init = $env:MIN_INIT_DIR; \
            if ($init -and (Test-Path -LiteralPath $init)) { $dlg.SelectedPath = $init }; \
            if ($dlg.ShowDialog() -eq 'OK') { [Console]::Out.WriteLine($dlg.SelectedPath) }";

        let mut cmd = Command::new("powershell");
        cmd.env("MIN_INIT_DIR", &initial_dir);
        cmd.args(["-NoProfile", "-STA", "-Command", PS_SCRIPT]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let output = cmd.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if chosen.is_empty() {
            None
        } else {
            let p = PathBuf::from(&chosen);
            let final_dir = if p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.eq_ignore_ascii_case("Min Downloader"))
                .unwrap_or(false)
            {
                p
            } else {
                p.join("Min Downloader")
            };
            Some(final_dir.to_string_lossy().to_string())
        }
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn run_uninstall(app: AppHandle, session: State<'_, InstallerSessionState>) -> Result<(), String> {
    if session
        .is_installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Đang có một tiến trình cài đặt khác đang chạy.".to_string());
    }
    let _guard = ResetBoolGuard(&session.is_installing);

    let (install_dir, install_mode, uninst_path) = detect_existing_install();
    let uninst = uninst_path.ok_or_else(|| "Không tìm thấy trình gỡ cài đặt hiện có.".to_string())?;
    let is_all_users = install_mode.as_deref() == Some("allUsers");

    tauri::async_runtime::spawn_blocking(move || {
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

        let status = if is_all_users {
            const PS_UNINST: &str = "\
                $ErrorActionPreference = 'Stop'; \
                try { \
                    $p = Start-Process -FilePath $env:MIN_UNINST -ArgumentList '/S' -Verb RunAs -Wait -PassThru; \
                    exit $p.ExitCode \
                } catch [System.ComponentModel.Win32Exception] { \
                    if ($_.Exception.NativeErrorCode -eq 1223) { exit 1223 }; \
                    exit 1603 \
                } catch { \
                    exit 1603 \
                }";
            let mut cmd = Command::new("powershell");
            cmd.env("MIN_UNINST", &uninst);
            cmd.args(["-NoProfile", "-Command", PS_UNINST]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status().map_err(|e| e.to_string())?
        } else {
            let mut cmd = Command::new(&uninst);
            cmd.arg("/S");
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status().map_err(|e| e.to_string())?
        };

        if !status.success() {
            let code = status.code().unwrap_or(-1);
            if code == 1223 {
                return Err(
                    "Bạn đã hủy xác nhận quyền Quản trị (UAC) khi gỡ cài đặt.".to_string(),
                );
            }
            return Err(format!("Gỡ cài đặt không thành công (mã lỗi {code})."));
        }
        if let Some(dir) = install_dir {
            let ext_dir = PathBuf::from(dir).join("browser-extension");
            let _ = fs::remove_dir_all(ext_dir);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = app.emit("setup://uninstalled", true);
    Ok(())
}

#[tauri::command]
async fn run_installation(
    app: AppHandle,
    session: State<'_, InstallerSessionState>,
    opts: InstallOptions,
) -> Result<InstallResult, String> {
    if session
        .is_installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Quá trình cài đặt đang diễn ra — vui lòng chờ hoàn tất.".to_string());
    }
    let _busy_guard = ResetBoolGuard(&session.is_installing);

    let result = tauri::async_runtime::spawn_blocking(move || {
        let clean_dir = sanitize_install_dir(&opts.install_dir)?;

        // Stage 1: Close running Min Downloader instances (Tauri binary + legacy upgrades)
        emit_progress(&app, 12, "closing_existing");
        stop_running_instances();

        // Stage 2: Write embedded NSIS payload & extension zip into unique private temp dir with RAII cleanup
        emit_progress(&app, 28, "unpacking_payload");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "min-dl-setup-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir)
            .map_err(|e| format!("Không thể tạo thư mục tạm: {e}"))?;
        let _temp_guard = TempDirGuard(temp_dir.clone());

        let temp_payload = temp_dir.join("min-downloader-nsis.exe");
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_payload)
                .map_err(|e| format!("Không thể giải nén gói cài đặt tạm: {e}"))?;
            f.write_all(NSIS_PAYLOAD)
                .map_err(|e| format!("Không thể ghi dữ liệu gói cài đặt: {e}"))?;
        }

        let temp_ext_zip = temp_dir.join("browser-extension.zip");
        if opts.extract_extension {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_ext_zip)
                .map_err(|e| format!("Không thể tạo tệp tiện ích tạm: {e}"))?;
            f.write_all(EXTENSION_ZIP)
                .map_err(|e| format!("Không thể ghi dữ liệu tiện ích: {e}"))?;
        }

        // Stage 3: Execute silent NSIS installation (single UAC prompt + injection-safe JSON params for All Users)
        emit_progress(&app, 52, "installing_core");

        let install_status = if opts.install_mode == "allUsers" {
            let elev_params = ElevatedInstallParams {
                payload: temp_payload.to_string_lossy().to_string(),
                install_dir: clean_dir.clone(),
                ext_zip: temp_ext_zip.to_string_lossy().to_string(),
                extract_ext: opts.extract_extension,
                remove_desktop: !opts.create_desktop_shortcut,
            };
            let (elev_script, _params_file) = write_elevated_install_files(&temp_dir, &elev_params)?;

            const PS_ELEVATE_SINGLE_UAC: &str = "\
                $ErrorActionPreference = 'Stop'; \
                try { \
                    $scriptPath = $env:MIN_ELEV_SCRIPT; \
                    $escaped = $scriptPath.Replace('\"', '\\\"'); \
                    $p = Start-Process -FilePath 'powershell.exe' -ArgumentList \"-NoProfile -ExecutionPolicy Bypass -File `\"$escaped`\"\" -Verb RunAs -Wait -PassThru -WindowStyle Hidden; \
                    exit $p.ExitCode \
                } catch [System.ComponentModel.Win32Exception] { \
                    if ($_.Exception.NativeErrorCode -eq 1223) { exit 1223 }; \
                    exit 1603 \
                } catch { \
                    exit 1603 \
                }";

            let mut cmd = Command::new("powershell");
            cmd.env("MIN_ELEV_SCRIPT", &elev_script);
            cmd.args(["-NoProfile", "-Command", PS_ELEVATE_SINGLE_UAC]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status()
                .map_err(|e| format!("Không thể khởi chạy tiến trình quyền Quản trị: {e}"))?
        } else {
            let mut cmd = Command::new(&temp_payload);
            cmd.env("__COMPAT_LAYER", "RunAsInvoker");
            cmd.args(["/S", "/CurrentUser"]);
            #[cfg(target_os = "windows")]
            cmd.raw_arg(format!("/D={clean_dir}"));
            #[cfg(not(target_os = "windows"))]
            cmd.arg(format!("/D={clean_dir}"));
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status()
                .map_err(|e| format!("Không thể chạy tiến trình cài đặt: {e}"))?
        };

        if !install_status.success() {
            let code = install_status.code().unwrap_or(-1);
            if code == 1223 {
                return Err(
                    "Bạn đã hủy xác nhận quyền Quản trị (UAC). Chọn 'Chỉ cho tôi' để cài đặt không cần quyền Admin."
                        .to_string(),
                );
            }
            return Err(format!("Quá trình cài đặt kết thúc với mã lỗi ({code})."));
        }

        if !opts.create_desktop_shortcut {
            if let Some(desktop_dir) = dirs::desktop_dir() {
                let _ = fs::remove_file(desktop_dir.join("Min Downloader.lnk"));
            }
        }

        // Stage 4: Verify / extract Chrome / Edge / Firefox MV3 Browser Extension
        emit_progress(&app, 78, "extracting_extension");
        let install_path = PathBuf::from(&clean_dir);
        let primary_ext_dir = install_path.join("browser-extension");
        let (extension_dir, extension_warning) = if opts.extract_extension {
            if primary_ext_dir.join("manifest.json").is_file() {
                (Some(primary_ext_dir.to_string_lossy().to_string()), None)
            } else {
                match extract_extension_zip_direct(&primary_ext_dir) {
                    Ok(p) => (Some(p.to_string_lossy().to_string()), None),
                    Err(_) => {
                        let fallback = default_current_user_dir().join("browser-extension");
                        match extract_extension_zip_direct(&fallback) {
                            Ok(p) => (
                                Some(p.to_string_lossy().to_string()),
                                Some(
                                    "Thư mục Program Files được bảo vệ; tiện ích đã được giải nén tại thư mục người dùng hiện tại."
                                        .to_string(),
                                ),
                            ),
                            Err(err) => (
                                None,
                                Some(format!("Không thể giải nén tiện ích trình duyệt: {err}")),
                            ),
                        }
                    }
                }
            }
        } else {
            // Respect unchecked "Extract browser extension" option by cleaning up any bundled folder (P1-12)
            let _ = fs::remove_dir_all(&primary_ext_dir);
            (None, None)
        };

        // Stage 5: Windows Startup Registration (write if enabled, DELETE if unchecked!)
        emit_progress(&app, 92, "finalizing");
        let exe_path = find_installed_exe(&install_path)
            .unwrap_or_else(|| install_path.join("min-downloader.exe"));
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

        std::thread::sleep(std::time::Duration::from_millis(200));
        emit_progress(&app, 100, "completed");

        Ok(InstallResult {
            install_dir: clean_dir,
            exe_path: exe_path.to_string_lossy().to_string(),
            extension_dir,
            extension_warning,
        })
    })
    .await
    .map_err(|e| format!("Installer worker error: {e}"))??;

    if let Ok(mut guard) = session.last_result.lock() {
        *guard = Some(result.clone());
    }

    Ok(result)
}

#[tauri::command]
fn launch_installed_app(
    app: AppHandle,
    session: State<'_, InstallerSessionState>,
) -> Result<(), String> {
    let exe_path = session
        .last_result
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|r| r.exe_path.clone()))
        .ok_or_else(|| "Chưa hoàn tất cài đặt Min Downloader.".to_string())?;

    if !Path::new(&exe_path).exists() {
        return Err(format!("Không tìm thấy tệp thực thi tại: {exe_path}"));
    }
    Command::new(&exe_path)
        .spawn()
        .map_err(|e| format!("Không thể mở Min Downloader: {e}"))?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_folder_in_explorer(
    session: State<'_, InstallerSessionState>,
    path: String,
) -> Result<(), String> {
    let allowed = session
        .last_result
        .lock()
        .ok()
        .and_then(|g| {
            g.as_ref().map(|r| {
                let mut v = vec![r.install_dir.clone()];
                if let Some(ext) = &r.extension_dir {
                    v.push(ext.clone());
                }
                v
            })
        })
        .unwrap_or_default();

    let canonical_req = Path::new(&path)
        .canonicalize()
        .map_err(|e| format!("Thư mục không tồn tại: {e}"))?;
    let is_allowed = allowed.iter().any(|a| {
        Path::new(a)
            .canonicalize()
            .map(|c| c == canonical_req)
            .unwrap_or(false)
    });
    if !is_allowed {
        return Err("Đường dẫn không thuộc phạm vi thư mục vừa cài đặt.".to_string());
    }

    // Strip Win32 `\\?\` verbatim prefix before launching explorer.exe (fixes C-13)
    let clean_path = strip_win32_verbatim_prefix(&canonical_req);
    Command::new("explorer")
        .arg(&clean_path)
        .spawn()
        .map_err(|e| format!("Không thể mở thư mục: {e}"))?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(InstallerSessionState {
            last_result: Mutex::new(None),
            is_installing: AtomicBool::new(false),
        })
        .setup(|app| {
            if let Some(win) = app.get_webview_window("setup") {
                apply_glass_effects(&win, true);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<InstallerSessionState>();
                if state.is_installing.load(Ordering::SeqCst) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_setup_defaults,
            set_setup_theme,
            pick_install_folder,
            run_installation,
            run_uninstall,
            launch_installed_app,
            open_folder_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Min Downloader Setup");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_installed_exe_prefers_tauri_binary() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "min-dl-setup-unit-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard(dir.clone());

        fs::write(dir.join("MinDownloader.exe"), b"legacy").unwrap();
        assert_eq!(find_installed_exe(&dir), Some(dir.join("MinDownloader.exe")));

        fs::write(dir.join("min-downloader.exe"), b"tauri").unwrap();
        assert_eq!(find_installed_exe(&dir), Some(dir.join("min-downloader.exe")));
    }

    #[test]
    fn test_elevated_install_files_handle_quotes_and_unicode_safely() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "min-dl-elev-unit-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let _guard = TempDirGuard(dir.clone());

        let params = ElevatedInstallParams {
            payload: r"C:\Users\O'Brien\AppData\Local\Temp\min-downloader-nsis.exe".to_string(),
            install_dir: r"C:\Program Files\O'Brien $Test\Min Downloader Tiếng Việt".to_string(),
            ext_zip: r"C:\Users\O'Brien\Temp\browser-extension.zip".to_string(),
            extract_ext: true,
            remove_desktop: true,
        };

        let (script_path, params_path) = write_elevated_install_files(&dir, &params).unwrap();
        let script_text = fs::read_to_string(&script_path).unwrap();
        // Verify user paths are NEVER interpolated into PowerShell source code
        assert!(!script_text.contains("O'Brien"));
        assert!(!script_text.contains("$Test"));
        assert!(script_text.contains("ConvertFrom-Json"));
        assert!(script_text.contains("-LiteralPath"));
        assert!(script_text.contains("Remove-Item -LiteralPath $extDest -Recurse -Force"));

        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&params_path).unwrap()).unwrap();
        assert_eq!(parsed["installDir"], params.install_dir);
        assert_eq!(parsed["payload"], params.payload);
        assert_eq!(parsed["extZip"], params.ext_zip);
        assert_eq!(parsed["extractExt"], true);
        assert_eq!(parsed["removeDesktop"], true);
    }
}
