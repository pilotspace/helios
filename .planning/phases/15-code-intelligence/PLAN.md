# Phase 15 — Code Intelligence

**Milestone:** v1.1 (demoted from v1.0 on 2026-04-29)
**Depends on:** Phase 14b (full `ArtifactStore` + `DiffPlan` with `ast_block_tag` stub)
**Requirements:** CI-01, CI-02, CI-03, CI-04, CI-05, CI-06, CI-07

---

## Goal

Ship `crates/helios-treesitter/` — an in-process, deterministic code-intelligence
facade that registers parsers for 10 languages + a Markdown text-tree. Consumers
get: symbol outlines (file navigation, retrieval chunking), in-file go-to-definition,
semantic AST chunks (reduced wasted tokens for agent Grep/Read), and AST-aware diff
hunks that fill the `ast_block_tag` stub already present in `helios-vcs::DiffPlan`.

No LSP. No cross-file resolution. No syntax highlighting (Monaco owns that). This is
tree-sitter only, v1.1 scope, fidelity upgrade over the line-diff shipped in v1.0.

**Language list:** Blueprint §10 is authoritative — 10 languages are Rust, TypeScript/TSX,
JavaScript/JSX, Python, Go, Java, C/C++, Ruby, Swift, Kotlin. Markdown is a "+" text-tree
(not counted in the 10). The task brief's default omitted Swift and Kotlin and counted
Markdown as a slot — overridden by blueprint.

---

## Crate / Module Layout

**New crate:** `crates/helios-treesitter/`

Reason to be its own crate (not a module inside `helios-tools` or `helios-vcs`):
- Binary-size impact of 11 grammar bundles should be opt-out at the *crate* level,
  not the module level; downstream binaries that don't do code-intel pay nothing.
- `helios-vcs` is a pure VCS concern; mixing AST here would break layer discipline.
- `helios-tools` (IO + tool dispatch) and `helios-memory` (recipe write) each consume
  this crate — a shared dependency at a lower layer avoids a circular dep.

```
crates/helios-treesitter/
├── Cargo.toml          # feature flags per language (see DECISION-1)
├── src/
│   ├── lib.rs          # re-exports, LanguagePlugin trait, ParserRegistry
│   ├── error.rs        # TsError enum, TsResult alias
│   ├── types.rs        # SymbolNode, Outline, Chunk, Definition, AstDiff, LanguageId
│   ├── registry.rs     # ParserRegistry: register/lookup/parse + plaintext fallback
│   ├── cache.rs        # DiskCache keyed by BLAKE3(content); LRU-eviction at 100 MB
│   ├── lang/
│   │   ├── mod.rs
│   │   ├── rust.rs
│   │   ├── typescript.rs   # handles TSX via second grammar
│   │   ├── javascript.rs   # handles JSX
│   │   ├── python.rs
│   │   ├── go.rs
│   │   ├── java.rs
│   │   ├── c.rs            # C + C++ share a plugin struct
│   │   ├── ruby.rs
│   │   ├── swift.rs
│   │   ├── kotlin.rs
│   │   └── markdown.rs     # text-tree: headings → sections
│   └── vcs_bridge.rs   # fill_ast_tags(diff_plan, registry) — populates DiffPlan stub
```

**`LanguagePlugin` trait** (from blueprint §10, quoted verbatim — do not redesign):

```rust
pub trait LanguagePlugin: Send + Sync + 'static {
    fn id(&self) -> LanguageId;
    fn parse(&self, src: &str) -> Tree;
    fn outline(&self, tree: &Tree, src: &str) -> Outline;
    fn definitions_in_file(&self, tree: &Tree, src: &str) -> Vec<Definition>;
    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk>;
    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff;
}
```

`#![forbid(unsafe_code)]` — the `tree-sitter` Rust crate exposes a fully safe public
API (`Parser::new`, `parser.parse`, `Tree::root_node`, `Node` accessors). Grammar
crates compile C parsers via `build.rs`, which is C-compilation overhead, not Rust
`unsafe` blocks; it does not trigger the lint. Consumers of `helios-treesitter` write
zero `unsafe` code. If T1 empirically shows a required `unsafe {}` in this crate's
source, downgrade to `deny` and document the exception per CLAUDE.md.

---

## Task Breakdown

### T1 — Crate scaffold + trait surface + Markdown text-tree (Deliverable: buildable crate, Markdown plugin working)
- Cargo.toml with all 11 feature flags; `tree-sitter = "0.26"` + `tree-sitter-markdown = "0.7"`
- `error.rs`, `types.rs`, `lib.rs`, `registry.rs` (plaintext fallback path)
- `lang/markdown.rs`: heading hierarchy as SymbolNode tree; semantic chunks at heading
  boundaries; diff identifies renamed/moved headings as structural hunks
- `cache.rs` skeleton (disk path only; full LRU in T2)
- **Tests:** ≥4 — LanguageId roundtrip, Markdown outline headings-3-deep, Markdown
  chunk boundary on H2, plaintext fallback returns `language: "plaintext"`
- **~LOC:** 400

### T2 — Disk cache (BLAKE3 content hash, LRU 100 MB eviction)
- `cache.rs` full implementation: serialize/deserialize `Tree` via node S-expression
  round-trip (tree-sitter exposes `to_sexp()`; re-parse from sexp is cheaper than
  disk read of full file for warm hits); keyed by BLAKE3(file bytes)
- Invalidation: mtime change OR hash mismatch → evict; on artifact write event
  (hook into `helios-vcs::GixArtifactStore::commit_artifact`) → invalidate by
  artifact_id prefix
- LRU eviction: `lru` crate (size-aware, 100 MB cap)
- Cache root: `<project>/.helios/.cache/treesitter/`
- **Tests:** ≥4 — cache hit returns same tree, mtime invalidation, size-eviction at cap,
  artifact write invalidation
- **~LOC:** 250

### T3 — Language plugins: Rust + TypeScript/TSX + JavaScript/JSX
- `lang/rust.rs`: outline = `fn`, `pub fn`, `impl`, `struct`, `enum`, `trait`,
  `type`, `const`, `mod`; definitions via `identifier` at `function_item` / `struct_item`
- `lang/typescript.rs`: outline = `function_declaration`, `class_declaration`,
  `interface_declaration`, `type_alias_declaration`, `enum_declaration`,
  `method_definition`; TSX via second grammar (`tree-sitter-typescript` ships both)
- `lang/javascript.rs`: `function_declaration`, `arrow_function`, `class_declaration`,
  `method_definition`; JSX inline
- `Cargo.toml` features: `lang-rust`, `lang-typescript`, `lang-javascript`
- **Tests:** ≥2 per language (outline + chunk) × 3 = ≥6 tests
- **~LOC:** 350

### T4 — Language plugins: Python + Go + Java
- `lang/python.rs`: `function_definition`, `class_definition`, `decorated_definition`
- `lang/go.rs`: `function_declaration`, `method_declaration`, `type_declaration`,
  `interface_type`
- `lang/java.rs`: `class_declaration`, `interface_declaration`, `method_declaration`,
  `constructor_declaration`
- `Cargo.toml` features: `lang-python`, `lang-go`, `lang-java`
- **Tests:** ≥6 (2 per language)
- **~LOC:** 300

### T5 — Language plugins: C/C++ + Ruby + Swift + Kotlin
- `lang/c.rs`: `function_definition`, `struct_specifier`, `typedef_declaration` (C);
  `function_definition`, `class_specifier`, `template_declaration` (C++)
- `lang/ruby.rs`: `method`, `singleton_method`, `class`, `module`
- `lang/swift.rs`: `function_declaration`, `class_declaration`, `protocol_declaration`,
  `struct_declaration`
- `lang/kotlin.rs`: uses `tree-sitter-kotlin = "0.3"` (latest stable); `function_declaration`,
  `class_declaration`, `object_declaration`, `interface_declaration`
- `Cargo.toml` features: `lang-c`, `lang-cpp`, `lang-ruby`, `lang-swift`, `lang-kotlin`
- **Tests:** ≥8 (2 per plugin, C and C++ share one plugin struct)
- **~LOC:** 400

### T6 — Symbol outline API + `helios-tools` integration (file_outline tool)
- `ParserRegistry::outline(path, content) -> TsResult<Outline>` public API (async
  wrapper; parse is CPU-bound so spawned via `tokio::task::spawn_blocking`)
- `ParserRegistry::defn_at(path, content, byte_offset) -> TsResult<Option<Range>>`
- Register new `FileOutline` tool in `helios-tools` ToolRegistry: input `{path}`,
  output `{language, symbols: Vec<SymbolNode>}`; calls `ParserRegistry::outline`
- **Tests:** ≥4 — outline round-trip for Rust file, defn_at inside/outside function
  body, FileOutline tool JSON schema validation, spawn_blocking does not block reactor
- **~LOC:** 250

### T7 — Semantic chunking + `helios-memory` ProjectKnowledge integration
- `ParserRegistry::chunks(path, content, target_tokens: usize) -> TsResult<Vec<Chunk>>`
  where Chunk = `{language, symbol_path, content, byte_range, token_estimate}`
- Wire into `ProjectKnowledge` recipe: when indexing a code file, use
  `ParserRegistry::chunks` instead of line-window slicing; plaintext fallback is
  unchanged
- Token estimate: `content.len() / 4` (conservative; no tokenizer dep in this crate)
- **Tests:** ≥4 — chunks don't split mid-function (Rust), chunk at heading boundary
  (Markdown), token estimate within 20% of actual, plaintext fallback produces
  non-empty chunks
- **~LOC:** 200

### T8 — AST-aware diff: fill `DiffPlan::ast_block_tag` stub in `helios-vcs`
- `vcs_bridge.rs` exports `fill_ast_tags(plan: &mut DiffPlan, registry: &ParserRegistry)`
- For each hunk in `DiffPlan`: if both versions parse in the same language, attach
  the AST node kind + symbol path containing the hunk start line as `ast_block_tag`
  (e.g., `"fn process_events"`); hunks spanning multiple AST nodes get
  `ast_block_tag: "mixed"` with a `containing_symbols` vec
- `helios-vcs` gets a new optional dep `helios-treesitter` (feature `ast-diff`); the
  stub field populates only when `fill_ast_tags` is called post-diff
- Update `xtask/src/check_layers.rs` to permit `helios-vcs → helios-treesitter` under
  the `ast-diff` feature; run `cargo xtask check-layers` green before merging T8
- **Tests:** ≥5 — Rust: renamed function → one structural hunk tagged `fn_item`;
  Python: moved method → tagged `function_definition`; cross-language (TS→JS)
  → no tag (plaintext fallback); Markdown: renamed heading → structural hunk;
  mixed hunk spanning two fns → `ast_block_tag: "mixed"`
- **~LOC:** 300

### T9 — Performance gates + acceptance test sweep
- Benchmark (`criterion`): `ParserRegistry::outline` for a 1 000-line Rust file
  ≤ 15 ms p50 uncached, cache hit ≤ 1 ms
- Cache hit ratio test: simulate 50-edit session on a single file, verify ≥ 0.9
  hit ratio
- Integration test: open a real workspace fixture, call `outline` + `chunks` across
  all 10 languages, verify no panics and ≥ 1 symbol per file
- Property test (`proptest`): random UTF-8 strings fed to each plugin — must not
  panic, must return `Ok` or `Err(TsError::ParseFailed)`, never `unwrap`
- **Tests:** ≥6 across the above
- **~LOC:** 200

---

## Dependencies

| Crate | Latest stable | MSRV note | Rationale |
|-------|--------------|-----------|-----------|
| `tree-sitter` | 0.26.8 | MSRV check required at cargo add | Core parser runtime |
| `tree-sitter-rust` | 0.24.2 | ok (ships with tree-sitter 0.24+ compat) | Rust grammar |
| `tree-sitter-typescript` | 0.23.2 | ok | TS + TSX grammars (bundled) |
| `tree-sitter-javascript` | 0.25.0 | ok | JS + JSX |
| `tree-sitter-python` | 0.25.0 | ok | Python |
| `tree-sitter-go` | 0.25.0 | ok | Go |
| `tree-sitter-java` | 0.23.5 | ok | Java |
| `tree-sitter-c` | 0.24.2 | ok | C |
| `tree-sitter-cpp` | 0.23.4 | ok | C++ |
| `tree-sitter-ruby` | 0.23.1 | ok | Ruby |
| `tree-sitter-swift` | 0.7.1 | **verify at T1** — swift grammar lags releases | Swift |
| `tree-sitter-kotlin` | 0.3.8 | **verify at T1** — multiple forks on crates.io; confirm `tree-sitter-kotlin` (not `-ng`, `-codanna`, etc.) builds under MSRV 1.94 | Kotlin |
| `tree-sitter-markdown` | 0.7.1 | ok | Markdown text-tree |
| `blake3` | latest | 1.94 compatible | Fast content hash for cache keys |
| `lru` | latest | 1.94 compatible | Size-aware LRU eviction |
| `serde` + `serde_json` | latest | already in workspace | Cache serialization |

**MSRV action:** Run `cargo add tree-sitter tree-sitter-kotlin tree-sitter-swift` in
a scratch workspace under `rustc 1.94` at the start of T1. If either grammar fails,
flag in the Risk section and evaluate `tree-sitter-kotlin-ng` (1.1.0) or the swift
alternative (`devgen-tree-sitter-swift 0.21.0`) as substitutes.

---

## Decisions Required

### DECISION-1 — Default features: all-10 vs top-3 opt-in (PROMINENT)

**Context:** Grammar crates compile C parsers via `build.rs`. Shipping all 10 by
default adds ~25–35 MB to the binary and ~60 s to cold `cargo build`.

| Option | Default features | Binary delta | Cold build delta | User experience |
|--------|-----------------|-------------|-----------------|-----------------|
| **A — All-10 default** | All 10 langs + Markdown | +30 MB | +60 s | "Open any project, it just works." |
| **B — Top-3 default** (Rust, TS, Python) | 3 langs + Markdown | +9 MB | +20 s | User must rebuild to get Go/Java/Swift/Kotlin |
| **C — None by default** | Markdown only | +2 MB | +5 s | Fully opt-in; breaks the "just works" promise |

**Recommendation: Option A.** Helios Studio is a desktop app, not a CLI tool
distributed as a musl binary. The +30 MB cost is invisible to the user (Tauri
already ships a multi-hundred-MB bundle). Option B forces users with Java/Go
projects to discover a feature-flag they've never heard of. The wedge value
("agent understands your code") breaks silently without the right grammar.

Distributors building CI tooling (size-sensitive) can use `--no-default-features
--features lang-rust,lang-python` — explicitly document this in the crate README.

**Action required:** Confirm Option A before T3 starts. If rejected, the task
breakdown is unchanged (features still compiled per-lang), but `Cargo.toml`
defaults change.

### DECISION-2 — Kotlin grammar fork

Three Kotlin grammars exist on crates.io (`tree-sitter-kotlin` 0.3.8,
`tree-sitter-kotlin-ng` 1.1.0, `tree-sitter-kotlin-codanna` 0.3.9).
Use the canonical `tree-sitter-kotlin` 0.3.8 unless T1 MSRV verification fails,
then evaluate `tree-sitter-kotlin-ng` (more active fork). Record choice in
`Cargo.toml` comment.

### DECISION-3 — Cache serialization format for `Tree`

Option A: store tree-sitter S-expression (`tree.root_node().to_sexp()`) and re-parse
from sexp on hit. Risk: sexp is often larger than source; some grammars (C/C++ macros)
don't round-trip cleanly; re-parse from sexp is not measurably faster than from source.
Option B: cache the **derived outputs** (serialized `Outline` + `Vec<Chunk>`) keyed
by BLAKE3(source bytes) — simpler, always correct, avoids re-parse on hit entirely.
File bytes stored separately for diff only. This is the standard pattern in
content-addressed systems.
Option C: custom binary AST format — complex, fragile against tree-sitter version bumps.

**Recommendation: Option B.** Cache `Outline` + `Vec<Chunk>` via `serde_json` keyed
by BLAKE3(file bytes). Cache hit returns deserialized structs in <1 ms; no re-parse.
On cache miss, parse live and write serialized output. Diff always re-parses from source
(both versions available at diff time). Simpler than Option A and no grammar-specific
round-trip edge cases.

---

## Test Strategy (Red/Green TDD per task)

Each task follows the standard red/green cycle:

1. Write failing test stubs (`#[ignore]` removed one by one during the task)
2. Implement the minimum code to make tests green
3. Refactor + ensure `cargo clippy -p helios-treesitter -- -D warnings` passes

**Minimum test counts per module (CLAUDE.md rule — ≥3 per module):**

| Module | Min tests |
|--------|-----------|
| `error.rs` | 3 (Display, From conversions, source chain) |
| `types.rs` | 3 (SymbolNode hierarchy, Chunk token estimate, AstDiff structural/mixed) |
| `registry.rs` | 3 (register/lookup, plaintext fallback, unknown extension fallback) |
| `cache.rs` | 4 (hit, mtime invalidation, LRU eviction, artifact write invalidation) |
| `lang/markdown.rs` | 4 (see T1) |
| `lang/rust.rs` + typescript + javascript | ≥2 each |
| `lang/python.rs` + go + java | ≥2 each |
| `lang/c.rs` + ruby + swift + kotlin | ≥2 each |
| `vcs_bridge.rs` | 5 (see T8) |
| Benchmarks (`benches/`) | outline-cold, outline-warm, chunk-large-file |
| Property tests (`proptest`) | all 11 plugins: random UTF-8 → no panic |

**No `.unwrap()` in lib code.** Tests may use `.expect("reason")`.

---

## Integration Points

| Consumer | Integration | Call site |
|----------|-------------|-----------|
| `helios-tools` | `FileOutline` tool → `ParserRegistry::outline` | T6 |
| `helios-memory::recipes::ProjectKnowledge` | Replace line-window chunker with `ParserRegistry::chunks` | T7 |
| `helios-vcs::DiffPlan` | `fill_ast_tags` populates `ast_block_tag` stub | T8 |
| Studio FileTreePanel | (UI only, no Rust change) Calls existing `file_outline` IPC added in T6 | v1.1 UI work |
| Artifact pane (code renderer) | (UI only) Calls `file_outline` to render symbol breadcrumb + Monaco jump | v1.1 UI work |

The `ParserRegistry` is constructed once in `AppState` (Tauri backend) and shared as
`Arc<ParserRegistry>` — consistent with existing service pattern in `studio/src-tauri/`.

---

## Out of Scope

- **LSP integration** (blueprint §10 explicitly defers to v1.x)
- **Cross-file go-to-def** (blueprint says in-file only; cross-file requires a project-wide
  symbol index — v1.2+ scope)
- **Syntax highlighting** (Monaco handles this; tree-sitter Highlight API not wired)
- **Languages beyond top-10 + Markdown** (plaintext fallback covers them)
- **Query API / tree-sitter predicates** (only `outline`, `chunks`, `defn_at`, `diff`
  exposed; raw `Query` is internal)
- **Incremental re-parse** (tree-sitter supports it; not wired in v1.1 — cache at
  file-hash level is sufficient)
- **Studio UI changes** (file-tree symbol breadcrumb, artifact pane outline panel) —
  tracked as v1.1 UI follow-on, not a Phase 15 deliverable

---

## Acceptance / Ship Criteria

Directly maps to ROADMAP.md Phase 15 success criteria:

1. `crates/helios-treesitter/` registers parsers for Rust, TypeScript/TSX,
   JavaScript/JSX, Python, Go, Java, C/C++, Ruby, Swift, Kotlin (10 langs) + Markdown
   text-tree; parser registration is feature-gated per language
2. `outline(file) → Vec<SymbolNode>` returns hierarchical outline (functions, types,
   methods); `chunks(file, target_tokens)` splits by AST nodes; `defn_at(file, position)
   → Option<Range>` resolves in-file declarations
3. `fill_ast_tags` augments `DiffPlan` line hunks with AST-block tags; per-hunk accept
   in the artifact pane (ART-10) respects function/class/heading boundaries; verified
   by tests on each supported language
4. Parsed AST cache at `<project>/.helios/.cache/treesitter/` keyed by file hash;
   cache hit ratio ≥ 0.9 on a typical edit session; LRU eviction at 100 MB
5. `cargo test -p helios-treesitter --all-features` passes with ≥2 tests per language
   (outline + chunk) plus AST-diff cross-language tests; total ≥ 43 tests
   (3 base modules × 3 + cache 4 + markdown 4 + 10 lang plugins × 2 + vcs_bridge 5 + T9 6)
6. `cargo clippy -p helios-treesitter -- -D warnings` passes
7. `cargo test -p helios-vcs --all-features` still passes (vcs_bridge integration)

---

## Estimated Effort

| Task | Engineer-days |
|------|--------------|
| T1 — Scaffold + Markdown text-tree | 1.0 |
| T2 — Disk cache (BLAKE3 + LRU) | 0.75 |
| T3 — Rust + TS + JS plugins | 1.0 |
| T4 — Python + Go + Java plugins | 0.75 |
| T5 — C/C++ + Ruby + Swift + Kotlin plugins | 1.0 |
| T6 — Symbol outline API + FileOutline tool | 0.75 |
| T7 — Semantic chunking + ProjectKnowledge wire | 0.75 |
| T8 — AST-aware diff (vcs_bridge) | 1.0 |
| T9 — Perf gates + property tests | 0.5 |
| **Total** | **7.5 engineer-days** |

---

## Risks

| # | Risk | Likelihood | Mitigation |
|---|------|-----------|-----------|
| R1 | `tree-sitter-swift` (0.7.1) or `tree-sitter-kotlin` (0.3.8) fails MSRV 1.94 check | Medium | T1 explicitly cargo-adds all grammars first; if either fails, evaluate forks (`devgen-tree-sitter-swift`, `tree-sitter-kotlin-ng`); document in Cargo.toml comment |
| R2 | Grammar crate minor version mismatch with `tree-sitter` 0.26 core | Medium | Pin core to 0.26.x in Cargo.toml; grammar crates must declare compat with 0.26 ABI; check `build.rs` of each grammar |
| R3 | `Outline`/`Chunk` cache format breaks on `helios-treesitter` version bump | Low | Cache entries are keyed by BLAKE3(source bytes); stale entries are never served if source changed; on crate upgrade, bump a `CACHE_VERSION` constant to force full eviction |
| R4 | `fill_ast_tags` performance: O(n_hunks × n_nodes) per diff | Medium | Pre-build a hunk-start-line → AST node map in O(n_nodes) before iterating hunks; benchmark in T9; ≤ 5 ms per diff on a 500-line file |
| R5 | `helios-vcs` optional dep on `helios-treesitter` creates layering violation | Low | `helios-treesitter` is a pure utility crate (no engine/memory/IO deps beyond disk cache); dep is feature-gated `ast-diff`; T8 updates `xtask/src/check_layers.rs` to allow this explicitly |
| R6 | `#![forbid(unsafe_code)]` conflicts with grammar FFI at consumer level | Low | The `tree-sitter` public API is fully safe; C compilation via `build.rs` is not Rust unsafe; empirically verified at T1 — if `cargo build` fails, downgrade to `deny` with documented exception |
