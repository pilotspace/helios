# Moon RFC

**Status:** Draft
**Version:** 0.1.0
**Authors:** Principal Systems Group
**Target GA:** Q3 2026
**Depends on:** none (foundational)

---

## 1. Summary

Moon is a single-binary Rust data engine that unifies four workloads previously served by four specialist systems: **Redis** (KV + pub/sub), **Qdrant** (vector search), **Neo4j** (property graph), and **Kafka** (partitioned log). It is built around an **MVCC undo-log** core with **bi-temporal timestamps** (valid time + system time) as the native clock, so every primitive — KV row, vector segment, graph edge, queue message — is naturally versioned, replay-able, and point-in-time queryable. The wire protocol is **RESP3** extended with verbs for vector, graph and queue operations, so an unmodified `redis-cli` can drive 80% of the surface.

---

## 2. Why a unified engine

AI workloads routinely need to write a fact, embed it, attach it to an entity, and notify a consumer — all in one logical step. On a best-of-breed stack (Redis + Qdrant + Neo4j + Kafka) that step becomes a distributed transaction across four systems with four consistency models. Teams end up writing glue code that is, in effect, a half-broken transaction manager.

**The fundamental bet:** the marginal engineering cost of adding a workload to a well-designed MVCC core is far smaller than the marginal operational cost of adding another service to the stack. The evidence supports this: Dragonfly replaced Redis with thread-per-core Rust-like semantics and 25× the throughput at the same quality bar; KuzuDB embedded a full Cypher engine in ~40K LoC; Tigris put object storage on top of FoundationDB. Nobody has combined them.

**Non-goals:** OLAP warehouse parity with Snowflake/ClickHouse; full-text relevance parity with Elasticsearch; multi-region strong consistency at the write path (we pick local-serializable + async global replicas).

---

## 3. CAP and consistency

Moon's writes are **strictly serializable within a region** and **asynchronously replicated across regions**. We choose **consistency over availability on writes** because AI memory systems that drop or duplicate facts become subtly untrustworthy in ways operators cannot detect. Reads are available on any replica at that replica's local timeline. We give the user three read modes:

- `READ latest` — strongly consistent, goes to leader.
- `READ AS OF <ts>` — bi-temporal snapshot on any replica.
- `READ follower_ok` — eventually consistent, lowest latency.

The default is `latest`. This mirrors FoundationDB and TiKV's philosophy and diverges from Cassandra/DynamoDB.

---

## 4. Rust as the implementation language

Rust was chosen over C++, Go, and Zig for four reasons:

1. **Memory safety without GC** — crucial for a long-running data process handling untrusted payloads.
2. **Single-binary distribution** — `cargo build --release` emits one 40–80 MB binary with no runtime.
3. **The async ecosystem** (tokio, axum, tower) is mature enough to cover the network and orchestration layers without writing them from scratch.
4. **Embedded-mode story** — the same crate can be linked into Lunaris and Helios via `cargo add moon`, collapsing three processes into one in SDK mode.

---

## 5. MVCC undo-log + bi-temporal timestamps

Every row in Moon has two periods:

```
(valid_from, valid_to)   — application time, user-assigned
(sys_from,  sys_to)      — transaction time, engine-assigned
```

Updates do not mutate in place: the old version's `sys_to` is stamped with the commit timestamp, the new version is appended with `sys_from = commit_ts, sys_to = ∞`. This is structurally the **Hyper/Umbra in-memory undo chain** pattern, not Postgres heap-only tuples — we chose undo chains because they keep the primary table compact (no VACUUM bloat) and make time-travel reads O(chain-length) rather than O(table-scan). Snapshot isolation is the default; SSI is an opt-in per-transaction flag.

**Why bi-temporal by default:** agent memory requires asking "what did we believe about X between April 1 and April 15" (system time) and "what was true about X between April 1 and April 15" (valid time) independently. Graphiti, XTDB, and SAP HANA all ship this. Retrofitting it later is expensive; shipping it from day one is one extra `u64` per row.

---

## 6. TurboQuant 4-bit vector quantization + reranking

TurboQuant (Google Research, ICLR 2026) is a data-oblivious two-stage quantizer: random Haar rotation → per-coordinate Lloyd-Max scalar quantization → 1-bit QJL residual. It is within ≈2.7× of the Shannon lower bound `4^-b` and beats PQ/RaBitQ at 4 bits on recall with **zero indexing time**. Moon's vector segments store 4-bit quantized vectors in HNSW + full-precision vectors on NVMe; ANN retrieval returns top-`k·α` candidates which are re-scored against full precision. This gives 8× memory compression with recall indistinguishable from FP16 on LongBench-sized workloads.

The alternative we rejected — **PQ/OPQ** — requires offline training per corpus, which is incompatible with an append-only streaming system.

---

## 7. CSR knowledge graph with Cypher-over-RESP3

Moon's graph storage is **immutable CSR segments** for warm partitions + **PCSR (Packed CSR)** for the hot ingest tier. This matches KuzuDB's approach and delivers sequential-SIMD-scan speed. Edges carry bi-temporal validity directly on the edge row, so "who worked at Acme on 2024-06-01" is a range predicate, not a join.

Cypher is parsed into a logical plan, optimized with KuzuDB-style **factorized execution + worst-case optimal joins**, and executed over CSR. We expose it over RESP3 as a single verb: `CYPHER <query> [PARAMS ...]` returning a map-of-arrays result.

---

## 8. Partitioned message queues as MVCC rows

A "queue" in Moon is simply a table keyed `(partition_u16, offset_u64)` with append-only rows and never-updated bi-temporal timestamps. Consumer groups are named snapshot cursors `(group_id, partition → committed_offset)`. Reading is a range scan; ACK is a CAS-update of the cursor. This gives us exactly-once semantics (dedup on msg key), replay (AS OF query on the partition), fan-out (multiple cursors over same base rows), and TTL (watermark low-bound purge analogous to Postgres horizon). **We get Kafka's semantics for free from the MVCC layer** — this is the single biggest architectural win in Moon.

---

## 9. Tiered storage: DRAM → NVMe → S3

Hot rows live in DRAM via the **foyer** crate (hybrid cache, zero-copy, proven in RisingWave and Chroma). Warm rows live on NVMe via **fjall** (pure-Rust LSM with keyspace=column-family semantics, KV separation via value-log, LZ4 compression). Cold rows live on an S3-compatible blob store via **opendal**. Temperature is tracked by a TinyLFU-approximated access-frequency counter + recency (SIEVE eviction). Demotion is asynchronous and WAL-logged so it survives crashes.

---

## 10. Replication model

Within a region: **Raft** quorum per shard (leader + 2 followers). Cross-region: **async WAL shipping** to read replicas, last-writer-wins on conflict (timestamped by the originating region's HLC). This is simpler than Spanner/CockroachDB but gives us global read locality with a documented write-region choice.

---

## 11. Operational risks and mitigations

| Risk | Severity | Mitigation |
|---|---|---|
| Single-binary means single blast radius on bugs | High | Property testing (proptest), Jepsen-style consistency testing, chaos injection in CI |
| Cypher planner is immature vs Neo4j's decades | High | Fall back to explicit traversal API for hot paths; ship Kuzu-style factorized exec from day one |
| 4-bit quantization recall regressions on niche embeddings | Medium | Always keep full-precision vectors on NVMe; rerank is mandatory |
| fjall is β-quality | Medium | Dual-backend support (rocksdb feature flag); CI runs both |
| Bi-temporal UX is confusing to Redis users | Medium | Default to "latest system time" unless user says `AS OF` |
| Thread-per-core model hard to scale vertically past ~128 cores | Low | Acceptable; distribute via sharding |

---

## 12. Dependencies

**Core:** `tokio`, `tokio-uring`, `axum`, `tower`, `serde`, `rkyv`, `bincode`.
**Storage:** `fjall` (primary), `rocksdb` (feature), `foyer`, `opendal`.
**Compute:** `pulp` (SIMD distance), `crossbeam`, `parking_lot`, `roaring`.
**Observability:** `tracing`, `opentelemetry`, `prometheus`.
**Graph:** in-house (no external Cypher parser meets quality bar).
**Vector:** in-house HNSW + TurboQuant.

---

## 13. Comparison with alternatives

| System | Shape | Why not that |
|---|---|---|
| **Redis Stack** | Modules over single-threaded Redis | Vertical ceiling; modules are second-class; no bi-temporal |
| **Dragonfly** | Thread-per-core Redis replacement | KV-only, no vector/graph/queue |
| **TiKV** | Distributed transactional KV | KV-only; Percolator adds latency; no AI primitives |
| **FoundationDB** | Ordered KV with deterministic sim-testing | 10MB/5s txn limits; no AI primitives; OCC abort storms |
| **Tigris** | Object storage on FDB | Different problem |
| **SurrealDB** | Multi-model Rust | Mature SurrealQL but not bi-temporal; no queue; vector story thin |
| **KuzuDB** | Embedded columnar graph | Graph-only; no KV/queue/wire protocol |

Moon's bet: **the AI-native union of these concerns is a product**, not a pile of sidecars.

---

## 14. Acceptance criteria

- 1M+ SET/s on single node (Dragonfly parity within 20%).
- HNSW recall@10 ≥ 0.95 at 8× compression vs FP16 baseline on SIFT1M, GIST1M, MS-MARCO.
- Cypher 3-hop traversal on 10M-edge graph < 50 ms p50.
- Queue throughput ≥ 500K msg/s single partition.
- Passes a Jepsen-style test harness for snapshot isolation under network partition.
- Single binary ≤ 80 MB; cold start ≤ 200 ms; idle memory ≤ 128 MB.

---

## 15. Open questions

- Do we ship a multi-writer coordination protocol (like FDB's sequencer) in v1, or require single-leader shards?
- Does the Cypher dialect target openCypher or GQL (ISO 39075)? Leaning GQL for futureproofing.
- Should `SUBSCRIBE` map to RESP3 push frames or a separate streaming endpoint for very high fan-out?
- What is the story for schema evolution on graph node/edge property types across bi-temporal history?

---

## 16. Success metrics (post-GA)

- Adoption: 1,000+ production deployments within 12 months of GA.
- Performance: matches or beats specialist systems on their own benchmark in 3 of 4 workload categories.
- Stability: MTBF > 90 days; Jepsen-compliant; zero-data-loss correctness reports from ≥ 3 external auditors.
- Ecosystem: at least 5 independent language clients beyond the three we ship.
