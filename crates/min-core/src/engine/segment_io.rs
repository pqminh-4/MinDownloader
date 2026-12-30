use anyhow::{bail, Context, Result};
#[cfg(not(any(windows, unix)))]
use parking_lot::Mutex;
#[cfg(any(windows, unix))]
use parking_lot::RwLock;
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Builds the legacy temporary `.minpart` path for an in-progress download.
pub fn part_file_path(save_dir: &Path, file_name: &str) -> PathBuf {
    save_dir.join(format!("{file_name}.minpart"))
}

/// Builds a task-isolated temporary `.minpart` path (`<file_name>.<id8>.minpart`) so concurrent
/// tasks sharing a directory can never open or overwrite each other's temporary file.
pub fn part_file_path_for_task(save_dir: &Path, file_name: &str, task_id: &str) -> PathBuf {
    let prefix: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if prefix.is_empty() {
        part_file_path(save_dir, file_name)
    } else {
        save_dir.join(format!("{file_name}.{prefix}.minpart"))
    }
}

/// Resolves an existing `.minpart` path for `task_id` (checks task-isolated path first, then legacy).
pub fn find_existing_part_path(save_dir: &Path, file_name: &str, task_id: &str) -> Option<PathBuf> {
    let scoped = part_file_path_for_task(save_dir, file_name, task_id);
    if scoped.exists() {
        return Some(scoped);
    }
    let legacy = part_file_path(save_dir, file_name);
    if legacy.exists() {
        return Some(legacy);
    }
    None
}

/// Resolves a collision-free filename inside `save_dir`, e.g. `ubuntu.iso` -> `ubuntu (1).iso`.
/// When `check_part_file` is `true`, also avoids colliding with an active `<name>.minpart` file.
pub fn resolve_unique_filename(
    save_dir: &Path,
    desired_name: &str,
    check_part_file: bool,
) -> String {
    resolve_unique_filename_with(save_dir, desired_name, check_part_file, |_| false)
}

/// Like [`resolve_unique_filename`], plus an extra in-memory reservation predicate `is_reserved`
/// so queued/concurrent downloads never reserve the same `(save_dir, file_name)` pair.
pub fn resolve_unique_filename_with<F>(
    save_dir: &Path,
    desired_name: &str,
    check_part_file: bool,
    is_reserved: F,
) -> String
where
    F: Fn(&str) -> bool,
{
    let collides = |candidate: &str| -> bool {
        if is_reserved(candidate) {
            return true;
        }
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

    let short_uid: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    format!("{stem}_{short_uid}{ext_suffix}")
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

/// Zero-merge positioned file writer backed by `<file_name>[.<id8>].minpart`.
///
/// On Windows, `.minpart` is marked sparse (`FSCTL_SET_SPARSE`) before `set_len` to eliminate
/// synchronous NTFS VDL zero-fill freezes, opened without `FILE_SHARE_WRITE` to block foreign
/// writers, and written at exact byte offsets via `FileExt::seek_write`.
pub struct PartFileWriter {
    save_dir: PathBuf,
    file_name: String,
    part_path: PathBuf,
    #[cfg(any(windows, unix))]
    handle: RwLock<Option<std::sync::Arc<File>>>,
    #[cfg(not(any(windows, unix)))]
    handle: Mutex<Option<File>>,
}

impl PartFileWriter {
    /// Opens or creates `<save_dir>/<file_name>.minpart` (legacy naming).
    pub fn open(
        save_dir: &Path,
        file_name: &str,
        total_bytes: Option<u64>,
        resume_existing: bool,
    ) -> Result<Self> {
        let part_path = part_file_path(save_dir, file_name);
        Self::open_at_path(save_dir, file_name, part_path, total_bytes, resume_existing)
    }

    /// Opens or creates a task-isolated `<save_dir>/<file_name>.<id8>.minpart`
    /// (falling back to existing legacy `.minpart` if `resume_existing == true`).
    pub fn open_for_task(
        save_dir: &Path,
        file_name: &str,
        task_id: &str,
        total_bytes: Option<u64>,
        resume_existing: bool,
    ) -> Result<Self> {
        let part_path = if resume_existing {
            find_existing_part_path(save_dir, file_name, task_id)
                .unwrap_or_else(|| part_file_path_for_task(save_dir, file_name, task_id))
        } else {
            part_file_path_for_task(save_dir, file_name, task_id)
        };
        Self::open_at_path(save_dir, file_name, part_path, total_bytes, resume_existing)
    }

    fn open_at_path(
        save_dir: &Path,
        file_name: &str,
        part_path: PathBuf,
        total_bytes: Option<u64>,
        resume_existing: bool,
    ) -> Result<Self> {
        let io_dir = crate::engine::probe::to_windows_extended_path(save_dir);
        let io_part_path = crate::engine::probe::to_windows_extended_path(&part_path);
        std::fs::create_dir_all(&io_dir).with_context(|| {
            format!(
                "Failed to create download directory: {}",
                save_dir.display()
            )
        })?;

        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);
        opts.truncate(!resume_existing);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ (1) only: disallow concurrent external writers from corrupting .minpart
            opts.share_mode(0x0000_0001);
        }

        let file = opts
            .open(&io_part_path)
            .with_context(|| format!("Failed to open .minpart file: {}", part_path.display()))?;

        if !resume_existing {
            // Mark sparse on Windows NTFS so high-offset segment writes never stall in VDL zero-fill
            let _ = crate::win_native::mark_file_sparse(&file);
        }

        if let Some(expected_len) = total_bytes {
            let current_len = file.metadata().map(|m| m.len()).unwrap_or(0);
            if !resume_existing || current_len != expected_len {
                if let Err(err) = file.set_len(expected_len) {
                    drop(file);
                    if !resume_existing {
                        let _ = std::fs::remove_file(&io_part_path);
                    }
                    return Err(err).with_context(|| {
                        format!(
                            "Failed to pre-allocate {} bytes for {}",
                            expected_len,
                            part_path.display()
                        )
                    });
                }
            }
        }

        Ok(Self {
            save_dir: save_dir.to_path_buf(),
            file_name: file_name.to_string(),
            part_path,
            #[cfg(any(windows, unix))]
            handle: RwLock::new(Some(std::sync::Arc::new(file))),
            #[cfg(not(any(windows, unix)))]
            handle: Mutex::new(Some(file)),
        })
    }

    pub fn part_path(&self) -> &Path {
        &self.part_path
    }

    /// Returns the current on-disk length of `.minpart` (used to detect truncated part files on resume).
    pub fn current_disk_len(&self) -> u64 {
        #[cfg(any(windows, unix))]
        let guard = self.handle.read();
        #[cfg(not(any(windows, unix)))]
        let guard = self.handle.lock();
        guard
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// Truncates an unbounded `.minpart` file back to 0 bytes (used when retrying non-resumable streams).
    pub fn reset_to_empty(&self) -> Result<()> {
        #[cfg(any(windows, unix))]
        let guard = self.handle.write();
        #[cfg(not(any(windows, unix)))]
        let guard = self.handle.lock();
        let file = guard
            .as_ref()
            .context("Attempted reset_to_empty after .minpart handle was closed")?;
        file.set_len(0)
            .with_context(|| format!("Failed to truncate {}", self.part_path.display()))?;
        Ok(())
    }

    /// Writes `data` at exact byte `offset` in `.minpart` without altering shared file cursors.
    pub fn write_at(&self, offset: u64, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;

            let file = {
                let guard = self.handle.read();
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

        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;

            let file = {
                let guard = self.handle.read();
                guard
                    .as_ref()
                    .cloned()
                    .context("Attempted write_at after .minpart handle was closed")?
            };
            file.write_all_at(data, offset).with_context(|| {
                format!(
                    "Unix write_all_at failed at offset {} on {}",
                    offset,
                    self.part_path.display()
                )
            })?;
            Ok(())
        }

        #[cfg(not(any(windows, unix)))]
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

    /// Flushes buffered OS data and closes the `.minpart` file handle (used on pause/cancel).
    pub fn flush_and_close(&self) -> Result<()> {
        #[cfg(any(windows, unix))]
        let taken = self.handle.write().take();
        #[cfg(not(any(windows, unix)))]
        let taken = self.handle.lock().take();
        if let Some(file) = taken {
            file.sync_data()
                .with_context(|| format!("Failed to flush {}", self.part_path.display()))?;
            drop(file);
        }
        Ok(())
    }

    /// Truncates `.minpart` to `final_size` (propagating errors), clears NTFS sparse attribute,
    /// syncs data, and closes the handle so checksum verification can inspect `.minpart` BEFORE renaming.
    pub fn prepare_for_verification(&self, final_size: Option<u64>) -> Result<PathBuf> {
        #[cfg(any(windows, unix))]
        let taken = self.handle.write().take();
        #[cfg(not(any(windows, unix)))]
        let taken = self.handle.lock().take();
        if let Some(file) = taken {
            if let Some(size) = final_size {
                file.set_len(size).with_context(|| {
                    format!(
                        "Failed to truncate {} to exact final size {} bytes",
                        self.part_path.display(),
                        size
                    )
                })?;
            }
            // Clear NTFS sparse flag now that all bytes are written so external apps see a regular file
            let _ = crate::win_native::clear_file_sparse(&file);
            file.sync_data().with_context(|| {
                format!(
                    "Failed to sync data before finalizing {}",
                    self.part_path.display()
                )
            })?;
            drop(file);
        }
        Ok(self.part_path.clone())
    }

    /// Atomically renames `<part_path>` -> collision-free `<final_name>` WITHOUT overwriting
    /// any existing destination file (retries on `AlreadyExists` race).
    pub fn commit_rename(&self) -> Result<(String, PathBuf)> {
        self.commit_rename_with(|_| false)
    }

    /// Like [`commit_rename`], additionally avoiding filenames currently reserved by other active tasks.
    pub fn commit_rename_with<F>(&self, is_reserved: F) -> Result<(String, PathBuf)>
    where
        F: Fn(&str) -> bool,
    {
        for _ in 0..64 {
            let resolved_name =
                resolve_unique_filename_with(&self.save_dir, &self.file_name, false, &is_reserved);
            let final_path = self.save_dir.join(&resolved_name);
            let src_io = crate::engine::probe::to_windows_extended_path(&self.part_path);
            let dst_io = crate::engine::probe::to_windows_extended_path(&final_path);

            match crate::win_native::atomic_rename_no_overwrite(&src_io, &dst_io) {
                Ok(()) => return Ok((resolved_name, final_path)),
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(err).with_context(|| {
                        format!(
                            "Failed to rename {} -> {}",
                            self.part_path.display(),
                            final_path.display()
                        )
                    });
                }
            }
        }

        bail!(
            "Failed to find a non-colliding final filename for {} after 64 attempts",
            self.file_name
        )
    }

    /// Flushes, truncates, closes `.minpart`, and atomically renames to final destination.
    pub fn finalize(&self, final_size: Option<u64>) -> Result<(String, PathBuf)> {
        self.prepare_for_verification(final_size)?;
        self.commit_rename()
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
