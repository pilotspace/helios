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

use crate::event::{ContentBlockStart, StreamEvent};
use crate::id::{MessageId, ToolCallId};
use crate::model::StopReason;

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
}
