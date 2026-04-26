# Lunaris Integration Surfaces — Helios Phase 2 & 4 Contract

**Status:** Verified against live Lunaris codebase @ `/Users/tindang/workspaces/tind-repo/lunaris`, 2026-04-21.

**Scope:** This trace maps the three Lunaris surfaces that Helios consumes as first-class primitives in Phase 2 (Memory) and Phase 4 (Tools): `HeliosScratchpad`, `Lunaris::recall()` + `RetrievalBuilder`, and `Lunaris::ingest()` + consolidation topic. Verifies all claims in `.planning/architect/REFERENCES.md` § 2 against actual signatures.

---

## 1. HeliosScratchpad Public API

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris/src/recipes/helios_scratchpad.rs`

**Contract enforced by:** HELIOS-01 unit test (`helios_scratchpad_public_surface_under_50_loc`) — exactly 9 public symbols (8 on `HeliosScratchpad` + 1 on `AsOfScratchpad`).

### HeliosScratchpad::new()

**Signature (lines 79-84):**
```rust
pub fn new(lunaris: Arc<Lunaris>, session_id: &str) -> Self
```

**Behavior:** Construct a scratchpad bound to `session_id`. The session prefix becomes `helios:fs/<session_id>/` — every write/read/edit/grep/ls/forget/as_of operation scopes through it.

**Returns:** `HeliosScratchpad` struct holding `Arc<Lunaris>` and `String` session_prefix.

**Lunaris subsystems called:** None directly (is a pure constructor).

### HeliosScratchpad::write()

**Signature (lines 90-107):**
```rust
pub async fn write(
    &self,
    path: &str,
    content: impl Into<String>,
) -> Result<Lsn, LunarisError>
```

**Behavior:** Write `content` to `path`. Maps to `lunaris.ingest(Episode { source: "helios:fs/<sid>/<path>", content, ... })`. Single atomic_write invariant (INGEST-04) preserved.

**Returns:** `Result<Lsn, LunarisError>` — Log Sequence Number on success.

**Lunaris subsystems called:** `Lunaris::ingest()`, which calls `lunaris_ingest::ingest_episode()` (fast path when graph OFF) or `ingest_episode_graph_on()` (graph ON).

### HeliosScratchpad::read()

**Signature (lines 116-119):**
```rust
pub async fn read(&self, path: &str) -> Result<Option<String>, LunarisError>
```

**Behavior:** Read the latest content at `path`. Hits are filtered on exact source equality and concatenated into a single `String` to reconstruct the full document body even when the chunker emitted multiple chunks. Calls internal `read_at()` helper with `as_of=None`.

**Returns:** `Result<Option<String>, LunarisError>` — full concatenated document text, or `None` when recall produced zero hits (never written / fully purged).

**Lunaris subsystems called:** `Lunaris::recall_with_degraded_check()` → `RetrievalBuilder::filter_str()` → `.execute()`.

### HeliosScratchpad::edit()

**Signature (lines 126-133):**
```rust
pub async fn edit(
    &self,
    path: &str,
    _old: &str,
    new: &str,
) -> Result<Lsn, LunarisError>
```

**Behavior:** Replace the contents at `path` with `new`. MVCC retains the prior version; `_old` is accepted for helios-rfc §5.3 surface symmetry but intentionally unused. Plan 04-04's existing `apply_supersede` path stamps the prior version's `bt.sys[1]` when the new ingest commits. **NO new mutation code lives here.**

**Returns:** `Result<Lsn, LunarisError>`.

**Lunaris subsystems called:** Delegates to `self.write(path, new)`.

### HeliosScratchpad::grep()

**Signature (lines 138-151):**
```rust
pub async fn grep(&self, pattern: &str, k: usize) -> Result<Vec<Hit>, LunarisError>
```

**Behavior:** Hybrid retrieval (Vector + Keyword(BM25) + RRF + rerank per Phase 2 hot path defaults) over the `helios:fs/<sid>/` prefix scope. Caller-controlled `k` (top hits returned). Uses `filter_str()` with `LIKE` syntax on source field.

**Returns:** `Result<Vec<Hit>, LunarisError>` — `Hit` structs from `lunaris_retrieve::Hit`.

**Lunaris subsystems called:** `Lunaris::recall_with_degraded_check()` → `RetrievalBuilder::filter_str()` → `.top(k)` → `.execute(Query::text(pattern))`.

### HeliosScratchpad::ls()

**Signature (lines 157-193):**
```rust
pub async fn ls(&self, prefix: Option<&str>) -> Result<Vec<String>, LunarisError>
```

**Behavior:** List unique stored `path`s under the optional sub-`prefix`. Walks `StoragePort::scan_range` over `episode:` keys, filters payloads whose `source` begins with `helios:fs/<sid>/<prefix>`, returns the `<sid>/`-stripped tail.

**Returns:** `Result<Vec<String>, LunarisError>` — sorted, deduplicated path list.

**Lunaris subsystems called:** `Lunaris::storage()` → `StoragePort::scan_range(b"episode:", None)`.

### HeliosScratchpad::forget()

**Signature (lines 199-205):**
```rust
pub async fn forget(&self) -> Result<ForgetReceipt, LunarisError>
```

**Behavior:** GDPR-style purge of every primitive under the session prefix. Plan 04-05 `BySource` prefix-match soft-delete by default. Production callers requiring hard delete use `Lunaris::confirm_hard_forget` two-step rail.

**Returns:** `Result<ForgetReceipt, LunarisError>`.

**Lunaris subsystems called:** `Lunaris::forget(ForgetTarget::Scope(ScopeSpec::BySource(...)))`.

### HeliosScratchpad::as_of()

**Signature (lines 210-212):**
```rust
pub fn as_of(&self, ts: Hlc) -> AsOfScratchpad<'_>
```

**Behavior:** Borrowed time-travel view per helios-rfc §5.3. Returns a temporary `AsOfScratchpad` borrow (not a clone) so time-travel queries cannot outlive the scratchpad. Held as a borrow to keep surface small.

**Returns:** `AsOfScratchpad<'_>` — a borrowed view.

**Lunaris subsystems called:** None directly (is a pure constructor of borrowed view).

### AsOfScratchpad::read()

**Signature (lines 228-231):**
```rust
pub async fn read(&self, path: &str) -> Result<Option<String>, LunarisError>
```

**Behavior:** Time-travel read. Same shape as `HeliosScratchpad::read()` but seeds the retrieval `as_of` with this view's fixed `Hlc` timestamp. Calls internal `read_at()` helper with `as_of=Some(self.ts)`.

**Returns:** `Result<Option<String>, LunarisError>`.

**Lunaris subsystems called:** `Lunaris::recall_with_degraded_check()` → `RetrievalBuilder::as_of(ts)` → `.execute()`.

### Public Surface Contract

**Lines 16–31 (docstring) + test at lines 289–303:**
- The ≤50 LOC surface is enforced by counting `pub fn` + `pub async fn` declarations *before* the `#[cfg(test)]` marker.
- **Exactly 9 public symbols:** 8 methods on `HeliosScratchpad` (`new`, `write`, `read`, `edit`, `grep`, `ls`, `forget`, `as_of`) + 1 on `AsOfScratchpad` (`read`).
- No private helper `read_at()` counts toward the contract.

---

## 2. Lunaris::recall() + RetrievalBuilder API

**Files:**
- `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris/src/recall.rs`
- `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-retrieve/src/builder.rs`

### Lunaris::recall()

**Signature (recall.rs lines 73-79):**
```rust
pub fn recall(&self) -> RetrievalBuilder
```

**Behavior:** Build a `RetrievalBuilder` bound to this handle's storage, keyword, embedder, and (when available) the typed `Arc<MoonStorage>` that enables Phase 1.5 RRF Moon-native dispatch. Default root operator is `Vector::new("chunks", 30)`.

**Returns:** `RetrievalBuilder` struct.

**Default example (from recall.rs docstring, lines 47–54):**
```rust
let hits = lunaris.recall()
    .with_root(Vector::new("chunks", 30)
        .and(Keyword::bm25("chunks", 30))
        .fuse_rrf(60)
        .top(5))
    .filter_str("source LIKE 'helios:fs/%'").unwrap()
    .execute(Query::text("brown fox"))
    .await?;
```

### Lunaris::recall_with_degraded_check() [NEW async variant]

**Signature (recall.rs lines 99-139):**
```rust
pub async fn recall_with_degraded_check(&self) -> Result<RetrievalBuilder, LunarisError>
```

**Behavior:** Reads the verifier queue depth ONCE per call and seeds the resulting `RetrievalBuilder` with `with_initial_degraded(true)` when the depth crosses `LUNARIS_VERIFY_QUEUE_WARN_THRESHOLD` (default 1000, configurable via `LUNARIS_VERIFY_QUEUE_WARN_THRESHOLD` env var). Used by `HeliosScratchpad::read()` and `grep()`.

**Returns:** `Result<RetrievalBuilder, LunarisError>`. When `StoragePort::queue_depth()` returns `Err(NotSupported)` (older backends), falls through with `initial_degraded=false` (best-effort observability).

**Closes:** VERIFY-05 (queue lag observability) + VERIFY-06 (backpressure surfaces in recall responses as `Hit::degraded`).

### RetrievalBuilder — Fluent Chain Methods

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-retrieve/src/builder.rs`

All methods return `Self` for chaining (except where noted).

#### RetrievalBuilder::with_root()

**Signature (builder.rs lines 116-119):**
```rust
pub fn with_root<R: Retriever + 'static>(mut self, root: R) -> Self
```

**Behavior:** Replace the root retriever. Example: `with_root(Vector::new("chunks", 30).and(Keyword::bm25("chunks", 30)).fuse_rrf(60).top(5))`.

#### RetrievalBuilder::filter() and filter_str()

**Signatures (builder.rs lines 129–140):**
```rust
pub fn filter(mut self, f: Filter) -> Self
pub fn filter_str(mut self, s: &str) -> Result<Self, FilterParseError>
```

**Behavior:** `filter()` sets a pre-built structured `Filter`. `filter_str()` parses a v0 string DSL into a `Filter` and sets it. Returns the parser error at builder time.

**v0 DSL syntax example:** `"source LIKE 'helios:fs/<sid>/%'"` (used by `HeliosScratchpad::grep()` and `read()`).

#### RetrievalBuilder::as_of()

**Signature (builder.rs lines 142–146):**
```rust
pub fn as_of(mut self, ts: Hlc) -> Self
```

**Behavior:** Set the bi-temporal `as_of` snapshot timestamp. Used by `AsOfScratchpad::read()` for time-travel queries.

#### RetrievalBuilder::with_initial_degraded()

**Signature (builder.rs lines 154–157):**
```rust
pub fn with_initial_degraded(mut self, deg: bool) -> Self
```

**Behavior:** Set a caller-provided degraded flag plumbed through hydration (Plan 04-04 B-9 fix). `Lunaris::recall_with_degraded_check()` sets this when the verifier queue depth crosses `LUNARIS_VERIFY_QUEUE_WARN_THRESHOLD` so every returned `Hit::degraded` is `true` (VERIFY-06 backpressure surface).

#### RetrievalBuilder::top()

**Signature (builder.rs lines 162–165):**
```rust
pub fn top(self, n: usize) -> Self
```

**Behavior:** Wrap an upstream operator with `top(n)` at builder time. Convenience over `.with_root(prev_root.top(n))`.

#### RetrievalBuilder::rerank()

**Signature (builder.rs lines 171–174):**
```rust
pub fn rerank(self, reranker: Arc<dyn lunaris_rerank::Reranker>) -> Self
```

**Behavior:** Wrap the current root with a cross-encoder rerank layer (Plan 02-03). The reranker reorders the top-30 (default) candidates and tags every hit with `rerank_applied = reranker.applies()`.

#### RetrievalBuilder::execute()

**Signature (builder.rs lines 188–215):**
```rust
pub async fn execute(self, mut query: Query) -> Result<Vec<Hit>, LunarisError>
```

**Behavior:** Run the operator tree and hydrate. Terminal — consumes the builder. Builder-level filter / as_of override per-query fields IFF the query didn't already set them. Snapshots `initial_degraded` before moving the rest of the builder into the QueryContext.

**Returns:** `Result<Vec<Hit>, LunarisError>` — vector of fully hydrated `Hit` structs with text and metadata.

#### RetrievalBuilder::execute_raw()

**Signature (builder.rs lines 233–251):**
```rust
pub async fn execute_raw(self, mut query: Query) -> Result<Vec<RawHit>, LunarisError>
```

**Behavior:** Run the operator tree and return unhydrated `RawHit`s. Terminal — consumes the builder. Useful for bench harnesses measuring search-path latency without full chunk text/episode metadata. Production callers should use `execute()` so the contract "hits always have chunk text" holds.

**Returns:** `Result<Vec<RawHit>, LunarisError>`.

### Session-Scope Filtering

**Exact API:** Session-scoped recall is expressed using `.filter_str("source LIKE 'helios:fs/<sid>/%'")` (see `HeliosScratchpad` line 139 and recall.rs lines 52).

**NOT `.filter_session_scope(sid)`** — that method does not exist (verified; REFERENCES.md §2 claimed it would be "partial", but it's actually the filter_str() pattern).

### Reranker Configuration

**Default reranker:** `BgeRerankerV2M3` when `~/.cache/lunaris/models/bge-reranker-v2-m3/` is present (handle.rs lines 52–55). Falls back to `NoopReranker` per RETRIEVE-06 contract when the cache is missing.

**Callers swap via:** `handle.with_reranker(Arc::new(CustomReranker))`.

**In v0 HeliosScratchpad:** `grep()` uses the default reranker baked into the `Lunaris` handle. No explicit `.rerank()` call in the scratchpad recipe — it's assumed the handle was wired with the desired reranker before `HeliosScratchpad::new()`.

---

## 3. Lunaris::ingest() and Consolidation

**Files:**
- `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris/src/ingest.rs`
- `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris/src/consolidator_pipeline.rs`

### Lunaris::ingest()

**Signature (ingest.rs lines 72–127):**
```rust
pub async fn ingest(&self, episode: Episode) -> Result<Lsn, LunarisError>
```

**Behavior:** Ingest one `Episode` through the appropriate pipeline based on `graph_pipeline().is_enabled()`. When graph OFF (default): delegates to `lunaris_ingest::ingest_episode()` (Phase 2 fast path). When graph ON: calls `ingest_episode_graph_on()` for extended fan-out (entities/relations/facts). Single atomic_write invariant (INGEST-04) preserved in both branches.

**Returns:** `Result<Lsn, LunarisError>` — Log Sequence Number representing the write's commit timestamp.

**Side effect:** After the atomic_write commits (both branches), publishes exactly ONE `__lunaris_consolidate__` event to the consolidation topic (lines 117–121). Fire-and-forget — a publish failure logs + continues; the ingest already committed and returns `Ok(Lsn)` (closes CONSOL-05).

### Episode Construction

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-core/src/primitives.rs`, lines 15–37.

**Struct fields (lines 15–24):**
```rust
pub struct Episode {
    pub id: Ulid,
    pub source: String,
    pub content: String,
    pub t_ref: Option<DateTime<Utc>>,
    pub bt: BiTemporal,
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}
```

**Factory function (lines 27–36):**
```rust
pub fn new(source: impl Into<String>, content: impl Into<String>, clock: &HlcClock) -> Self {
    Self {
        id: Ulid::new(),
        source: source.into(),
        content: content.into(),
        t_ref: None,
        bt: BiTemporal::now(clock),
        metadata: serde_json::Map::new(),
    }
}
```

**How `source` is used:** Scopes every recall query via `.filter_str("source LIKE ...")` patterns. In `HeliosScratchpad`, the source format is `"helios:fs/<session_id>/<path>"` (line 95 of helios_scratchpad.rs).

**Hlc construction:** No public helper like `lunaris::clock::now()`. The caller constructs `Episode::new()` passing a `&HlcClock`, which calls `BiTemporal::now(clock)` internally to stamp `bt` with the current `Hlc`.

### Consolidation Topic

**Topic name:** `__lunaris_consolidate__` (ingest.rs line 53, recall.rs line 35).

**Event shape (ingest.rs lines 143–148):**
```rust
let envelope = json!({
    "kind": "ingest_committed",
    "episode_id": episode_id.to_string(),
    "lsn_wall_ms": lsn.wall_ms,
    "lsn_counter": lsn.counter,
});
```

**Publishing:** Every successful `Lunaris::ingest()` publishes one consolidate event via `storage.publish(__lunaris_consolidate__, json_envelope)` after the atomic_write commits (lines 117–121).

**Semantics:** Short-path (v0) per REFERENCES.md §2.2 — Helios emits a consolidate-request event and rebuilds `build_context` immediately. The consolidator worker catches up asynchronously. This is **NOT** a per-session `lunaris.consolidate(sid)` call — Lunaris has no such method (line 90 of REFERENCES.md confirms it doesn't exist).

### ConsolidatorPipelineHandle

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris/src/consolidator_pipeline.rs`

**Type:** `pub struct ConsolidatorPipelineHandle` (lines 43–50).

**Public methods (key for Phase 2 integration):**

| Method | Signature | Purpose |
|--------|-----------|---------|
| `enable()` | `pub fn enable(&self)` (line 123) | Turn consolidator worker ON. Idempotent. Spawns worker task. |
| `disable()` | `pub fn disable(&self)` (line 136) | Turn consolidator worker OFF. Idempotent. Signals shutdown. |
| `is_enabled()` | `pub fn is_enabled(&self) -> bool` (line 157) | Current state. |
| `join_worker()` | `pub async fn join_worker(&self)` (line 148) | Await full worker exit after `disable()`. |

**Access via Lunaris:** `lunaris.consolidator_pipeline().enable() / .disable()` (handle.rs lines 431–435).

**Initial state:** Default OFF unless `LUNARIS_CONSOLIDATE_ENABLED=1|true|on` is set in env at `Lunaris::open()` time (consolidator_pipeline.rs line 39, handle.rs lines 138–147).

---

## 4. Episode + Bi-Temporal Types

### Hlc (Hybrid Logical Clock)

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-core/src/hlc.rs`

**Struct (lines 20–25):**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Hlc {
    pub wall_ms: u64,
    pub counter: u32,
    pub node_id: u16,
}
```

**Constants & Methods:**
- `Hlc::ZERO: Hlc` (line 28)
- `Hlc::from_parts(wall_ms, counter, node_id)` (lines 30–32)

**HlcClock** — the mutable clock (lines 35–79):
```rust
pub struct HlcClock {
    inner: Mutex<Hlc>,
    node_id: u16,
}

pub fn new(node_id: u16) -> Arc<Self>          // lines 42–46
pub fn tick(&self) -> Hlc                      // lines 57–69 (issue next monotonic timestamp)
pub fn node_id(&self) -> u16                   // lines 71–73
```

**No public helper like `lunaris::clock::now()`** — callers construct `HlcClock::new()` and call `.tick()` to issue timestamps, or construct `Hlc` from parts directly.

### Lsn (Log Sequence Number)

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-core/src/storage/types.rs`, lines 10–28.

**Struct:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Lsn {
    pub wall_ms: u64,
    pub counter: u32,
}
```

**Constants & Methods:**
- `Lsn::ZERO: Lsn` (line 23)
- `Lsn::from_hlc(h: Hlc) -> Self` (lines 25–27) — derives Lsn from Hlc by dropping the `node_id`.

**Meaning & usage:** Log Sequence Number returned by `atomic_write` (and thus `Lunaris::ingest()`). Backends derive this from the HLC issued at commit time. Higher Lsn = later write. Lsns are totally ordered by `(wall_ms, counter)`.

### BiTemporal

**File:** `/Users/tindang/workspaces/tind-repo/lunaris/crates/lunaris-core/src/bitemporal.rs` (not read in detail, but referenced in Episode struct).

**Pattern:** Every primitive (Episode, Chunk, Entity, Relation, Fact, Community) carries a `BiTemporal { valid, sys }` stamp from the `HlcClock`.

**Construction:** `BiTemporal::now(clock)` is called by `Episode::new()` and other factories (confirmed in primitives.rs).

---

## 5. Drift vs REFERENCES.md Claims

**Verification against REFERENCES.md §2 / §2.1 / §2.2:**

| Claim | Status | Finding |
|-------|--------|---------|
| `HeliosScratchpad` public API is "≤50 LOC surface" | **VERIFIED** | Test `helios_scratchpad_public_surface_under_50_loc` enforces exactly 9 public symbols (lines 289–303). No drift. |
| `Episode::user_turn(sid, text)` does NOT exist | **VERIFIED** | No such factory on Episode. Only `Episode::new(source, content, clock)` exists (primitives.rs:27). |
| `Episode::assistant_turn(sid, msg)` does NOT exist | **VERIFIED** | Same as above — only `Episode::new()`. |
| `Episode::tool_result(sid, r)` does NOT exist | **VERIFIED** | Same. |
| `Episode::new_scratchpad(source, content, sid)` does NOT exist | **VERIFIED** | HeliosScratchpad already wraps this; use the recipe, don't reinvent. |
| `lunaris.recent_turns(sid, n)` does NOT exist | **VERIFIED** | No such method on Lunaris. Build via `recall() + filter("source LIKE ...") + order by HLC desc`. |
| `lunaris.consolidate(sid)` does NOT exist | **VERIFIED** | Consolidation is pipeline-scoped (global toggle via `ConsolidatorPipelineHandle::enable()`), not per-session. Helios schedules consolidation by emitting events onto `__lunaris_consolidate__` topic. |
| `.filter_session_scope(sid)` exists and is the recommended session-scope filter | **DRIFTED** | REFERENCES.md §2 claims "partial" `.filter_session_scope(sid)` exists. **Reality:** no such method. Session-scoped recall is expressed using `.filter_str("source LIKE 'helios:fs/<sid>/%'")` (HeliosScratchpad line 139, recall.rs docstring). This is simpler and more correct than REFERENCES.md implied. |
| `lunaris.recall()` returns a `RetrievalBuilder` | **VERIFIED** | Returns `RetrievalBuilder` (recall.rs:73). |
| `RetrievalBuilder` has `.fuse_rrf()` method | **NOT FOUND** | `.fuse_rrf()` is called on the **Retriever operator** (`Vector.and(Keyword).fuse_rrf(60)`, builder.rs lines 49–50, 115), not on the builder itself. The builder's root can be any `Retriever`. `.fuse_rrf()` is a method on the operator tree, not the `RetrievalBuilder`. |
| `RetrievalBuilder` has `.k()` method | **NOT FOUND** | No `.k()` method. Use `.top(n)` instead (builder.rs:162). |
| `RetrievalBuilder` has `.rerank()` method | **VERIFIED** | `pub fn rerank(self, reranker: Arc<dyn lunaris_rerank::Reranker>) -> Self` (builder.rs:171). |
| `RetrievalBuilder` has `.as_of()` method | **VERIFIED** | `pub fn as_of(mut self, ts: Hlc) -> Self` (builder.rs:142). |
| `BgeRerankerV2M3` is configurable as a named rerank backend | **VERIFIED** | Default reranker when `~/.cache/lunaris/models/bge-reranker-v2-m3/` is present (handle.rs:52–55). Falls back to `NoopReranker` if cache missing. Callers wire custom backends via `Lunaris::with_reranker(reranker)`. |
| `__lunaris_consolidate__` topic is where consolidation requests are emitted | **VERIFIED** | Topic name `__lunaris_consolidate__` (ingest.rs:53). Every successful `Lunaris::ingest()` publishes one event to this topic after atomic_write commits (ingest.rs:117–121). |
| `ConsolidatorPipelineHandle::enable()` exists | **VERIFIED** | `pub fn enable(&self)` (consolidator_pipeline.rs:123). Idempotent. Spawns worker task. |

---

## 6. Cargo Dependency Setup for Helios

### Crate Name & Path

**Correct pin for Helios workspace `Cargo.toml`:**
```toml
lunaris = { path = "../lunaris/crates/lunaris" }
```

**Verify:** Lunaris workspace at `/Users/tindang/workspaces/tind-repo/lunaris/Cargo.toml` lists member `"crates/lunaris"` (line 8). The facade crate's lib.rs literally says: *"the higher-level `Lunaris` handle … is what Helios uses."*

### Feature Flags

**Current features in lunaris/Cargo.toml (lines 57–77):**
- `default = ["candle"]` — real EmbeddingGemma 768d for embed + real bge-reranker-v2-m3 cross-encoder for rerank.
- `candle` — (default) real model backends via candle 0.10.
- `ollama` — HTTP embedder + reranker backends.
- `cloud-api` — Anthropic / OpenAI / Gemini provider-mux.
- `moon-it` — integration tests requiring live Moon instance.
- `pg-it` — integration tests requiring live Postgres+pgvector+age+pgmq.

**Helios should use (Phase 2):**
```toml
lunaris = { path = "../lunaris/crates/lunaris", default-features = true }
```

Default `["candle"]` provides the real `BgeRerankerV2M3` reranker + embedder. For offline/light dev, Phase 2 can override with `default-features = false` + `features = ["ollama"]`.

### Minimum Toolchain / Edition

**Lunaris workspace.toml:**
- `edition = "2024"` (line 22)
- `rust-version = "1.94"` (line 23)

**Helios must match:** Helios's workspace already has `rust-toolchain.toml → channel = "1.94"` + `edition = "2024"` per REFERENCES.md §1.3.

---

## 7. Unknowns / Gotchas

### 1. Graph Pipeline is OFF by Default

**Impact:** `Lunaris::ingest()` will take the Phase 2 fast path (calling `lunaris_ingest::ingest_episode()` directly) for all of Phase 2 until Phase 3 enables graph extraction. No risk to Phase 2 but be aware the `graph_pipeline` field in the handle exists and is wired.

### 2. RetrievalBuilder's `.top()` vs Operator `.top()`

**Gotcha:** REFERENCES.md §2 mentions `.k()` but the API uses `.top(n)`. The builder has `.top()` (builder.rs:162), and the **operators** (Vector, Keyword, Graph) compose via `.and()` then `.fuse_rrf()` then `.rerank()` then `.top()`. Don't confuse the two layers.

### 3. No Per-Session Consolidation

**Gotcha:** Lunaris has no `lunaris.consolidate(sid)` — consolidation is pipeline-scoped (global toggle). Helios must emit per-episode events to `__lunaris_consolidate__` and let the consolidator worker debounce them (60 s default per ingest.rs line 132). The short-path v0 strategy (REFERENCES.md §2.2) is baked in.

### 4. Verifier Queue Lag is Observable

**Gotcha:** `recall_with_degraded_check()` is async and probes the queue depth. If the verifier pipeline is enabled and falling behind, `Hit::degraded=true` will signal backpressure. Phase 2 can use this to decide whether to rebuild context from recall or use a cached summary. This is intentional (VERIFY-05 + VERIFY-06).

### 5. HeliosScratchpad Uses `.recall_with_degraded_check()`, Not `.recall()`

**Gotcha:** `HeliosScratchpad::read()` and `grep()` call `self.lunaris.recall_with_degraded_check().await?` (line 140), not the sync `recall()` method. This means the scratchpad inherits the verifier queue lag signaling at no extra cost. Phase 2 tools will automatically see backpressure without additional wiring.

### 6. Filter String Syntax is Simple but Positional

**Gotcha:** `.filter_str("source LIKE 'helios:fs/<sid>/%'")` is the v0 syntax. The DSL supports `LIKE`, `=`, `AND`, `OR` (builder.rs / operators/modifiers). A typo in the string returns a `FilterParseError` at builder time, not at execute time — good for early failure detection.

### 7. No Unsafe Code in HeliosScratchpad

**Gotcha (positive):** `#![forbid(unsafe_code)]` at the top of helios_scratchpad.rs (line 41). The scratchpad is safe Rust throughout. Same for the rest of the `lunaris` facade crate.

### 8. BiTemporal::now() is Automatic

**Gotcha:** When `HeliosScratchpad::write()` constructs an `Episode`, it stamps `bt` via `BiTemporal::at(Hlc::ZERO, Hlc::ZERO)` (line 103), not `BiTemporal::now()`. The actual server timestamp is applied by `lunaris_ingest::ingest_episode()` (server-stamped per Plan 02-01). Don't try to pass a custom `Hlc` — the chunker will overwrite it.

---

## 8. Integration Checklist for Phases 2 & 4

- [ ] Helios `helios-memory` crate adds `lunaris = { path = "../lunaris/crates/lunaris" }` (no version pin).
- [ ] Phase 2 `LunarisPort` wraps `HeliosScratchpad` + `lunaris.recall_with_degraded_check()` for `build_context`.
- [ ] Phase 4 tools (`Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`) delegate to `HeliosScratchpad`, not re-implement episode construction.
- [ ] Session-scope filter uses `.filter_str("source LIKE 'helios:fs/<sid>/%'")`, not `.filter_session_scope(sid)` (doesn't exist).
- [ ] Consolidation path: emit events to `__lunaris_consolidate__` topic (handled by `Lunaris::ingest()` automatically); optionally enable `ConsolidatorPipelineHandle` for async consolidation worker.
- [ ] Reranker is configured at `Lunaris::open()` / `with_reranker()` time; HeliosScratchpad uses the handle's reranker automatically.
- [ ] `AsOfScratchpad` time-travel views work via `RetrievalBuilder::as_of(Hlc)` — no special Helios code needed, just pass the timestamp.
- [ ] Verify that `recall_with_degraded_check()` queue-depth probing doesn't add unacceptable latency to every `read()` / `grep()` call (expected <1ms on fast paths).

---

## Summary: Key Findings

**Top 2 findings (load-bearing for Phase 2 & 4):**

1. **HeliosScratchpad is complete and production-ready (≤50 LOC, enforced by HELIOS-01 test).** Helios Phase 4 tools should delegate directly to `HeliosScratchpad` methods instead of reimplementing episode construction. No risk — the recipe is the contract.

2. **Session-scope filter uses `.filter_str("source LIKE 'helios:fs/<sid>/%'")`, not `.filter_session_scope(sid)` (which doesn't exist).** REFERENCES.md §2 understated the API — there's no partial gap. The filter_str() DSL is simple and works for all v0 recall patterns.

**Bonus (Gotchas):**

3. `recall_with_degraded_check()` is async and probes verifier queue lag at recall start — this is intentional (VERIFY-05/06) and provides backpressure signaling to Helios tools for free.

4. BiTemporal `bt` is server-stamped by the chunker during ingest, not by the caller — don't try to pass custom Hlc; it will be overwritten.

5. Consolidation is pipeline-scoped (global toggle), not per-session. The short-path v0 strategy is baked in: emit events to `__lunaris_consolidate__` and let the consolidator worker debounce asynchronously.
