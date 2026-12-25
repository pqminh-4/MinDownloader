//! Pure Rust Ed25519 Minisign signer producing base64-encoded `.sig` files
//! 100% compatible with `min-core::updater_native` (v2.0+ / v4.0+) and legacy v1.1.x clients.

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use minisign::{SecretKey, SecretKeyBox};
use std::io::Cursor;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Loads a minisign `SecretKey` from either:
/// - raw minisign secret key text (`untrusted comment: ...`),
/// - base64-encoded minisign secret key text (standard `TAURI_SIGNING_PRIVATE_KEY` secret format), or
/// - a filesystem path pointing to a key file containing either of the above.
pub fn load_secret_key(raw_key_or_path: &str, password: Option<&str>) -> Result<SecretKey> {
    let trimmed = raw_key_or_path.trim();
    if trimmed.is_empty() {
        bail!("Signing key is empty.");
    }

    let content = if !trimmed.contains('\n')
        && !trimmed.contains('\r')
        && trimmed.len() < 260
        && Path::new(trimmed).is_file()
    {
        std::fs::read_to_string(trimmed)
            .with_context(|| format!("Failed to read signing key file: {trimmed}"))?
    } else {
        trimmed.to_string()
    };

    let key_text = decode_maybe_base64_key(&content)?;
    let sk_box = SecretKeyBox::from_string(&key_text)
        .map_err(|e| anyhow!("Failed to parse minisign secret key box: {e}"))?;

    // Always pass `Some(...)` (defaulting to empty string) so minisign NEVER blocks on an
    // interactive `rpassword` terminal prompt in CI or automated scripts.
    let pwd = password.unwrap_or("").to_string();
    sk_box
        .into_secret_key(Some(pwd))
        .map_err(|e| anyhow!("Failed to decrypt minisign secret key: {e}"))
}

fn decode_maybe_base64_key(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("untrusted comment:") {
        return Ok(trimmed.to_string());
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = B64
        .decode(compact.as_bytes())
        .context("TAURI_SIGNING_PRIVATE_KEY is neither raw minisign text nor valid base64")?;
    let text = String::from_utf8(decoded).context("Decoded secret key is not valid UTF-8")?;
    if !text.trim_start().starts_with("untrusted comment:") {
        bail!("Decoded secret key does not appear to be a minisign secret key");
    }
    Ok(text)
}

/// Builds the signed trusted comment binding timestamp, filename, and version (anti-downgrade).
pub fn build_trusted_comment(file_name: &str, app_version: &str, unix_ts: u64) -> String {
    let clean_ver = app_version.trim().trim_start_matches('v');
    format!("timestamp:{unix_ts}\tfile:{file_name}\tversion:{clean_ver}")
}

/// Signs arbitrary bytes and returns the base64-encoded minisign signature string
/// (matching `latest.json`'s `platforms.windows-x86_64.signature` and `.sig` file content).
pub fn sign_bytes_b64(
    data: &[u8],
    secret_key: &SecretKey,
    file_name: &str,
    app_version: &str,
) -> Result<String> {
    let clean_ver = app_version.trim().trim_start_matches('v');
    if clean_ver.is_empty() {
        bail!("app_version must not be empty");
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let trusted = build_trusted_comment(file_name, clean_ver, ts);
    let untrusted = format!("signature from min-signer v{}", env!("CARGO_PKG_VERSION"));

    let sig_box = minisign::sign(
        None,
        secret_key,
        Cursor::new(data),
        Some(trusted.as_str()),
        Some(untrusted.as_str()),
    )
    .map_err(|e| anyhow!("Ed25519 minisign signing failed: {e}"))?;

    let sig_text = sig_box.to_string();
    Ok(B64.encode(sig_text.as_bytes()))
}

/// Signs `target_file` on disk and atomically writes `<target_file>.sig`.
pub fn sign_file(
    target_file: &Path,
    secret_key: &SecretKey,
    app_version: &str,
) -> Result<std::path::PathBuf> {
    if !target_file.is_file() {
        bail!("Target file does not exist: {}", target_file.display());
    }
    let file_name = target_file
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid target file name: {}", target_file.display()))?;
    let data = std::fs::read(target_file)
        .with_context(|| format!("Failed to read target file: {}", target_file.display()))?;

    let sig_b64 = sign_bytes_b64(&data, secret_key, file_name, app_version)?;

    let mut sig_os = target_file.as_os_str().to_os_string();
    sig_os.push(".sig");
    let sig_path = std::path::PathBuf::from(sig_os);

    let mut tmp_os = sig_path.as_os_str().to_os_string();
    tmp_os.push(".tmp");
    let tmp_path = std::path::PathBuf::from(tmp_os);

    std::fs::write(&tmp_path, format!("{sig_b64}\n"))
        .with_context(|| format!("Failed to write temp signature file: {}", tmp_path.display()))?;
    if let Err(err) = std::fs::rename(&tmp_path, &sig_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err)
            .with_context(|| format!("Failed to finalize signature file: {}", sig_path.display()));
    }

    Ok(sig_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::{KeyAlgorithm, KeyPair};
    use tempfile::tempdir;

    // Public Tauri CLI test key encrypted with an empty string `""` (fails on minisign 0.7.x!).
    const EMPTY_PASSWORD_ENCRYPTED_TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWduIGVuY3J5cHRlZCBzZWNyZXQga2V5ClJXUlRZMEl5dkpDN09RZm5GeVAzc2RuYlNzWVVJelJRQnNIV2JUcGVXZUplWXZXYXpqUUFBQkFBQUFBQUFBQUFBQUlBQUFBQTZrN2RnWGh5dURxSzZiL1ZQSDdNcktiaHRxczQwMXdQelRHbjRNcGVlY1BLMTBxR2dpa3I3dDE1UTVDRDE4MXR4WlQwa1BQaXdxKy9UU2J2QmVSNXhOQWFDeG1GSVllbUNpTGJQRkhhTnROR3I5RmdUZi90OGtvaGhJS1ZTcjdZU0NyYzhQWlQ5cGM9Cg==";

    #[test]
    fn loads_and_signs_with_empty_password_encrypted_tauri_key() {
        let sk = load_secret_key(EMPTY_PASSWORD_ENCRYPTED_TEST_KEY, Some(""))
            .expect("minisign 0.11 must decrypt empty-password-encrypted Tauri/rsign keys");
        let sig = sign_bytes_b64(
            b"MinDownloader-v4.0.0-payload",
            &sk,
            "Min Downloader_4.0.0_x64-setup.exe",
            "4.0.0",
        )
        .expect("sign payload with empty-password encrypted key");
        assert!(!sig.is_empty());

        // Also verify `None` (unset env var) defaults cleanly to empty password without blocking
        let sk2 = load_secret_key(EMPTY_PASSWORD_ENCRYPTED_TEST_KEY, None)
            .expect("unset password must default to empty string cleanly");
        assert_eq!(sk.keynum(), sk2.keynum());
    }

    #[test]
    fn roundtrip_sign_and_verify_with_min_core_updater_for_filename_with_spaces() {
        let kp = KeyPair::generate_encrypted_keypair(
            KeyAlgorithm::Ed25519,
            Some("s3cr3t-pass!".to_string()),
        )
        .expect("generate encrypted keypair");
        let pub_text = kp.pk.to_box().unwrap().to_string();
        let sk_box_text = kp.sk.to_box(None).unwrap().to_string();
        let sk_b64 = B64.encode(sk_box_text.as_bytes());

        // 1. Load from base64 env-style string with password
        let loaded = load_secret_key(&sk_b64, Some("s3cr3t-pass!")).expect("load b64 key");
        let payload = b"MZ\x90\x00MinDownloader-v4.0.0-NSIS-Test-Payload-Bytes";
        let sig_b64 = sign_bytes_b64(
            payload,
            &loaded,
            "Min Downloader_4.0.0_x64-setup.exe",
            "4.0.0",
        )
        .expect("sign payload");

        // 2. Verify with min-core's real Ed25519 + anti-downgrade verifier
        min_core::updater_native::verify_minisign_bytes_with_pubkey(
            payload,
            &sig_b64,
            &pub_text,
            "4.0.0",
        )
        .expect("min-core verifier must accept min-signer signature");

        // 3. Reject tampered payload
        let mut tampered = payload.to_vec();
        tampered[10] ^= 0xFF;
        assert!(
            min_core::updater_native::verify_minisign_bytes_with_pubkey(
                &tampered,
                &sig_b64,
                &pub_text,
                "4.0.0",
            )
            .is_err()
        );

        // 4. Reject version mismatch (anti-downgrade / rollback protection)
        assert!(
            min_core::updater_native::verify_minisign_bytes_with_pubkey(
                payload,
                &sig_b64,
                &pub_text,
                "4.0.1",
            )
            .is_err()
        );
    }

    #[test]
    fn sign_file_on_disk_and_load_empty_password_key_file() {
        let dir = tempdir().unwrap();
        let kp = KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, Some(String::new()))
            .expect("generate empty-password keypair");
        let pub_text = kp.pk.to_box().unwrap().to_string();
        let sk_text = kp.sk.to_box(None).unwrap().to_string();

        let key_path = dir.path().join("release.key");
        std::fs::write(&key_path, &sk_text).unwrap();

        let target = dir.path().join("Min Downloader_4.0.0_x64-setup.exe");
        let data = b"fake-installer-binary-content-4.0.0";
        std::fs::write(&target, data).unwrap();

        let loaded = load_secret_key(key_path.to_str().unwrap(), None).expect("load key file");
        let sig_path = sign_file(&target, &loaded, "v4.0.0").expect("sign file");
        assert!(sig_path.is_file());
        assert_eq!(
            sig_path.file_name().unwrap().to_str().unwrap(),
            "Min Downloader_4.0.0_x64-setup.exe.sig"
        );

        let sig_b64 = std::fs::read_to_string(&sig_path).unwrap();
        min_core::updater_native::verify_minisign_bytes_with_pubkey(
            data,
            sig_b64.trim(),
            &pub_text,
            "4.0.0",
        )
        .expect("disk .sig must verify cleanly");
    }
}
