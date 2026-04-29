#![cfg(any(test, feature = "testing"))]

//! Test-only canonical `StreamEvent` turn builders.
//!
//! Lives in `helios-core` so helios-core unit tests AND `helios-provider`'s
//! `MockModel` (Plan 03-01) can consume the same builders without crossing
//! the layered-architecture boundary. Gated behind
//! `#[cfg(any(test, feature = "testing"))]`; zero production-build cost.
//!
//! Per Phase 3 03-CONTEXT.md D-10 — `tool_use_turn` emits BOTH
//! `ContentBlockStart { block: ToolUse { id, name } }` AND a sibling
//! `ToolUseStart { index, tool_use_id, name }` so scripted `MockModel` turns
//! match the adapter-emitted shape that `saw_tool_use_block` (Phase 5
//! engine invariant from claude-code/query.ts:554-556) depends on.
//!
//! # Wire shape
//!
//! Each builder returns a `Vec<StreamEvent>` representing a single
//! complete turn, ordered as the wire would emit them:
//! `MessageStart → ContentBlockStart → <delta events> → ContentBlockStop →
//! MessageDelta { stop_reason, usage: None } → MessageStop`.
//! Usage is deliberately `None` — consumers that care about token
//! accounting should script it explicitly (D-11 locks usage as a
//! single-point authoritative value, not a test-helper concern).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::error::{HeliosError, HeliosResult, ToolError};
use crate::event::{AgentEvent, ContentBlockStart, StreamEvent};
use crate::id::{ConversationId, HlcStamp, MessageId, SessionId, ToolCallId};
use crate::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit};
use crate::model::StopReason;
use crate::traits::{MemoryPort, ScratchpadPort};

/// Name used by builders for the `MessageStart.model` field.
const TEST_MODEL_NAME: &str = "test-model";

/// Canonical 6-event text turn.
///
/// Sequence: `MessageStart → ContentBlockStart { Text } → TextDelta →
/// ContentBlockStop → MessageDelta { stop_reason: EndTurn } → MessageStop`.
///
/// Consumers (Plan 03-01 `MockModel::push_text_turn`, Phase 5 engine tests)
/// rely on this exact ordering.
#[must_use]
pub fn text_turn(text: &str) -> Vec<StreamEvent> {
    vec![
        StreamEvent::MessageStart {
            message_id: MessageId::new(),
            model: TEST_MODEL_NAME.to_owned(),
        },
        StreamEvent::ContentBlockStart {
            index: 0,
            block: ContentBlockStart::Text,
        },
        StreamEvent::TextDelta {
            index: 0,
            text: text.to_owned(),
        },
        StreamEvent::ContentBlockStop { index: 0 },
        StreamEvent::MessageDelta {
            stop_reason: Some(StopReason::EndTurn),
            usage: None,
        },
        StreamEvent::MessageStop,
    ]
}

/// Canonical tool-use turn per D-10.
///
/// Emits the `ContentBlockStart{ToolUse}` and sibling `ToolUseStart` pair
/// (mirroring Anthropic's two-event signal) so `MockModel` scripts match
/// the adapter-emitted shape Phase 5's engine expects.
///
/// Sequence (7 events): `MessageStart`, `ContentBlockStart{ToolUse{id, name}}`,
/// `ToolUseStart{index, tool_use_id: id, name}`, `InputJsonDelta{index, json}`,
/// `ContentBlockStop`, `MessageDelta{stop_reason: ToolUse}`, `MessageStop`.
///
/// # Parameters
/// - `id` — tool-call identifier (caller-supplied so engine tests can
///   correlate the call and its later `ToolResult`).
/// - `name` — tool name as the model requested it.
/// - `input_json` — serialized JSON fragment for the tool input. The
///   adapter emits this as a single `InputJsonDelta`; a multi-delta
///   variant is out of scope for v1.
#[must_use]
pub fn tool_use_turn(id: ToolCallId, name: &str, input_json: &str) -> Vec<StreamEvent> {
    vec![
        StreamEvent::MessageStart {
            message_id: MessageId::new(),
            model: TEST_MODEL_NAME.to_owned(),
        },
        StreamEvent::ContentBlockStart {
            index: 0,
            block: ContentBlockStart::ToolUse {
                id,
                name: name.to_owned(),
            },
        },
        StreamEvent::ToolUseStart {
            index: 0,
            tool_use_id: id,
            name: name.to_owned(),
        },
        StreamEvent::InputJsonDelta {
            index: 0,
            json: input_json.to_owned(),
        },
        StreamEvent::ContentBlockStop { index: 0 },
        StreamEvent::MessageDelta {
            stop_reason: Some(StopReason::ToolUse),
            usage: None,
        },
        StreamEvent::MessageStop,
    ]
}

/// Canonical Anthropic extended-thinking turn.
///
/// Sequence (6 events): `MessageStart → ContentBlockStart{Thinking} →
/// ThinkingDelta → ContentBlockStop → MessageDelta{stop_reason: EndTurn}
/// → MessageStop`.
#[must_use]
pub fn thinking_turn(text: &str) -> Vec<StreamEvent> {
    vec![
        StreamEvent::MessageStart {
            message_id: MessageId::new(),
            model: TEST_MODEL_NAME.to_owned(),
        },
        StreamEvent::ContentBlockStart {
            index: 0,
            block: ContentBlockStart::Thinking,
        },
        StreamEvent::ThinkingDelta {
            index: 0,
            text: text.to_owned(),
        },
        StreamEvent::ContentBlockStop { index: 0 },
        StreamEvent::MessageDelta {
            stop_reason: Some(StopReason::EndTurn),
            usage: None,
        },
        StreamEvent::MessageStop,
    ]
}

// --- MockScratchpadPort (Plan 04-00 Task 4) --------------------------------

/// Scripted reply for a single `ScratchpadPort` method call. The builder
/// pushes one reply per expected call; the mock pops them FIFO.
#[derive(Clone, Debug)]
pub enum ScriptedScratchpadReply {
    /// Reply for `read` — Ok branch.
    ReadOk(Option<String>),
    /// Reply for `read` — Err branch (mapped to `ToolError::MemoryError`).
    ReadErr(String),
    /// Reply for `write` — Ok branch.
    WriteOk(Lsn),
    /// Reply for `write` — Err branch.
    WriteErr(String),
    /// Reply for `edit` — Ok branch.
    EditOk(Lsn),
    /// Reply for `edit` — Err branch.
    EditErr(String),
    /// Reply for `grep` — Ok branch.
    GrepOk(Vec<ScratchpadHit>),
    /// Reply for `grep` — Err branch.
    GrepErr(String),
    /// Reply for `ls` — Ok branch.
    LsOk(Vec<String>),
    /// Reply for `ls` — Err branch.
    LsErr(String),
}

struct MockScratchpadState {
    scripts: VecDeque<ScriptedScratchpadReply>,
    call_count: u32,
    last_read: Option<String>,
    last_write: Option<(String, String)>,
    last_edit: Option<(String, String, String, bool)>,
    last_grep: Option<(String, usize)>,
    // Outer Option distinguishes "not called" from "called"; inner Option is
    // the `prefix: Option<&str>` arg. Three states are genuinely needed, so
    // `clippy::option_option` is silenced with justification here.
    #[allow(clippy::option_option)]
    last_ls: Option<Option<String>>,
}

/// `VecDeque`-scripted mock of [`ScratchpadPort`]. Mirrors the `MockModel`
/// pattern from `helios-provider::mock` (see Plan 04-00 PATTERNS §P4).
///
/// Scope-bound lock discipline per PATTERNS §S4: the internal `std::sync::Mutex`
/// guard is dropped before returning from every method, so
/// `await_holding_lock=deny` never trips.
#[derive(Clone)]
pub struct MockScratchpadPort {
    inner: Arc<Mutex<MockScratchpadState>>,
}

impl std::fmt::Debug for MockScratchpadPort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MockScratchpadPort")
            .field("call_count", &self.call_count())
            .finish()
    }
}

impl MockScratchpadPort {
    /// Builder entry-point.
    #[must_use]
    pub fn builder() -> MockScratchpadPortBuilder {
        MockScratchpadPortBuilder::default()
    }

    /// Total calls observed across all methods.
    #[must_use]
    pub fn call_count(&self) -> u32 {
        self.inner.lock().map(|g| g.call_count).unwrap_or(0)
    }

    /// Last `read` path.
    #[must_use]
    pub fn last_read_args(&self) -> Option<String> {
        self.inner.lock().ok().and_then(|g| g.last_read.clone())
    }

    /// Last `write` `(path, content)`.
    #[must_use]
    pub fn last_write_args(&self) -> Option<(String, String)> {
        self.inner.lock().ok().and_then(|g| g.last_write.clone())
    }

    /// Last `edit` `(path, old, new, replace_all)`.
    #[must_use]
    pub fn last_edit_args(&self) -> Option<(String, String, String, bool)> {
        self.inner.lock().ok().and_then(|g| g.last_edit.clone())
    }

    /// Last `grep` `(pattern, k)`.
    #[must_use]
    pub fn last_grep_args(&self) -> Option<(String, usize)> {
        self.inner.lock().ok().and_then(|g| g.last_grep.clone())
    }

    /// Last `ls` prefix (outer `Option` is "was called"; inner is the arg).
    #[must_use]
    #[allow(clippy::option_option)]
    pub fn last_ls_args(&self) -> Option<Option<String>> {
        self.inner.lock().ok().and_then(|g| g.last_ls.clone())
    }

    fn pop(&self) -> HeliosResult<ScriptedScratchpadReply> {
        // Scope-bound lock; drop BEFORE returning an await-able value.
        let mut g = self.inner.lock().map_err(|e| {
            HeliosError::Tool(ToolError::MemoryError(format!(
                "mock scratchpad mutex poisoned: {e}"
            )))
        })?;
        g.call_count += 1;
        g.scripts
            .pop_front()
            .ok_or_else(|| HeliosError::Tool(ToolError::MemoryError("no scripted response".into())))
    }
}

/// Builder for [`MockScratchpadPort`]. Pushes scripted replies in FIFO order
/// across every method (the mock does not partition by method — callers
/// push replies matching the expected method call order).
#[derive(Default)]
pub struct MockScratchpadPortBuilder {
    scripts: VecDeque<ScriptedScratchpadReply>,
}

impl MockScratchpadPortBuilder {
    /// Push a scripted reply for `read`.
    #[must_use]
    pub fn push_read(mut self, r: HeliosResult<Option<String>>) -> Self {
        self.scripts.push_back(match r {
            Ok(v) => ScriptedScratchpadReply::ReadOk(v),
            Err(e) => ScriptedScratchpadReply::ReadErr(e.to_string()),
        });
        self
    }

    /// Push a scripted reply for `write`.
    #[must_use]
    pub fn push_write(mut self, r: HeliosResult<Lsn>) -> Self {
        self.scripts.push_back(match r {
            Ok(lsn) => ScriptedScratchpadReply::WriteOk(lsn),
            Err(e) => ScriptedScratchpadReply::WriteErr(e.to_string()),
        });
        self
    }

    /// Push a scripted reply for `edit`.
    #[must_use]
    pub fn push_edit(mut self, r: HeliosResult<Lsn>) -> Self {
        self.scripts.push_back(match r {
            Ok(lsn) => ScriptedScratchpadReply::EditOk(lsn),
            Err(e) => ScriptedScratchpadReply::EditErr(e.to_string()),
        });
        self
    }

    /// Push a scripted reply for `grep`.
    #[must_use]
    pub fn push_grep(mut self, r: HeliosResult<Vec<ScratchpadHit>>) -> Self {
        self.scripts.push_back(match r {
            Ok(v) => ScriptedScratchpadReply::GrepOk(v),
            Err(e) => ScriptedScratchpadReply::GrepErr(e.to_string()),
        });
        self
    }

    /// Push a scripted reply for `ls`.
    #[must_use]
    pub fn push_ls(mut self, r: HeliosResult<Vec<String>>) -> Self {
        self.scripts.push_back(match r {
            Ok(v) => ScriptedScratchpadReply::LsOk(v),
            Err(e) => ScriptedScratchpadReply::LsErr(e.to_string()),
        });
        self
    }

    /// Finalize into a `MockScratchpadPort`.
    #[must_use]
    pub fn build(self) -> MockScratchpadPort {
        MockScratchpadPort {
            inner: Arc::new(Mutex::new(MockScratchpadState {
                scripts: self.scripts,
                call_count: 0,
                last_read: None,
                last_write: None,
                last_edit: None,
                last_grep: None,
                last_ls: None,
            })),
        }
    }
}

fn mem_err(msg: impl Into<String>) -> HeliosError {
    HeliosError::Tool(ToolError::MemoryError(msg.into()))
}

#[async_trait]
impl ScratchpadPort for MockScratchpadPort {
    async fn read(&self, path: &str) -> HeliosResult<Option<String>> {
        {
            let mut g = self
                .inner
                .lock()
                .map_err(|e| mem_err(format!("mock scratchpad mutex poisoned: {e}")))?;
            g.last_read = Some(path.to_owned());
        }
        match self.pop()? {
            ScriptedScratchpadReply::ReadOk(v) => Ok(v),
            ScriptedScratchpadReply::ReadErr(m) => Err(mem_err(m)),
            other => Err(mem_err(format!(
                "script mismatch: expected Read*, got {other:?}"
            ))),
        }
    }

    async fn write(&self, path: &str, content: &str) -> HeliosResult<Lsn> {
        {
            let mut g = self
                .inner
                .lock()
                .map_err(|e| mem_err(format!("mock scratchpad mutex poisoned: {e}")))?;
            g.last_write = Some((path.to_owned(), content.to_owned()));
        }
        match self.pop()? {
            ScriptedScratchpadReply::WriteOk(lsn) => Ok(lsn),
            ScriptedScratchpadReply::WriteErr(m) => Err(mem_err(m)),
            other => Err(mem_err(format!(
                "script mismatch: expected Write*, got {other:?}"
            ))),
        }
    }

    async fn edit(&self, path: &str, old: &str, new: &str, replace_all: bool) -> HeliosResult<Lsn> {
        {
            let mut g = self
                .inner
                .lock()
                .map_err(|e| mem_err(format!("mock scratchpad mutex poisoned: {e}")))?;
            g.last_edit = Some((path.to_owned(), old.to_owned(), new.to_owned(), replace_all));
        }
        match self.pop()? {
            ScriptedScratchpadReply::EditOk(lsn) => Ok(lsn),
            ScriptedScratchpadReply::EditErr(m) => Err(mem_err(m)),
            other => Err(mem_err(format!(
                "script mismatch: expected Edit*, got {other:?}"
            ))),
        }
    }

    async fn grep(&self, pattern: &str, k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
        {
            let mut g = self
                .inner
                .lock()
                .map_err(|e| mem_err(format!("mock scratchpad mutex poisoned: {e}")))?;
            g.last_grep = Some((pattern.to_owned(), k));
        }
        match self.pop()? {
            ScriptedScratchpadReply::GrepOk(v) => Ok(v),
            ScriptedScratchpadReply::GrepErr(m) => Err(mem_err(m)),
            other => Err(mem_err(format!(
                "script mismatch: expected Grep*, got {other:?}"
            ))),
        }
    }

    async fn ls(&self, prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        {
            let mut g = self
                .inner
                .lock()
                .map_err(|e| mem_err(format!("mock scratchpad mutex poisoned: {e}")))?;
            g.last_ls = Some(prefix.map(str::to_owned));
        }
        match self.pop()? {
            ScriptedScratchpadReply::LsOk(v) => Ok(v),
            ScriptedScratchpadReply::LsErr(m) => Err(mem_err(m)),
            other => Err(mem_err(format!(
                "script mismatch: expected Ls*, got {other:?}"
            ))),
        }
    }
}

// --- MockMemoryPort (Plan 04-00 Task 4 — Rule 3 deviation) ----------------
//
// The plan assumed MockMemoryPort already existed in this file. It did not
// (helios-core 01-01's testing.rs shipped only the StreamEvent turn
// builders). Rule 3 auto-fix: create the minimal MockMemoryPort shim here
// so Plan 04-00 must_haves can be satisfied and Plan 04-01 can extend it.
// The memory CRUD methods return empty/default values — Plan 04-01 /
// downstream engine tests drive the scratchpad accessor exclusively.

/// Minimal in-test [`MemoryPort`] used by Phase 4 Plan 04-00's `must_have`
/// for a scripted scratchpad accessor. The memory-CRUD methods return
/// `Ok(default)` values: they exist only to satisfy the trait surface for
/// downstream `Arc<dyn MemoryPort>` composition. Test authors drive the
/// scratchpad via [`MockMemoryPort::replace_scratchpad`].
#[derive(Clone, Debug)]
pub struct MockMemoryPort {
    scratchpad: MockScratchpadPort,
}

impl Default for MockMemoryPort {
    fn default() -> Self {
        Self {
            scratchpad: MockScratchpadPort::builder().build(),
        }
    }
}

impl MockMemoryPort {
    /// Construct a new `MockMemoryPort` with an empty scratchpad script.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the scratchpad mock with a pre-scripted one.
    pub fn replace_scratchpad(&mut self, mock: MockScratchpadPort) {
        self.scratchpad = mock;
    }

    /// Direct handle to the internal mock for assertions on `call_count` /
    /// `last_*_args`.
    #[must_use]
    pub fn scratchpad_mock(&self) -> MockScratchpadPort {
        self.scratchpad.clone()
    }
}

#[allow(deprecated)]
#[async_trait]
impl MemoryPort for MockMemoryPort {
    async fn project_by_conversation(
        &self,
        _session_id: SessionId,
        _conversation_id: ConversationId,
        _event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn build_context_by_conversation(
        &self,
        _session_id: SessionId,
        _conversation_id: ConversationId,
        _budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        Ok(vec![])
    }
    async fn compact_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> HeliosResult<CompactionReport> {
        Ok(CompactionReport::default())
    }
    async fn as_of_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(vec![])
    }
    fn scratchpad_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(self.scratchpad.clone()) as Arc<dyn ScratchpadPort>
    }
    async fn recall_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _query: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(vec![])
    }
    async fn wait_for_compaction_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        Ok(())
    }
    fn bridge_conversation_id(&self, _session_id: SessionId) -> ConversationId {
        ConversationId::new_single_session()
    }
    async fn recall(&self, _query: RecallQuery) -> HeliosResult<Vec<Episode>> {
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::{TEST_MODEL_NAME, text_turn, thinking_turn, tool_use_turn};
    use crate::event::{ContentBlockStart, StreamEvent};
    use crate::id::ToolCallId;
    use crate::model::StopReason;

    #[test]
    fn test_text_turn_emits_canonical_six_event_sequence() {
        let events = text_turn("hi");
        assert_eq!(events.len(), 6, "text_turn must emit exactly 6 events");

        // 0. MessageStart with TEST_MODEL_NAME.
        match &events[0] {
            StreamEvent::MessageStart { model, .. } => {
                assert_eq!(model, TEST_MODEL_NAME);
            },
            other => panic!("event 0: expected MessageStart, got {other:?}"),
        }

        // 1. ContentBlockStart { Text } at index 0.
        match &events[1] {
            StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::Text,
            } => assert_eq!(*index, 0),
            other => panic!("event 1: expected ContentBlockStart{{Text}}, got {other:?}"),
        }

        // 2. TextDelta carrying the input text.
        match &events[2] {
            StreamEvent::TextDelta { index, text } => {
                assert_eq!(*index, 0);
                assert_eq!(text, "hi");
            },
            other => panic!("event 2: expected TextDelta, got {other:?}"),
        }

        // 3. ContentBlockStop at the same index.
        assert!(
            matches!(events[3], StreamEvent::ContentBlockStop { index: 0 }),
            "event 3: {:?}",
            events[3]
        );

        // 4. MessageDelta with stop_reason = EndTurn, usage = None.
        match &events[4] {
            StreamEvent::MessageDelta { stop_reason, usage } => {
                assert_eq!(*stop_reason, Some(StopReason::EndTurn));
                assert!(usage.is_none(), "text_turn does not emit usage");
            },
            other => panic!("event 4: expected MessageDelta, got {other:?}"),
        }

        // 5. MessageStop.
        assert!(
            matches!(events[5], StreamEvent::MessageStop),
            "event 5: {:?}",
            events[5]
        );
    }

    #[test]
    fn test_tool_use_turn_emits_content_block_start_and_tool_use_start_pair() {
        // D-10 invariant: ContentBlockStart{ToolUse} AND ToolUseStart both
        // present, in that order, so MockModel scripts match the adapter
        // emission pattern that drives `saw_tool_use_block`.
        let id = ToolCallId::new();
        let events = tool_use_turn(id, "Bash", r#"{"cmd":"ls"}"#);
        assert_eq!(
            events.len(),
            7,
            "tool_use_turn must emit exactly 7 events (D-10 two-event-pair)"
        );

        // 0. MessageStart.
        assert!(
            matches!(&events[0], StreamEvent::MessageStart { .. }),
            "event 0: {:?}",
            events[0]
        );

        // 1. ContentBlockStart { ToolUse { id, name } } — D-10 first half.
        match &events[1] {
            StreamEvent::ContentBlockStart {
                index,
                block:
                    ContentBlockStart::ToolUse {
                        id: cb_id,
                        name: cb_name,
                    },
            } => {
                assert_eq!(*index, 0);
                assert_eq!(*cb_id, id);
                assert_eq!(cb_name, "Bash");
            },
            other => {
                panic!("event 1: expected ContentBlockStart{{ToolUse}}, got {other:?}")
            },
        }

        // 2. ToolUseStart — D-10 second half (sibling event).
        match &events[2] {
            StreamEvent::ToolUseStart {
                index,
                tool_use_id,
                name,
            } => {
                assert_eq!(*index, 0);
                assert_eq!(*tool_use_id, id);
                assert_eq!(name, "Bash");
            },
            other => panic!("event 2: expected ToolUseStart, got {other:?}"),
        }

        // 3. InputJsonDelta carrying the serialized input.
        match &events[3] {
            StreamEvent::InputJsonDelta { index, json } => {
                assert_eq!(*index, 0);
                assert_eq!(json, r#"{"cmd":"ls"}"#);
            },
            other => panic!("event 3: expected InputJsonDelta, got {other:?}"),
        }

        // 4. ContentBlockStop.
        assert!(
            matches!(events[4], StreamEvent::ContentBlockStop { index: 0 }),
            "event 4: {:?}",
            events[4]
        );

        // 5. MessageDelta with stop_reason = ToolUse.
        match &events[5] {
            StreamEvent::MessageDelta { stop_reason, usage } => {
                assert_eq!(*stop_reason, Some(StopReason::ToolUse));
                assert!(usage.is_none());
            },
            other => panic!("event 5: expected MessageDelta, got {other:?}"),
        }

        // 6. MessageStop.
        assert!(
            matches!(events[6], StreamEvent::MessageStop),
            "event 6: {:?}",
            events[6]
        );
    }

    #[test]
    fn test_thinking_turn_emits_canonical_six_event_sequence() {
        let events = thinking_turn("reasoning...");
        assert_eq!(events.len(), 6, "thinking_turn must emit exactly 6 events");

        // 0. MessageStart.
        assert!(matches!(&events[0], StreamEvent::MessageStart { .. }));

        // 1. ContentBlockStart { Thinking }.
        assert!(
            matches!(
                &events[1],
                StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::Thinking,
                }
            ),
            "event 1: {:?}",
            events[1]
        );

        // 2. ThinkingDelta.
        match &events[2] {
            StreamEvent::ThinkingDelta { index, text } => {
                assert_eq!(*index, 0);
                assert_eq!(text, "reasoning...");
            },
            other => panic!("event 2: expected ThinkingDelta, got {other:?}"),
        }

        // 3. ContentBlockStop.
        assert!(matches!(
            events[3],
            StreamEvent::ContentBlockStop { index: 0 }
        ));

        // 4. MessageDelta with EndTurn.
        match &events[4] {
            StreamEvent::MessageDelta { stop_reason, usage } => {
                assert_eq!(*stop_reason, Some(StopReason::EndTurn));
                assert!(usage.is_none());
            },
            other => panic!("event 4: expected MessageDelta, got {other:?}"),
        }

        // 5. MessageStop.
        assert!(matches!(events[5], StreamEvent::MessageStop));
    }

    #[test]
    fn test_text_turn_preserves_empty_input() {
        // Edge case: empty text is still a valid turn; the builder must not
        // short-circuit to zero events.
        let events = text_turn("");
        assert_eq!(events.len(), 6);
        match &events[2] {
            StreamEvent::TextDelta { text, .. } => assert!(text.is_empty()),
            other => panic!("expected TextDelta, got {other:?}"),
        }
    }

    // --- Plan 04-00 Task 4: MockScratchpadPort / MockMemoryPort ----------

    use super::{MockMemoryPort, MockScratchpadPort};
    use crate::error::{HeliosError, ToolError};
    use crate::id::SessionId;
    use crate::memory::Lsn;
    use crate::traits::{MemoryPort, ScratchpadPort};

    #[tokio::test]
    async fn test_mock_scratchpad_scripted_read() {
        let mock = MockScratchpadPort::builder()
            .push_read(Ok(Some("hello".into())))
            .build();
        let got = mock.read("x").await.expect("scripted read");
        assert_eq!(got, Some("hello".into()));
        assert_eq!(mock.call_count(), 1);
        assert_eq!(mock.last_read_args(), Some("x".into()));
    }

    #[tokio::test]
    async fn test_mock_scratchpad_scripts_exhausted_errors() {
        let mock = MockScratchpadPort::builder().build();
        let err = mock.read("x").await.expect_err("empty script must err");
        match err {
            HeliosError::Tool(ToolError::MemoryError(m)) => {
                assert!(
                    m.contains("no scripted response"),
                    "unexpected err message: {m}"
                );
            },
            other => panic!("expected MemoryError, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_mock_scratchpad_records_last_args() {
        let mock = MockScratchpadPort::builder()
            .push_write(Ok(Lsn {
                wall_ms: 1,
                counter: 0,
            }))
            .push_edit(Ok(Lsn {
                wall_ms: 2,
                counter: 0,
            }))
            .push_grep(Ok(vec![]))
            .push_ls(Ok(vec!["a".into()]))
            .build();
        let _ = mock.write("a", "b").await.expect("write");
        assert_eq!(mock.last_write_args(), Some(("a".into(), "b".into())));

        let _ = mock
            .edit("p", "o", "n", true)
            .await
            .expect("edit replace_all=true");
        assert_eq!(
            mock.last_edit_args(),
            Some(("p".into(), "o".into(), "n".into(), true))
        );

        let _ = mock.grep("pat", 5).await.expect("grep");
        assert_eq!(mock.last_grep_args(), Some(("pat".into(), 5)));

        let _ = mock.ls(Some("pre/")).await.expect("ls");
        assert_eq!(mock.last_ls_args(), Some(Some("pre/".into())));
    }

    #[tokio::test]
    async fn test_mock_memory_port_scratchpad_accessor_returns_mock() {
        let mut mp = MockMemoryPort::new();
        let scripted = MockScratchpadPort::builder()
            .push_read(Ok(Some("fixture".into())))
            .build();
        mp.replace_scratchpad(scripted);

        #[allow(deprecated)]
        let sp = mp.scratchpad(SessionId::new());
        let got = sp.read("any").await.expect("read via Arc<dyn>");
        assert_eq!(got, Some("fixture".into()));

        // Handle on the underlying mock also sees the call.
        assert_eq!(mp.scratchpad_mock().call_count(), 1);
        assert_eq!(mp.scratchpad_mock().last_read_args(), Some("any".into()));
    }
}
