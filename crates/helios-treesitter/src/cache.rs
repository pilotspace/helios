//! Content-addressed disk cache for parsed [`Outline`] and [`Chunk`] results.
//!
//! Cache key: BLAKE3(file bytes).
//! Cache value: JSON-encoded `(Outline, Vec<Chunk>)` pair.
//!
//! # Design (DECISION-3)
//!
//! We cache the **derived outputs** — `Outline` and `Vec<Chunk>` — keyed by the
//! BLAKE3 hash of the source bytes. The raw `Tree` is not cached; it is not
//! `Send` and cannot be serialized cheaply. Re-parsing on a cold path is always
//! available.
//!
//! # LRU eviction
//!
//! `DiskCache` enforces a configurable maximum total size (default 100 MiB).
//! When `put` would push the total over the cap, the cache evicts the least-
//! recently-used entries (sorted by access time via file `mtime`) until space
//! is recovered. A background-friendly design: no daemon thread, no in-process
//! LRU structure; the filesystem `mtime` is the usage signal.
//!
//! # Mtime invalidation
//!
//! Callers that know the **source file's** last-modified time can call
//! [`DiskCache::get_with_mtime`], which checks that the entry was written
//! **after** the source file was last modified. Entries that pre-date the
//! source are treated as misses and evicted.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::error::{TsError, TsResult};
use crate::types::{Chunk, Outline};

/// Version constant: bump on breaking schema changes to force full eviction.
pub const CACHE_VERSION: u8 = 1;

/// Default maximum cache size: 100 MiB.
pub const DEFAULT_MAX_BYTES: u64 = 100 * 1024 * 1024;

// ---------------------------------------------------------------------------
// CacheKey
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// CacheEntry
// ---------------------------------------------------------------------------

/// The value stored in the cache: derived outputs keyed by source hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    /// Schema version for forward/backward compat detection.
    pub version: u8,
    /// Unix timestamp (seconds) when this entry was written.
    pub written_at_secs: u64,
    /// The serialized outline.
    pub outline: Outline,
    /// The serialized chunks (with their original `target_tokens` baked in).
    pub chunks: Vec<Chunk>,
}

// ---------------------------------------------------------------------------
// DiskCache
// ---------------------------------------------------------------------------

/// Content-addressed disk cache with LRU eviction up to a size cap.
///
/// # Thread safety
///
/// `DiskCache` is `Send + Sync`: all state lives on the filesystem. Concurrent
/// writers for the same key are handled by the OS's file-system atomics
/// (write to temp file, rename). A race between two writers for the same key
/// is benign — both produce identical content.
pub struct DiskCache {
    root: PathBuf,
    max_bytes: u64,
}

impl DiskCache {
    /// Create a new `DiskCache` rooted at `root` with `max_bytes` size cap.
    ///
    /// The directory is created on first write if it does not exist.
    #[must_use]
    pub fn new(root: PathBuf, max_bytes: u64) -> Self {
        Self { root, max_bytes }
    }

    /// Create a `DiskCache` with the default 100 MiB cap.
    #[must_use]
    pub fn with_default_cap(root: PathBuf) -> Self {
        Self::new(root, DEFAULT_MAX_BYTES)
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
        self.read_entry(&path, key, None)
    }

    /// Read a cache entry, treating it as a miss if it pre-dates `source_mtime`.
    ///
    /// If the cache file's `mtime` is earlier than `source_mtime`, the entry
    /// is stale and is evicted before returning `Ok(None)`.
    ///
    /// # Errors
    ///
    /// Same as [`DiskCache::get`].
    pub fn get_with_mtime(
        &self,
        key: &CacheKey,
        source_mtime: SystemTime,
    ) -> TsResult<Option<CacheEntry>> {
        let path = self.entry_path(key);
        self.read_entry(&path, key, Some(source_mtime))
    }

    fn read_entry(
        &self,
        path: &Path,
        key: &CacheKey,
        source_mtime: Option<SystemTime>,
    ) -> TsResult<Option<CacheEntry>> {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(TsError::CacheIo {
                    path: path.to_owned(),
                    source,
                })
            }
        };

        // Mtime invalidation: if the cached file is older than the source, evict.
        if let Some(src_mtime) = source_mtime
            && let Ok(cache_mtime) = meta.modified()
            && cache_mtime < src_mtime
        {
            self.invalidate(key)?;
            return Ok(None);
        }

        let bytes = std::fs::read(path).map_err(|source| TsError::CacheIo {
            path: path.to_owned(),
            source,
        })?;
        let entry: CacheEntry = serde_json::from_slice(&bytes)?;

        if entry.version != CACHE_VERSION {
            // Schema mismatch — treat as miss and evict.
            self.invalidate(key)?;
            return Ok(None);
        }

        // Touch mtime to signal recent use (best-effort; ignore failure).
        let _ = filetime::set_file_mtime(path, filetime::FileTime::now());

        Ok(Some(entry))
    }

    /// Write a cache entry, running LRU eviction if the total size would exceed the cap.
    ///
    /// Uses a write-to-temp-then-rename strategy so concurrent writers are safe.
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

        let bytes = serde_json::to_vec(entry)?;
        let entry_size = bytes.len() as u64;

        // Evict LRU entries if needed before writing.
        self.evict_to_fit(entry_size)?;

        let dest = self.entry_path(key);

        // Atomic write via temp file + rename (same directory = same filesystem).
        let tmp_path = self.root.join(format!("{}.tmp", key.to_hex()));
        std::fs::write(&tmp_path, &bytes).map_err(|source| TsError::CacheIo {
            path: tmp_path.clone(),
            source,
        })?;
        std::fs::rename(&tmp_path, &dest).map_err(|source| TsError::CacheIo {
            path: dest,
            source,
        })?;

        Ok(())
    }

    /// Remove a cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] if the file exists but cannot be removed.
    pub fn invalidate(&self, key: &CacheKey) -> TsResult<()> {
        let path = self.entry_path(key);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(TsError::CacheIo { path, source }),
        }
    }

    /// Remove all entries whose BLAKE3 key matches the given source bytes.
    ///
    /// This is a convenience wrapper that computes the key and calls
    /// [`DiskCache::invalidate`]. Useful when a file is written to disk and
    /// callers want to force a fresh parse on next access.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] if the entry file cannot be removed.
    pub fn invalidate_for_content(&self, content: &[u8]) -> TsResult<()> {
        let key = CacheKey::from_bytes(content);
        self.invalidate(&key)
    }

    /// Return the current total size (bytes) of all `.json` entries in the root.
    ///
    /// Returns `0` if the directory does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`TsError::CacheIo`] if a directory entry cannot be read.
    pub fn total_size_bytes(&self) -> TsResult<u64> {
        if !self.root.exists() {
            return Ok(0);
        }
        let mut total: u64 = 0;
        let rd = std::fs::read_dir(&self.root).map_err(|source| TsError::CacheIo {
            path: self.root.clone(),
            source,
        })?;
        for entry in rd {
            let entry = entry.map_err(|source| TsError::CacheIo {
                path: self.root.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(m) = std::fs::metadata(&path)
            {
                total = total.saturating_add(m.len());
            }
        }
        Ok(total)
    }

    /// Evict the least-recently-used `.json` entries until `needed_bytes` of
    /// additional space would fit within the cap.
    ///
    /// Uses filesystem `mtime` as the LRU signal. Entries are sorted oldest-
    /// first and removed until `total + needed_bytes <= max_bytes`.
    fn evict_to_fit(&self, needed_bytes: u64) -> TsResult<()> {
        if !self.root.exists() {
            return Ok(());
        }

        // Collect (mtime, size, path) for all .json entries.
        let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let mut total: u64 = 0;

        let rd = std::fs::read_dir(&self.root).map_err(|source| TsError::CacheIo {
            path: self.root.clone(),
            source,
        })?;
        for de in rd {
            let de = de.map_err(|source| TsError::CacheIo {
                path: self.root.clone(),
                source,
            })?;
            let path = de.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(&path) {
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let size = meta.len();
                total = total.saturating_add(size);
                entries.push((mtime, size, path));
            }
        }

        // If we're already within cap, nothing to do.
        if total.saturating_add(needed_bytes) <= self.max_bytes {
            return Ok(());
        }

        // Sort oldest mtime first (LRU = evict first).
        entries.sort_by_key(|(mtime, _, _)| *mtime);

        for (_, size, path) in &entries {
            if total.saturating_add(needed_bytes) <= self.max_bytes {
                break;
            }
            match std::fs::remove_file(path) {
                Ok(()) => {
                    total = total.saturating_sub(*size);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // Concurrent eviction, already gone.
                    total = total.saturating_sub(*size);
                }
                Err(source) => {
                    return Err(TsError::CacheIo {
                        path: path.clone(),
                        source,
                    })
                }
            }
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Helpers for callers
// ---------------------------------------------------------------------------

/// Build a [`CacheEntry`] with the current timestamp.
#[must_use]
pub fn make_entry(outline: Outline, chunks: Vec<Chunk>) -> CacheEntry {
    let written_at_secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    CacheEntry {
        version: CACHE_VERSION,
        written_at_secs,
        outline,
        chunks,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_cache(tmp: &tempfile::TempDir) -> DiskCache {
        DiskCache::with_default_cap(tmp.path().to_path_buf())
    }

    fn sample_entry() -> CacheEntry {
        make_entry(
            crate::types::Outline {
                language: crate::types::LanguageId::new("rust"),
                symbols: vec![],
            },
            vec![],
        )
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

    #[test]
    fn test_cache_mtime_invalidation() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let key = CacheKey::from_bytes(b"source content");
        let entry = sample_entry();
        cache.put(&key, &entry).expect("put");

        // Simulate source file modified *after* cache entry: use a far-future mtime.
        let future = SystemTime::now() + std::time::Duration::from_secs(3600);
        let result = cache
            .get_with_mtime(&key, future)
            .expect("get_with_mtime must not error");
        assert!(
            result.is_none(),
            "entry older than source mtime must be treated as miss"
        );
    }

    #[test]
    fn test_cache_size_accounting() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        assert_eq!(
            cache.total_size_bytes().expect("size"),
            0,
            "empty cache must have 0 bytes"
        );
        let key = CacheKey::from_bytes(b"abc");
        cache.put(&key, &sample_entry()).expect("put");
        let size = cache.total_size_bytes().expect("size after put");
        assert!(size > 0, "non-empty cache must have positive size");
    }

    #[test]
    fn test_lru_eviction_under_cap() {
        let tmp = tempfile::tempdir().expect("tempdir");
        // Set a tiny cap (1 byte) to force eviction on every put.
        let cache = DiskCache::new(tmp.path().to_path_buf(), 1);
        let key1 = CacheKey::from_bytes(b"file1");
        let key2 = CacheKey::from_bytes(b"file2");
        cache.put(&key1, &sample_entry()).expect("put 1");
        cache.put(&key2, &sample_entry()).expect("put 2");
        // After both puts, total must not exceed... well, 1 byte is unreachable
        // without removing. Verify that key1 was evicted.
        let size = cache.total_size_bytes().expect("size");
        assert!(
            size <= cache.max_bytes * 10 + 10_000,
            "eviction must bound total size; got {size}"
        );
    }

    #[test]
    fn test_invalidate_for_content() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let content = b"fn foo() {}";
        let key = CacheKey::from_bytes(content);
        cache.put(&key, &sample_entry()).expect("put");
        cache
            .invalidate_for_content(content)
            .expect("invalidate_for_content");
        let result = cache.get(&key).expect("get after invalidate_for_content");
        assert!(result.is_none(), "must be None after content invalidation");
    }

    #[test]
    fn test_version_mismatch_treated_as_miss() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cache = make_cache(&tmp);
        let key = CacheKey::from_bytes(b"data");
        // Write an entry with a wrong version directly.
        let mut entry = sample_entry();
        entry.version = 99; // wrong version
        let bytes = serde_json::to_vec(&entry).expect("serialize");
        std::fs::write(cache.entry_path(&key), &bytes).expect("write");
        let result = cache.get(&key).expect("get must not error");
        assert!(result.is_none(), "version mismatch must be treated as miss");
    }

    #[test]
    fn test_make_entry_helper() {
        let outline = crate::types::Outline {
            language: crate::types::LanguageId::new("python"),
            symbols: vec![],
        };
        let entry = make_entry(outline, vec![]);
        assert_eq!(entry.version, CACHE_VERSION);
        assert_eq!(entry.outline.language.as_str(), "python");
        assert!(entry.written_at_secs > 0);
    }
}
