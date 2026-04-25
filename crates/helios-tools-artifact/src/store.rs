//! `InMemoryArtifactStore` — in-memory MVCC artifact storage.
//!
//! Append-only version history backed by a `HashMap<ArtifactId, Artifact>`
//! protected by a `tokio::sync::RwLock`. Suitable for development and
//! testing; the Lunaris backend drops in at Phase 9 via the same
//! `ArtifactPort` trait.
