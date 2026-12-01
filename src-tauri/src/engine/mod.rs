// Engine module — Owned by Worker `engine-core`
// Implements HTTP probing, zero-merge positioned writes (.minpart), atomic dynamic segment splitting,
// hierarchical token-bucket speed limiter, batch wildcard expansion, and streaming checksums.

pub mod batch;
pub mod checksum;
pub mod limiter;
pub mod manager;
pub mod probe;
pub mod segment_io;

#[cfg(test)]
mod tests;

pub use batch::expand_batch_pattern;
pub use checksum::{compute_file_checksum, infer_checksum_algorithm};
pub use limiter::SpeedLimiter;
pub use manager::DownloadManager;
pub use probe::{
    build_http_client, determine_filename, filename_from_url, parse_content_disposition_filename,
    probe_url_with_client, probe_url_with_headers, query_disk_free_bytes,
    resolve_category_and_save_dir, sanitize_filename, DEFAULT_USER_AGENT,
};
pub use segment_io::{part_file_path, resolve_unique_filename, PartFileWriter};
