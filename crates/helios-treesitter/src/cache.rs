//! Content-addressed disk cache for parsed [`Outline`] and [`Chunk`] results.
//!
//! Cache key: BLAKE3(file bytes).
//! Cache value: JSON-encoded `(Outline, Vec<Chunk>)` pair.
//!
//! The full LRU 100 MB eviction implementation arrives in T2. This module
//! ships the skeleton: path computation, key type, and stub read/write that
//! store to `<cache_root>/<blake3_hex>.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{TsError, TsResult};
use crate::types::{Chunk, Outline};

/// Version constant: bump on breaking schema changes to force full eviction.
pub const CACHE_VERSION: u8 = 1;

/// A BLAKE3 hash used as a cache key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey([u8; 32]);

impl CacheKey {
    /// Compute a cache key from file bytes.
    #[must_use]
    pub fn from_bytes(data: &[u8]) -> Self {
        let hash = blake3::hash(data);
        Self(*hash.as_bytes())
    }

    /// Return the hex-encoded key string (64 chars).
    #[must_use]
    pub fn to_hex(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::with_capacity(64);
        for byte in &self.0 {
            let _ = write!(s, "{byte:02x}");
        }
        s
    }
}

/// The value stored in the cache: derived outputs keyed by source hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    /// Schema version for forward/backward compat detection.
    pub version: u8,
    /// The serialized outline.
    pub outline: Outline,
    /// The serialized chunks (with their original `target_tokens` baked in).
    pub chunks: Vec<Chunk>,
}

/// Skeleton disk cache.
///
/// T2 will add LRU size tracking and eviction. This version provides:
/// - `get` — deserialize entry from `<root>/<key>.json`
/// - `put` — serialize entry to `<root>/<key>.json`
/// - `invalidate` — remove a specific key
pub struct DiskCache {
    root: PathBuf,
}

impl DiskCache {
    /// Create a new `DiskCache` rooted at `root`.
    ///
    /// The directory is created on first write if it does not exist.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Default cache root: `<workspace>/.helios/.cache/treesitter/`.
    #[must_use]
    pub fn default_root(workspace: &Path) -> PathBuf {
        workspace.join(".helios").join(".cache").join("treesitter")
    }

    fn entry_path(&self, key: &CacheKey) -> PathBuf {
        self.root.join(format!("{}.json", key.to_hex()))
    }

    /// Read a cache entry. Returns `None` on miss.
    ///
    /// Returns `Ok(None)` on a cache miss (file absent) and propagates I/O or
    /// deserialization errors as `Err`.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] on I/O failure or [`TsError::CacheDeser`]
    /// if the stored JSON is malformed.
    pub fn get(&self, key: &CacheKey) -> TsResult<Option<CacheEntry>> {
        let path = self.entry_path(key);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path).map_err(|source| TsError::CacheIo {
            path: path.clone(),
            source,
        })?;
        let entry: CacheEntry = serde_json::from_slice(&bytes)?;
        if entry.version != CACHE_VERSION {
            // Schema mismatch — treat as miss and evict.
            self.invalidate(key)?;
            return Ok(None);
        }
        Ok(Some(entry))
    }

    /// Write a cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] if the directory cannot be created or the
    /// file cannot be written. Returns [`TsError::CacheDeser`] if serialization
    /// fails (should not happen in practice).
    pub fn put(&self, key: &CacheKey, entry: &CacheEntry) -> TsResult<()> {
        std::fs::create_dir_all(&self.root).map_err(|source| TsError::CacheIo {
            path: self.root.clone(),
            source,
        })?;
        let path = self.entry_path(key);
        let bytes = serde_json::to_vec(entry)?;
        std::fs::write(&path, &bytes).map_err(|source| TsError::CacheIo { path, source })?;
        Ok(())
    }

    /// Remove a cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] if the file exists but cannot be removed.
    pub fn invalidate(&self, key: &CacheKey) -> TsResult<()> {
        let path = self.entry_path(key);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|source| TsError::CacheIo { path, source })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_cache(tmp: &tempfile::TempDir) -> DiskCache {
        DiskCache::new(tmp.path().to_path_buf())
    }

    fn sample_entry() -> CacheEntry {
        CacheEntry {
            version: CACHE_VERSION,
            outline: crate::types::Outline {
                language: crate::types::LanguageId::new("rust"),
                symbols: vec![],
            },
            chunks: vec![],
        }
    }

    #[test]
    fn test_cache_miss_returns_none() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let key = CacheKey::from_bytes(b"nonexistent");
        let result = cache.get(&key).expect("get must not error on miss");
        assert!(result.is_none(), "miss must return None");
    }

    #[test]
    fn test_cache_hit_returns_same_entry() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let key = CacheKey::from_bytes(b"fn main() {}");
        let entry = sample_entry();
        cache.put(&key, &entry).expect("put must succeed");
        let got = cache
            .get(&key)
            .expect("get must succeed")
            .expect("must be Some");
        assert_eq!(
            got.outline.language.as_str(),
            "rust",
            "cached language must match"
        );
    }

    #[test]
    fn test_cache_invalidate_removes_entry() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let key = CacheKey::from_bytes(b"some source");
        let entry = sample_entry();
        cache.put(&key, &entry).expect("put");
        cache.invalidate(&key).expect("invalidate");
        let result = cache.get(&key).expect("get after invalidate");
        assert!(result.is_none(), "after invalidation, get must return None");
    }

    #[test]
    fn test_cache_key_hex_is_64_chars() {
        let key = CacheKey::from_bytes(b"hello world");
        assert_eq!(key.to_hex().len(), 64, "BLAKE3 hex must be 64 chars");
    }
}
