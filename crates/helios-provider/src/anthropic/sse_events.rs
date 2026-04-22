#![allow(clippy::doc_markdown, clippy::unused_self, clippy::map_unwrap_or)]
//! Anthropic SSE event → [`StreamEvent`] translator.
//!
//! Stateful mapper: input is a stream of `(event_kind, data)` pairs from
//! [`reqwest_eventsource::Event::Message`], output is an ordered sequence of
//! [`helios_core::event::StreamEvent`]s.
//!
//! # Translator invariants (CONTEXT.md)
//!
//! - **D-10 — ToolUseStart on first signal.** `content_block_start` with
//!   `content_block.type == "tool_use"` emits TWO events in order:
//!   `ContentBlockStart { block: ToolUse }` then `ToolUseStart`. Subsequent
//!   `input_json_delta` fragments ride on [`StreamEvent::InputJsonDelta`].
//!   The engine's `saw_tool_use_block` flag fires on the FIRST signal —
//!   emitting on block-end would miss the early trigger.
//!
//! - **D-11 — usage aggregation.** `message_start.usage` carries input /
//!   `cache_read` / `cache_creation` tokens; `message_delta.usage` carries
//!   output tokens (cumulative per Anthropic spec). The translator threads
//!   a `partial_usage: TokenUsage` across the stream and emits ONE
//!   authoritative `MessageDelta { usage: Some(partial_usage) }` on the
//!   terminal `message_delta`.
//!
//! - **strict parsing (T-03-02-01 mitigation).** Unknown event kinds fail
//!   with `shape_error("anthropic", "unknown_event", ..)` rather than
//!   silently skipping — defends against provider-side protocol drift.
//!
//! # `ToolCallId` materialization
//!
//! Anthropic returns tool-use ids as opaque strings (e.g. `"toolu_01ABC…"`);
//! [`ToolCallId`] wraps a [`uuid::Uuid`] so we cannot round-trip the
//! upstream id through `FromStr` (not a UUID). The translator generates a
//! fresh [`ToolCallId::new`] per tool block — this matches
//! [`helios_core::testing::tool_use_turn`] which does the same. Phase 5's
//! engine correlates `tool_result` submissions back to Anthropic via an
//! index mapping, not via id equality on the wire string.
//! **Known stub** (tracked in Plan 03-02 SUMMARY): upstream Anthropic id is
//! dropped on the floor at this boundary; Phase 5 must preserve the wire
//! string via a side channel before sending `tool_result` back.

use helios_core::error::HeliosResult;
use helios_core::event::{ContentBlockStart, StreamEvent};
use helios_core::id::{MessageId, ToolCallId};
use helios_core::model::{StopReason, TokenUsage};
use serde_json::Value;
use std::str::FromStr;

use crate::error::shape_error;

/// Stateful Anthropic SSE translator.
///
/// Constructed per HTTP response; each new connection gets a fresh
/// translator so `partial_usage` doesn't leak across retries.
pub(crate) struct AnthropicTranslator {
    /// D-11 aggregation state. Updated on `message_start` (input / cache
    /// tokens) and `message_delta` (output tokens). Emitted as
    /// `MessageDelta.usage` on the terminal `message_delta`.
    partial_usage: TokenUsage,
}

impl AnthropicTranslator {
    pub(crate) fn new() -> Self {
        Self {
            partial_usage: TokenUsage::default(),
        }
    }

    /// Decode one SSE frame into zero or more [`StreamEvent`]s.
    ///
    /// `event_kind` is the SSE `event:` field (e.g. `"message_start"`,
    /// `"content_block_start"`, `"ping"`); `data` is the raw JSON payload.
    ///
    /// # Returns
    ///
    /// - `Ok(Vec<StreamEvent>)` — zero, one, or two events (D-10 emits
    ///   two for tool-use block starts).
    /// - `Err(HeliosError::Model)` — malformed JSON, unknown event kind,
    ///   or structural mismatch against the expected Anthropic shape.
    pub(crate) fn translate(
        &mut self,
        event_kind: &str,
        data: &str,
    ) -> HeliosResult<Vec<StreamEvent>> {
        match event_kind {
            "message_start" => self.on_message_start(data).map(|e| vec![e]),
            "content_block_start" => self.on_content_block_start(data),
            "content_block_delta" => self.on_content_block_delta(data).map(|e| vec![e]),
            "content_block_stop" => self.on_content_block_stop(data).map(|e| vec![e]),
            "message_delta" => self.on_message_delta(data).map(|e| vec![e]),
            "message_stop" => Ok(vec![StreamEvent::MessageStop]),
            "ping" => Ok(vec![StreamEvent::Ping]),
            "error" => self.on_error_event(data).map(|e| vec![e]),
            // T-03-02-01 — strict parse: do NOT silently skip.
            other => Err(shape_error(
                "anthropic",
                "unknown_event",
                format!("event={other}"),
            )),
        }
    }

    fn on_message_start(&mut self, data: &str) -> HeliosResult<StreamEvent> {
        let v = parse_json(data)?;
        let message = v.get("message").ok_or_else(|| {
            shape_error("anthropic", "bad_shape", "message_start: missing `message`")
        })?;
        let model = message
            .get("model")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                shape_error(
                    "anthropic",
                    "bad_shape",
                    "message_start: missing `message.model`",
                )
            })?
            .to_owned();

        // Absorb input + cache tokens into partial_usage (D-11).
        if let Some(usage) = message.get("usage") {
            self.partial_usage.prompt_tokens = saturating_u32(usage.get("input_tokens"));
            self.partial_usage.cache_read_tokens =
                saturating_u32(usage.get("cache_read_input_tokens"));
            self.partial_usage.cache_creation_tokens =
                saturating_u32(usage.get("cache_creation_input_tokens"));
        }

        // MessageId is a helios-core newtype over Uuid. Anthropic's msg_
        // string isn't a UUID, so we synthesize a fresh id; Phase 5
        // preserves the upstream id via a side channel if needed.
        Ok(StreamEvent::MessageStart {
            message_id: MessageId::new(),
            model,
        })
    }

    fn on_content_block_start(&mut self, data: &str) -> HeliosResult<Vec<StreamEvent>> {
        let v = parse_json(data)?;
        let index = parse_index(&v)?;
        let block = v.get("content_block").ok_or_else(|| {
            shape_error(
                "anthropic",
                "bad_shape",
                "content_block_start: missing `content_block`",
            )
        })?;
        let kind = block.get("type").and_then(Value::as_str).ok_or_else(|| {
            shape_error(
                "anthropic",
                "bad_shape",
                "content_block_start: missing `content_block.type`",
            )
        })?;

        match kind {
            "text" => Ok(vec![StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::Text,
            }]),
            "thinking" => Ok(vec![StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::Thinking,
            }]),
            "tool_use" => {
                // D-10: fresh ToolCallId; Phase 5 correlates via index.
                let name = block
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        shape_error("anthropic", "bad_shape", "tool_use block: missing `name`")
                    })?
                    .to_owned();
                // Try to parse the upstream id as a `ToolCallId` (Display
                // format is `toolu_<uuid>`). If Anthropic's id isn't our
                // UUID shape, generate a fresh id — the wire string is
                // lost at this boundary (Known Stub; see module docs).
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(|s| ToolCallId::from_str(s).ok())
                    .unwrap_or_else(ToolCallId::new);
                Ok(vec![
                    StreamEvent::ContentBlockStart {
                        index,
                        block: ContentBlockStart::ToolUse {
                            id,
                            name: name.clone(),
                        },
                    },
                    StreamEvent::ToolUseStart {
                        index,
                        tool_use_id: id,
                        name,
                    },
                ])
            },
            other => Err(shape_error(
                "anthropic",
                "unknown_block",
                format!("content_block.type={other}"),
            )),
        }
    }

    fn on_content_block_delta(&mut self, data: &str) -> HeliosResult<StreamEvent> {
        let v = parse_json(data)?;
        let index = parse_index(&v)?;
        let delta = v.get("delta").ok_or_else(|| {
            shape_error(
                "anthropic",
                "bad_shape",
                "content_block_delta: missing `delta`",
            )
        })?;
        let kind = delta.get("type").and_then(Value::as_str).ok_or_else(|| {
            shape_error(
                "anthropic",
                "bad_shape",
                "content_block_delta: missing `delta.type`",
            )
        })?;

        match kind {
            "text_delta" => {
                let text = delta
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Ok(StreamEvent::TextDelta { index, text })
            },
            "input_json_delta" => {
                let json_frag = delta
                    .get("partial_json")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Ok(StreamEvent::InputJsonDelta {
                    index,
                    json: json_frag,
                })
            },
            "thinking_delta" => {
                let text = delta
                    .get("thinking")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Ok(StreamEvent::ThinkingDelta { index, text })
            },
            other => Err(shape_error(
                "anthropic",
                "unknown_delta",
                format!("delta.type={other}"),
            )),
        }
    }

    fn on_content_block_stop(&mut self, data: &str) -> HeliosResult<StreamEvent> {
        let v = parse_json(data)?;
        let index = parse_index(&v)?;
        Ok(StreamEvent::ContentBlockStop { index })
    }

    fn on_message_delta(&mut self, data: &str) -> HeliosResult<StreamEvent> {
        let v = parse_json(data)?;

        // Absorb output tokens into partial_usage (D-11).
        if let Some(usage) = v.get("usage") {
            self.partial_usage.completion_tokens = saturating_u32(usage.get("output_tokens"));
            // Some Anthropic responses carry refreshed cache totals on
            // message_delta; honor them when present.
            if let Some(tok) = usage.get("cache_read_input_tokens") {
                self.partial_usage.cache_read_tokens = saturating_u32(Some(tok));
            }
            if let Some(tok) = usage.get("cache_creation_input_tokens") {
                self.partial_usage.cache_creation_tokens = saturating_u32(Some(tok));
            }
        }

        let stop_reason = v
            .get("delta")
            .and_then(|d| d.get("stop_reason"))
            .and_then(Value::as_str)
            .map(map_stop_reason);

        Ok(StreamEvent::MessageDelta {
            stop_reason,
            usage: Some(self.partial_usage),
        })
    }

    fn on_error_event(&mut self, data: &str) -> HeliosResult<StreamEvent> {
        let v = parse_json(data)?;
        // Anthropic's error event shape is
        // `{ "type": "error", "error": { "type": "overloaded_error",
        // "message": "..."  } }` per the Messages API docs. The inner
        // `error.type` is what the stream event's `kind` carries.
        let inner = v.get("error").unwrap_or(&v);
        let kind = inner
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown_error")
            .trim_end_matches("_error")
            .to_owned();
        let message = inner
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        Ok(StreamEvent::Error { kind, message })
    }
}

fn parse_json(data: &str) -> HeliosResult<Value> {
    serde_json::from_str(data)
        .map_err(|e| shape_error("anthropic", "bad_json", format!("parse: {e}")))
}

fn parse_index(v: &Value) -> HeliosResult<u32> {
    v.get("index")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| shape_error("anthropic", "bad_shape", "missing or non-u32 `index`"))
}

/// Convert a JSON number to `u32`, clamping to `u32::MAX` on overflow and
/// defaulting to `0` for non-numeric / missing values. Defensive against
/// provider-side oddities (huge numbers, negative values, nulls).
fn saturating_u32(v: Option<&Value>) -> u32 {
    v.and_then(Value::as_u64)
        .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        .unwrap_or(0)
}

fn map_stop_reason(s: &str) -> StopReason {
    match s {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        "refusal" => StopReason::Refusal,
        // Unknown reasons → Error (defensive; new Anthropic reasons
        // surface as terminal errors instead of panicking).
        _ => StopReason::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::{AnthropicTranslator, map_stop_reason};
    use helios_core::error::HeliosError;
    use helios_core::event::{ContentBlockStart, StreamEvent};
    use helios_core::model::StopReason;

    fn translator() -> AnthropicTranslator {
        AnthropicTranslator::new()
    }

    fn expect_single(t: &mut AnthropicTranslator, kind: &str, data: &str) -> StreamEvent {
        let mut evs = t.translate(kind, data).expect("translate ok");
        assert_eq!(evs.len(), 1, "expected 1 event, got {}: {evs:?}", evs.len());
        evs.pop().unwrap()
    }

    // -- D-10 + shape coverage -----------------------------------------------

    #[test]
    fn message_start_absorbs_input_tokens_d11() {
        let mut t = translator();
        let data = r#"{
            "type": "message_start",
            "message": {
                "id": "msg_01",
                "model": "claude-opus-4-7",
                "usage": { "input_tokens": 42 }
            }
        }"#;
        let ev = expect_single(&mut t, "message_start", data);
        match ev {
            StreamEvent::MessageStart { model, .. } => {
                assert_eq!(model, "claude-opus-4-7");
            },
            other => panic!("expected MessageStart, got {other:?}"),
        }
        assert_eq!(t.partial_usage.prompt_tokens, 42);
    }

    #[test]
    fn content_block_start_text() {
        let mut t = translator();
        let data = r#"{"index":0,"content_block":{"type":"text","text":""}}"#;
        let ev = expect_single(&mut t, "content_block_start", data);
        match ev {
            StreamEvent::ContentBlockStart { index, block } => {
                assert_eq!(index, 0);
                assert_eq!(block, ContentBlockStart::Text);
            },
            other => panic!("expected ContentBlockStart, got {other:?}"),
        }
    }

    #[test]
    fn content_block_start_tool_use_emits_two_events_d10() {
        // D-10: `content_block_start{type:tool_use}` emits BOTH
        // `ContentBlockStart{ToolUse{..}}` AND `ToolUseStart{..}` in
        // that order. The engine's `saw_tool_use_block` flag fires on
        // the FIRST signal — delay → late/missing tool dispatch.
        let mut t = translator();
        let data = r#"{
            "index": 1,
            "content_block": { "type": "tool_use", "id": "toolu_abc", "name": "Bash", "input": {} }
        }"#;
        let evs = t.translate("content_block_start", data).expect("ok");
        assert_eq!(evs.len(), 2, "D-10 requires TWO events: {evs:?}");
        match (&evs[0], &evs[1]) {
            (
                StreamEvent::ContentBlockStart {
                    index: i1,
                    block: ContentBlockStart::ToolUse { id: id1, name: n1 },
                },
                StreamEvent::ToolUseStart {
                    index: i2,
                    tool_use_id: id2,
                    name: n2,
                },
            ) => {
                assert_eq!(i1, i2, "indices must match");
                assert_eq!(*i1, 1u32);
                assert_eq!(id1, id2, "D-10: SAME tool-call id in both events");
                assert_eq!(n1, "Bash");
                assert_eq!(n2, "Bash");
            },
            other => panic!(
                "D-10 violated — expected (ContentBlockStart{{ToolUse}}, ToolUseStart), got {other:?}"
            ),
        }
    }

    #[test]
    fn content_block_start_thinking() {
        let mut t = translator();
        let data = r#"{"index":0,"content_block":{"type":"thinking","thinking":""}}"#;
        let ev = expect_single(&mut t, "content_block_start", data);
        match ev {
            StreamEvent::ContentBlockStart { index, block } => {
                assert_eq!(index, 0);
                assert_eq!(block, ContentBlockStart::Thinking);
            },
            other => panic!("expected Thinking ContentBlockStart, got {other:?}"),
        }
    }

    #[test]
    fn content_block_delta_text_delta() {
        let mut t = translator();
        let data = r#"{"index":0,"delta":{"type":"text_delta","text":"hello"}}"#;
        let ev = expect_single(&mut t, "content_block_delta", data);
        match ev {
            StreamEvent::TextDelta { index, text } => {
                assert_eq!(index, 0);
                assert_eq!(text, "hello");
            },
            other => panic!("expected TextDelta, got {other:?}"),
        }
    }

    #[test]
    fn content_block_delta_input_json_delta() {
        let mut t = translator();
        let data = r#"{"index":1,"delta":{"type":"input_json_delta","partial_json":"{\"cmd\":"}}"#;
        let ev = expect_single(&mut t, "content_block_delta", data);
        match ev {
            StreamEvent::InputJsonDelta { index, json } => {
                assert_eq!(index, 1);
                assert_eq!(json, "{\"cmd\":");
            },
            other => panic!("expected InputJsonDelta, got {other:?}"),
        }
    }

    #[test]
    fn content_block_delta_thinking_delta() {
        let mut t = translator();
        let data = r#"{"index":0,"delta":{"type":"thinking_delta","thinking":"reasoning..."}}"#;
        let ev = expect_single(&mut t, "content_block_delta", data);
        match ev {
            StreamEvent::ThinkingDelta { index, text } => {
                assert_eq!(index, 0);
                assert_eq!(text, "reasoning...");
            },
            other => panic!("expected ThinkingDelta, got {other:?}"),
        }
    }

    #[test]
    fn content_block_stop_emits_with_index() {
        let mut t = translator();
        let ev = expect_single(&mut t, "content_block_stop", r#"{"index":1}"#);
        match ev {
            StreamEvent::ContentBlockStop { index } => assert_eq!(index, 1),
            other => panic!("expected ContentBlockStop, got {other:?}"),
        }
    }

    #[test]
    fn message_delta_aggregates_usage_d11() {
        // D-11: message_start feeds input tokens; message_delta feeds
        // output tokens; the emitted MessageDelta.usage merges BOTH.
        let mut t = translator();
        let _ = t
            .translate(
                "message_start",
                r#"{"type":"message_start","message":{"id":"msg_01","model":"claude-opus-4-7","usage":{"input_tokens":42}}}"#,
            )
            .expect("ok");
        let ev = expect_single(
            &mut t,
            "message_delta",
            r#"{"delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":17}}"#,
        );
        match ev {
            StreamEvent::MessageDelta {
                stop_reason,
                usage: Some(u),
            } => {
                assert_eq!(stop_reason, Some(StopReason::EndTurn));
                assert_eq!(
                    u.prompt_tokens, 42,
                    "prompt tokens preserved from message_start"
                );
                assert_eq!(u.completion_tokens, 17);
            },
            other => panic!("expected MessageDelta with Some(usage), got {other:?}"),
        }
    }

    #[test]
    fn message_stop_emits_no_payload() {
        let mut t = translator();
        let ev = expect_single(&mut t, "message_stop", "{}");
        assert_eq!(ev, StreamEvent::MessageStop);
    }

    #[test]
    fn ping_preserved_per_context_specifics_bullet_2() {
        // Anthropic `event: ping\n\n` → StreamEvent::Ping. No filtering
        // (CONTEXT.md §Specifics bullet 2): the TUI / watchdog treats
        // Ping as a keepalive signal.
        let mut t = translator();
        let ev = expect_single(&mut t, "ping", "{}");
        assert_eq!(ev, StreamEvent::Ping);
    }

    #[test]
    fn error_event_extracts_kind_and_message() {
        let mut t = translator();
        let data = r#"{"type":"error","error":{"type":"overloaded_error","message":"slow down"}}"#;
        let ev = expect_single(&mut t, "error", data);
        match ev {
            StreamEvent::Error { kind, message } => {
                // trim_end "_error" — `overloaded_error` → `overloaded`.
                assert_eq!(kind, "overloaded");
                assert_eq!(message, "slow down");
            },
            other => panic!("expected Error, got {other:?}"),
        }
    }

    #[test]
    fn malformed_json_returns_bad_json_error() {
        let mut t = translator();
        let res = t.translate("message_start", "{not-valid-json");
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(e.0.contains("provider=anthropic"), "{}", e.0);
                assert!(e.0.contains("bad_json"), "{}", e.0);
            },
            other => panic!("expected bad_json error, got {other:?}"),
        }
    }

    #[test]
    fn unknown_event_kind_rejected_t_03_02_01() {
        // T-03-02-01 — strict parse: do not silently skip future event
        // kinds. Defense against provider-side injection / drift.
        let mut t = translator();
        let res = t.translate("future_event_kind", "{}");
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(e.0.contains("unknown_event"), "{}", e.0);
                assert!(e.0.contains("future_event_kind"), "{}", e.0);
            },
            other => panic!("expected unknown_event error, got {other:?}"),
        }
    }

    #[test]
    fn cache_read_and_creation_tokens_captured_from_message_start() {
        // Phase 7 cost tracking reads cache_read_tokens +
        // cache_creation_tokens; they arrive on message_start.
        let mut t = translator();
        let data = r#"{
            "type": "message_start",
            "message": {
                "id": "msg_01",
                "model": "claude-opus-4-7",
                "usage": {
                    "input_tokens": 100,
                    "cache_read_input_tokens": 50,
                    "cache_creation_input_tokens": 25
                }
            }
        }"#;
        let _ = expect_single(&mut t, "message_start", data);
        assert_eq!(t.partial_usage.cache_read_tokens, 50);
        assert_eq!(t.partial_usage.cache_creation_tokens, 25);
        assert_eq!(t.partial_usage.prompt_tokens, 100);

        // Now message_delta with output tokens — verify aggregation
        // preserves the cache fields.
        let ev = expect_single(
            &mut t,
            "message_delta",
            r#"{"delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":12}}"#,
        );
        if let StreamEvent::MessageDelta { usage: Some(u), .. } = ev {
            assert_eq!(u.cache_read_tokens, 50);
            assert_eq!(u.cache_creation_tokens, 25);
            assert_eq!(u.completion_tokens, 12);
        } else {
            panic!("expected MessageDelta");
        }
    }

    #[test]
    fn stop_reason_unknown_maps_to_error_variant() {
        assert_eq!(map_stop_reason("end_turn"), StopReason::EndTurn);
        assert_eq!(map_stop_reason("tool_use"), StopReason::ToolUse);
        assert_eq!(map_stop_reason("max_tokens"), StopReason::MaxTokens);
        assert_eq!(map_stop_reason("stop_sequence"), StopReason::StopSequence);
        assert_eq!(map_stop_reason("refusal"), StopReason::Refusal);
        // Unknown / future reasons → Error (defensive).
        assert_eq!(map_stop_reason("aliens"), StopReason::Error);
    }

    #[test]
    fn content_block_start_unknown_type_rejected() {
        let mut t = translator();
        let data = r#"{"index":0,"content_block":{"type":"laser_beam"}}"#;
        let res = t.translate("content_block_start", data);
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(e.0.contains("unknown_block"), "{}", e.0);
                assert!(e.0.contains("laser_beam"), "{}", e.0);
            },
            other => panic!("expected unknown_block error, got {other:?}"),
        }
    }

    #[test]
    fn content_block_start_missing_index_errors() {
        let mut t = translator();
        let data = r#"{"content_block":{"type":"text"}}"#;
        let res = t.translate("content_block_start", data);
        assert!(
            matches!(res, Err(HeliosError::Model(_))),
            "missing index must error, got {res:?}"
        );
    }
}
