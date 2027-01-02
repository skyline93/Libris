//! Book import and storage metadata extraction.

pub mod annotations;
pub mod collections;
pub mod epub_meta;
pub mod epub_text;
pub mod export;
pub mod import;
pub mod indexer;
pub mod passages;
pub mod progress;
pub mod repo;

use std::path::{Path, PathBuf};

/// Path of a stored book file, sharded by the first two characters of its hash.
#[must_use]
pub fn book_path(data_dir: &Path, hash: &str) -> PathBuf {
    data_dir
        .join("books")
        .join(shard(hash))
        .join(format!("{hash}.epub"))
}

/// Path of a stored cover image.
#[must_use]
pub fn cover_path(data_dir: &Path, hash: &str, ext: &str) -> PathBuf {
    data_dir
        .join("covers")
        .join(shard(hash))
        .join(format!("{hash}.{ext}"))
}

fn shard(hash: &str) -> &str {
    hash.get(..2).unwrap_or("00")
}
