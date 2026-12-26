//! Chrome / Edge / Brave / Firefox Native Messaging Host for Min Downloader.
//!
//! Allows the MV3 browser extension to automatically receive `rpcPort` and `X-Min-Token`
//! directly from the local Min Downloader Desktop installation without manual copy-paste
//! or hitting `401 Unauthorized` on fresh install.

use crate::models::{AppSettings, NativeMessagingStatus};
use crate::storage::Database;
use crate::win_native;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const NATIVE_HOST_NAME: &str = "com.minstudio.mindownloader";
pub const FIREFOX_EXTENSION_ID: &str = "min-downloader@minstudio.dev";
const MAX_NATIVE_MESSAGE_BYTES: usize = 1024 * 1024; // 1 MiB safety cap

const CHROMIUM_MANIFEST_FILE: &str = "com.minstudio.mindownloader.chromium.json";
const FIREFOX_MANIFEST_FILE: &str = "com.minstudio.mindownloader.firefox.json";

const CHROMIUM_REG_KEYS: &[&str] = &[
    r"Software\Google\Chrome\NativeMessagingHosts\com.minstudio.mindownloader",
    r"Software\Microsoft\Edge\NativeMessagingHosts\com.minstudio.mindownloader",
    r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.minstudio.mindownloader",
];

const FIREFOX_REG_KEY: &str =
    r"Software\Mozilla\NativeMessagingHosts\com.minstudio.mindownloader";

/// Detects whether `min-downloader.exe` was spawned by a browser as a Native Messaging Host.
pub fn is_native_messaging_invocation<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for raw in args {
        let arg = raw.as_ref().trim();
        let lower = arg.to_ascii_lowercase();
        if lower == "--native-messaging-host"
            || lower.starts_with("chrome-extension://")
            || lower.starts_with("extension://")
            || lower == FIREFOX_EXTENSION_ID
            || lower.ends_with(CHROMIUM_MANIFEST_FILE)
            || lower.ends_with(FIREFOX_MANIFEST_FILE)
        {
            return true;
        }
    }
    false
}

/// Normalizes either a bare Chromium extension ID (`abcdefghijklmnop...`) or a full
/// `chrome-extension://<id>/` origin into canonical `chrome-extension://<id>/`.
pub fn normalize_chromium_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return None;
    }
    let id = trimmed
        .strip_prefix("chrome-extension://")
        .or_else(|| trimmed.strip_prefix("extension://"))
        .unwrap_or(trimmed)
        .trim_end_matches('/');

    if id.len() < 16
        || id.len() > 64
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(format!("chrome-extension://{}/", id.to_ascii_lowercase()))
}

pub fn default_native_messaging_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinDownloader")
        .join("native-messaging")
}

/// Reads a single 4-byte little-endian length-prefixed JSON message from `reader`.
pub fn read_native_message<R: Read>(reader: &mut R) -> Result<Option<Value>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e).context("Failed to read native message header"),
    }

    let msg_len = u32::from_le_bytes(len_buf) as usize;
    if msg_len == 0 || msg_len > MAX_NATIVE_MESSAGE_BYTES {
        bail!("Invalid native message length: {msg_len}");
    }

    let mut payload = vec![0u8; msg_len];
    reader
        .read_exact(&mut payload)
        .context("Failed to read native message body")?;
    let val: Value =
        serde_json::from_slice(&payload).context("Native message body is not valid JSON")?;
    Ok(Some(val))
}

/// Writes a single 4-byte little-endian length-prefixed JSON message to `writer`.
pub fn write_native_message<W: Write>(writer: &mut W, payload: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(payload).context("Failed to serialize native response")?;
    if bytes.len() > MAX_NATIVE_MESSAGE_BYTES {
        bail!("Native message response exceeds maximum size");
    }
    let len_bytes = (bytes.len() as u32).to_le_bytes();
    writer
        .write_all(&len_bytes)
        .context("Failed to write native message length prefix")?;
    writer
        .write_all(&bytes)
        .context("Failed to write native message payload")?;
    writer.flush().context("Failed to flush native stdout")?;
    Ok(())
}

/// Handles a parsed Native Messaging request JSON against loaded Desktop `AppSettings`.
pub fn handle_native_request(req: &Value, settings: &AppSettings) -> Value {
    let action = req
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("get_pairing")
        .trim()
        .to_ascii_lowercase();

    match action.as_str() {
        "" | "get_pairing" | "ping" => json!({
            "ok": true,
            "hostName": NATIVE_HOST_NAME,
            "version": env!("CARGO_PKG_VERSION"),
            "port": settings.rpc_port,
            "token": settings.rpc_token,
            "autoCaptureMinSizeBytes": settings.auto_capture_min_size_bytes,
        }),
        other => json!({
            "ok": false,
            "error": format!("Unsupported native messaging action: {other}"),
        }),
    }
}

/// Runs the synchronous Native Messaging stdio request/response loop using `db_path`.
pub fn run_stdio_host(db_path: &Path) -> Result<()> {
    let db = Database::open(db_path)
        .with_context(|| format!("Failed to open Min Downloader DB at {}", db_path.display()))?;
    let settings = db.load_settings().unwrap_or_default();

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    if let Some(req) = read_native_message(&mut reader)? {
        let resp = handle_native_request(&req, &settings);
        write_native_message(&mut writer, &resp)?;
    }
    Ok(())
}

fn load_existing_chromium_origins(manifest_path: &Path) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return set;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return set;
    };
    if let Some(arr) = val.get("allowed_origins").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str().and_then(normalize_chromium_origin) {
                set.insert(s);
            }
        }
    }
    set
}

pub fn build_chromium_manifest(exe_path: &Path, allowed_origins: &[String]) -> Value {
    let clean_exe = win_native::strip_win32_verbatim_prefix(&exe_path.to_string_lossy());
    json!({
        "name": NATIVE_HOST_NAME,
        "description": "Min Downloader Desktop Native Messaging Pairing Host",
        "path": clean_exe,
        "type": "stdio",
        "allowed_origins": allowed_origins,
    })
}

pub fn build_firefox_manifest(exe_path: &Path) -> Value {
    let clean_exe = win_native::strip_win32_verbatim_prefix(&exe_path.to_string_lossy());
    json!({
        "name": NATIVE_HOST_NAME,
        "description": "Min Downloader Desktop Native Messaging Pairing Host",
        "path": clean_exe,
        "type": "stdio",
        "allowed_extensions": [FIREFOX_EXTENSION_ID],
    })
}

fn write_json_atomic(path: &Path, val: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(val)? + "\n";
    std::fs::write(&tmp, text)?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// Writes Native Messaging manifests (preserving previously paired Chromium origins)
/// and optionally registers HKCU browser registry keys on Windows.
pub fn register_native_messaging_hosts(
    manifest_dir: &Path,
    exe_path: &Path,
    extra_chromium_origin: Option<&str>,
    write_registry: bool,
) -> Result<NativeMessagingStatus> {
    std::fs::create_dir_all(manifest_dir)?;
    let chromium_path = manifest_dir.join(CHROMIUM_MANIFEST_FILE);
    let firefox_path = manifest_dir.join(FIREFOX_MANIFEST_FILE);

    let mut origins = load_existing_chromium_origins(&chromium_path);
    if let Some(raw) = extra_chromium_origin.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = normalize_chromium_origin(raw)
            .ok_or_else(|| anyhow::anyhow!("Invalid Chromium Extension ID / Origin: {raw}"))?;
        origins.insert(normalized);
    }

    let allowed_origins: Vec<String> = origins.into_iter().collect();
    let chromium_manifest = build_chromium_manifest(exe_path, &allowed_origins);
    let firefox_manifest = build_firefox_manifest(exe_path);

    write_json_atomic(&chromium_path, &chromium_manifest)?;
    write_json_atomic(&firefox_path, &firefox_manifest)?;

    let chromium_str = win_native::strip_win32_verbatim_prefix(&chromium_path.to_string_lossy());
    let firefox_str = win_native::strip_win32_verbatim_prefix(&firefox_path.to_string_lossy());

    if write_registry {
        for subkey in CHROMIUM_REG_KEYS {
            win_native::set_hkcu_default_reg_sz(subkey, &chromium_str)?;
        }
        win_native::set_hkcu_default_reg_sz(FIREFOX_REG_KEY, &firefox_str)?;
    }

    Ok(NativeMessagingStatus {
        registered: true,
        host_name: NATIVE_HOST_NAME.to_string(),
        chromium_manifest_path: Some(chromium_str),
        firefox_manifest_path: Some(firefox_str),
        allowed_chromium_origins: allowed_origins,
        error: None,
    })
}

/// Inspects current manifest files and HKCU registry keys to report Native Messaging status.
pub fn get_native_messaging_status(manifest_dir: &Path) -> NativeMessagingStatus {
    let chromium_path = manifest_dir.join(CHROMIUM_MANIFEST_FILE);
    let firefox_path = manifest_dir.join(FIREFOX_MANIFEST_FILE);
    let allowed_origins: Vec<String> = load_existing_chromium_origins(&chromium_path)
        .into_iter()
        .collect();

    let files_exist = chromium_path.is_file() && firefox_path.is_file();
    let reg_present = if cfg!(windows) {
        CHROMIUM_REG_KEYS
            .iter()
            .any(|k| win_native::get_hkcu_default_reg_sz(k).is_some())
            || win_native::get_hkcu_default_reg_sz(FIREFOX_REG_KEY).is_some()
    } else {
        files_exist
    };

    NativeMessagingStatus {
        registered: files_exist && reg_present,
        host_name: NATIVE_HOST_NAME.to_string(),
        chromium_manifest_path: chromium_path
            .is_file()
            .then(|| chromium_path.to_string_lossy().to_string()),
        firefox_manifest_path: firefox_path
            .is_file()
            .then(|| firefox_path.to_string_lossy().to_string()),
        allowed_chromium_origins: allowed_origins,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::tempdir;

    #[test]
    fn test_native_messaging_invocation_detection() {
        assert!(!is_native_messaging_invocation(["--autostart", "--minimized"]));
        assert!(is_native_messaging_invocation(["--native-messaging-host"]));
        assert!(is_native_messaging_invocation([
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/"
        ]));
        assert!(is_native_messaging_invocation([
            r"C:\Users\Min\AppData\Roaming\MinDownloader\native-messaging\com.minstudio.mindownloader.firefox.json",
            "min-downloader@minstudio.dev",
        ]));
    }

    #[test]
    fn test_wire_protocol_roundtrip_and_pairing_response() {
        let settings = AppSettings::default();
        let req = json!({ "action": "get_pairing" });

        let mut buf = Vec::new();
        write_native_message(&mut buf, &req).unwrap();
        let parsed = read_native_message(&mut Cursor::new(&buf))
            .unwrap()
            .expect("message must decode");
        assert_eq!(parsed["action"], "get_pairing");

        let resp = handle_native_request(&parsed, &settings);
        assert_eq!(resp["ok"], true);
        assert_eq!(resp["port"], settings.rpc_port);
        assert_eq!(resp["token"], settings.rpc_token);
        assert_eq!(resp["hostName"], NATIVE_HOST_NAME);

        let bad = handle_native_request(&json!({ "action": "shell_exec" }), &settings);
        assert_eq!(bad["ok"], false);
    }

    #[test]
    fn test_normalize_chromium_origin_and_manifest_merge() {
        assert_eq!(
            normalize_chromium_origin("ABCDEFGHIJKLMNOPABCDEFGHIJKLMNOP"),
            Some("chrome-extension://abcdefghijklmnopabcdefghijklmnop/".to_string())
        );
        assert_eq!(
            normalize_chromium_origin("chrome-extension://abcdefghijklmnopabcdefghijklmnop/"),
            Some("chrome-extension://abcdefghijklmnopabcdefghijklmnop/".to_string())
        );
        assert_eq!(normalize_chromium_origin("too-short"), None);
        assert_eq!(normalize_chromium_origin("chrome-extension://bad id/"), None);

        let dir = tempdir().unwrap();
        let fake_exe = dir.path().join("min-downloader.exe");
        let st1 = register_native_messaging_hosts(
            dir.path(),
            &fake_exe,
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            false,
        )
        .unwrap();
        assert_eq!(
            st1.allowed_chromium_origins,
            vec!["chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"]
        );

        // Registering a second extension ID preserves the first
        let st2 = register_native_messaging_hosts(
            dir.path(),
            &fake_exe,
            Some("chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/"),
            false,
        )
        .unwrap();
        assert_eq!(
            st2.allowed_chromium_origins,
            vec![
                "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/",
                "chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/",
            ]
        );
        assert!(dir.path().join(FIREFOX_MANIFEST_FILE).is_file());
    }
}
