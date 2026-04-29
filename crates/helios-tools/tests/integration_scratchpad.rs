//! Live-Lunaris integration tests for the memory-first tool builtins.
//!
//! **Gated by `HELIOS_LUNARIS_INTEGRATION=1` + `MOON_URL` / `PG_URL`.**
//! All tests are `#[ignore]`-marked so `cargo test` (no `--ignored`) skips
//! them; `cargo test -- --ignored` runs them but early-returns when the env
//! gate is absent — developer laptops without a live Lunaris instance stay
//! green.
//!
//! Replicates Phase 2 `helios-memory/tests/integration_lunaris.rs` env-probe
//! shape (same `probe_backend(url_env)` helper) so a single env setup runs
//! both suites.
//!
//! ## Running
//!
//! ```bash
//! HELIOS_LUNARIS_INTEGRATION=1 MOON_URL=moon://127.0.0.1:6379 \
//!     cargo test -p helios-tools --test integration_scratchpad -- --ignored
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt;
use helios_core::event::AgentEvent;
use helios_core::id::SessionId;
use helios_core::permission::PermissionMode;
use helios_core::tool::{SessionSnapshot, ToolCtx, ToolEvent};
use helios_core::traits::{
    ApprovalPrompt, ApprovalResponse, CancellationToken, EventSink, MemoryPort, ScratchpadPort,
    Tool,
};
use helios_memory::{ConsolidatorConfig, LunarisPort, LunarisPortConfig};
use helios_tools::tools::{Edit, Grep, Read, Write};
use serde_json::json;

/// Early-return helper — mirrors Phase 2's `probe_backend`.
fn probe_backend(url_env: &str) -> Option<String> {
    if std::env::var("HELIOS_LUNARIS_INTEGRATION").ok().as_deref() != Some("1") {
        return None;
    }
    std::env::var(url_env).ok().filter(|u| !u.is_empty())
}

fn first_reachable_backend() -> Option<String> {
    for env in ["MOON_URL", "PG_URL"] {
        if let Some(url) = probe_backend(env) {
            return Some(url);
        }
    }
    None
}

struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

async fn try_build_port() -> Option<LunarisPort> {
    let url = first_reachable_backend()?;
    let lunaris = Arc::new(
        lunaris::Lunaris::open(&url)
            .await
            .expect("open lunaris against live backend"),
    );
    let sink: Arc<dyn EventSink> = Arc::new(NullSink);
    Some(LunarisPort::new(
        lunaris,
        LunarisPortConfig {
            reranker: None,
            consolidator: ConsolidatorConfig::AutoEnable,
            audit_recalls: false,
        },
        sink,
    ))
}

/// Wire a ToolCtx with a live scratchpad. No sandbox — memory-first tools
/// don't need it.
fn ctx_for(sid: SessionId, scratchpad: Arc<dyn ScratchpadPort>) -> ToolCtx {
    let session = SessionSnapshot {
        id: sid,
        cwd: std::path::PathBuf::from("/tmp/helios-scratchpad-integration"),
        permission_mode: PermissionMode::Default,
        depth: 0,
    };
    let mut ctx = ToolCtx::for_test(session, CancellationToken::new());
    ctx.scratchpad = Some(scratchpad);
    ctx
}

async fn drain_result(stream: futures::stream::BoxStream<'static, ToolEvent>) -> ToolEvent {
    let events: Vec<ToolEvent> = stream.collect().await;
    events
        .into_iter()
        .rev()
        .find(|e| matches!(e, ToolEvent::Finished { .. }))
        .expect("stream must yield Finished")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL or PG_URL"]
async fn test_scratchpad_read_write_edit_roundtrip_live_lunaris() {
    let Some(port) = try_build_port().await else {
        eprintln!("SKIP: no reachable backend (HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL/PG_URL)");
        return;
    };
    let sid = SessionId::new();
    let cid = helios_core::id::ConversationId::new_single_session();
    let sp: Arc<dyn ScratchpadPort> = port.scratchpad_by_conversation(cid);
    let ctx = ctx_for(sid, Arc::clone(&sp));

    // 1. Write "hello scratchpad"
    let write_ev = drain_result(
        Write
            .run(
                json!({"path": "notes.txt", "content": "hello scratchpad"}),
                ctx.clone(),
            )
            .await
            .expect("Write.run ok"),
    )
    .await;
    match write_ev {
        ToolEvent::Finished { result, .. } => {
            assert!(!result.is_error, "Write must succeed, got {result:?}");
        },
        other => panic!("expected Finished, got {other:?}"),
    }

    // 2. Read → must see the written content.
    let read_ev = drain_result(
        Read.run(json!({"path": "notes.txt"}), ctx.clone())
            .await
            .expect("Read.run ok"),
    )
    .await;
    match read_ev {
        ToolEvent::Finished { result, .. } => {
            assert!(!result.is_error, "Read must succeed, got {result:?}");
            let content = result.output["content"].as_str().unwrap_or_default();
            assert!(
                content.contains("hello scratchpad"),
                "Read output must carry written content, got {content:?}"
            );
        },
        other => panic!("expected Finished, got {other:?}"),
    }

    // 3. Edit: replace "scratchpad" with "lunaris".
    let edit_ev = drain_result(
        Edit.run(
            json!({
                "path": "notes.txt",
                "old_string": "scratchpad",
                "new_string": "lunaris",
            }),
            ctx.clone(),
        )
        .await
        .expect("Edit.run ok"),
    )
    .await;
    match edit_ev {
        ToolEvent::Finished { result, .. } => {
            assert!(!result.is_error, "Edit must succeed, got {result:?}");
        },
        other => panic!("expected Finished, got {other:?}"),
    }

    // 4. Read again → must see the edited content.
    let read2_ev = drain_result(
        Read.run(json!({"path": "notes.txt"}), ctx)
            .await
            .expect("Read.run ok"),
    )
    .await;
    match read2_ev {
        ToolEvent::Finished { result, .. } => {
            assert!(!result.is_error);
            let content = result.output["content"].as_str().unwrap_or_default();
            assert!(
                content.contains("hello lunaris"),
                "Edit must have rewritten content, got {content:?}"
            );
        },
        other => panic!("expected Finished, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL or PG_URL"]
async fn test_scratchpad_grep_live_lunaris() {
    let Some(port) = try_build_port().await else {
        eprintln!("SKIP: no reachable backend (HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL/PG_URL)");
        return;
    };
    let sid = SessionId::new();
    let cid = helios_core::id::ConversationId::new_single_session();
    let sp: Arc<dyn ScratchpadPort> = port.scratchpad_by_conversation(cid);
    let ctx = ctx_for(sid, Arc::clone(&sp));

    // Write 3 files with distinct content containing the word "TARGET".
    for (path, body) in [
        ("a.txt", "line TARGET alpha"),
        ("b.txt", "no match here"),
        ("c.txt", "beta TARGET gamma"),
    ] {
        let ev = drain_result(
            Write
                .run(json!({"path": path, "content": body}), ctx.clone())
                .await
                .expect("Write.run ok"),
        )
        .await;
        match ev {
            ToolEvent::Finished { result, .. } => {
                assert!(
                    !result.is_error,
                    "Write {path} must succeed, got {result:?}"
                );
            },
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    // Grep with path=None → memory-first scratchpad hybrid recall.
    let grep_ev = drain_result(
        Grep.run(json!({"pattern": "TARGET", "output_mode": "files"}), ctx)
            .await
            .expect("Grep.run ok"),
    )
    .await;
    match grep_ev {
        ToolEvent::Finished { result, .. } => {
            assert!(!result.is_error, "Grep must succeed, got {result:?}");
            let files = result.output["files"].as_array().expect("files array");
            let names: Vec<&str> = files.iter().filter_map(|v| v.as_str()).collect();
            // Hybrid recall may return varying top-k shapes; we assert that
            // at least one of the two matching paths is surfaced. This is a
            // lower-bound integration assertion appropriate for a live
            // hybrid-recall backend (deterministic exact-match is Phase 4
            // unit-test territory via MockScratchpadPort).
            assert!(
                names.iter().any(|n| *n == "a.txt" || *n == "c.txt"),
                "scratchpad grep must surface at least one matching path, got {names:?}"
            );
        },
        other => panic!("expected Finished, got {other:?}"),
    }
}
