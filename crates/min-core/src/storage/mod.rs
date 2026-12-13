// Storage module — Owned by Worker `engine-core`
// Implements SQLite WAL persistence for tasks, segments, queues, headers, and settings.

pub mod sqlite;

pub use sqlite::Database;
