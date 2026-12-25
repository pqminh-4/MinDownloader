use anyhow::{bail, Result};
use min_signer::{load_secret_key, sign_file};
use std::path::PathBuf;

fn usage() -> &'static str {
    "Usage: min-signer --app-version <ver> [-f <key_file>] [-p <password>] <target_file>\n\
     Env:   TAURI_SIGNING_PRIVATE_KEY (base64 key text or path), TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut app_version: Option<String> = None;
    let mut key_file: Option<String> = None;
    let mut password: Option<String> = None;
    let mut target_file: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(());
            }
            "--app-version" | "-v" => {
                app_version = Some(
                    args.next()
                        .ok_or_else(|| anyhow::anyhow!("Missing value for {arg}"))?,
                );
            }
            "-f" | "--private-key-path" => {
                key_file = Some(
                    args.next()
                        .ok_or_else(|| anyhow::anyhow!("Missing value for {arg}"))?,
                );
            }
            "-p" | "--password" => {
                password = Some(
                    args.next()
                        .ok_or_else(|| anyhow::anyhow!("Missing value for {arg}"))?,
                );
            }
            other if other.starts_with('-') => {
                bail!("Unknown flag: {other}\n{}", usage());
            }
            positional => {
                if target_file.is_some() {
                    bail!("Unexpected extra positional argument: {positional}\n{}", usage());
                }
                target_file = Some(PathBuf::from(positional));
            }
        }
    }

    let Some(version) = app_version else {
        bail!("Missing required --app-version <ver>\n{}", usage());
    };
    let Some(target) = target_file else {
        bail!("Missing required <target_file>\n{}", usage());
    };

    let raw_key = key_file
        .or_else(|| std::env::var("TAURI_SIGNING_PRIVATE_KEY").ok())
        .unwrap_or_default();
    if raw_key.trim().is_empty() {
        bail!("No signing key provided (set TAURI_SIGNING_PRIVATE_KEY or pass -f <key_file>).");
    }

    let pwd = password.or_else(|| std::env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD").ok());
    let sk = load_secret_key(&raw_key, pwd.as_deref())?;
    let sig_path = sign_file(&target, &sk, &version)?;

    println!(
        "Signed {} -> {} (Ed25519 minisign, version:{})",
        target.display(),
        sig_path.display(),
        version.trim().trim_start_matches('v')
    );
    Ok(())
}
