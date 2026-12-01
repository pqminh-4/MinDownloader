use crate::models::ChecksumAlgorithm;
use anyhow::{Context, Result};
use md5::Digest as _;
use std::path::Path;
use tokio::io::AsyncReadExt;

const STREAM_CHUNK_BYTES: usize = 1_048_576; // 1 MiB

/// Computes a lowercase hexadecimal digest (`MD5`, `SHA-256`, or `BLAKE3`) of `path`
/// by streaming in 1 MiB async chunks so multi-GB ISOs never spike RAM usage.
pub async fn compute_file_checksum(path: &Path, algo: ChecksumAlgorithm) -> Result<String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("Failed to open file for checksum: {}", path.display()))?;

    let mut buf = vec![0u8; STREAM_CHUNK_BYTES];

    match algo {
        ChecksumAlgorithm::Md5 => {
            let mut hasher = md5::Md5::new();
            loop {
                let n = file
                    .read(&mut buf)
                    .await
                    .context("Failed while reading file for MD5 checksum")?;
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
                let n = file
                    .read(&mut buf)
                    .await
                    .context("Failed while reading file for SHA-256 checksum")?;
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
                let n = file
                    .read(&mut buf)
                    .await
                    .context("Failed while reading file for BLAKE3 checksum")?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hasher.finalize().to_hex().to_string())
        }
    }
}

/// Infers `ChecksumAlgorithm` from expected hex digest length when not explicitly specified.
pub fn infer_checksum_algorithm(expected: &str) -> Option<ChecksumAlgorithm> {
    let trimmed = expected.trim();
    if !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match trimmed.len() {
        32 => Some(ChecksumAlgorithm::Md5),
        64 => Some(ChecksumAlgorithm::Sha256),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_streaming_md5_sha256_blake3() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("payload.bin");
        // 2.5 MiB deterministic payload spanning multiple 1 MiB read chunks
        let data: Vec<u8> = (0..(2_621_440usize))
            .map(|i| ((i.wrapping_mul(31) ^ (i >> 7)) & 0xFF) as u8)
            .collect();
        tokio::fs::write(&file_path, &data).await.unwrap();

        let expected_md5 = hex::encode(md5::Md5::digest(&data));
        let expected_sha256 = hex::encode(sha2::Sha256::digest(&data));
        let expected_blake3 = blake3::hash(&data).to_hex().to_string();

        assert_eq!(
            compute_file_checksum(&file_path, ChecksumAlgorithm::Md5)
                .await
                .unwrap(),
            expected_md5
        );
        assert_eq!(
            compute_file_checksum(&file_path, ChecksumAlgorithm::Sha256)
                .await
                .unwrap(),
            expected_sha256
        );
        assert_eq!(
            compute_file_checksum(&file_path, ChecksumAlgorithm::Blake3)
                .await
                .unwrap(),
            expected_blake3
        );
    }
}
