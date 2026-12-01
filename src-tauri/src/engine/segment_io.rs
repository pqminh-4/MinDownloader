use anyhow::{bail, Context, Result};
use parking_lot::Mutex;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// Builds the temporary `.minpart` path for an in-progress download.
pub fn part_file_path(save_dir: &Path, file_name: &str) -> PathBuf {
    save_dir.join(format!("{file_name}.minpart"))
}

/// Resolves a collision-free filename inside `save_dir`, e.g. `ubuntu.iso` -> `ubuntu (1).iso`.
/// When `check_part_file` is `true`, also avoids colliding with an active `<name>.minpart` file.
pub fn resolve_unique_filename(
    save_dir: &Path,
    desired_name: &str,
    check_part_file: bool,
) -> String {
    let collides = |candidate: &str| -> bool {
        let target = save_dir.join(candidate);
        if target.exists() {
            return true;
        }
        if check_part_file && part_file_path(save_dir, candidate).exists() {
            return true;
        }
        false
    };

    if !collides(desired_name) {
        return desired_name.to_string();
    }

    let (stem, ext_suffix) = split_stem_and_ext(desired_name);
    for idx in 1..=9_999u32 {
        let candidate = format!("{stem} ({idx}){ext_suffix}");
        if !collides(&candidate) {
            return candidate;
        }
    }

    format!("{stem}_{}{ext_suffix}", uuid::Uuid::new_v4().simple())
}

fn split_stem_and_ext(file_name: &str) -> (&str, String) {
    // Preserve common double extensions such as .tar.gz, .tar.xz, .tar.bz2, .tar.zst
    let lower = file_name.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] {
        if lower.ends_with(compound) && file_name.len() > compound.len() {
            let split_at = file_name.len() - compound.len();
            return (&file_name[..split_at], file_name[split_at..].to_string());
        }
    }

    match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, format!(".{ext}")),
        _ => (file_name, String::new()),
    }
}

/// Zero-merge positioned file writer backed by `<file_name>.minpart`.
///
/// On Windows, concurrent segment workers write directly to exact byte offsets via
/// `std::os::windows::fs::FileExt::seek_write` (`WriteFile` with `OVERLAPPED` offset)
/// with zero lock contention and 0ms post-download merge cost.
pub struct PartFileWriter {
    save_dir: PathBuf,
    file_name: String,
    part_path: PathBuf,
    #[cfg(windows)]
    handle: Mutex<Option<std::sync::Arc<File>>>,
    #[cfg(not(windows))]
    handle: Mutex<Option<File>>,
}

impl PartFileWriter {
    /// Opens or creates `<save_dir>/<file_name>.minpart`.
    /// - When `resume_existing == false`, creates/truncates `.minpart` and pre-allocates `total_bytes` if known.
    /// - When `resume_existing == true`, opens the existing `.minpart` without truncating.
    pub fn open(
        save_dir: &Path,
        file_name: &str,
        total_bytes: Option<u64>,
        resume_existing: bool,
    ) -> Result<Self> {
        std::fs::create_dir_all(save_dir).with_context(|| {
            format!(
                "Failed to create download directory: {}",
                save_dir.display()
            )
        })?;

        let part_path = part_file_path(save_dir, file_name);
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);

        if !resume_existing {
            opts.truncate(true);
        } else {
            opts.truncate(false);
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
            opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
        }

        let file = opts
            .open(&part_path)
            .with_context(|| format!("Failed to open .minpart file: {}", part_path.display()))?;

        if let Some(expected_len) = total_bytes {
            let current_len = file
                .metadata()
                .map(|m| m.len())
                .unwrap_or(0);
            if !resume_existing || current_len != expected_len {
                file.set_len(expected_len).with_context(|| {
                    format!(
                        "Failed to pre-allocate {} bytes for {}",
                        expected_len,
                        part_path.display()
                    )
                })?;
            }
        }

        Ok(Self {
            save_dir: save_dir.to_path_buf(),
            file_name: file_name.to_string(),
            part_path,
            #[cfg(windows)]
            handle: Mutex::new(Some(std::sync::Arc::new(file))),
            #[cfg(not(windows))]
            handle: Mutex::new(Some(file)),
        })
    }

    pub fn part_path(&self) -> &Path {
        &self.part_path
    }

    /// Writes `data` at exact byte `offset` in `.minpart` without altering shared file cursors.
    pub fn write_at(&self, offset: u64, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;

            // Clone the Arc briefly so concurrent segment workers perform lock-free kernel seek_write
            let file = {
                let guard = self.handle.lock();
                guard
                    .as_ref()
                    .cloned()
                    .context("Attempted write_at after .minpart handle was closed")?
            };

            let mut pos = offset;
            let mut remaining = data;
            while !remaining.is_empty() {
                let written = file.seek_write(remaining, pos).with_context(|| {
                    format!(
                        "Windows seek_write failed at offset {} on {}",
                        pos,
                        self.part_path.display()
                    )
                })?;
                if written == 0 {
                    bail!(
                        "seek_write wrote 0 bytes at offset {} on {}",
                        pos,
                        self.part_path.display()
                    );
                }
                pos += written as u64;
                remaining = &remaining[written..];
            }
            Ok(())
        }

        #[cfg(not(windows))]
        {
            use std::io::{Seek, SeekFrom, Write};

            let mut guard = self.handle.lock();
            let file = guard
                .as_mut()
                .context("Attempted write_at after .minpart handle was closed")?;
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(data)?;
            Ok(())
        }
    }

    /// Flushes data without closing the file (used when pausing a download).
    pub fn flush_and_close(&self) -> Result<()> {
        let taken = self.handle.lock().take();
        if let Some(file) = taken {
            file.sync_data()
                .with_context(|| format!("Failed to flush {}", self.part_path.display()))?;
            drop(file);
        }
        Ok(())
    }

    /// Flushes, closes the `.minpart` handle, resolves any duplicate final filename,
    /// and atomically renames `<name>.minpart` -> `<final_name>` with 0ms merge overhead.
    /// Returns `(final_file_name, final_path)`.
    pub fn finalize(&self, final_size: Option<u64>) -> Result<(String, PathBuf)> {
        {
            let taken = self.handle.lock().take();
            if let Some(file) = taken {
                if let Some(size) = final_size {
                    let _ = file.set_len(size);
                }
                file.sync_data().with_context(|| {
                    format!(
                        "Failed to sync data before finalizing {}",
                        self.part_path.display()
                    )
                })?;
                drop(file);
            }
        }

        let resolved_name = resolve_unique_filename(&self.save_dir, &self.file_name, false);
        let final_path = self.save_dir.join(&resolved_name);

        std::fs::rename(&self.part_path, &final_path).with_context(|| {
            format!(
                "Failed to rename {} -> {}",
                self.part_path.display(),
                final_path.display()
            )
        })?;

        Ok((resolved_name, final_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_concurrent_positioned_writes_and_zero_merge_rename() {
        let dir = tempdir().unwrap();
        let total_size: u64 = 1_024 * 512; // 512 KiB
        let writer = Arc::new(
            PartFileWriter::open(dir.path(), "archive.tar.gz", Some(total_size), false).unwrap(),
        );
        assert!(writer.part_path().exists());

        // Spawn 8 concurrent tasks writing distinct 64 KiB stripes out-of-order
        let mut handles = Vec::new();
        for seg_idx in (0..8u64).rev() {
            let w = Arc::clone(&writer);
            handles.push(tokio::spawn(async move {
                let offset = seg_idx * 65_536;
                let payload = vec![(seg_idx as u8) + 10; 65_536];
                w.write_at(offset, &payload).unwrap();
            }));
        }
        for h in handles {
            h.await.unwrap();
        }

        let (final_name, final_path) = writer.finalize(Some(total_size)).unwrap();
        assert_eq!(final_name, "archive.tar.gz");
        assert!(!writer.part_path().exists());
        assert!(final_path.exists());

        let bytes = std::fs::read(&final_path).unwrap();
        assert_eq!(bytes.len(), total_size as usize);
        for seg_idx in 0..8usize {
            let slice = &bytes[seg_idx * 65_536..(seg_idx + 1) * 65_536];
            assert!(slice.iter().all(|&b| b == (seg_idx as u8) + 10));
        }

        // Verify duplicate name resolution when archive.tar.gz already exists
        let w2 = PartFileWriter::open(dir.path(), "archive.tar.gz", Some(4), false).unwrap();
        w2.write_at(0, b"test").unwrap();
        let (dup_name, dup_path) = w2.finalize(Some(4)).unwrap();
        assert_eq!(dup_name, "archive (1).tar.gz");
        assert_eq!(std::fs::read(&dup_path).unwrap(), b"test");
    }
}
