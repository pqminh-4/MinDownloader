use crate::engine::DownloadManager;
use crate::media::{CancelReason, MediaEngine};
use crate::models::{UpdateInfo, UpdateProgressEvent};
use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use url::Url;
use uuid::Uuid;

pub const DEFAULT_RELEASE_URL: &str = "https://github.com/pqminh-4/MinDownloader/releases/latest";
pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/pqminh-4/MinDownloader/releases/latest/download/latest.json";
const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/pqminh-4/MinDownloader/";
const MAX_UPDATER_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB hard safety cap

/// Official Min Downloader Ed25519 minisign public key (identical to tauri.conf.json).
const MINISIGN_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkxRDkyNzAyOEQ5QkJEMjkKUldRcHZadU5BaWZaa1lhTjhwYkRhcnhXbS9iTDNONk9vcGZpOFkrdXFsdUNHanEzaUw4UjVmZXAK";

#[derive(Debug, Clone, Deserialize)]
struct RemotePlatformEntry {
    signature: String,
    url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct RemoteLatestManifest {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
    platforms: HashMap<String, RemotePlatformEntry>,
}

#[derive(Debug, Clone)]
struct CachedUpdate {
    version: String,
    download_url: String,
    signature_b64: String,
}

struct ResetBoolGuard<'a>(&'a AtomicBool);
impl<'a> Drop for ResetBoolGuard<'a> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub fn validate_release_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|e| anyhow!("URL phát hành không hợp lệ: {e}"))?;
    if parsed.scheme() != "https" {
        bail!("Chỉ cho phép mở liên kết HTTPS an toàn.");
    }
    if parsed.host_str() != Some("github.com") {
        bail!("Liên kết không thuộc github.com.");
    }
    let normalized = parsed.as_str();
    if !normalized.starts_with(ALLOWED_RELEASE_PREFIX) {
        bail!("Liên kết không thuộc kho lưu trữ chính thức MinDownloader.");
    }
    Ok(normalized.to_string())
}

fn sanitize_version_for_filename(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .trim_start_matches('v')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(32)
        .collect();
    if clean.is_empty() {
        "latest".to_string()
    } else {
        clean
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSemver {
    major: u64,
    minor: u64,
    patch: u64,
    /// `None` for stable releases (which sort HIGHER than any pre-release `Some(...)`)
    pre: Option<String>,
}

impl Ord for ParsedSemver {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater, // 1.1.0 > 1.1.0-beta.1
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for ParsedSemver {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(xn), Ok(yn)) => xn.cmp(&yn),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let stripped = raw.trim().trim_start_matches('v').split('+').next()?;
    let (core, pre) = match stripped.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
        _ => (stripped, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let major = parts[0].parse().ok()?;
    let minor = parts.get(1).copied().unwrap_or("0").parse().ok()?;
    let patch = parts.get(2).copied().unwrap_or("0").parse().ok()?;
    Some(ParsedSemver {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn decode_b64_utf8(raw: &str) -> Result<String> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lut = [255u8; 256];
    for (i, &c) in TABLE.iter().enumerate() {
        lut[c as usize] = i as u8;
    }

    let cleaned: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if !cleaned.len().is_multiple_of(4) {
        bail!("Base64 payload length invalid");
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for chunk in cleaned.as_chunks::<4>().0 {
        let a = lut[chunk[0] as usize];
        let b = lut[chunk[1] as usize];
        if a == 255 || b == 255 {
            bail!("Invalid base64 character");
        }
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = lut[chunk[2] as usize];
            if c == 255 {
                bail!("Invalid base64 character");
            }
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = lut[chunk[3] as usize];
                if d == 255 {
                    bail!("Invalid base64 character");
                }
                out.push((c << 6) | d);
            }
        }
    }
    String::from_utf8(out).context("Decoded minisign payload is not valid UTF-8")
}

/// Verifies the signed trusted comment binds the binary to `expected_version` (anti-downgrade / anti-rollback).
/// Correctly parses filenames containing spaces (e.g. `timestamp:1700\tfile:Min Downloader_2.0.0_x64-setup.exe`).
pub fn verify_trusted_comment_version(trusted_comment: &str, expected_version: &str) -> Result<()> {
    let expected_clean = expected_version.trim().trim_start_matches('v');
    if expected_clean.is_empty() {
        bail!("Phiên bản mục tiêu không hợp lệ.");
    }

    let mut matched_file_version = false;

    // Split on tabs/semicolons first so filenames containing spaces remain intact,
    // while also checking space-delimited `version:` tokens inside single-line comments.
    for field in trusted_comment.split(['\t', ';']) {
        let trimmed = field.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(v) = trimmed.strip_prefix("version:") {
            let clean = v
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_start_matches('v');
            if !clean.eq_ignore_ascii_case(expected_clean) {
                bail!(
                    "Phát hiện xung đột phiên bản chữ ký (rollback/downgrade): chữ ký thuộc v{clean} nhưng manifest yêu cầu v{expected_clean}."
                );
            }
            return Ok(());
        }
        // Check space-separated `version:<ver>` embedded inside a tab/semicolon segment
        for sub in trimmed.split_whitespace() {
            if let Some(v) = sub.strip_prefix("version:") {
                let clean = v.trim().trim_start_matches('v');
                if !clean.eq_ignore_ascii_case(expected_clean) {
                    bail!(
                        "Phát hiện xung đột phiên bản chữ ký (rollback/downgrade): chữ ký thuộc v{clean} nhưng manifest yêu cầu v{expected_clean}."
                    );
                }
                return Ok(());
            }
        }
        if let Some(file_pos) = trimmed.find("file:") {
            let fname = &trimmed[file_pos + 5..];
            // Strip any trailing `version:...` or `timestamp:...` key if space-delimited
            let fname_clean = fname
                .split(" version:")
                .next()
                .unwrap_or(fname)
                .split(" timestamp:")
                .next()
                .unwrap_or(fname)
                .trim();
            let lower = fname_clean.to_ascii_lowercase();
            let needle_v = format!("v{}", expected_clean.to_ascii_lowercase());
            let needle_u = format!("_{}_", expected_clean.to_ascii_lowercase());
            let needle_d = format!("-{}-", expected_clean.to_ascii_lowercase());
            if lower.contains(&needle_u) || lower.contains(&needle_v) || lower.contains(&needle_d) {
                matched_file_version = true;
            }
        }
    }

    if matched_file_version {
        return Ok(());
    }

    bail!(
        "Trusted comment của chữ ký Ed25519 không khớp với phiên bản mục tiêu v{expected_clean}."
    );
}

/// Verifies downloaded binary bytes against the official Min Downloader Ed25519 public key
/// AND ensures the signed trusted comment matches `expected_version`.
pub fn verify_minisign_bytes_for_version(
    data: &[u8],
    signature_b64: &str,
    expected_version: &str,
) -> Result<()> {
    let pubkey_text = decode_b64_utf8(MINISIGN_PUBKEY_B64)?;
    verify_minisign_bytes_with_pubkey(data, signature_b64, &pubkey_text, expected_version)
}

/// Verifies bytes against a specified decoded minisign public key & `expected_version`
/// (used both in production with the embedded official key and in roundtrip signer tests).
pub fn verify_minisign_bytes_with_pubkey(
    data: &[u8],
    signature_b64: &str,
    pubkey_text: &str,
    expected_version: &str,
) -> Result<()> {
    let sig_text = decode_b64_utf8(signature_b64)?;
    let pk = PublicKey::decode(pubkey_text)
        .map_err(|e| anyhow!("Không thể giải mã khóa công khai Ed25519: {e}"))?;
    let sig = Signature::decode(&sig_text)
        .map_err(|e| anyhow!("Chữ ký Ed25519 không hợp lệ: {e}"))?;
    pk.verify(data, &sig, false)
        .map_err(|e| anyhow!("Xác thực chữ ký Ed25519 thất bại: {e}"))?;
    verify_trusted_comment_version(sig.trusted_comment(), expected_version)?;
    Ok(())
}

struct TempDirCleanupGuard {
    dir: PathBuf,
    armed: bool,
}

impl TempDirCleanupGuard {
    fn new(dir: PathBuf) -> Self {
        Self { dir, armed: true }
    }
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempDirCleanupGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Creates a unique private temporary file path for a verified installer binary (mitigates TOCTOU/temp hijacking).
pub fn create_private_temp_installer_path(version: &str) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("min-upd-{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("Không thể tạo thư mục tạm riêng: {}", dir.display()))?;
    let safe_ver = sanitize_version_for_filename(version);
    Ok(dir.join(format!("MinDownloader-update-v{safe_ver}.exe")))
}

fn build_https_only_updater_client(
    current_version: &str,
    settings: &crate::models::AppSettings,
    timeout_secs: u64,
) -> Result<reqwest::Client> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 8 {
            return attempt.error("Quá nhiều lượt chuyển hướng khi tải bản cập nhật.");
        }
        if attempt.url().scheme() != "https" {
            return attempt.error("Chặn chuyển hướng hạ cấp HTTP không an toàn trong trình cập nhật.");
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(redirect_policy)
        .user_agent(format!("MinDownloader/{current_version}"));

    match settings.proxy.mode {
        crate::models::ProxyMode::None => {
            builder = builder.no_proxy();
        }
        crate::models::ProxyMode::System => {}
        crate::models::ProxyMode::Manual => {
            let host = settings.proxy.host.trim();
            if !host.is_empty() && settings.proxy.port > 0 {
                let scheme = match settings.proxy.protocol {
                    crate::models::ProxyProtocol::Http => "http",
                    crate::models::ProxyProtocol::Https => "https",
                    crate::models::ProxyProtocol::Socks5 => "socks5h",
                };
                let proxy_url = format!("{scheme}://{host}:{}", settings.proxy.port);
                let mut proxy = reqwest::Proxy::all(&proxy_url)?;
                if let Some(user) = settings
                    .proxy
                    .username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let pass = settings.proxy.password.as_deref().unwrap_or("");
                    proxy = proxy.basic_auth(user, pass);
                }
                builder = builder.proxy(proxy);
            }
        }
    }

    builder
        .build()
        .context("Không thể khởi tạo HTTP client cập nhật")
}

pub struct NativeUpdater {
    current_version: String,
    cached: tokio::sync::Mutex<Option<CachedUpdate>>,
    installing: AtomicBool,
}

impl NativeUpdater {
    pub fn new(current_version: impl Into<String>) -> Self {
        Self {
            current_version: current_version.into(),
            cached: tokio::sync::Mutex::new(None),
            installing: AtomicBool::new(false),
        }
    }

    pub async fn check_for_update(
        &self,
        manager: &DownloadManager,
        manual: bool,
    ) -> Result<UpdateInfo> {
        let settings = manager.get_settings();
        let client = build_https_only_updater_client(&self.current_version, &settings, 20)?;

        let manifest: RemoteLatestManifest = client
            .get(LATEST_MANIFEST_URL)
            .send()
            .await
            .context("Không thể kết nối GitHub Releases để kiểm tra cập nhật")?
            .error_for_status()
            .context("GitHub Releases trả về lỗi khi tải latest.json")?
            .json()
            .await
            .context("Định dạng latest.json không hợp lệ")?;

        let clean_latest = manifest.version.trim().trim_start_matches('v').to_string();
        let is_skipped = !manual
            && settings
                .skipped_update_version
                .as_deref()
                .map(|s| s.trim().trim_start_matches('v').eq_ignore_ascii_case(&clean_latest))
                .unwrap_or(false);

        let platform = manifest.platforms.get("windows-x86_64");
        let newer = is_newer_version(&self.current_version, &clean_latest);
        let available = newer && !is_skipped && platform.is_some();

        if let Some(entry) = platform.filter(|_| available) {
            let validated_url = validate_release_url(&entry.url)?;
            *self.cached.lock().await = Some(CachedUpdate {
                version: clean_latest.clone(),
                download_url: validated_url,
                signature_b64: entry.signature.clone(),
            });
        } else {
            *self.cached.lock().await = None;
        }

        let checked_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        Ok(UpdateInfo {
            available,
            current_version: self.current_version.clone(),
            latest_version: Some(clean_latest.clone()),
            release_notes: manifest.notes,
            published_at: manifest.pub_date.map(|d| d.chars().take(10).collect()),
            release_url: format!(
                "https://github.com/pqminh-4/MinDownloader/releases/tag/v{clean_latest}"
            ),
            checked_at_ms,
        })
    }

    pub async fn install_available_update(
        &self,
        manager: Arc<DownloadManager>,
        media: Arc<MediaEngine>,
        emit_progress: impl Fn(UpdateProgressEvent) + Send + Sync + 'static,
    ) -> Result<()> {
        if self
            .installing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            bail!("Quá trình cập nhật đang chạy.");
        }
        let _reset_guard = ResetBoolGuard(&self.installing);

        let res: Result<()> = async {
            let cached = self
                .cached
                .lock()
                .await
                .clone()
                .ok_or_else(|| {
                    anyhow!("Chưa có bản cập nhật nào sẵn sàng. Vui lòng kiểm tra lại.")
                })?;

            emit_progress(UpdateProgressEvent {
                stage: "downloading".into(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: 0.0,
                speed_bps: 0,
                message: None,
            });

            let settings = manager.get_settings();
            let client = build_https_only_updater_client(&self.current_version, &settings, 300)?;

            let resp = client
                .get(&cached.download_url)
                .send()
                .await?
                .error_for_status()?;
            let total_bytes = resp.content_length();
            if let Some(len) = total_bytes {
                if len > MAX_UPDATER_DOWNLOAD_BYTES {
                    bail!(
                        "Gói cập nhật vượt quá giới hạn an toàn ({} MiB).",
                        MAX_UPDATER_DOWNLOAD_BYTES / (1024 * 1024)
                    );
                }
            }

            let installer_path = create_private_temp_installer_path(&cached.version)?;
            let mut temp_dir_guard = installer_path
                .parent()
                .map(|p| TempDirCleanupGuard::new(p.to_path_buf()));
            let mut file = tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&installer_path)
                .await
                .with_context(|| {
                    format!(
                        "Không thể tạo tệp cài đặt tạm tại {}",
                        installer_path.display()
                    )
                })?;

            let mut stream = resp.bytes_stream();
            let mut downloaded: u64 = 0;
            let started = Instant::now();
            let mut last_emit = Instant::now();

            while let Some(chunk) = stream.next().await {
                let bytes = chunk?;
                downloaded = downloaded.saturating_add(bytes.len() as u64);
                if downloaded > MAX_UPDATER_DOWNLOAD_BYTES {
                    drop(file);
                    bail!("Gói cập nhật vượt quá giới hạn kích thước an toàn.");
                }
                file.write_all(&bytes).await?;

                if last_emit.elapsed() >= Duration::from_millis(120) {
                    last_emit = Instant::now();
                    let elapsed = started.elapsed().as_secs_f64().max(0.05);
                    let speed = (downloaded as f64 / elapsed) as u64;
                    let pct = total_bytes
                        .filter(|&t| t > 0)
                        .map(|t| (downloaded as f64 / t as f64) * 100.0)
                        .unwrap_or(0.0);
                    emit_progress(UpdateProgressEvent {
                        stage: "downloading".into(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        percent: pct.min(100.0),
                        speed_bps: speed,
                        message: None,
                    });
                }
            }
            file.flush().await?;
            drop(file);

            emit_progress(UpdateProgressEvent {
                stage: "verifying".into(),
                downloaded_bytes: downloaded,
                total_bytes: Some(downloaded),
                percent: 100.0,
                speed_bps: 0,
                message: Some("Đang xác thực chữ ký mật mã Ed25519...".into()),
            });

            // Read verified file back for Ed25519 + trusted comment version verification
            let file_bytes = tokio::fs::read(&installer_path)
                .await
                .context("Không thể đọc tệp cập nhật để xác thực chữ ký")?;
            verify_minisign_bytes_for_version(
                &file_bytes,
                &cached.signature_b64,
                &cached.version,
            )?;
            drop(file_bytes);

            emit_progress(UpdateProgressEvent {
                stage: "pausing_tasks".into(),
                downloaded_bytes: downloaded,
                total_bytes: Some(downloaded),
                percent: 100.0,
                speed_bps: 0,
                message: Some("Đang tạm dừng an toàn các tệp đang tải...".into()),
            });

            #[cfg(windows)]
            {
                if crate::win_native::is_portable_mode() {
                    bail!(
                        "Phiên bản Portable (portable.flag) không hỗ trợ ghi đè bằng bộ cài NSIS. Vui lòng tải gói Portable .zip mới nhất tại trang GitHub Releases."
                    );
                }
            }

            media.cancel_all_media_tasks(CancelReason::Pause).await;
            let _ = manager.pause_all().await;
            let db_chk = manager.database().clone();
            let _ = tokio::task::spawn_blocking(move || db_chk.checkpoint_wal()).await;

            emit_progress(UpdateProgressEvent {
                stage: "installing".into(),
                downloaded_bytes: downloaded,
                total_bytes: Some(downloaded),
                percent: 100.0,
                speed_bps: 0,
                message: Some("Đang khởi chạy bộ cài nâng cấp...".into()),
            });

            tokio::time::sleep(Duration::from_millis(120)).await;

            #[cfg(windows)]
            {
                let scope_arg = crate::win_native::detect_nsis_install_scope_arg();
                let current_install_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| crate::win_native::strip_win32_verbatim_prefix(&d.to_string_lossy())));
                let mut cmd = std::process::Command::new(&installer_path);
                cmd.args(["/S", "/P", "/UPDATE", "/R"]);
                if let Some(scope) = scope_arg {
                    cmd.arg(scope);
                }
                if scope_arg == Some("/CurrentUser") {
                    // Prevent unnecessary UAC prompt on per-user updates when installer requests `highest`
                    cmd.env("__COMPAT_LAYER", "RunAsInvoker");
                }
                // NSIS `/D=<path>` MUST be the final argument and MUST NOT be quoted
                if let Some(ref dir) = current_install_dir {
                    cmd.arg(format!("/D={dir}"));
                }

                match cmd.spawn() {
                    Ok(_) => {
                        if let Some(ref mut g) = temp_dir_guard {
                            g.disarm();
                        }
                    }
                    Err(err) => {
                        let raw_os = err.raw_os_error();
                        let needs_uac = raw_os == Some(740)
                            || err.kind() == std::io::ErrorKind::PermissionDenied;
                        if needs_uac {
                            let scope_flag = scope_arg.map(|s| format!(" {s}")).unwrap_or_default();
                            let dir_flag = current_install_dir
                                .as_deref()
                                .map(|d| format!(" /D={d}"))
                                .unwrap_or_default();
                            let args = format!("/S /P /UPDATE /R{scope_flag}{dir_flag}");
                            crate::win_native::launch_elevated_updater(&installer_path, &args)
                                .context("Không thể khởi chạy bộ cài nâng cấp với quyền Administrator")?;
                            if let Some(ref mut g) = temp_dir_guard {
                                g.disarm();
                            }
                        } else {
                            return Err(err).context("Không thể khởi chạy bộ cài cập nhật");
                        }
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = &mut temp_dir_guard;
                bail!("Tự động cài đặt gói cập nhật hiện chỉ hỗ trợ Windows x64.");
            }

            Ok(())
        }
        .await;

        if let Err(ref err) = res {
            emit_progress(UpdateProgressEvent {
                stage: "error".into(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: 0.0,
                speed_bps: 0,
                message: Some(format!("{err:#}")),
            });
        }

        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison_and_url_validation() {
        assert!(is_newer_version("1.0.5", "1.0.6"));
        assert!(is_newer_version("1.0.6", "1.1.0"));
        assert!(!is_newer_version("1.0.6", "1.0.6"));
        assert!(!is_newer_version("1.0.6", "1.0.5"));

        // Pre-release ordering (fixes C-16 prerelease bug)
        assert!(is_newer_version("1.1.0-beta.1", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0-beta.1"));
        assert!(is_newer_version("1.1.0-alpha.1", "1.1.0-beta.1"));
        assert!(is_newer_version("1.1.0-beta.2", "1.1.0-beta.10"));

        assert!(validate_release_url(DEFAULT_RELEASE_URL).is_ok());
        assert!(validate_release_url("https://evil.com/fake.exe").is_err());
        assert!(
            validate_release_url("http://github.com/pqminh-4/MinDownloader/releases").is_err()
        );
    }

    #[test]
    fn test_updater_native_rejects_downgrade_trusted_comment() {
        // Matching explicit version: tag succeeds
        assert!(verify_trusted_comment_version("timestamp:1700\tversion:1.1.0\tfile:setup.exe", "1.1.0").is_ok());
        // Mismatched version: tag MUST fail (rollback attack)
        assert!(verify_trusted_comment_version("timestamp:1700\tversion:1.0.5\tfile:setup.exe", "1.1.0").is_err());
        // Legacy tauri-cli comment with matching filename succeeds
        assert!(verify_trusted_comment_version("timestamp:1700\tfile:Min_Downloader_1.1.0_x64-setup.exe", "1.1.0").is_ok());
        // Legacy tauri-cli comment with older filename MUST fail
        assert!(verify_trusted_comment_version("timestamp:1700\tfile:Min_Downloader_1.0.5_x64-setup.exe", "1.1.0").is_err());
        // Legacy tauri-cli comment with spaces in filename MUST succeed!
        assert!(
            verify_trusted_comment_version(
                "timestamp:1700\tfile:Min Downloader_2.0.0_x64-setup.exe",
                "2.0.0"
            )
            .is_ok()
        );
        assert!(
            verify_trusted_comment_version(
                "timestamp:1700 file:Min Downloader_2.0.0_x64-setup.exe",
                "2.0.0"
            )
            .is_ok()
        );
        // 4-part semver must not silently compare equal
        assert!(parse_semver("2.0.0.1").is_none());
        // Comment missing both version and filename MUST fail
        assert!(verify_trusted_comment_version("timestamp:1700", "1.1.0").is_err());
    }

    #[test]
    fn test_embedded_ed25519_pubkey_decodes_cleanly() {
        let decoded = decode_b64_utf8(MINISIGN_PUBKEY_B64).expect("pubkey base64");
        assert!(PublicKey::decode(&decoded).is_ok());
    }
}
