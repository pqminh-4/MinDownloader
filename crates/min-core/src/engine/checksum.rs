use crate::models::ChecksumAlgorithm;
use anyhow::{bail, Context, Result};
use md5::Digest as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const STREAM_CHUNK_BYTES: usize = 1_048_576; // 1 MiB

/// Returns the exact lowercase hexadecimal digest length for `algo`.
pub fn expected_hex_length(algo: ChecksumAlgorithm) -> usize {
    match algo {
        ChecksumAlgorithm::Crc32 => 8,
        ChecksumAlgorithm::Md5 => 32,
        ChecksumAlgorithm::Sha1 => 40,
        ChecksumAlgorithm::Sha256 | ChecksumAlgorithm::Blake3 => 64,
        ChecksumAlgorithm::Sha512 => 128,
    }
}

/// Computes a lowercase hexadecimal digest (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, or `BLAKE3`)
/// of `path` inside a single `spawn_blocking` worker with cooperative cancellation support.
pub async fn compute_file_checksum(path: &Path, algo: ChecksumAlgorithm) -> Result<String> {
    compute_file_checksum_cancellable(path, algo, None).await
}

/// Same as [`compute_file_checksum`], aborting promptly if `cancel_flag` becomes `true`.
pub async fn compute_file_checksum_cancellable(
    path: &Path,
    algo: ChecksumAlgorithm,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<String> {
    let path_buf = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let mut file = File::open(&path_buf)
            .with_context(|| format!("Failed to open file for checksum: {}", path_buf.display()))?;
        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];

        let check_cancel = || -> Result<()> {
            if let Some(ref flag) = cancel_flag {
                if flag.load(Ordering::Acquire) {
                    bail!("Checksum verification cancelled");
                }
            }
            Ok(())
        };

        match algo {
            ChecksumAlgorithm::Crc32 => {
                let mut hasher = crc32fast::Hasher::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for CRC32 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(format!("{:08x}", hasher.finalize()))
            }
            ChecksumAlgorithm::Md5 => {
                let mut hasher = md5::Md5::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for MD5 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(hex::encode(hasher.finalize()))
            }
            ChecksumAlgorithm::Sha1 => {
                let mut hasher = sha1::Sha1::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for SHA-1 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(hex::encode(hasher.finalize()))
            }
            ChecksumAlgorithm::Sha256 => {
                let mut hasher = sha2::Sha256::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for SHA-256 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(hex::encode(hasher.finalize()))
            }
            ChecksumAlgorithm::Sha512 => {
                let mut hasher = sha2::Sha512::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for SHA-512 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(hex::encode(hasher.finalize()))
            }
            ChecksumAlgorithm::Blake3 => {
                let mut hasher = blake3::Hasher::new();
                loop {
                    check_cancel()?;
                    let n = file
                        .read(&mut buf)
                        .context("Failed while reading file for BLAKE3 checksum")?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                Ok(hasher.finalize().to_hex().to_string())
            }
        }
    })
    .await
    .context("Checksum blocking task panicked")?
}

/// Parses an optional prefixed checksum string (e.g. `sha256:<hex>`, `sha1:<hex>`, `sha512:<hex>`,
/// `md5:<hex>`, `blake3:<hex>`, `crc32:<hex>`, or bare hex digest) into `(inferred_or_explicit_algo, clean_lowercase_hex)`.
pub fn parse_expected_checksum(raw: &str) -> Result<(Option<ChecksumAlgorithm>, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Expected checksum must not be empty");
    }

    let (prefixed_algo, hex_part) = if let Some((prefix, rest)) = trimmed.split_once(':') {
        let algo = match prefix.trim().to_ascii_lowercase().as_str() {
            "crc32" | "crc-32" => ChecksumAlgorithm::Crc32,
            "md5" => ChecksumAlgorithm::Md5,
            "sha1" | "sha-1" => ChecksumAlgorithm::Sha1,
            "sha256" | "sha-256" => ChecksumAlgorithm::Sha256,
            "sha512" | "sha-512" => ChecksumAlgorithm::Sha512,
            "blake3" | "b3" => ChecksumAlgorithm::Blake3,
            other => bail!("Unsupported checksum algorithm prefix '{other}'"),
        };
        (Some(algo), rest.trim())
    } else {
        (None, trimmed)
    };

    if hex_part.is_empty() || !hex_part.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Expected checksum must be valid hexadecimal digits");
    }

    let clean = hex_part.to_ascii_lowercase();
    let inferred = prefixed_algo.or_else(|| infer_checksum_algorithm(&clean));
    if let Some(algo) = inferred {
        let expected_len = expected_hex_length(algo);
        if clean.len() != expected_len {
            bail!(
                "Checksum length {} does not match {:?} (expected {} hex chars)",
                clean.len(),
                algo,
                expected_len
            );
        }
    }

    Ok((inferred, clean))
}

/// Infers `ChecksumAlgorithm` from expected hex digest length when not explicitly specified.
pub fn infer_checksum_algorithm(expected: &str) -> Option<ChecksumAlgorithm> {
    let trimmed = expected.trim();
    if !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match trimmed.len() {
        8 => Some(ChecksumAlgorithm::Crc32),
        32 => Some(ChecksumAlgorithm::Md5),
        40 => Some(ChecksumAlgorithm::Sha1),
        64 => Some(ChecksumAlgorithm::Sha256),
        128 => Some(ChecksumAlgorithm::Sha512),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_streaming_all_six_checksum_algorithms() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("payload.bin");
        let data: Vec<u8> = (0..(2_621_440usize))
            .map(|i| ((i.wrapping_mul(31) ^ (i >> 7)) & 0xFF) as u8)
            .collect();
        tokio::fs::write(&file_path, &data).await.unwrap();

        let expected_crc32 = format!("{:08x}", crc32fast::hash(&data));
        let expected_md5 = hex::encode(md5::Md5::digest(&data));
        let expected_sha1 = hex::encode(sha1::Sha1::digest(&data));
        let expected_sha256 = hex::encode(sha2::Sha256::digest(&data));
        let expected_sha512 = hex::encode(sha2::Sha512::digest(&data));
        let expected_blake3 = blake3::hash(&data).to_hex().to_string();

        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Crc32).await.unwrap(), expected_crc32);
        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Md5).await.unwrap(), expected_md5);
        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Sha1).await.unwrap(), expected_sha1);
        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Sha256).await.unwrap(), expected_sha256);
        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Sha512).await.unwrap(), expected_sha512);
        assert_eq!(compute_file_checksum(&file_path, ChecksumAlgorithm::Blake3).await.unwrap(), expected_blake3);
    }

    #[test]
    fn test_parse_expected_checksum_prefixes_and_validation() {
        assert!(parse_expected_checksum("sha256:AABBCCDD").is_err());

        let valid_sha = "a".repeat(64);
        let (algo, hex) = parse_expected_checksum(&format!("SHA256:{valid_sha}")).unwrap();
        assert_eq!(algo, Some(ChecksumAlgorithm::Sha256));
        assert_eq!(hex, valid_sha);

        let valid_sha1 = "c".repeat(40);
        let (algo, hex) = parse_expected_checksum(&valid_sha1).unwrap();
        assert_eq!(algo, Some(ChecksumAlgorithm::Sha1));
        assert_eq!(hex, valid_sha1);

        let valid_crc = "deadbeef";
        let (algo, hex) = parse_expected_checksum(&format!("crc32:{valid_crc}")).unwrap();
        assert_eq!(algo, Some(ChecksumAlgorithm::Crc32));
        assert_eq!(hex, valid_crc);

        let valid_b3 = "b".repeat(64);
        let (algo, hex) = parse_expected_checksum(&format!("blake3:{valid_b3}")).unwrap();
        assert_eq!(algo, Some(ChecksumAlgorithm::Blake3));
        assert_eq!(hex, valid_b3);
    }
}
