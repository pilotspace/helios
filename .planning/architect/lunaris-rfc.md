# Lunaris RFC

**Status:** Draft
**Version:** 0.1.0
**Depends on:** Moon ≥ 0.1.0 OR Postgres ≥ 15 with pgvector + AGE
**Target GA:** Q3 2026

---

## 1. Summary

Lunaris is a **pure framework** (not a service) that implements an agent memory engine on top of Moon — or, via the `StoragePort` escape hatch, on top of Postgres + pgvector + AGE. It follows the LangChain philosophy ("library you link") rather than the Mem0/Zep philosophy ("service you call"). It ships **six DataPoint primitives** (Episode, Chunk, Entity, Relation, Fact, Community), a **two-model extraction/verification architecture** (Gemma-3 4B fast path + Gemma-3 27B or cloud cold path), a **consolidation worker** grounded in ACT-R, a **temporal validator**, and a **recipes library** of opinionated pipelines.

---

## 2. Why a framework, not a service

Framework products (LangChain, Llama-Index) outgrew service products (Pinecone's consulting era, Weaviate Cloud) for one reason: agents need to interleave memory operations with business logic under one process and one transaction boundary. Adding network hops between the agent runtime and its memory is an availability tax and a debugging tax. With Lunaris embedded, a Helios agent can `upsert_fact → query_graph → vector_search` in a single async function with one failure mode.

The escape hatch matters: some deployments will not accept a new data engine (Moon) in production. Postgres + pgvector + AGE is widely accepted. `StoragePort` is the contract that lets Lunaris run in either.

---

## 3. Six DataPoint primitives

Drawing from Graphiti (Episode/EntityEdge), Cognee (DataPoint), Mem0 (fact), and GraphRAG (Community):

| Primitive | Role |
|---|---|
| **Episode** | Raw ingest unit — a message, document chunk, event. Carries `t_ref`. |
| **Chunk** | Slice of text for embedding (default 500 tokens, 100 overlap). |
| **Entity** | Resolved named thing (person, place, concept). |
| **Relation** | Edge between entities with type + bi-temporal validity. |
| **Fact** | Reified statement (subject-predicate-object + fact_text + embedding + validity). First-class retrievable unit. |
| **Community** | Leiden/label-propagation cluster + LLM-generated summary. |

These six are the minimum covering set for the union of Graphiti + Zep + Mem0 + GraphRAG + Cognee. Fewer primitives (e.g., only Mem0's "fact") sacrifice graph reasoning; more (e.g., Cognee's open-ended DataPoint tree) sacrifice interoperability.

---

## 4. Two-model extraction/verification

**Hot path (Gemma-3 4B, local via Candle):** chunk → NER → relation extraction → produce candidate DataPoints under GBNF grammar constraint. Runs at ingest, ≤100 ms per chunk on a consumer GPU. Entity-resolution confidence may be low; that's OK.

**Cold path (Gemma-3 27B local, or Claude/GPT-4o cloud):** verifier. Runs on a Moon queue subscription with back-pressure. Does entity resolution against existing graph (via vector + BM25 + graph-BFS RRF fusion), detects contradictions, promotes confidence. Writes back via MVCC updates.

**Why two models:** latency at ingest (4B is fast) separated from correctness (27B or cloud is accurate). Graphiti runs one model synchronously and pays both costs on every write. Mem0 uses a single LLM and struggles with entity resolution F1. The two-model split is the architectural answer.

---

## 5. Bi-temporal graph via Moon MVCC

Graphiti's bi-temporal model is implemented natively: Lunaris doesn't maintain separate `valid_at/invalid_at` columns — it uses Moon's built-in `BiTemporal` row metadata. Edge invalidation on contradiction is a simple `UPDATE SET valid_to = new_fact.valid_from`. Querying "what did we know at T" is `AS OF T`.

---

## 6. Consolidation primitive (ACT-R)

A background worker computes, per memory `m`, the ACT-R base-level activation:

```
B_m = ln( Σ_{j=1..n} τ_j^(−d) )       d ≈ 0.5
```

with Petrov's 2006 hybrid approximation (exact over k most-recent + steady-state over the tail). `B_m` is used as a multiplicative boost on retrieval scores and as the decision variable for `promote(episode→fact)` / `forget` at thresholds `τ_promote` / `τ_forget`. This gives us **principled decay with theoretical grounding** rather than hand-tuned half-lives.

---

## 7. Temporal validator

Before a new Fact is written:
- Assert `valid_from < valid_to`.
- Probe existing facts on same `(subject, predicate, object)` for contradiction by overlap.
- If overlap found with a contradictory object, flag the write for verifier attention and attach a `needs_review=true` marker.

This prevents the extractor from silently stamping wrong valid_times — a failure mode observed in Graphiti at scale.

---

## 8. Degraded retrieval mode

If the graph/verifier queue is lagging (observable via queue depth metric), retrievers transparently fall back to HNSW-only mode. The client sees a `degraded=true` field in results but receives useful output. This is the **Jepsen-style liveness-over-completeness** answer: memory systems must not block the agent loop.

---

## 9. StoragePort abstraction

One trait, minimal surface: atomic multi-key write, vector search with filter, graph traversal, MVCC snapshot read, queue publish/subscribe. Two canonical implementations: `MoonStorage` and `PostgresStorage` (Postgres + pgvector + AGE). Third-party backends possible. No recipes in the core; the core is 100% port-agnostic.

---

## 10. Recipes library

Packaged separately as `lunaris-recipes`: opinionated starter pipelines for common scenarios. This is where our taste lives. Ten canonical recipes: `ChatAgentMemory`, `DocumentKnowledgeBase`, `CustomerSupportHistory`, `ResearchPaperCorpus`, `CodeRepoMemory`, `MeetingNotesMemory`, `SlackArchive`, `EmailThreading`, `TimelineReconstruction`, `MultiTurnConversation`.

---

## 11. Local-first default

Default stack: **Gemma-3 4B** (extractor) + **EmbeddingGemma 768d** + **bge-reranker-v2-m3** + **Moon-embed**. Runs entirely on a single developer laptop with a 16 GB GPU. Cloud models are explicit opt-ins.

---

## 12. Theoretical grounding

- **Bi-temporal KG**: Graphiti (arXiv 2501.13956), XTDB, SQL:2011 PERIOD.
- **ECL pipeline shape**: Cognee.
- **Fact reification**: Zep, Mem0.
- **Consolidation**: Anderson & Lebiere ACT-R, Petrov 2006.
- **Communities**: Microsoft GraphRAG, Traag et al. Leiden.
- **Self-editing blocks (optional)**: Letta MemGPT (offered as a recipe, not a core primitive).
- **Benchmarks**: LoCoMo (arXiv 2402.17753), LongMemEval (arXiv 2410.10813).

---

## 13. Open questions

- Is the 4B model's entity-resolution F1 ceiling acceptable for production use, or do we need to ship a small fine-tuned variant?
- Should consolidation be user-triggered or fully automatic? Default: automatic with a kill switch.
- How do we surface `degraded=true` in every SDK idiomatically without making the normal path heavier?

---

## 14. Risks

| Risk | Mitigation |
|---|---|
| Entity resolution F1 ceiling on 4B models | Verifier cold-path with 27B/cloud model; ship fine-tune recipe |
| Consolidation correctness — dropping wrong facts | Soft-delete by default; `forget` requires `--hard` flag; ACT-R below threshold is "archived" not "deleted" |
| Lock-in to Moon | StoragePort + PostgresStorage implementation from day one |
| Recipes drift out of sync with core | Recipes in monorepo, CI matrix runs recipes on each core change |

---

## 15. Acceptance criteria

- LongMemEval J-score ≥ 72 on default stack.
- Retrieval p50 latency ≤ 25 ms on 1M-fact corpus.
- Entity resolution F1 ≥ 0.80 on a held-out benchmark (internal + a public set).
- Memory footprint ≤ 2 GB for 1M facts + embeddings (at 4-bit via Moon).

---

## 16. Success metrics (post-GA)

- Adoption: 10,000+ weekly PyPI downloads within 6 months of GA.
- Quality: outperforms Graphiti and Mem0 on LongMemEval by ≥ 5 points.
- Portability: both storage backends (Moon, Postgres) used in production by external teams.
- Ecosystem: at least 3 third-party recipes contributed.
