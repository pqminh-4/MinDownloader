use crate::runtime::{CoreInitConfig, CoreRuntime, HostEventCallback};
use parking_lot::{Mutex, RwLock};
use serde_json::json;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, OnceLock};

pub type CEventCallback = extern "C" fn(event_name: *const c_char, payload_json: *const c_char);

static GLOBAL_CORE: OnceLock<Mutex<Option<Arc<CoreRuntime>>>> = OnceLock::new();
static GLOBAL_EVENT_CB: OnceLock<Arc<RwLock<Option<CEventCallback>>>> = OnceLock::new();

fn core_slot() -> &'static Mutex<Option<Arc<CoreRuntime>>> {
    GLOBAL_CORE.get_or_init(|| Mutex::new(None))
}

fn callback_slot() -> &'static Arc<RwLock<Option<CEventCallback>>> {
    GLOBAL_EVENT_CB.get_or_init(|| Arc::new(RwLock::new(None)))
}

fn to_owned_cstr(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| {
            CString::new(r#"{"ok":false,"error":"Internal NUL byte in response"}"#).unwrap()
        })
        .into_raw()
}

fn ok_envelope(data: serde_json::Value) -> *mut c_char {
    to_owned_cstr(json!({ "ok": true, "data": data }).to_string())
}

fn err_envelope(msg: impl std::fmt::Display) -> *mut c_char {
    to_owned_cstr(json!({ "ok": false, "error": format!("{msg:#}") }).to_string())
}

fn format_panic_payload(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unknown internal panic across FFI boundary".to_string()
    }
}

unsafe fn read_c_str(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

/// Initializes the singleton in-process Rust core runtime (`min_core.dll`).
/// Returns a JSON envelope `{"ok": true, "data": {"version": "..."}}` that MUST be freed with `min_core_free_string`.
///
/// # Safety
/// `config_json` must be null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn min_core_init(
    config_json: *const c_char,
    callback: Option<CEventCallback>,
) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(|| {
        let raw_cfg = read_c_str(config_json);
        let config: CoreInitConfig = if raw_cfg.trim().is_empty() {
            CoreInitConfig::default()
        } else {
            match serde_json::from_str(&raw_cfg) {
                Ok(c) => c,
                Err(e) => return err_envelope(format!("Invalid CoreInitConfig JSON: {e}")),
            }
        };

        // Store/update the FFI callback in a lock-protected slot that `min_core_shutdown`
        // atomically clears BEFORE returning to the host, preventing any use-after-free
        // callback into a torn-down .NET delegate.
        let cb_slot = Arc::clone(callback_slot());
        *cb_slot.write() = callback;

        let host_cb: HostEventCallback = Arc::new(move |event_name: &str, payload: String| {
            // Hold read lock across the FFI call so `min_core_shutdown()` (which acquires write lock)
            // waits for any in-flight callback to return before releasing host delegates!
            let guard = cb_slot.read();
            if let Some(cb_fn) = *guard {
                if let (Ok(c_ev), Ok(c_payload)) = (CString::new(event_name), CString::new(payload))
                {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        cb_fn(c_ev.as_ptr(), c_payload.as_ptr());
                    }));
                }
            }
        });

        let mut guard = core_slot().lock();
        if guard.is_some() {
            return ok_envelope(
                json!({ "alreadyInitialized": true, "version": env!("CARGO_PKG_VERSION") }),
            );
        }

        match CoreRuntime::start(config, host_cb) {
            Ok(rt) => {
                *guard = Some(Arc::new(rt));
                ok_envelope(json!({ "version": env!("CARGO_PKG_VERSION") }))
            }
            Err(err) => {
                *callback_slot().write() = None;
                err_envelope(err)
            }
        }
    })) {
        Ok(ptr) => ptr,
        Err(panic_payload) => err_envelope(format!(
            "Panic in min_core_init: {}",
            format_panic_payload(panic_payload)
        )),
    }
}

/// Invokes any min-core command synchronously (blocks on internal Tokio runtime; call from a background Task in C#).
/// Returns a JSON envelope `{"ok": true, "data": ...}` or `{"ok": false, "error": "..."}`.
///
/// # Safety
/// `cmd` and `payload_json` must be null or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn min_core_invoke(
    cmd: *const c_char,
    payload_json: *const c_char,
) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(|| {
        let cmd_str = read_c_str(cmd);
        let payload_str = read_c_str(payload_json);

        let rt = {
            let guard = core_slot().lock();
            match guard.as_ref() {
                Some(r) => Arc::clone(r),
                None => return err_envelope("min_core is not initialized"),
            }
        };

        match rt.dispatch_command(&cmd_str, &payload_str) {
            Ok(val) => ok_envelope(val),
            Err(err) => err_envelope(err),
        }
    })) {
        Ok(ptr) => ptr,
        Err(panic_payload) => err_envelope(format!(
            "Panic in min_core_invoke: {}",
            format_panic_payload(panic_payload)
        )),
    }
}

/// Frees any UTF-8 C string returned by `min_core_init` or `min_core_invoke`.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by `min_core_init` / `min_core_invoke` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn min_core_free_string(ptr: *mut c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !ptr.is_null() {
            let _ = CString::from_raw(ptr);
        }
    }));
}

/// Gracefully pauses active downloads, silences host event callbacks, stops RPC bridge, and tears down the runtime.
#[no_mangle]
pub extern "C" fn min_core_shutdown() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // 1. Atomically clear callback slot first (blocks until any in-flight callback exits)
        *callback_slot().write() = None;

        // 2. Detach and gracefully shut down the CoreRuntime
        let rt = {
            let mut guard = core_slot().lock();
            guard.take()
        };
        if let Some(rt) = rt {
            rt.shutdown_gracefully();
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::tempdir;

    static TEST_CB_CALLS: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn test_callback(_ev: *const c_char, _payload: *const c_char) {
        TEST_CB_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn test_ffi_roundtrip_init_invoke_and_shutdown() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("ffi_test.db");
        let cfg = json!({
            "dbPath": db_path.to_string_lossy(),
            "enableRpc": false,
            "enableClipboard": false,
            "enableTelemetry": false
        })
        .to_string();

        unsafe {
            let c_cfg = CString::new(cfg).unwrap();
            let init_ptr = min_core_init(c_cfg.as_ptr(), Some(test_callback));
            let init_str = read_c_str(init_ptr);
            min_core_free_string(init_ptr);
            let init_val: serde_json::Value = serde_json::from_str(&init_str).unwrap();
            assert_eq!(init_val["ok"], true);

            let c_cmd = CString::new("get_settings").unwrap();
            let c_arg = CString::new("{}").unwrap();
            let res_ptr = min_core_invoke(c_cmd.as_ptr(), c_arg.as_ptr());
            let res_str = read_c_str(res_ptr);
            min_core_free_string(res_ptr);
            let res_val: serde_json::Value = serde_json::from_str(&res_str).unwrap();
            assert_eq!(res_val["ok"], true);
            assert!(res_val["data"]["rpcPort"].as_u64().unwrap() > 0);

            // Unknown command returns structured error envelope instead of panicking
            let bad_cmd = CString::new("__nonexistent_cmd__").unwrap();
            let bad_ptr = min_core_invoke(bad_cmd.as_ptr(), c_arg.as_ptr());
            let bad_str = read_c_str(bad_ptr);
            min_core_free_string(bad_ptr);
            let bad_val: serde_json::Value = serde_json::from_str(&bad_str).unwrap();
            assert_eq!(bad_val["ok"], false);

            min_core_shutdown();

            // After shutdown, callback slot must be cleared and invoke returns not-initialized error
            assert!(callback_slot().read().is_none());
            let after_ptr = min_core_invoke(c_cmd.as_ptr(), c_arg.as_ptr());
            let after_str = read_c_str(after_ptr);
            min_core_free_string(after_ptr);
            let after_val: serde_json::Value = serde_json::from_str(&after_str).unwrap();
            assert_eq!(after_val["ok"], false);
        }
    }
}
