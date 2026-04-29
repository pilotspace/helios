//! EVAL-03 / ROADMAP Phase 7 SC 3 — session-isolation proof.
//!
//! Two serial `SessionScopedMemory` instances wrap a single shared
//! `InMemoryPort` (helios-memory dev-no-lunaris feature). Task A projects a
//! marker episode; task B's recall must return zero hits containing task A's
//! marker string.

use std::sync::Arc;

use helios_core::event::AgentEvent;
use helios_core::id::SessionId;
use helios_core::memory::RecallQuery;
use helios_core::traits::MemoryPort;
use helios_eval::session_scope::SessionScopedMemory;
use helios_memory::InMemoryPort;

#[tokio::test]
async fn test_session_isolation_in_eval() {
    let inner = Arc::new(InMemoryPort::new());
    let sid_a = SessionId::new();
    let sid_b = SessionId::new();

    // Task A: project a distinctive marker.
    let scope_a = SessionScopedMemory::new(inner.clone(), sid_a);
    let ev_a = AgentEvent::UserPrompt {
        text: "TASK_A_MARKER".into(),
    };
    let cid_a = helios_core::id::ConversationId::new_single_session();
    scope_a
        .project_by_conversation(sid_a, cid_a, &ev_a)
        .await
        .expect("project A");

    // Task B: project its own marker.
    let scope_b = SessionScopedMemory::new(inner.clone(), sid_b);
    let ev_b = AgentEvent::UserPrompt {
        text: "TASK_B_MARKER".into(),
    };
    let cid_b = helios_core::id::ConversationId::new_single_session();
    scope_b
        .project_by_conversation(sid_b, cid_b, &ev_b)
        .await
        .expect("project B");

    // Task B recall for task A's marker string must return zero hits that
    // render the A marker — session scope prevents cross-task leakage.
    let q = RecallQuery {
        session_id: sid_b,
        query: "TASK_A_MARKER".into(),
        top_k: 10,
        filter: None,
        as_of: None,
        conversation_id: None,
    };
    let hits = scope_b.recall(q).await.expect("recall B");
    for h in &hits {
        let rendered = serde_json::to_string(h).unwrap_or_default();
        assert!(
            !rendered.contains("TASK_A_MARKER"),
            "Session isolation violated: task B recall surfaced task A marker: {rendered}"
        );
    }
}
