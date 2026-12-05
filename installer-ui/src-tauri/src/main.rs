#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewWindow};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static NSIS_PAYLOAD: &[u8] = include_bytes!("../payload/min-downloader-nsis.exe");
static EXTENSION_ZIP: &[u8] = include_bytes!("../payload/browser-extension.zip");

struct InstallerSessionState {
    last_result: Mutex<Option<InstallResult>>,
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

#[cfg(target_os = "windows")]
fn query_registry_install_dir(reg_key: &str, value_name: &str) -> Option<PathBuf> {
    let mut cmd = Command::new("reg");
    cmd.args(["query", reg_key, "/v", value_name]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().contains("reg_sz") {
            if let Some(pos) = trimmed.to_ascii_lowercase().find("reg_sz") {
                let raw_val = trimmed[pos + 6..].trim().trim_matches('"');
                if !raw_val.is_empty() {
                    let p = PathBuf::from(raw_val);
                    if p.join("min-downloader.exe").exists() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn detect_existing_install() -> (Option<String>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        // Check NSIS / Uninstall Registry keys first so custom install paths are detected cleanly
        for (key, val, mode) in [
            (
                r"HKCU\Software\Min Studio\Min Downloader",
                "InstallDir",
                "currentUser",
            ),
            (
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                "currentUser",
            ),
            (
                r"HKLM\Software\Min Studio\Min Downloader",
                "InstallDir",
                "allUsers",
            ),
            (
                r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Min Downloader",
                "InstallLocation",
                "allUsers",
            ),
        ] {
            if let Some(dir) = query_registry_install_dir(key, val) {
                return (
                    Some(dir.to_string_lossy().to_string()),
                    Some(mode.to_string()),
                );
            }
        }
    }

    let cur = default_current_user_dir();
    if cur.join("min-downloader.exe").exists() {
        return (
            Some(cur.to_string_lossy().to_string()),
            Some("currentUser".to_string()),
        );
    }

    let all = default_all_users_dir();
    if all.join("min-downloader.exe").exists() {
        return (
            Some(all.to_string_lossy().to_string()),
            Some("allUsers".to_string()),
        );
    }

    (None, None)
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

fn extract_extension_zip(target_dir: &Path) -> Result<PathBuf, String> {
    let attempt_extract = |dest: &Path| -> Result<PathBuf, String> {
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
    };

    let primary = target_dir.join("browser-extension");
    match attempt_extract(&primary) {
        Ok(path) => Ok(path),
        Err(_) => {
            // Fallback to writable LocalAppData folder when Program Files requires admin write
            let fallback = default_current_user_dir().join("browser-extension");
            attempt_extract(&fallback)
        }
    }
}

fn run_hidden_command(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

#[tauri::command]
fn get_setup_defaults() -> SetupDefaults {
    let (existing_install_dir, existing_install_mode) = detect_existing_install();
    SetupDefaults {
        version: env!("CARGO_PKG_VERSION").to_string(),
        current_user_dir: default_current_user_dir().to_string_lossy().to_string(),
        all_users_dir: default_all_users_dir().to_string_lossy().to_string(),
        existing_install_dir,
        existing_install_mode,
        estimated_size_mb: 22,
    }
}

#[tauri::command]
fn set_setup_theme(window: WebviewWindow, dark: bool) {
    apply_glass_effects(&window, dark);
}

#[tauri::command]
async fn pick_install_folder(initial_dir: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Static PowerShell script reading initial path from environment variable (zero injection risk)
        // and outputting UTF-8 so Vietnamese / Unicode folder names never corrupt.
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
            // Automatically append "Min Downloader" if user picked a root/parent folder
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
async fn run_installation(
    app: AppHandle,
    session: State<'_, InstallerSessionState>,
    opts: InstallOptions,
) -> Result<InstallResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let clean_dir = sanitize_install_dir(&opts.install_dir)?;

        // Stage 1: Close any running instance gracefully first, then force-kill only if stuck
        emit_progress(&app, 12, "closing_existing");
        let _ = run_hidden_command("taskkill", &["/IM", "min-downloader.exe"]);
        std::thread::sleep(std::time::Duration::from_millis(450));
        let _ = run_hidden_command("taskkill", &["/IM", "min-downloader.exe", "/F"]);
        std::thread::sleep(std::time::Duration::from_millis(200));

        // Stage 2: Write embedded NSIS payload into a unique private temp directory with RAII cleanup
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

        // Stage 3: Execute silent NSIS installation.
        // Never pass /NS (which also strips Start Menu shortcuts). Instead, keep Start Menu
        // intact and remove only the Desktop shortcut afterwards if unchecked.
        emit_progress(&app, 52, "installing_core");

        let install_status = if opts.install_mode == "allUsers" {
            // Static PowerShell script reading paths strictly from environment variables (zero injection risk)
            const PS_ELEVATE: &str = "\
                $ErrorActionPreference = 'Stop'; \
                try { \
                    $argLine = '/S /AllUsers /D=' + $env:MIN_INSTALL_DIR; \
                    $p = Start-Process -FilePath $env:MIN_PAYLOAD -ArgumentList $argLine -Verb RunAs -Wait -PassThru; \
                    if ($p.ExitCode -eq 0 -and $env:MIN_REMOVE_DESKTOP -eq '1') { \
                        $pubDesk = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'Min Downloader.lnk'; \
                        if (Test-Path -LiteralPath $pubDesk) { Remove-Item -LiteralPath $pubDesk -Force -ErrorAction SilentlyContinue } \
                    }; \
                    exit $p.ExitCode \
                } catch [System.ComponentModel.Win32Exception] { \
                    if ($_.Exception.NativeErrorCode -eq 1223) { exit 1223 }; \
                    exit 1603 \
                } catch { \
                    exit 1603 \
                }";

            let mut cmd = Command::new("powershell");
            cmd.env("MIN_PAYLOAD", &temp_payload);
            cmd.env("MIN_INSTALL_DIR", &clean_dir);
            cmd.env(
                "MIN_REMOVE_DESKTOP",
                if opts.create_desktop_shortcut { "0" } else { "1" },
            );
            cmd.args(["-NoProfile", "-Command", PS_ELEVATE]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status()
                .map_err(|e| format!("Không thể khởi chạy tiến trình quyền Quản trị: {e}"))?
        } else {
            let mut cmd = Command::new(&temp_payload);
            cmd.env("__COMPAT_LAYER", "RunAsInvoker");
            cmd.args(["/S", "/CurrentUser"]);
            // NSIS requires /D= to be the final UNQUOTED parameter even when clean_dir has spaces!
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

        // Remove only the per-user Desktop shortcut if user unchecked Desktop Shortcut
        if !opts.create_desktop_shortcut {
            if let Some(desktop_dir) = dirs::desktop_dir() {
                let _ = fs::remove_file(desktop_dir.join("Min Downloader.lnk"));
            }
        }

        // Stage 4: Extract Chrome / Edge MV3 Browser Extension
        emit_progress(&app, 78, "extracting_extension");
        let install_path = PathBuf::from(&clean_dir);
        let (extension_dir, extension_warning) = if opts.extract_extension {
            match extract_extension_zip(&install_path) {
                Ok(p) => (Some(p.to_string_lossy().to_string()), None),
                Err(err) => (
                    None,
                    Some(format!("Không thể giải nén tiện ích trình duyệt: {err}")),
                ),
            }
        } else {
            (None, None)
        };

        // Stage 5: Optional Windows Startup Registration (with --autostart so app boots silently to System Tray)
        emit_progress(&app, 92, "finalizing");
        let exe_path = install_path.join("min-downloader.exe");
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
    // Only permit opening folders created during this installer session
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

    Command::new("explorer")
        .arg(&canonical_req)
        .spawn()
        .map_err(|e| format!("Không thể mở thư mục: {e}"))?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(InstallerSessionState {
            last_result: Mutex::new(None),
        })
        .setup(|app| {
            if let Some(win) = app.get_webview_window("setup") {
                apply_glass_effects(&win, true);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_setup_defaults,
            set_setup_theme,
            pick_install_folder,
            run_installation,
            launch_installed_app,
            open_folder_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Min Downloader Setup");
}
