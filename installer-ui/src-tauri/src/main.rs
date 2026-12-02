#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::image::Image;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewWindow};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static NSIS_PAYLOAD: &[u8] = include_bytes!("../payload/min-downloader-nsis.exe");
static EXTENSION_ZIP: &[u8] = include_bytes!("../payload/browser-extension.zip");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupDefaults {
    version: String,
    current_user_dir: String,
    all_users_dir: String,
    existing_install_dir: Option<String>,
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

fn detect_existing_install() -> Option<String> {
    let candidates = [default_current_user_dir(), default_all_users_dir()];
    for dir in candidates {
        if dir.join("min-downloader.exe").exists() {
            return Some(dir.to_string_lossy().to_string());
        }
    }
    None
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

fn run_hidden_command(program: &str, args: &[&str]) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.output();
}

#[tauri::command]
fn get_setup_defaults() -> SetupDefaults {
    SetupDefaults {
        version: "1.0.0".to_string(),
        current_user_dir: default_current_user_dir().to_string_lossy().to_string(),
        all_users_dir: default_all_users_dir().to_string_lossy().to_string(),
        existing_install_dir: detect_existing_install(),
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
        let safe_init = initial_dir.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $dlg.Description = 'Min Downloader — Install Directory'; \
             $dlg.ShowNewFolderButton = $true; \
             if (Test-Path '{safe_init}') {{ $dlg.SelectedPath = '{safe_init}' }}; \
             if ($dlg.ShowDialog() -eq 'OK') {{ Write-Output $dlg.SelectedPath }}"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &ps]);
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
async fn run_installation(app: AppHandle, opts: InstallOptions) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean_dir = opts.install_dir.trim().trim_end_matches(['\\', '/']).to_string();
        if clean_dir.is_empty() {
            return Err("Thư mục cài đặt không hợp lệ.".to_string());
        }

        // Stage 1: Close any running instance cleanly
        emit_progress(&app, 12, "closing_existing");
        run_hidden_command("taskkill", &["/IM", "min-downloader.exe", "/F"]);
        std::thread::sleep(std::time::Duration::from_millis(260));

        // Stage 2: Write embedded NSIS payload to temporary folder
        emit_progress(&app, 28, "unpacking_payload");
        let temp_payload = std::env::temp_dir().join(format!(
            "min-downloader-payload-{}.exe",
            std::process::id()
        ));
        {
            let mut f = fs::File::create(&temp_payload)
                .map_err(|e| format!("Không thể giải nén gói cài đặt tạm: {e}"))?;
            f.write_all(NSIS_PAYLOAD)
                .map_err(|e| format!("Không thể ghi dữ liệu gói cài đặt: {e}"))?;
        }

        // Stage 3: Execute silent NSIS installation (zero UAC for currentUser; native UAC for allUsers)
        emit_progress(&app, 52, "installing_core");
        let mut nsis_args: Vec<String> = vec!["/S".to_string()];
        if opts.install_mode == "allUsers" {
            nsis_args.push("/AllUsers".to_string());
        } else {
            nsis_args.push("/CurrentUser".to_string());
        }
        if !opts.create_desktop_shortcut {
            nsis_args.push("/NS".to_string());
        }
        // NSIS requires /D= to be the final unquoted parameter
        nsis_args.push(format!("/D={clean_dir}"));

        let install_status = if opts.install_mode == "allUsers" {
            let payload_ps = temp_payload.to_string_lossy().replace('\'', "''");
            let arg_list = nsis_args
                .iter()
                .map(|a| format!("'{}'", a.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(", ");
            let ps = format!(
                "try {{ \
                    $p = Start-Process -FilePath '{payload_ps}' -ArgumentList @({arg_list}) -Verb RunAs -Wait -PassThru -ErrorAction Stop; \
                    exit $p.ExitCode \
                 }} catch {{ exit 1223 }}"
            );
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-Command", &ps]);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status()
                .map_err(|e| format!("Không thể khởi chạy tiến trình quyền Quản trị: {e}"))?
        } else {
            let mut cmd = Command::new(&temp_payload);
            cmd.env("__COMPAT_LAYER", "RunAsInvoker");
            cmd.args(&nsis_args);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.status()
                .map_err(|e| format!("Không thể chạy tiến trình cài đặt: {e}"))?
        };

        let _ = fs::remove_file(&temp_payload);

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

        // Stage 4: Extract Chrome / Edge MV3 Browser Extension
        emit_progress(&app, 78, "extracting_extension");
        let install_path = PathBuf::from(&clean_dir);
        let extension_dir = if opts.extract_extension {
            extract_extension_zip(&install_path)
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        } else {
            None
        };

        // Stage 5: Optional Windows Startup Registration
        emit_progress(&app, 92, "finalizing");
        let exe_path = install_path.join("min-downloader.exe");
        if opts.launch_at_startup {
            let run_val = format!("\"{}\"", exe_path.to_string_lossy());
            run_hidden_command(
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

        std::thread::sleep(std::time::Duration::from_millis(240));
        emit_progress(&app, 100, "completed");

        Ok(InstallResult {
            install_dir: clean_dir,
            exe_path: exe_path.to_string_lossy().to_string(),
            extension_dir,
        })
    })
    .await
    .map_err(|e| format!("Installer worker error: {e}"))?
}

#[tauri::command]
fn launch_installed_app(app: AppHandle, exe_path: String) -> Result<(), String> {
    if Path::new(&exe_path).exists() {
        Command::new(&exe_path)
            .spawn()
            .map_err(|e| format!("Không thể mở Min Downloader: {e}"))?;
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_folder_in_explorer(path: String) -> Result<(), String> {
    Command::new("explorer")
        .arg(&path)
        .spawn()
        .map_err(|e| format!("Không thể mở thư mục: {e}"))?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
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
