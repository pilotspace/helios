# Lunaris Technical Specification

**Version:** 0.1.0
**Status:** Draft
**Companion RFC:** `lunaris-rfc.md`

---

## 1. Crate layout

```
lunaris/
├── crates/
│   ├── lunaris-core/          # DataPoints, StoragePort trait, retrieval DSL
│   ├── lunaris-extractors/    # chunker, embedder, NER, relation extraction
│   ├── lunaris-verifier/      # entity resolution, contradiction detection
│   ├── lunaris-consolidate/   # ACT-R worker
│   ├── lunaris-validator/     # temporal validator
│   ├── lunaris-storage-moon/  # MoonStorage
│   ├── lunaris-storage-pg/    # PostgresStorage (pgvector + AGE)
│   ├── lunaris-recipes/       # ten starter pipelines
│   ├── lunaris-py/            # PyO3 bindings
│   └── lunaris-ts/            # NAPI-RS bindings
```

---

## 2. Six DataPoints (Rust)

```rust
use moon_core::{BiTemporal, Hlc};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
pub struct Episode {
    pub id: Uuid,
    pub source: String,        // "chat", "doc:kb/xyz.md", ...
    pub content: String,
    pub t_ref: Hlc,
    pub bt: BiTemporal,
    pub metadata: serde_json::Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Chunk {
    pub id: Uuid,
    pub episode_id: Uuid,
    pub text: String,
    pub tokens: u32,
    pub offset: u32,
    pub embedding: Vec<f32>,   // 768d EmbeddingGemma
    pub bt: BiTemporal,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: Uuid,
    pub name: String,
    pub aliases: Vec<String>,
    pub entity_type: String,   // "Person", "Org", "Concept", ...
    pub embedding: Vec<f32>,
    pub bt: BiTemporal,
    pub confidence: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Relation {
    pub id: Uuid,
    pub src: Uuid, pub dst: Uuid,
    pub rel_type: String,      // "WORKS_AT", "LIVES_IN", ...
    pub bt: BiTemporal,
    pub confidence: f32,
    pub provenance: Vec<Uuid>, // episode ids
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Fact {
    pub id: Uuid,
    pub subject: Uuid, pub predicate: String, pub object: FactObject,
    pub fact_text: String,
    pub embedding: Vec<f32>,
    pub bt: BiTemporal,
    pub confidence: f32,
    pub provenance: Vec<Uuid>,
    pub activation: f32,       // cached ACT-R B_m
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag="k", content="v")]
pub enum FactObject { Entity(Uuid), Literal(serde_json::Value) }

#[derive(Clone, Serialize, Deserialize)]
pub struct Community {
    pub id: Uuid,
    pub level: u8, pub parent: Option<Uuid>,
    pub members: Vec<Uuid>,
    pub summary: String,
    pub summary_embedding: Vec<f32>,
    pub bt: BiTemporal,
}
```

Equivalent Pydantic models are generated automatically via `lunaris-py`.

---

## 3. StoragePort trait

```rust
#[async_trait]
pub trait StoragePort: Send + Sync + 'static {
    // Atomic multi-key write
    async fn atomic_write(&self, ops: &[WriteOp]) -> Result<Lsn>;

    // Vector search with structured filter
    async fn vector_search(
        &self, index: &str, query: &[f32],
        k: usize, filter: Option<&Filter>,
        as_of: Option<Hlc>, rerank: bool,
    ) -> Result<Vec<VectorHit>>;

    // Graph
    async fn graph_traverse(
        &self, pattern: &CypherQuery, as_of: Option<Hlc>,
    ) -> Result<GraphResult>;

    // MVCC snapshot read
    async fn read_as_of<K: Key>(&self, k: K, as_of: Hlc)
        -> Result<Option<Row<Bytes>>>;

    // Queue
    async fn publish(&self, topic: &str, partition: u16, payload: Bytes) -> Result<u64>;
    async fn subscribe(&self, group: &str, topic: &str, partition: u16)
        -> Result<BoxStream<'static, QueueMsg>>;

    // Capabilities
    fn capabilities(&self) -> StorageCapabilities;
}
```

`StorageCapabilities` reports whether the backend supports bi-temporal natively, whether it has a native graph engine, and whether rerank is backend-side (Moon: yes; Postgres: client-side).

---

## 4. Implementations

### 4.1 MoonStorage

Direct pass-through to `moon::Client`. Native bi-temporal, native graph, native rerank. Latency bounded by one network hop within a region.

### 4.2 PostgresStorage

- KV via `jsonb` tables.
- Vectors via `pgvector`.
- Graph via `AGE`.
- Queue via `pgmq` (or a simple log table with `LISTEN/NOTIFY`).
- Bi-temporal emulated with `valid_from/valid_to/sys_from/sys_to` columns + triggers.
- Rerank is client-side (bge-reranker-v2-m3 via candle).

~30% slower on vector search, ~3× slower on graph, but fully functional.

---

## 5. Extraction pipeline

```
Episode
  │
  ▼ (chunker: tiktoken-rs, 500 tokens / 100 overlap)
Chunks
  │
  ▼ (embedder: EmbeddingGemma 768d via candle)
Embedded Chunks
  │
  ▼ (entity extractor: Gemma-3 4B + GBNF)
Candidate Entities
  │
  ▼ (relation extractor: Gemma-3 4B + GBNF)
Candidate Relations
  │
  ▼ (fact reifier)
Candidate Facts
  │
  ▼ (StoragePort::atomic_write)
Persisted DataPoints
  │
  ▼ (publish to __lunaris_verify__ queue)
Verifier (27B / cloud, async)
  │
  ▼ (community builder, periodic)
Communities
```

Each stage is a `tower::Service<In, Response=Out>` so backpressure and retries compose naturally.

---

## 6. Gemma-3 4B integration

Two paths:

```rust
// Candle (in-process)
pub struct CandleGemmaExtractor {
    model: candle_transformers::models::gemma3::Model,
    tokenizer: tokenizers::Tokenizer,
    grammar: llama_cpp_2::Grammar,
}

// Ollama (HTTP, for teams without CUDA on the server)
pub struct OllamaGemmaExtractor {
    client: reqwest::Client,
    base_url: String,
    model_name: String, // "gemma3:4b-it-q8_0"
    grammar: String,
}
```

Both implement `trait Extractor { async fn extract(&self, chunk: &Chunk) -> Result<ExtractionBatch>; }`.

---

## 7. GBNF grammar

```
root        ::= extraction
extraction  ::= "{" ws "\"entities\":" entity-list "," ws
                 "\"relations\":" rel-list "}" ws
entity-list ::= "[" (entity ("," ws entity)*)? "]"
entity      ::= "{" ws "\"name\":" string "," ws
                       "\"type\":"  entity-type "," ws
                       "\"span\":"  "[" int "," int "]" "}"
entity-type ::= "\"Person\"" | "\"Org\"" | "\"Concept\"" | "\"Place\"" | "\"Event\""
rel-list    ::= "[" (rel ("," ws rel)*)? "]"
rel         ::= "{" ws "\"src\":" string "," ws "\"dst\":" string "," ws
                       "\"type\":" string "," ws
                       "\"valid_from\":" iso-date "," ws
                       "\"valid_to\":"   iso-date-or-null "}"
string      ::= "\"" ([^"\\] | "\\" any-char)* "\""
iso-date    ::= "\"" [0-9]{4} "-" [0-9]{2} "-" [0-9]{2} "\""
iso-date-or-null ::= iso-date | "null"
```

Parse errors are impossible — the grammar constrains sampling.

---

## 8. Verifier pipeline

```rust
pub struct Verifier<S: StoragePort, M: ChatModel> {
    storage: Arc<S>, model: Arc<M>,
    rrf_k: usize,    // 60
    reranker: Arc<dyn Reranker>,
}

impl<S,M> Verifier<S,M> {
    pub async fn resolve(&self, cand: &Entity) -> Result<Resolution> {
        let sem   = self.storage.vector_search("entity", &cand.embedding, 20, None, None, true).await?;
        let bm25  = self.storage.graph_traverse(&CypherQuery::bm25_entity(&cand.name), None).await?;
        let graph = self.storage.graph_traverse(&CypherQuery::neighbors_of_recent(&cand.entity_type), None).await?;
        let fused = rrf_fuse(&[sem.ids(), bm25.ids(), graph.ids()], self.rrf_k);
        let top   = self.reranker.rerank(&cand.name, &fused).await?;
        let decision = self.model.judge_merge_or_create(cand, &top).await?;
        Ok(decision)
    }
}
```

Contradiction detection: for each new Fact, query `FOR (s,p,*) OVERLAPPING valid_at` — any result with a different object and overlapping validity is flagged.

---

## 9. Consolidation worker

Subscribes to `__lunaris_consolidate__` (Moon queue). For each batch, computes ACT-R activations, updates `Fact.activation`, promotes Episodes → Facts at threshold, rebuilds Communities (Leiden via `rustworkx`-bindings if present, else label-propagation).

```rust
fn actr_activation(access_times: &[Hlc], now: Hlc, d: f32) -> f32 {
    let sum: f64 = access_times.iter()
        .map(|t| {
            let tau = (now.0.saturating_sub(t.0)) as f64 / 1000.0;
            if tau < 1.0 { 1.0 } else { tau.powf(-d as f64) }
        })
        .sum();
    if sum <= 0.0 { f32::NEG_INFINITY } else { sum.ln() as f32 }
}
```

Petrov hybrid extension keeps a `tail_count + tail_sum` alongside the 8 most-recent accesses for constant-space amortization.

---

## 10. Temporal validator

```rust
pub fn validate_fact(new: &Fact, existing: &[Fact]) -> Validation {
    if new.bt.valid.from >= new.bt.valid.to {
        return Validation::Invalid("valid_from >= valid_to");
    }
    let conflicts: Vec<_> = existing.iter().filter(|f|
        f.subject==new.subject && f.predicate==new.predicate
        && periods_overlap(&f.bt.valid, &new.bt.valid)
        && f.object != new.object
    ).collect();
    if conflicts.is_empty() { Validation::Ok }
    else { Validation::NeedsReview(conflicts.iter().map(|f| f.id).collect()) }
}
```

---

## 11. Degraded retrieval

```rust
pub trait Retriever: Send + Sync {
    async fn retrieve(&self, q: &Query) -> Result<Vec<Hit>>;
    fn modes(&self) -> &[RetrievalMode]; // [Vector, Graph, Keyword, RRF]
}

pub struct DegradingRetriever<R: Retriever> {
    primary: R,
    fallback: Box<dyn Retriever>,
    health: Arc<HealthGauge>, // reports queue-lag / verifier-lag
}

impl<R: Retriever> Retriever for DegradingRetriever<R> {
    async fn retrieve(&self, q: &Query) -> Result<Vec<Hit>> {
        if self.health.is_healthy() { self.primary.retrieve(q).await }
        else {
            let mut hits = self.fallback.retrieve(q).await?;
            for h in &mut hits { h.degraded = true; }
            Ok(hits)
        }
    }
    fn modes(&self) -> &[RetrievalMode] { self.primary.modes() }
}
```

---

## 12. Retrieval DSL (combinators)

```rust
let r = Vector::new("fact", 20)
        .and(Graph::bfs(3))
        .and(Keyword::bm25())
        .fuse_rrf(60)
        .rerank(bge.clone())
        .top(5);
let hits = r.retrieve(&Query::text("what did Alice do at Acme last April?")).await?;
```

Operator set: `and`, `or`, `then`, `fuse_rrf(k)`, `rerank(r)`, `top(n)`, `filter(pred)`, `as_of(ts)`.

---

## 13. Recipes

Each recipe is a `fn build(config: C) -> Pipeline`. Example `ChatAgentMemory`:

```rust
pub fn chat_agent_memory(cfg: ChatCfg) -> Pipeline {
    Pipeline::new()
        .stage(Chunker::sentences(500, 100))
        .stage(Embedder::embedding_gemma())
        .stage(Extractor::candle_gemma_4b())
        .stage(FactReifier::default())
        .sink(storage::moon(cfg.storage))
        .with_consolidation(Schedule::every_hours(1))
        .with_retriever(chat_retriever(cfg.retrieval))
}
```

The other nine recipes follow the same shape with different chunkers, extractors, and retrievers.

---

## 14. Python SDK

```python
pip install lunaris

from lunaris import Lunaris, Episode
from lunaris.recipes import ChatAgentMemory

mem = ChatAgentMemory.default(backend="moon://localhost:6390")

mem.ingest(Episode(source="chat", content="Alice joined Acme on 2024-04-01."))
mem.ingest(Episode(source="chat", content="Alice left Acme on 2025-02-15."))

hits = mem.recall("Where did Alice work in 2024?", k=5, as_of="2025-06-01")
for h in hits:
    print(h.fact_text, h.valid_from, h.valid_to, h.score, h.degraded)
```

---

## 15. TypeScript SDK

```ts
// npm install lunaris
import { Lunaris, Episode } from "lunaris";
import { chatAgentMemory } from "lunaris/recipes";

const mem = chatAgentMemory({ backend: "moon://localhost:6390" });

await mem.ingest({ source: "chat", content: "Alice joined Acme on 2024-04-01." });
const hits = await mem.recall("Where did Alice work in 2024?", { k: 5, asOf: "2025-06-01" });
```

---

## 16. Rust SDK

```rust
// cargo add lunaris
use lunaris::{Lunaris, Episode, recipes::ChatAgentMemory};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mem = ChatAgentMemory::default().backend("moon://localhost:6390").build().await?;
    mem.ingest(Episode::from_text("Alice joined Acme on 2024-04-01.")).await?;
    let hits = mem.recall("Where did Alice work in 2024?")
        .k(5).as_of("2025-06-01").await?;
    for h in &hits { println!("{} ({})", h.fact_text, h.score); }
    Ok(())
}
```

---

## 17. Embedding strategy

- **EmbeddingGemma** 768d at query-time, 768d at ingest.
- **Matryoshka truncation**: indices are built at 256d (coarse recall) + 768d (rerank). Coarse tier is 3× faster to scan at small recall cost.
- **Chunking**: 500 tokens, 100 overlap, sentence-aware.
- **Reranker**: `BAAI/bge-reranker-v2-m3`, batched at 32 pairs, via candle or ONNX `ort`.

---

## 18. Test strategy

- **Unit**: each crate ≥ 80% coverage.
- **Integration**: each recipe end-to-end against both MoonStorage and PostgresStorage.
- **Eval harness** (`lunaris-bench`): runs LoCoMo + LongMemEval + internal entity-resolution set. Reports J-score, F1, p50/p99 latencies. Wired into CI as a nightly job.
- **Chaos**: inject verifier queue lag, confirm `degraded=true` propagates.

---

## 19. Benchmarks

Target on default stack (M2 Max, Ollama Gemma-3 4B):

| Metric | Target |
|---|---|
| Ingest throughput (chunks/s) | ≥ 25 |
| Recall p50 latency | ≤ 25 ms |
| Entity resolution F1 (internal) | ≥ 0.80 |
| LongMemEval J-score | ≥ 72 |
| LoCoMo J-score | ≥ 80 |

---

## 20. Observability

- All `tower::Service` stages emit OTel spans.
- Consolidation worker exposes queue depth, activation histogram, and promotion/forget rates.
- `degraded=true` propagation is a per-retrieval-hit counter.

---

## 21. Versioning

- SemVer on all crates.
- `StoragePort` trait is a versioned contract; breaking changes bump minor. Third-party storage implementations must declare `impl_version = 0x0001`.
- DataPoint schemas carry `version: u16`; migration helpers live in `lunaris-migrate`.
