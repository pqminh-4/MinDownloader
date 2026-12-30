//! Native OS helpers (Win32 FFI on Windows, safe cross-platform fallbacks elsewhere).
//! Provides STA-safe ShellExecuteW, Explorer file selection (including archives),
//! Windows DPAPI encryption, sparse attribute control, Windows Toast notifications,
//! completion sound, Windows Defender scanning, Job Objects, single-instance locking,
//! and startup registry management.

use anyhow::{Context, Result};
use std::path::Path;

#[cfg(windows)]
mod imp {
    use anyhow::{bail, Context, Result};
    use std::ffi::{c_void, OsStr};
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;

    const SW_SHOWNORMAL: i32 = 1;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;
    const RPC_E_CHANGED_MODE: i32 = -2147417850; // 0x80010106
    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_ENUMERATE_SUB_KEYS: u32 = 0x0008;
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONERROR: u32 = 0x0000_0010;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    const MB_ICONASTERISK: u32 = 0x0000_0040;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[repr(C)]
    struct FileSetSparseBuffer {
        set_sparse: u8,
    }

    #[repr(C)]
    struct CryptIntegerBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
        fn SHParseDisplayName(
            psz_name: *const u16,
            pbc: *mut c_void,
            ppidl: *mut *mut c_void,
            sfgao_in: u32,
            psfgao_out: *mut u32,
        ) -> i32;
        fn SHOpenFolderAndSelectItems(
            pidl_folder: *const c_void,
            cidl: u32,
            apidl: *const *const c_void,
            dw_flags: u32,
        ) -> i32;
        fn ILFindLastID(pidl: *const c_void) -> *const c_void;
        fn ILRemoveLastID(pidl: *mut c_void) -> i32;
        fn ILClone(pidl: *const c_void) -> *mut c_void;
        fn ILFree(pidl: *mut c_void);
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut c_void);
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const CryptIntegerBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const CryptIntegerBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptIntegerBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const CryptIntegerBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const CryptIntegerBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptIntegerBlob,
        ) -> i32;
    }

    #[link(name = "powrprof")]
    extern "system" {
        fn SetSuspendState(
            b_hibernate: u8,
            b_force: u8,
            b_wakeup_events_disabled: u8,
        ) -> u8;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
        fn IsIconic(h_wnd: *mut c_void) -> i32;
        fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn MessageBeep(u_type: u32) -> i32;
        fn MessageBoxW(
            h_wnd: *mut c_void,
            lp_text: *const u16,
            lp_caption: *const u16,
            u_type: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn DeviceIoControl(
            h_device: *mut c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *const c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
        fn CreateMutexW(
            lp_mutex_attributes: *mut c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn CreateEventW(
            lp_event_attributes: *mut c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn OpenEventW(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn SetEvent(h_event: *mut c_void) -> i32;
        fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
        fn CreateJobObjectW(
            lp_job_attributes: *mut c_void,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn SetInformationJobObject(
            h_job: *mut c_void,
            job_object_information_class: u32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut c_void;
        fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
        fn TerminateJobObject(h_job: *mut c_void, u_exit_code: u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut c_void,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
        ) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCreateKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *mut u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *mut c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(h_key: isize, lp_value_name: *const u16) -> i32;
        fn RegEnumKeyExW(
            h_key: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut c_void,
        ) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    fn to_wide_null(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn str_to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Executes `f` inside a guaranteed COM STA apartment (spawning a short-lived STA helper thread
    /// if the calling thread is already initialized as MTA — fixes H-05).
    fn run_in_com_sta<T, F>(f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T> + Send + 'static,
    {
        let hr = unsafe {
            CoInitializeEx(
                null_mut(),
                COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
            )
        };
        if hr == RPC_E_CHANGED_MODE {
            let handle = std::thread::Builder::new()
                .name("min-com-sta".to_string())
                .spawn(move || {
                    let hr2 = unsafe {
                        CoInitializeEx(
                            null_mut(),
                            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
                        )
                    };
                    let should_uninit = hr2 == S_OK || hr2 == S_FALSE;
                    let res = f();
                    if should_uninit {
                        unsafe {
                            CoUninitialize();
                        }
                    }
                    res
                })
                .context("Failed to spawn COM STA helper thread")?;
            return handle
                .join()
                .map_err(|_| anyhow::anyhow!("COM STA helper thread panicked"))?;
        }
        let should_uninit = hr == S_OK || hr == S_FALSE;
        let res = f();
        if should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
        res
    }

    /// Safely opens a file or directory using Win32 `ShellExecuteW("open")` inside COM STA.
    pub fn shell_open_path(path: &Path) -> Result<()> {
        let clean = super::strip_win32_verbatim_prefix(&path.to_string_lossy());
        run_in_com_sta(move || {
            let verb = str_to_wide_null("open");
            let target = str_to_wide_null(&clean);
            let rc = unsafe {
                ShellExecuteW(
                    null_mut(),
                    verb.as_ptr(),
                    target.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
            if rc <= 32 {
                bail!("ShellExecuteW failed with code {} for {}", rc, clean);
            }
            Ok(())
        })
    }

    /// Safely opens an external HTTPS URL in the user's default browser via `ShellExecuteW("open")`.
    pub fn open_external_url(url: &str) -> Result<()> {
        let url_owned = url.to_string();
        run_in_com_sta(move || {
            let verb = str_to_wide_null("open");
            let target = str_to_wide_null(&url_owned);
            let rc = unsafe {
                ShellExecuteW(
                    null_mut(),
                    verb.as_ptr(),
                    target.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
            if rc <= 32 {
                bail!("ShellExecuteW failed with code {} for URL {}", rc, url_owned);
            }
            Ok(())
        })
    }

    /// Launches a verified Windows installer executable with explicit UAC elevation (`"runas"`).
    pub fn launch_elevated_updater(installer_path: &Path, args: &str) -> Result<()> {
        let clean = super::strip_win32_verbatim_prefix(&installer_path.to_string_lossy());
        let args_owned = args.to_string();
        run_in_com_sta(move || {
            let verb = str_to_wide_null("runas");
            let target = str_to_wide_null(&clean);
            let params = str_to_wide_null(&args_owned);
            let rc = unsafe {
                ShellExecuteW(
                    null_mut(),
                    verb.as_ptr(),
                    target.as_ptr(),
                    params.as_ptr(),
                    null(),
                    SW_SHOW,
                )
            };
            if rc <= 32 {
                bail!(
                    "ShellExecuteW(runas) failed with code {} for {}",
                    rc,
                    clean
                );
            }
            Ok(())
        })
    }

    /// Opens Windows Explorer and selects `file_path` (handles spaces, commas, Unicode, UNC paths,
    /// AND archive files like `.zip`/`.cab` by passing parent folder PIDL + child item PIDL).
    /// Falls back to opening `dir_path` if `file_path` does not exist.
    pub fn reveal_in_explorer(file_path: &Path, dir_path: &Path) -> Result<()> {
        if !file_path.exists() {
            let _ = std::fs::create_dir_all(dir_path);
            return shell_open_path(dir_path);
        }

        let canonical =
            std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        let clean = super::strip_win32_verbatim_prefix(&canonical.to_string_lossy());
        let fallback_dir = dir_path.to_path_buf();

        let res = run_in_com_sta(move || {
            let wide_path = str_to_wide_null(&clean);
            unsafe {
                let mut full_pidl: *mut c_void = null_mut();
                let hr_parse =
                    SHParseDisplayName(wide_path.as_ptr(), null_mut(), &mut full_pidl, 0, null_mut());
                if hr_parse < 0 || full_pidl.is_null() {
                    bail!("SHParseDisplayName failed: 0x{hr_parse:08x}");
                }

                // Clone full PIDL to construct parent folder PIDL and extract child item PIDL
                // so `.zip` / `.cab` archives are selected in their parent folder rather than opened inside!
                let parent_pidl = ILClone(full_pidl);
                let child_pidl = ILFindLastID(full_pidl);
                let hr_open = if !parent_pidl.is_null()
                    && !child_pidl.is_null()
                    && ILRemoveLastID(parent_pidl) != 0
                {
                    let items: [*const c_void; 1] = [child_pidl];
                    SHOpenFolderAndSelectItems(parent_pidl, 1, items.as_ptr(), 0)
                } else {
                    SHOpenFolderAndSelectItems(full_pidl, 0, null(), 0)
                };

                if !parent_pidl.is_null() {
                    ILFree(parent_pidl);
                }
                CoTaskMemFree(full_pidl);

                if hr_open >= 0 {
                    Ok(())
                } else {
                    bail!("SHOpenFolderAndSelectItems failed: 0x{hr_open:08x}")
                }
            }
        });

        if res.is_err() {
            return shell_open_path(&fallback_dir);
        }
        res
    }

    /// Triggers Windows Sleep (S3 / Modern Standby) via direct `SetSuspendState(0, 0, 0)` FFI.
    pub fn suspend_system_sleep() -> Result<()> {
        let ok = unsafe { SetSuspendState(0, 0, 0) };
        if ok == 0 {
            bail!("SetSuspendState failed: {}", io::Error::last_os_error());
        }
        Ok(())
    }

    /// Returns the Win32 clipboard sequence number without opening/locking the clipboard.
    pub fn clipboard_sequence_number() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    /// Marks an NTFS `.minpart` file sparse before `set_len` to prevent synchronous VDL zero-fill freezes.
    pub fn mark_file_sparse(file: &File) -> io::Result<()> {
        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                null(),
                0,
                null_mut(),
                0,
                &mut bytes_returned,
                null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Clears the NTFS sparse attribute once a download finishes so downstream tools/backups see a regular file.
    pub fn clear_file_sparse(file: &File) -> io::Result<()> {
        let buf = FileSetSparseBuffer { set_sparse: 0 };
        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                &buf as *const _ as *const c_void,
                std::mem::size_of::<FileSetSparseBuffer>() as u32,
                null_mut(),
                0,
                &mut bytes_returned,
                null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Encrypts bytes using Windows DPAPI (`CryptProtectData` scoped to the current Windows user).
    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        if plaintext.is_empty() {
            return Ok(Vec::new());
        }
        let data_in = CryptIntegerBlob {
            cb_data: plaintext.len() as u32,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut data_out = CryptIntegerBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &data_in,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            bail!("CryptProtectData failed: {}", io::Error::last_os_error());
        }
        let result = unsafe {
            let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
            let out = slice.to_vec();
            LocalFree(data_out.pb_data as *mut c_void);
            out
        };
        Ok(result)
    }

    /// Decrypts bytes encrypted by `dpapi_protect` using `CryptUnprotectData`.
    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
        if ciphertext.is_empty() {
            return Ok(Vec::new());
        }
        let data_in = CryptIntegerBlob {
            cb_data: ciphertext.len() as u32,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut data_out = CryptIntegerBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &data_in,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            bail!("CryptUnprotectData failed: {}", io::Error::last_os_error());
        }
        let result = unsafe {
            let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
            let out = slice.to_vec();
            LocalFree(data_out.pb_data as *mut c_void);
            out
        };
        Ok(result)
    }

    pub const GRACEFUL_EXIT_EVENT_NAME: &str = r"Local\MinDownloader_GracefulExit_v1";

    /// Displays a blocking Win32 error dialog when fatal startup initialization fails
    /// under `#![windows_subsystem = "windows"]` so errors are never silent (P1-02).
    pub fn show_fatal_error_dialog(title: &str, body: &str) {
        let title_w = str_to_wide_null(title);
        let body_w = str_to_wide_null(body);
        unsafe {
            let _ = MessageBoxW(
                std::ptr::null_mut(),
                body_w.as_ptr(),
                title_w.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    /// Spawns a background thread listening for `Local\MinDownloader_GracefulExit_v1`
    /// signaled by `GlassSetup` so the running app can flush SQLite WAL & exit cleanly (P1-02).
    pub fn start_graceful_exit_listener<F>(on_exit_requested: F)
    where
        F: Fn() + Send + 'static,
    {
        let ev_w = str_to_wide_null(GRACEFUL_EXIT_EVENT_NAME);
        let raw_handle = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, ev_w.as_ptr()) };
        if raw_handle.is_null() {
            return;
        }
        let handle_val = raw_handle as usize;
        let _ = std::thread::Builder::new()
            .name("min-graceful-exit".to_string())
            .spawn(move || {
                let h = handle_val as *mut c_void;
                let wait = unsafe { WaitForSingleObject(h, u32::MAX) };
                unsafe {
                    CloseHandle(h);
                }
                if wait == WAIT_OBJECT_0 {
                    on_exit_requested();
                }
            });
    }

    fn read_reg_sz_value(hkey: isize, value_name: &str) -> Option<String> {
        let name_w = str_to_wide_null(value_name);
        let mut reg_type: u32 = 0;
        let mut cb_data: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut cb_data,
            )
        };
        if status != 0 || cb_data < 2 || (reg_type != REG_SZ && reg_type != 2) {
            return None;
        }
        let mut buf = vec![0u8; cb_data as usize];
        let status2 = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut cb_data,
            )
        };
        if status2 != 0 {
            return None;
        }
        let (chunks, _) = buf.as_chunks::<2>();
        let words: Vec<u16> = chunks
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let trimmed = words.split(|&w| w == 0).next().unwrap_or(&[]).to_vec();
        Some(String::from_utf16_lossy(&trimmed))
    }

    fn normalize_dir_for_cmp(raw: &str) -> String {
        raw.trim()
            .trim_matches('"')
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    }

    /// Queries HKLM and HKCU Uninstall registry hives to detect whether `exe_dir` matches
    /// a per-machine (`/AllUsers`) or per-user (`/CurrentUser`) NSIS installation (P2-08).
    pub(super) fn detect_install_scope_from_registry(exe_dir: &Path) -> Option<&'static str> {
        let target_norm = normalize_dir_for_cmp(&exe_dir.to_string_lossy());
        if target_norm.is_empty() {
            return None;
        }
        let hives = [
            (
                HKEY_LOCAL_MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                "/AllUsers",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
                "/AllUsers",
            ),
            (
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                "/CurrentUser",
            ),
        ];
        for (root, subkey, scope_arg) in hives {
            let sub_w = str_to_wide_null(subkey);
            let mut h_uninstall: isize = 0;
            let open_res = unsafe {
                RegOpenKeyExW(
                    root,
                    sub_w.as_ptr(),
                    0,
                    KEY_READ | KEY_ENUMERATE_SUB_KEYS,
                    &mut h_uninstall,
                )
            };
            if open_res != 0 {
                continue;
            }
            let mut idx: u32 = 0;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let enum_res = unsafe {
                    RegEnumKeyExW(
                        h_uninstall,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if enum_res != 0 {
                    break;
                }
                idx += 1;
                let mut h_entry: isize = 0;
                if unsafe {
                    RegOpenKeyExW(h_uninstall, name_buf.as_ptr(), 0, KEY_READ, &mut h_entry)
                } != 0
                {
                    continue;
                }
                let display_name = read_reg_sz_value(h_entry, "DisplayName").unwrap_or_default();
                let install_loc = read_reg_sz_value(h_entry, "InstallLocation").unwrap_or_default();
                let uninstall_str =
                    read_reg_sz_value(h_entry, "UninstallString").unwrap_or_default();
                unsafe {
                    RegCloseKey(h_entry);
                }
                let is_min = display_name.to_ascii_lowercase().contains("min downloader")
                    || uninstall_str.to_ascii_lowercase().contains("min downloader");
                if !is_min {
                    continue;
                }
                if !install_loc.is_empty() && normalize_dir_for_cmp(&install_loc) == target_norm {
                    unsafe {
                        RegCloseKey(h_uninstall);
                    }
                    return Some(scope_arg);
                }
                if let Some(uninst_parent) =
                    Path::new(uninstall_str.trim().trim_matches('"')).parent()
                {
                    if normalize_dir_for_cmp(&uninst_parent.to_string_lossy()) == target_norm {
                        unsafe {
                            RegCloseKey(h_uninstall);
                        }
                        return Some(scope_arg);
                    }
                }
            }
            unsafe {
                RegCloseKey(h_uninstall);
            }
        }
        None
    }

    /// Plays a subtle native Windows completion chime without blocking.
    pub fn play_completion_sound() {
        unsafe {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
    }

    /// Constant PowerShell script for Windows Toast notifications.
    /// Untrusted `title` and `body` are NEVER interpolated into `-Command` — they are passed
    /// exclusively via process environment variables (`MIN_TOAST_TITLE`, `MIN_TOAST_BODY`) and
    /// XML-escaped at runtime via `[System.Security.SecurityElement]::Escape(...)`, completely
    /// neutralizing PowerShell 5.1 Unicode smart-quote (`U+2018`–`U+201B`) command injection (P0-01).
    const TOAST_PS_SCRIPT: &str = concat!(
        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; ",
        "[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; ",
        "$t = [System.Security.SecurityElement]::Escape([string]$env:MIN_TOAST_TITLE); ",
        "$b = [System.Security.SecurityElement]::Escape([string]$env:MIN_TOAST_BODY); ",
        "$xml = New-Object Windows.Data.Xml.Dom.XmlDocument; ",
        "$xml.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>$t</text><text>$b</text></binding></visual></toast>\"); ",
        "$toast = [Windows.UI.Notifications.ToastNotification]::new($xml); ",
        "[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Min Downloader').Show($toast)"
    );

    fn sanitize_toast_text(raw: &str) -> String {
        raw.chars()
            .filter(|&c| !c.is_control() || c == ' ')
            .take(240)
            .collect()
    }

    /// Displays a non-blocking Windows Toast notification (best-effort via WinRT ToastNotificationManager).
    pub fn show_windows_toast(title: &str, body: &str) {
        let safe_title = sanitize_toast_text(title);
        let safe_body = sanitize_toast_text(body);
        let _ = std::thread::Builder::new()
            .name("min-toast".to_string())
            .spawn(move || {
                let _ = std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        TOAST_PS_SCRIPT,
                    ])
                    .env("MIN_TOAST_TITLE", safe_title)
                    .env("MIN_TOAST_BODY", safe_body)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
            });
    }

    /// Scans a downloaded file using Windows Defender (`MpCmdRun.exe -Scan -ScanType 3 -File <path>`).
    /// Returns `Ok(true)` if clean, `Ok(false)` if threat detected, or `Err` if Defender CLI is unavailable.
    pub fn scan_file_with_defender(path: &Path) -> Result<(bool, String)> {
        let candidates = [
            PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe"),
            PathBuf::from(r"C:\ProgramData\Microsoft\Windows Defender\Platform"),
        ];

        let mut exe: Option<PathBuf> = None;
        if candidates[0].is_file() {
            exe = Some(candidates[0].clone());
        } else if candidates[1].is_dir() {
            if let Ok(entries) = std::fs::read_dir(&candidates[1]) {
                let mut dirs: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                if let Some(latest) = dirs.into_iter().rev().find(|d| d.join("MpCmdRun.exe").is_file()) {
                    exe = Some(latest.join("MpCmdRun.exe"));
                }
            }
        }

        let Some(mpcmd) = exe else {
            bail!("Không tìm thấy Windows Defender (MpCmdRun.exe) trên hệ thống.");
        };

        let out = std::process::Command::new(mpcmd)
            .args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .context("Không thể chạy Windows Defender MpCmdRun.exe")?;

        let code = out.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        match code {
            0 => Ok((true, "An toàn (Windows Defender: 0 mối đe dọa)".to_string())),
            2 => Ok((
                false,
                format!("Cảnh báo: Windows Defender phát hiện mối đe dọa! {stdout}"),
            )),
            _ => bail!("Windows Defender trả về mã {code}: {stdout}"),
        }
    }

    /// Renames `from` -> `to` atomically WITHOUT overwriting an existing destination file.
    pub fn atomic_rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
        let src = to_wide_null(from.as_os_str());
        let dst = to_wide_null(to.as_os_str());
        let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Writes or deletes the `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Min Downloader` value.
    pub fn set_launch_at_startup(enabled: bool) -> Result<()> {
        let subkey = str_to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let value_name = str_to_wide_null("Min Downloader");
        let mut hkey: isize = 0;
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null_mut(),
                0,
                KEY_SET_VALUE,
                null_mut(),
                &mut hkey,
                null_mut(),
            )
        };
        if status != 0 {
            bail!("RegCreateKeyExW failed with error {status}");
        }

        let res = if enabled {
            let exe = std::env::current_exe().context("Failed to locate current executable")?;
            let command = super::format_startup_registry_command(&exe);
            let data_wide = str_to_wide_null(&command);
            let byte_len = (data_wide.len() * std::mem::size_of::<u16>()) as u32;
            let rc = unsafe {
                RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    data_wide.as_ptr() as *const u8,
                    byte_len,
                )
            };
            if rc != 0 {
                Err(anyhow::anyhow!("RegSetValueExW failed with error {rc}"))
            } else {
                Ok(())
            }
        } else {
            let rc = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
            if rc != 0 && rc != 2 {
                Err(anyhow::anyhow!("RegDeleteValueW failed with error {rc}"))
            } else {
                Ok(())
            }
        };

        unsafe {
            RegCloseKey(hkey);
        }
        res
    }

    /// Returns `true` if `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Min Downloader` exists.
    pub fn is_launch_at_startup_enabled() -> bool {
        let subkey = str_to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let value_name = str_to_wide_null("Min Downloader");
        let mut hkey: isize = 0;
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        };
        if status != 0 {
            return false;
        }

        let mut val_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let query_rc = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                null_mut(),
                &mut val_type,
                null_mut(),
                &mut byte_len,
            )
        };

        let enabled = if query_rc == 0 && val_type == REG_SZ && byte_len > 2 {
            let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
            let mut actual_len = byte_len;
            let read_rc = unsafe {
                RegQueryValueExW(
                    hkey,
                    value_name.as_ptr(),
                    null_mut(),
                    &mut val_type,
                    buf.as_mut_ptr() as *mut u8,
                    &mut actual_len,
                )
            };
            if read_rc == 0 {
                let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let val = String::from_utf16_lossy(&buf[..nul_pos]);
                !val.trim().is_empty()
            } else {
                false
            }
        } else {
            false
        };

        unsafe {
            RegCloseKey(hkey);
        }
        enabled
    }

    /// Writes the `(Default)` `REG_SZ` value of an `HKCU\<subkey>` key (used for Native Messaging Host registration).
    pub fn set_hkcu_default_reg_sz(subkey: &str, value: &str) -> Result<()> {
        let subkey_w = str_to_wide_null(subkey);
        let mut hkey: isize = 0;
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                null_mut(),
                0,
                KEY_SET_VALUE,
                null_mut(),
                &mut hkey,
                null_mut(),
            )
        };
        if status != 0 {
            bail!("RegCreateKeyExW({subkey}) failed with error {status}");
        }

        let data_wide = str_to_wide_null(value);
        let byte_len = (data_wide.len() * std::mem::size_of::<u16>()) as u32;
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                null(),
                0,
                REG_SZ,
                data_wide.as_ptr() as *const u8,
                byte_len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if rc != 0 {
            bail!("RegSetValueExW({subkey}) failed with error {rc}");
        }
        Ok(())
    }

    /// Reads the `(Default)` `REG_SZ` value of an `HKCU\<subkey>` key.
    pub fn get_hkcu_default_reg_sz(subkey: &str) -> Option<String> {
        let subkey_w = str_to_wide_null(subkey);
        let mut hkey: isize = 0;
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        };
        if status != 0 {
            return None;
        }

        let mut val_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let query_rc = unsafe {
            RegQueryValueExW(
                hkey,
                null(),
                null_mut(),
                &mut val_type,
                null_mut(),
                &mut byte_len,
            )
        };
        if query_rc != 0 || val_type != REG_SZ || byte_len < 2 {
            unsafe {
                RegCloseKey(hkey);
            }
            return None;
        }

        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let mut actual_len = byte_len;
        let read_rc = unsafe {
            RegQueryValueExW(
                hkey,
                null(),
                null_mut(),
                &mut val_type,
                buf.as_mut_ptr() as *mut u8,
                &mut actual_len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if read_rc != 0 {
            return None;
        }
        let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let decoded = String::from_utf16_lossy(&buf[..nul_pos]).trim().to_string();
        if decoded.is_empty() {
            None
        } else {
            Some(decoded)
        }
    }

    /// RAII guard for a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
    pub struct ProcessJobGuard {
        handle: *mut c_void,
    }

    unsafe impl Send for ProcessJobGuard {}
    unsafe impl Sync for ProcessJobGuard {}

    impl ProcessJobGuard {
        pub fn new_kill_on_close() -> Result<Self> {
            let handle = unsafe { CreateJobObjectW(null_mut(), null()) };
            if handle.is_null() {
                bail!("CreateJobObjectW failed: {}", io::Error::last_os_error());
            }

            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if ok == 0 {
                let err = io::Error::last_os_error();
                unsafe {
                    CloseHandle(handle);
                }
                bail!("SetInformationJobObject failed: {err}");
            }

            Ok(Self { handle })
        }

        pub fn assign_pid(&self, pid: u32) -> Result<()> {
            let proc_handle =
                unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
            if proc_handle.is_null() {
                bail!("OpenProcess({pid}) failed: {}", io::Error::last_os_error());
            }
            let ok = unsafe { AssignProcessToJobObject(self.handle, proc_handle) };
            let err = if ok == 0 {
                Some(io::Error::last_os_error())
            } else {
                None
            };
            unsafe {
                CloseHandle(proc_handle);
            }
            if let Some(e) = err {
                bail!("AssignProcessToJobObject({pid}) failed: {e}");
            }
            Ok(())
        }

        pub fn terminate(&self) {
            unsafe {
                let _ = TerminateJobObject(self.handle, 1);
            }
        }
    }

    impl Drop for ProcessJobGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    CloseHandle(self.handle);
                }
                self.handle = null_mut();
            }
        }
    }

    /// OS-level single-instance mutex guard paired with an auto-reset Win32 Named Event.
    pub struct SingleInstanceGuard {
        mutex_handle: *mut c_void,
        activate_event: *mut c_void,
        shutdown: Arc<AtomicBool>,
        listener_thread: Option<JoinHandle<()>>,
    }

    unsafe impl Send for SingleInstanceGuard {}
    unsafe impl Sync for SingleInstanceGuard {}

    impl SingleInstanceGuard {
        pub fn acquire(
            mutex_name: &str,
            activate_event_name: &str,
            existing_window_title: &str,
            suppress_activation: bool,
        ) -> Result<Option<Self>> {
            let wide_name = str_to_wide_null(mutex_name);
            let mutex_handle = unsafe { CreateMutexW(null_mut(), 0, wide_name.as_ptr()) };
            if mutex_handle.is_null() {
                bail!("CreateMutexW failed: {}", io::Error::last_os_error());
            }
            let last_err = unsafe { GetLastError() };
            if last_err == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(mutex_handle);
                }

                if !suppress_activation {
                    unsafe {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);

                        let wide_ev = str_to_wide_null(activate_event_name);
                        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, wide_ev.as_ptr());
                        if !ev.is_null() {
                            let _ = SetEvent(ev);
                            CloseHandle(ev);
                        } else {
                            let wide_title = str_to_wide_null(existing_window_title);
                            let hwnd = FindWindowW(null(), wide_title.as_ptr());
                            if !hwnd.is_null() {
                                ShowWindow(hwnd, SW_SHOW);
                                if IsIconic(hwnd) != 0 {
                                    ShowWindow(hwnd, SW_RESTORE);
                                }
                                SetForegroundWindow(hwnd);
                            }
                        }
                    }
                }
                return Ok(None);
            }

            let wide_ev = str_to_wide_null(activate_event_name);
            let activate_event = unsafe { CreateEventW(null_mut(), 0, 0, wide_ev.as_ptr()) };
            Ok(Some(Self {
                mutex_handle,
                activate_event,
                shutdown: Arc::new(AtomicBool::new(false)),
                listener_thread: None,
            }))
        }

        pub fn start_activation_listener<F>(&mut self, on_activate: F)
        where
            F: Fn() + Send + 'static,
        {
            if self.activate_event.is_null() || self.listener_thread.is_some() {
                return;
            }
            let event_raw = self.activate_event as usize;
            let shutdown = Arc::clone(&self.shutdown);
            let handle = std::thread::Builder::new()
                .name("min-single-instance-wake".to_string())
                .spawn(move || loop {
                    let rc = unsafe { WaitForSingleObject(event_raw as *mut c_void, INFINITE) };
                    if shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    if rc == WAIT_OBJECT_0 {
                        on_activate();
                    } else {
                        break;
                    }
                })
                .ok();
            self.listener_thread = handle;
        }
    }

    /// Hints Windows to trim unused pages from the current process's working set
    /// (called after destroying WebView2 windows to System Tray or when minimizing).
    pub fn trim_process_working_set() {
        unsafe {
            let proc_handle = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(proc_handle, usize::MAX, usize::MAX);
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::Release);
            if !self.activate_event.is_null() {
                unsafe {
                    let _ = SetEvent(self.activate_event);
                }
            }
            if let Some(thread) = self.listener_thread.take() {
                let _ = thread.join();
            }
            if !self.activate_event.is_null() {
                unsafe {
                    CloseHandle(self.activate_event);
                }
                self.activate_event = null_mut();
            }
            if !self.mutex_handle.is_null() {
                unsafe {
                    CloseHandle(self.mutex_handle);
                }
                self.mutex_handle = null_mut();
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use anyhow::Result;
    use std::fs::File;
    use std::io;
    use std::path::Path;
    use std::process::Command;

    pub fn shell_open_path(path: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(path).spawn()?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Command::new("xdg-open").arg(path).spawn()?;
        }
        Ok(())
    }

    pub fn open_external_url(url: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(url).spawn()?;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Command::new("xdg-open").arg(url).spawn()?;
        }
        Ok(())
    }

    pub fn launch_elevated_updater(_installer_path: &Path, _args: &str) -> Result<()> {
        anyhow::bail!("Elevated updater fallback is only supported on Windows")
    }

    pub fn reveal_in_explorer(file_path: &Path, dir_path: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            if file_path.exists() {
                Command::new("open").arg("-R").arg(file_path).spawn()?;
            } else {
                Command::new("open").arg(dir_path).spawn()?;
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let target = if dir_path.exists() { dir_path } else { file_path };
            Command::new("xdg-open").arg(target).spawn()?;
        }
        Ok(())
    }

    pub fn suspend_system_sleep() -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("pmset").arg("sleepnow").spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = Command::new("systemctl").arg("suspend").spawn();
        }
        Ok(())
    }

    pub fn clipboard_sequence_number() -> u32 {
        0
    }

    pub fn mark_file_sparse(_file: &File) -> io::Result<()> {
        Ok(())
    }

    pub fn clear_file_sparse(_file: &File) -> io::Result<()> {
        Ok(())
    }

    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        Ok(plaintext.to_vec())
    }

    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
        Ok(ciphertext.to_vec())
    }

    pub fn play_completion_sound() {}

    pub fn show_windows_toast(_title: &str, _body: &str) {}

    pub fn scan_file_with_defender(_path: &Path) -> Result<(bool, String)> {
        Ok((true, "Skipped (non-Windows)".to_string()))
    }

    pub fn atomic_rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::hard_link(from, to)?;
        std::fs::remove_file(from)?;
        Ok(())
    }

    pub fn set_launch_at_startup(_enabled: bool) -> Result<()> {
        Ok(())
    }

    pub fn is_launch_at_startup_enabled() -> bool {
        false
    }

    pub fn set_hkcu_default_reg_sz(_subkey: &str, _value: &str) -> Result<()> {
        Ok(())
    }

    pub fn get_hkcu_default_reg_sz(_subkey: &str) -> Option<String> {
        None
    }

    pub fn trim_process_working_set() {}

    pub const GRACEFUL_EXIT_EVENT_NAME: &str = "Local\\MinDownloader_GracefulExit_v1";

    pub fn show_fatal_error_dialog(title: &str, body: &str) {
        eprintln!("{title}: {body}");
    }

    pub fn start_graceful_exit_listener<F>(_on_exit_requested: F)
    where
        F: Fn() + Send + 'static,
    {
    }

    pub struct ProcessJobGuard;

    impl ProcessJobGuard {
        pub fn new_kill_on_close() -> Result<Self> {
            Ok(Self)
        }
        pub fn assign_pid(&self, _pid: u32) -> Result<()> {
            Ok(())
        }
        pub fn terminate(&self) {}
    }

    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire(
            _mutex_name: &str,
            _activate_event_name: &str,
            _existing_window_title: &str,
            _suppress_activation: bool,
        ) -> Result<Option<Self>> {
            Ok(Some(Self))
        }

        pub fn start_activation_listener<F>(&mut self, _on_activate: F)
        where
            F: Fn() + Send + 'static,
        {
        }
    }
}

pub use imp::{
    atomic_rename_no_overwrite, clear_file_sparse, clipboard_sequence_number, dpapi_protect,
    dpapi_unprotect, get_hkcu_default_reg_sz, is_launch_at_startup_enabled,
    launch_elevated_updater, mark_file_sparse, open_external_url, play_completion_sound,
    reveal_in_explorer, scan_file_with_defender, set_hkcu_default_reg_sz, set_launch_at_startup,
    shell_open_path, show_fatal_error_dialog, show_windows_toast, start_graceful_exit_listener,
    suspend_system_sleep, trim_process_working_set, ProcessJobGuard, SingleInstanceGuard,
    GRACEFUL_EXIT_EVENT_NAME,
};

pub const DPAPI_PREFIX: &str = "dpapi:";

/// Strips Windows verbatim path prefixes (`\\?\UNC\server\share` -> `\\server\share`, `\\?\C:\...` -> `C:\...`).
pub fn strip_win32_verbatim_prefix(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    }
}

/// Encrypts a secret UTF-8 string using Windows DPAPI and encodes as `"dpapi:<hex>"`.
pub fn protect_secret_string(plaintext: &str) -> String {
    if plaintext.is_empty() || plaintext.starts_with(DPAPI_PREFIX) {
        return plaintext.to_string();
    }
    match dpapi_protect(plaintext.as_bytes()) {
        Ok(cipher) => format!("{DPAPI_PREFIX}{}", hex::encode(cipher)),
        Err(err) => {
            tracing::warn!("DPAPI encrypt fallback (storing raw): {err}");
            plaintext.to_string()
        }
    }
}

/// Decrypts a `"dpapi:<hex>"` string back to plaintext (passes legacy unprefixed plaintext through cleanly).
pub fn unprotect_secret_string(stored: &str) -> Option<String> {
    if stored.is_empty() {
        return Some(String::new());
    }
    if let Some(hex_body) = stored.strip_prefix(DPAPI_PREFIX) {
        let bytes = hex::decode(hex_body).ok()?;
        let plain = dpapi_unprotect(&bytes).ok()?;
        String::from_utf8(plain).ok()
    } else {
        Some(stored.to_string())
    }
}

/// CLI flag appended to the Windows `CurrentVersion\Run` registry command so Min Downloader
/// can distinguish Windows logon startup from interactive user launches.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Formats the quoted `REG_SZ` startup command stored in `HKCU\...\CurrentVersion\Run`.
pub fn format_startup_registry_command(exe_path: &Path) -> String {
    let clean = strip_win32_verbatim_prefix(&exe_path.to_string_lossy());
    format!("\"{}\" {}", clean, AUTOSTART_ARG)
}

/// Detects whether the current executable is installed in a per-machine (`/AllUsers`)
/// or per-user (`/CurrentUser`) scope by querying Windows Uninstall Registry keys first
/// (handles custom install directories like `D:\Apps\Min Downloader`), then falling back
/// to path heuristics (P2-08).
pub fn detect_nsis_install_scope_arg() -> Option<&'static str> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
        if let Some(exe_dir) = exe.parent() {
            if let Some(reg_scope) = imp::detect_install_scope_from_registry(exe_dir) {
                return Some(reg_scope);
            }
        }
        let normalized = exe.to_string_lossy().to_ascii_lowercase();
        if normalized.contains(r"\program files\") || normalized.contains(r"\program files (x86)\")
        {
            return Some("/AllUsers");
        }
        if normalized.contains(r"\appdata\local\") {
            return Some("/CurrentUser");
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Safely aborts a pending Windows shutdown (`shutdown /a`).
pub fn abort_system_shutdown() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("shutdown")
            .arg("/a")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

/// Validates that a user-provided custom binary path is safe and matches an expected executable stem
/// (and `.exe` extension on Windows to block `.bat`/`.cmd`/`.ps1` hijacking).
pub fn validate_custom_binary_path(raw: &str, allowed_stems: &[&str]) -> Result<std::path::PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    let path = Path::new(trimmed);
    let canonical = std::fs::canonicalize(path)
        .with_context(|| format!("Binary path does not exist: {}", path.display()))?;
    if !canonical.is_file() {
        anyhow::bail!("Binary path is not a regular file: {}", canonical.display());
    }
    #[cfg(windows)]
    {
        let ext = canonical
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "exe" {
            anyhow::bail!(
                "Custom binary on Windows must be an .exe executable (got '.{ext}')"
            );
        }
    }
    let stem = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !allowed_stems.iter().any(|allowed| stem == *allowed) {
        anyhow::bail!(
            "Executable name '{}' is not in allowed list {:?}",
            stem,
            allowed_stems
        );
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_strip_win32_verbatim_prefix_handles_drive_and_unc() {
        assert_eq!(
            strip_win32_verbatim_prefix(r"\\?\C:\Users\Min\file.zip"),
            r"C:\Users\Min\file.zip"
        );
        assert_eq!(
            strip_win32_verbatim_prefix(r"\\?\UNC\nas\share\video.mkv"),
            r"\\nas\share\video.mkv"
        );
        assert_eq!(
            strip_win32_verbatim_prefix(r"D:\Downloads\test.iso"),
            r"D:\Downloads\test.iso"
        );
    }

    #[test]
    fn test_dpapi_secret_roundtrip() {
        let secret = "session_id=abc123; password=P@ssw0rd!TiếngViệt";
        let encrypted = protect_secret_string(secret);
        assert!(encrypted.starts_with(DPAPI_PREFIX));
        assert_ne!(encrypted, secret);
        let decrypted = unprotect_secret_string(&encrypted).expect("decrypt");
        assert_eq!(decrypted, secret);

        // Legacy plaintext passthrough
        assert_eq!(
            unprotect_secret_string("legacy_plain").as_deref(),
            Some("legacy_plain")
        );
    }

    #[test]
    fn test_atomic_rename_no_overwrite_refuses_clobber() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("file.minpart");
        let dst = dir.path().join("file.bin");
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dst, b"existing").unwrap();

        let err = atomic_rename_no_overwrite(&src, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&dst).unwrap(), b"existing");
        assert!(src.exists());
    }

    #[test]
    fn test_job_object_creation() {
        let guard = ProcessJobGuard::new_kill_on_close().unwrap();
        guard.terminate();
    }

    #[test]
    fn test_trim_process_working_set_succeeds() {
        trim_process_working_set();
    }

    #[test]
    fn test_mark_and_clear_file_sparse_on_temp_file() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("sparse.minpart");
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&p)
            .unwrap();
        let _ = mark_file_sparse(&f);
        let _ = clear_file_sparse(&f);
    }

    #[test]
    fn test_format_startup_registry_command_quotes_spaces_and_appends_autostart() {
        let path = Path::new(r"C:\Program Files\Min Downloader\MinDownloader.exe");
        assert_eq!(
            format_startup_registry_command(path),
            r#""C:\Program Files\Min Downloader\MinDownloader.exe" --autostart"#
        );
    }

    #[cfg(windows)]
    #[test]
    fn test_single_instance_guard_activation_event_and_suppression() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;

        let nonce = std::process::id();
        let mutex = format!("Local\\MinDownloader_TestMutex_{nonce}");
        let event = format!("Local\\MinDownloader_TestEvent_{nonce}");

        let mut primary = SingleInstanceGuard::acquire(&mutex, &event, "", false)
            .unwrap()
            .expect("primary instance should acquire lock");

        let wake_count = Arc::new(AtomicUsize::new(0));
        let wake_count_cb = Arc::clone(&wake_count);
        primary.start_activation_listener(move || {
            wake_count_cb.fetch_add(1, Ordering::SeqCst);
        });

        let dup_suppressed = SingleInstanceGuard::acquire(&mutex, &event, "", true).unwrap();
        assert!(dup_suppressed.is_none());
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(wake_count.load(Ordering::SeqCst), 0);

        let dup_normal = SingleInstanceGuard::acquire(&mutex, &event, "", false).unwrap();
        assert!(dup_normal.is_none());
        for _ in 0..20 {
            if wake_count.load(Ordering::SeqCst) >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(wake_count.load(Ordering::SeqCst), 1);

        drop(primary);
    }

    #[cfg(windows)]
    #[test]
    fn test_toast_env_xml_escape_blocks_powershell_unicode_smart_quote_injection() {
        use std::os::windows::process::CommandExt;

        let hostile_title = "Tải xong\u{2018}); Write-Output PWNED_TITLE; #";
        let hostile_body = "video\u{2019}); Write-Output PWNED_BODY; \u{201A}\u{201B}<>&\"'";
        // Execute the exact XML-escaping half of TOAST_PS_SCRIPT using env vars and confirm
        // PowerShell 5.1 treats the Unicode smart quotes purely as data (never executes Write-Output).
        let check_script = concat!(
            "$t = [System.Security.SecurityElement]::Escape([string]$env:MIN_TOAST_TITLE); ",
            "$b = [System.Security.SecurityElement]::Escape([string]$env:MIN_TOAST_BODY); ",
            "[xml]$doc = \"<toast><visual><binding template='ToastGeneric'><text>$t</text><text>$b</text></binding></visual></toast>\"; ",
            "Write-Output ('OK:' + $doc.toast.visual.binding.text[1])"
        );
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", check_script])
            .env("MIN_TOAST_TITLE", hostile_title)
            .env("MIN_TOAST_BODY", hostile_body)
            .creation_flags(0x0800_0000)
            .output()
            .expect("powershell.exe should run");
        assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("OK:video\u{2019}") || stdout.contains("OK:video"));
        assert!(!stdout.lines().any(|l| l.trim() == "PWNED_BODY" || l.trim() == "PWNED_TITLE"));
    }
}
