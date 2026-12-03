//! Native OS helpers (Win32 FFI on Windows, safe cross-platform fallbacks elsewhere).
//! Avoids invoking `cmd.exe` or `powershell.exe` for file opening, Explorer reveal,
//! system sleep, clipboard change detection, NTFS sparse preallocation, atomic non-overwriting
//! rename, Win32 Job Object process-tree cleanup, single-instance locking, and startup registry.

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
    use std::path::Path;
    use std::ptr::{null, null_mut};

    const SW_SHOWNORMAL: i32 = 1;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;
    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;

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
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut c_void);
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
        fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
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
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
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
    }

    #[link(name = "advapi32")]
    extern "system" {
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
        fn RegCloseKey(h_key: isize) -> i32;
    }

    fn to_wide_null(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn str_to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Safely opens a file or directory using Win32 `ShellExecuteW("open")`, never invoking `cmd.exe`.
    pub fn shell_open_path(path: &Path) -> Result<()> {
        let verb = str_to_wide_null("open");
        let target = to_wide_null(path.as_os_str());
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
            bail!(
                "ShellExecuteW failed with code {} for {}",
                rc,
                path.display()
            );
        }
        Ok(())
    }

    /// Safely opens an external HTTPS URL in the user's default browser via `ShellExecuteW("open")`.
    pub fn open_external_url(url: &str) -> Result<()> {
        let verb = str_to_wide_null("open");
        let target = str_to_wide_null(url);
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
            bail!("ShellExecuteW failed with code {} for URL {}", rc, url);
        }
        Ok(())
    }

    /// Launches a verified Windows installer executable with explicit UAC elevation (`"runas"`).
    pub fn launch_elevated_updater(installer_path: &Path, args: &str) -> Result<()> {
        let verb = str_to_wide_null("runas");
        let target = to_wide_null(installer_path.as_os_str());
        let params = str_to_wide_null(args);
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
                installer_path.display()
            );
        }
        Ok(())
    }

    /// Opens Windows Explorer and selects `file_path` (handles spaces, commas, and Unicode safely).
    /// Falls back to opening `dir_path` if `file_path` does not exist.
    pub fn reveal_in_explorer(file_path: &Path, dir_path: &Path) -> Result<()> {
        if !file_path.exists() {
            let _ = std::fs::create_dir_all(dir_path);
            return shell_open_path(dir_path);
        }

        let canonical = std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
        let display_str = canonical.to_string_lossy();
        // Strip extended-length prefix \\?\ which SHParseDisplayName dislikes
        let clean = display_str.strip_prefix(r"\\?\").unwrap_or(&display_str);
        let wide_path = str_to_wide_null(clean);

        unsafe {
            let hr_init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = hr_init == S_OK || hr_init == S_FALSE;

            let mut pidl: *mut c_void = null_mut();
            let hr_parse = SHParseDisplayName(wide_path.as_ptr(), null_mut(), &mut pidl, 0, null_mut());
            let result = if hr_parse >= 0 && !pidl.is_null() {
                let hr_open = SHOpenFolderAndSelectItems(pidl, 0, null(), 0);
                CoTaskMemFree(pidl);
                if hr_open >= 0 {
                    Ok(())
                } else {
                    Err(anyhow::anyhow!("SHOpenFolderAndSelectItems failed: 0x{hr_open:08x}"))
                }
            } else {
                Err(anyhow::anyhow!("SHParseDisplayName failed: 0x{hr_parse:08x}"))
            };

            if should_uninit {
                CoUninitialize();
            }

            if result.is_err() {
                // Safe fallback to opening parent directory
                return shell_open_path(dir_path);
            }
            result
        }
    }

    /// Triggers Windows Sleep (S3 / Modern Standby) via direct `SetSuspendState(0, 0, 0)` FFI.
    pub fn suspend_system_sleep() -> Result<()> {
        let ok = unsafe { SetSuspendState(0, 0, 0) };
        if ok == 0 {
            bail!(
                "SetSuspendState failed: {}",
                io::Error::last_os_error()
            );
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
                file.as_raw_handle() as *mut c_void,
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
            let quoted = format!("\"{}\"", exe.to_string_lossy());
            let data_wide = str_to_wide_null(&quoted);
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
            // ERROR_FILE_NOT_FOUND (2) is fine when disabling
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

    /// RAII guard for a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
    /// Assigning a child PID guarantees that the entire process tree (e.g. PyInstaller `yt-dlp.exe`
    /// wrapper + Python worker + `ffmpeg.exe`) is terminated on `terminate()` or drop.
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

    /// OS-level single-instance mutex guard.
    pub struct SingleInstanceGuard {
        handle: *mut c_void,
    }

    unsafe impl Send for SingleInstanceGuard {}
    unsafe impl Sync for SingleInstanceGuard {}

    impl SingleInstanceGuard {
        /// Attempts to acquire the global single-instance lock.
        /// Returns `Ok(Some(guard))` for the primary instance, or `Ok(None)` if another instance
        /// is already running (after attempting to restore and focus the existing main window).
        pub fn acquire(mutex_name: &str, existing_window_title: &str) -> Result<Option<Self>> {
            let wide_name = str_to_wide_null(mutex_name);
            let handle = unsafe { CreateMutexW(null_mut(), 0, wide_name.as_ptr()) };
            if handle.is_null() {
                bail!("CreateMutexW failed: {}", io::Error::last_os_error());
            }
            let last_err = unsafe { GetLastError() };
            if last_err == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(handle);
                    let wide_title = str_to_wide_null(existing_window_title);
                    let hwnd = FindWindowW(null(), wide_title.as_ptr());
                    if !hwnd.is_null() {
                        ShowWindow(hwnd, SW_SHOW);
                        ShowWindow(hwnd, SW_RESTORE);
                        SetForegroundWindow(hwnd);
                    }
                }
                return Ok(None);
            }
            Ok(Some(Self { handle }))
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    CloseHandle(self.handle);
                }
                self.handle = null_mut();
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

    pub fn atomic_rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::hard_link(from, to)?;
        std::fs::remove_file(from)?;
        Ok(())
    }

    pub fn set_launch_at_startup(_enabled: bool) -> Result<()> {
        Ok(())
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
        pub fn acquire(_mutex_name: &str, _existing_window_title: &str) -> Result<Option<Self>> {
            Ok(Some(Self))
        }
    }
}

pub use imp::{
    atomic_rename_no_overwrite, clipboard_sequence_number, launch_elevated_updater,
    mark_file_sparse, open_external_url, reveal_in_explorer, set_launch_at_startup,
    shell_open_path, suspend_system_sleep, ProcessJobGuard, SingleInstanceGuard,
};

/// Detects whether the current executable is installed in a per-machine (`Program Files`)
/// or per-user (`AppData\Local`) directory so NSIS updates preserve the exact installation scope.
pub fn detect_nsis_install_scope_arg() -> Option<&'static str> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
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

/// Validates that a user-provided custom binary path is safe and matches an expected executable stem.
pub fn validate_custom_binary_path(raw: &str, allowed_stems: &[&str]) -> Result<std::path::PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    let path = Path::new(trimmed);
    let canonical = std::fs::canonicalize(path)
        .with_context(|| format!("Binary path does not exist: {}", path.display()))?;
    if !canonical.is_file() {
        anyhow::bail!("Binary path is not a regular file: {}", canonical.display());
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
    fn test_mark_file_sparse_on_temp_file() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("sparse.minpart");
        let f = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&p)
            .unwrap();
        // Should succeed on NTFS (and be a no-op elsewhere); ignore unsupported FS errors
        let _ = mark_file_sparse(&f);
    }
}
