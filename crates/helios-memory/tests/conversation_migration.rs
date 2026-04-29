//! Phase 17b Task 1 — ConversationId migration tests.
//!
//! These tests exercise the conversation-scoped API introduced by ADR-0003a.
//! They prove:
//!
//! 1. **Success Criterion 3:** scratchpad data persists across sessions
//!    that share the same `ConversationId`.
//! 2. The new API works without invoking any bridge.
//!
//! Gated behind `dev-no-lunaris` because `InMemoryPort` is the test-friendly
//! impl and it requires that feature.

#![cfg(feature = "dev-no-lunaris")]

use helios_core::id::{ConversationId, SessionId};
use helios_core::traits::MemoryPort;
use helios_memory::InMemoryPort;

// ── Success Criterion 3: scratchpad persists across sessions ────────────

#[tokio::test]
async fn test_scratchpad_persists_across_sessions_in_conversation() {
    // 1. Create a shared ConversationId and port.
    let conv_id = ConversationId::new();
    let port = InMemoryPort::new();

    // 2. Session 1 writes to the scratchpad via the new API.
    let _session_1 = SessionId::new();
    let sp1 = port.scratchpad_by_conversation(conv_id);
    sp1.write("notes.md", "hello from session 1")
        .await
        .expect("write in session 1");
    // "Close" session 1 — drop the scratchpad handle.
    drop(sp1);

    // 3. Session 2 (different SessionId, SAME ConversationId) reads.
    let session_2 = SessionId::new();
    assert_ne!(_session_1, session_2, "sessions must be distinct");
    let sp2 = port.scratchpad_by_conversation(conv_id);
    let content = sp2.read("notes.md").await.expect("read in session 2");
    assert_eq!(
        content,
        Some("hello from session 1".to_string()),
        "scratchpad must persist across sessions sharing a ConversationId"
    );
}

#[tokio::test]
async fn test_scratchpad_edit_persists_across_sessions() {
    let conv_id = ConversationId::new();
    let port = InMemoryPort::new();

    // Session 1: write then edit.
    let sp1 = port.scratchpad_by_conversation(conv_id);
    sp1.write("src/main.rs", "fn main() { hello() }")
        .await
        .expect("write");
    sp1.edit("src/main.rs", "hello()", "world()", false)
        .await
        .expect("edit");
    drop(sp1);

    // Session 2: verify the edit landed.
    let sp2 = port.scratchpad_by_conversation(conv_id);
    let content = sp2
        .read("src/main.rs")
        .await
        .expect("read")
        .expect("should exist");
    assert_eq!(content, "fn main() { world() }");
}

#[tokio::test]
async fn test_scratchpad_ls_persists_across_sessions() {
    let conv_id = ConversationId::new();
    let port = InMemoryPort::new();

    let sp1 = port.scratchpad_by_conversation(conv_id);
    sp1.write("a.rs", "1").await.expect("write a");
    sp1.write("b.rs", "2").await.expect("write b");
    drop(sp1);

    let sp2 = port.scratchpad_by_conversation(conv_id);
    let paths = sp2.ls(None).await.expect("ls");
    assert_eq!(paths.len(), 2, "both files must be visible: {paths:?}");
    assert!(paths.contains(&"a.rs".to_string()));
    assert!(paths.contains(&"b.rs".to_string()));
}

#[tokio::test]
async fn test_different_conversations_are_isolated() {
    let port = InMemoryPort::new();
    let conv_a = ConversationId::new();
    let conv_b = ConversationId::new();

    // Write to conversation A.
    let sp_a = port.scratchpad_by_conversation(conv_a);
    sp_a.write("secret.txt", "A-only").await.expect("write A");

    // Conversation B must NOT see A's data.
    let sp_b = port.scratchpad_by_conversation(conv_b);
    let got = sp_b.read("secret.txt").await.expect("read B");
    assert_eq!(
        got, None,
        "conversation B must not see conversation A's scratchpad data"
    );
}

// ── New API works without bridge ────────────────────────────────────────

#[tokio::test]
async fn test_new_api_does_not_use_bridge() {
    // Create a ConversationId directly — no bridge involved.
    let conv_id = ConversationId::new();
    let port = InMemoryPort::new();

    let sp = port.scratchpad_by_conversation(conv_id);
    sp.write("direct.md", "no bridge needed")
        .await
        .expect("write via new API");

    let content = sp.read("direct.md").await.expect("read via new API");
    assert_eq!(
        content,
        Some("no bridge needed".to_string()),
        "new API must work without any bridge call"
    );
}

#[tokio::test]
async fn test_grep_persists_across_sessions() {
    let conv_id = ConversationId::new();
    let port = InMemoryPort::new();

    let sp1 = port.scratchpad_by_conversation(conv_id);
    sp1.write("code.rs", "fn important_function() {}")
        .await
        .expect("write");
    drop(sp1);

    let sp2 = port.scratchpad_by_conversation(conv_id);
    let hits = sp2.grep("important", 10).await.expect("grep");
    assert_eq!(hits.len(), 1, "grep must find content from session 1");
    assert_eq!(hits[0].path, "code.rs");
}
