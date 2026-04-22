//! `OpenAI` Chat Completions SSE translator.
//!
//! Stateful translator that converts `chat.completion.chunk` JSON
//! objects into one or more [`StreamEvent`]s. Per CONTEXT.md:
//!
//! - **D-03** — terminal chunk carries `usage: {...}` (only when
//!   `stream_options.include_usage=true` — see [`super::request`]);
//!   translator reads usage there and emits a single authoritative
//!   [`StreamEvent::MessageDelta`] with `usage: Some(..)`.
//! - **D-10** — first `delta.tool_calls[i]` chunk (carrying both `id` and
//!   `function.name`) triggers `ContentBlockStart{ToolUse}` +
//!   `ToolUseStart`. Subsequent `arguments` fragments at the same index
//!   emit `InputJsonDelta`. Index advance emits `ContentBlockStop` +
//!   new `ContentBlockStart` + `ToolUseStart`.
//! - **D-11** — exactly ONE `MessageDelta { usage: Some(..) }` per stream,
//!   on the terminal chunk. Intermediate `MessageDelta`s (if any) carry
//!   `usage: None`.
//!
//! # `ToolCallId` policy
//!
//! `StreamEvent::ToolUseStart.tool_use_id` is a `ToolCallId` (UUID-backed
//! newtype). `OpenAI` returns tool-call identifiers as free-form strings
//! (`"call_abc..."`) that are NOT UUIDs — and `Anthropic` returns
//! `"toolu_..."` which is also not a parseable UUID. Neither string
//! round-trips through `ToolCallId::from_str`. Convention across both
//! adapters (mirrors [`helios_core::testing::tool_use_turn`]): generate a
//! fresh `ToolCallId::new()` for each inbound tool call. Provider-string
//! round-trip (needed for `tool_result.tool_call_id`) is a Phase 5 ENG-02
//! concern — the adapter can expose a side-mapping when that phase lands.
//!
//! # Content-block indexing convention
//!
//! `OpenAI` does not have Anthropic's explicit `content_block` model; its
//! chunks interleave `delta.content`, `delta.reasoning_content`, and
//! `delta.tool_calls[]`. The translator reserves **index 0** for the
//! text/reasoning block and maps `tool_calls[i].index` → content-block
//! index `i + 1`. So a single-turn stream with text + two tool calls
//! uses indices 0 (text), 1 (tool 0), 2 (tool 1).

use helios_core::{
    error::HeliosResult,
    event::{ContentBlockStart, StreamEvent},
    id::{MessageId, ToolCallId},
    model::{StopReason, TokenUsage},
};
use serde_json::Value;

use crate::error::shape_error;

/// Stateful translator for `OpenAI` `chat.completion.chunk` objects.
///
/// One instance per streaming request. Drive it by calling
/// [`OpenAITranslator::translate_chunk`] once per SSE `data:` line; check
/// [`OpenAITranslator::is_done_sentinel`] to detect the `[DONE]` line
/// that terminates the stream.
pub(crate) struct OpenAITranslator {
    /// Per D-10: which `tool_calls[i].index` is currently open (mapped to
    /// content-block index `i + 1`). `None` when no tool call is in
    /// progress.
    current_tool_oi_index: Option<u32>,

    /// `true` once we've emitted `MessageStart`. Drives lazy emission on
    /// the first chunk that has any non-empty delta.
    message_started: bool,

    /// `true` once we've emitted `ContentBlockStart { Text }` for the
    /// text channel. Gates subsequent `TextDelta` emission so we emit
    /// `ContentBlockStart` at most once per text block.
    text_block_open: bool,

    /// `true` once we've emitted `ContentBlockStart { Reasoning }` for
    /// the reasoning channel. Gates subsequent `ReasoningDelta` emission.
    reasoning_block_open: bool,
}

impl OpenAITranslator {
    /// Construct a fresh translator with all state flags cleared.
    pub(crate) fn new() -> Self {
        Self {
            current_tool_oi_index: None,
            message_started: false,
            text_block_open: false,
            reasoning_block_open: false,
        }
    }

    /// Returns `true` when `raw` is the `[DONE]` sentinel `OpenAI` sends
    /// to mark the end of a streaming response. Callers use this to break
    /// the SSE-drain loop.
    pub(crate) fn is_done_sentinel(raw: &str) -> bool {
        raw.trim() == "[DONE]"
    }

    /// Translate one `chat.completion.chunk` JSON frame into zero or more
    /// [`StreamEvent`]s.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Model`] with `code=bad_json` if the frame
    /// is not valid JSON, or `code=bad_schema` if the frame is missing
    /// the expected `choices[0]` fields. `[DONE]` must be detected by
    /// the caller via [`OpenAITranslator::is_done_sentinel`] BEFORE
    /// calling this method; passing `[DONE]` here returns `Ok(vec![])`
    /// defensively.
    pub(crate) fn translate_chunk(&mut self, chunk_json: &str) -> HeliosResult<Vec<StreamEvent>> {
        if Self::is_done_sentinel(chunk_json) {
            return Ok(vec![]);
        }

        let value: Value = serde_json::from_str(chunk_json)
            .map_err(|e| shape_error("openai", "bad_json", format!("chunk parse failed: {e}")))?;

        let model = value
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let choices = value.get("choices").and_then(Value::as_array);
        let top_level_usage = value.get("usage");

        // Some frames (esp. the terminal one) carry an empty choices array
        // OR only usage. Handle each branch explicitly.
        let mut events: Vec<StreamEvent> = Vec::new();

        // Lazy `MessageStart` — emit once on the first chunk that has any
        // substantive content signal OR on a chunk that only carries usage
        // (defensive; OpenAI's spec says usage-only terminal chunks are
        // preceded by content chunks).
        let needs_message_start = !self.message_started;

        if let Some(choices) = choices {
            if let Some(choice0) = choices.first() {
                let delta = choice0.get("delta");
                let finish_reason = choice0
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);

                if delta.is_some() || finish_reason.is_some() {
                    // MessageStart fires before any content if not yet emitted.
                    if needs_message_start && Self::delta_has_content(delta) {
                        events.push(StreamEvent::MessageStart {
                            message_id: MessageId::new(),
                            model: model.clone(),
                        });
                        self.message_started = true;
                    }

                    if let Some(delta) = delta {
                        self.handle_delta(delta, &mut events);
                    }

                    if let Some(fr) = finish_reason {
                        // Close any open block(s) before the terminal
                        // MessageDelta + MessageStop (or an intermediate
                        // MessageDelta with usage: None).
                        if let Some(tool_idx) = self.current_tool_oi_index.take() {
                            events.push(StreamEvent::ContentBlockStop { index: tool_idx });
                        }
                        if self.text_block_open {
                            events.push(StreamEvent::ContentBlockStop { index: 0 });
                            self.text_block_open = false;
                        }
                        if self.reasoning_block_open {
                            events.push(StreamEvent::ContentBlockStop { index: 0 });
                            self.reasoning_block_open = false;
                        }

                        let stop_reason = Self::map_finish_reason(&fr);
                        let usage = top_level_usage.map(Self::parse_usage);

                        events.push(StreamEvent::MessageDelta {
                            stop_reason: Some(stop_reason),
                            usage,
                        });
                        events.push(StreamEvent::MessageStop);
                    }
                }
            }
        } else if top_level_usage.is_some() {
            // Usage-only frame (rare in practice but defensively handled):
            // emit an intermediate MessageDelta with usage.
            if needs_message_start {
                events.push(StreamEvent::MessageStart {
                    message_id: MessageId::new(),
                    model,
                });
                self.message_started = true;
            }
            events.push(StreamEvent::MessageDelta {
                stop_reason: None,
                usage: top_level_usage.map(Self::parse_usage),
            });
        }

        Ok(events)
    }

    /// Returns true if the `delta` object carries any content signal
    /// (`content`, `reasoning_content`, `tool_calls`, or `role=assistant`).
    fn delta_has_content(delta: Option<&Value>) -> bool {
        let Some(d) = delta else {
            return false;
        };
        let has_content = d
            .get("content")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let has_reasoning = d
            .get("reasoning_content")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let has_tools = d
            .get("tool_calls")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        let has_role = d.get("role").and_then(Value::as_str).is_some();
        has_content || has_reasoning || has_tools || has_role
    }

    /// Dispatch the `delta` object into text / reasoning / `tool_calls`
    /// handlers.
    fn handle_delta(&mut self, delta: &Value, events: &mut Vec<StreamEvent>) {
        // Text content.
        if let Some(text) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            if !self.text_block_open {
                // Close reasoning block first if it was open (never
                // interleave in practice, but defensive).
                if self.reasoning_block_open {
                    events.push(StreamEvent::ContentBlockStop { index: 0 });
                    self.reasoning_block_open = false;
                }
                events.push(StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::Text,
                });
                self.text_block_open = true;
            }
            events.push(StreamEvent::TextDelta {
                index: 0,
                text: text.to_owned(),
            });
        }

        // Reasoning content (o-series).
        if let Some(text) = delta
            .get("reasoning_content")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            if !self.reasoning_block_open {
                if self.text_block_open {
                    events.push(StreamEvent::ContentBlockStop { index: 0 });
                    self.text_block_open = false;
                }
                events.push(StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::Reasoning,
                });
                self.reasoning_block_open = true;
            }
            events.push(StreamEvent::ReasoningDelta {
                index: 0,
                text: text.to_owned(),
            });
        }

        // Tool calls (D-10).
        if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc in tool_calls {
                self.handle_tool_call(tc, events);
            }
        }
    }

    /// Handle a single `delta.tool_calls[i]` element.
    ///
    /// Per D-10:
    /// - First chunk (carries `id` + `function.name`) for an index
    ///   emits `ContentBlockStart{ToolUse}` + `ToolUseStart` at
    ///   content-block index `oi + 1`.
    /// - Subsequent chunks at the same index emit `InputJsonDelta` with
    ///   the `function.arguments` fragment.
    /// - Index advance emits `ContentBlockStop` for the old content-block
    ///   index, then the new-tool sequence.
    fn handle_tool_call(&mut self, tc: &Value, events: &mut Vec<StreamEvent>) {
        let Some(oi) = tc.get("index").and_then(Value::as_u64) else {
            return;
        };
        #[allow(clippy::cast_possible_truncation)]
        let oi = oi as u32;
        let block_index = oi + 1;

        let function = tc.get("function");
        let name = function.and_then(|f| f.get("name")).and_then(Value::as_str);
        let arguments = function
            .and_then(|f| f.get("arguments"))
            .and_then(Value::as_str);
        let id_str = tc.get("id").and_then(Value::as_str);

        // Determine "first chunk for this tool" vs "continuation".
        // First chunk: current_tool_oi_index != Some(oi) AND this chunk carries id+name.
        let is_first_chunk = match self.current_tool_oi_index {
            Some(active) if active == block_index => false,
            _ => id_str.is_some() && name.is_some(),
        };

        if is_first_chunk {
            // Close any text/reasoning block first.
            if self.text_block_open {
                events.push(StreamEvent::ContentBlockStop { index: 0 });
                self.text_block_open = false;
            }
            if self.reasoning_block_open {
                events.push(StreamEvent::ContentBlockStop { index: 0 });
                self.reasoning_block_open = false;
            }
            // Close prior tool call if one was open at a DIFFERENT index.
            if let Some(prior) = self.current_tool_oi_index.filter(|p| *p != block_index) {
                events.push(StreamEvent::ContentBlockStop { index: prior });
            }

            // Per module docs: ToolCallId::new() — provider string is not
            // round-trippable through the UUID-backed newtype. Phase 5
            // ENG-02 lands the side-table for provider-string mapping.
            let id = ToolCallId::new();
            let name_s = name.unwrap_or("").to_owned();

            events.push(StreamEvent::ContentBlockStart {
                index: block_index,
                block: ContentBlockStart::ToolUse {
                    id,
                    name: name_s.clone(),
                },
            });
            events.push(StreamEvent::ToolUseStart {
                index: block_index,
                tool_use_id: id,
                name: name_s,
            });
            self.current_tool_oi_index = Some(block_index);

            // An "arguments" fragment may be present on the same first chunk
            // (OpenAI sometimes sends an empty "" here; sometimes opens the
            // JSON object immediately). Emit only if non-empty.
            if let Some(args) = arguments.filter(|s| !s.is_empty()) {
                events.push(StreamEvent::InputJsonDelta {
                    index: block_index,
                    json: args.to_owned(),
                });
            }
        } else {
            // Continuation chunk: InputJsonDelta only (index already open).
            if let Some(args) = arguments.filter(|s| !s.is_empty()) {
                let idx = self.current_tool_oi_index.unwrap_or(block_index);
                events.push(StreamEvent::InputJsonDelta {
                    index: idx,
                    json: args.to_owned(),
                });
            }
        }
    }

    /// Map the `OpenAI` `finish_reason` string onto [`StopReason`].
    ///
    /// Unknown strings map to [`StopReason::Error`] defensively — engine
    /// Phase 5 surfaces these rather than silently advancing (T-03-03-08).
    fn map_finish_reason(fr: &str) -> StopReason {
        match fr {
            "stop" => StopReason::EndTurn,
            "length" => StopReason::MaxTokens,
            "tool_calls" | "function_call" => StopReason::ToolUse,
            "content_filter" => StopReason::Refusal,
            _ => StopReason::Error,
        }
    }

    /// Parse the `usage` object from a terminal chunk into [`TokenUsage`].
    ///
    /// Maps `prompt_tokens` → `prompt_tokens`, `completion_tokens` →
    /// `completion_tokens`, `prompt_tokens_details.cached_tokens` →
    /// `cache_read_tokens`. `cache_creation_tokens` is always `0` —
    /// `OpenAI` does not surface cache-write tokens.
    fn parse_usage(usage: &Value) -> TokenUsage {
        let prompt = usage
            .get("prompt_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let completion = usage
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cached = usage
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        #[allow(clippy::cast_possible_truncation)]
        TokenUsage {
            prompt_tokens: prompt as u32,
            completion_tokens: completion as u32,
            cache_read_tokens: cached as u32,
            cache_creation_tokens: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OpenAITranslator;
    use helios_core::{
        event::{ContentBlockStart, StreamEvent},
        model::StopReason,
    };

    fn run_chunk(t: &mut OpenAITranslator, json: &str) -> Vec<StreamEvent> {
        t.translate_chunk(json).expect("chunk must translate")
    }

    // -- Test 1: simple text chunk + MessageStart + lazy text block open --

    #[test]
    fn test_01_simple_text_chunk_emits_message_start_then_block_start_then_text_delta() {
        let mut t = OpenAITranslator::new();
        let chunk = r#"{"id":"chatcmpl-x","object":"chat.completion.chunk","model":"gpt-5","choices":[{"index":0,"delta":{"role":"assistant","content":"Hello"},"finish_reason":null}],"usage":null}"#;
        let events = run_chunk(&mut t, chunk);
        assert_eq!(events.len(), 3, "expected 3 events, got {events:?}");

        match &events[0] {
            StreamEvent::MessageStart { model, .. } => assert_eq!(model, "gpt-5"),
            other => panic!("event 0: expected MessageStart, got {other:?}"),
        }
        match &events[1] {
            StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::Text,
            } => assert_eq!(*index, 0),
            other => panic!("event 1: expected ContentBlockStart{{Text}}, got {other:?}"),
        }
        match &events[2] {
            StreamEvent::TextDelta { index, text } => {
                assert_eq!(*index, 0);
                assert_eq!(text, "Hello");
            },
            other => panic!("event 2: expected TextDelta, got {other:?}"),
        }
    }

    // -- Test 2: subsequent text delta — no MessageStart dup --

    #[test]
    fn test_02_subsequent_text_delta_no_dup_message_start() {
        let mut t = OpenAITranslator::new();
        // First chunk establishes state.
        let _ = run_chunk(
            &mut t,
            r#"{"id":"x","object":"chat.completion.chunk","model":"gpt-5","choices":[{"index":0,"delta":{"role":"assistant","content":"Hello"},"finish_reason":null}],"usage":null}"#,
        );
        // Second chunk should emit only TextDelta.
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"index":0,"delta":{"content":" world"},"finish_reason":null}]}"#,
        );
        assert_eq!(events.len(), 1, "expected 1 event, got {events:?}");
        match &events[0] {
            StreamEvent::TextDelta { index, text } => {
                assert_eq!(*index, 0);
                assert_eq!(text, " world");
            },
            other => panic!("expected TextDelta, got {other:?}"),
        }
    }

    // -- Test 3: finish + terminal usage per D-03/D-11 --

    #[test]
    fn test_03_finish_and_terminal_usage_emits_block_stop_message_delta_message_stop() {
        let mut t = OpenAITranslator::new();
        // Prime with a text chunk.
        let _ = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{"role":"assistant","content":"Hello"},"finish_reason":null}],"model":"gpt-5"}"#,
        );
        // Terminal chunk: finish_reason=stop + usage.
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#,
        );
        assert_eq!(events.len(), 3, "expected 3 events, got {events:?}");
        assert!(
            matches!(events[0], StreamEvent::ContentBlockStop { index: 0 }),
            "event 0: {:?}",
            events[0]
        );
        match &events[1] {
            StreamEvent::MessageDelta { stop_reason, usage } => {
                assert_eq!(*stop_reason, Some(StopReason::EndTurn));
                let usage = usage.as_ref().expect("usage must be Some");
                assert_eq!(usage.prompt_tokens, 10);
                assert_eq!(usage.completion_tokens, 5);
                assert_eq!(usage.cache_read_tokens, 0);
                assert_eq!(usage.cache_creation_tokens, 0);
            },
            other => panic!("event 1: expected MessageDelta, got {other:?}"),
        }
        assert!(
            matches!(events[2], StreamEvent::MessageStop),
            "event 2: {:?}",
            events[2]
        );
    }

    // -- Test 4: [DONE] sentinel handling --

    #[test]
    fn test_04_done_sentinel_detection_and_empty_translation() {
        assert!(OpenAITranslator::is_done_sentinel("[DONE]"));
        assert!(OpenAITranslator::is_done_sentinel(" [DONE] "));
        assert!(!OpenAITranslator::is_done_sentinel("{}"));
        assert!(!OpenAITranslator::is_done_sentinel("not-done"));

        let mut t = OpenAITranslator::new();
        let events = t.translate_chunk("[DONE]").expect("[DONE] must not error");
        assert!(
            events.is_empty(),
            "translate_chunk([DONE]) must yield zero events"
        );
    }

    // -- Test 5: tool_calls first chunk (D-10) --

    #[test]
    fn test_05_tool_calls_first_chunk_emits_tool_use_start_at_index_1() {
        let mut t = OpenAITranslator::new();
        let chunk = r#"{"id":"x","object":"chat.completion.chunk","model":"gpt-5","choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"Bash","arguments":""}}]},"finish_reason":null}],"usage":null}"#;
        let events = run_chunk(&mut t, chunk);
        assert_eq!(
            events.len(),
            3,
            "expected MessageStart + ContentBlockStart{{ToolUse}} + ToolUseStart, got {events:?}"
        );
        assert!(matches!(events[0], StreamEvent::MessageStart { .. }));
        match &events[1] {
            StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::ToolUse { name, .. },
            } => {
                assert_eq!(*index, 1, "tool block reserved at index oi+1 = 1");
                assert_eq!(name, "Bash");
            },
            other => panic!("event 1: {other:?}"),
        }
        match &events[2] {
            StreamEvent::ToolUseStart { index, name, .. } => {
                assert_eq!(*index, 1);
                assert_eq!(name, "Bash");
            },
            other => panic!("event 2: {other:?}"),
        }
    }

    // -- Test 6: tool_calls subsequent arguments fragment --

    #[test]
    fn test_06_tool_calls_continuation_emits_input_json_delta_only() {
        let mut t = OpenAITranslator::new();
        let _ = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"Bash","arguments":""}}]},"finish_reason":null}]}"#,
        );
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"cmd\":\""}}]},"finish_reason":null}]}"#,
        );
        assert_eq!(events.len(), 1);
        match &events[0] {
            StreamEvent::InputJsonDelta { index, json } => {
                assert_eq!(*index, 1, "index must match opened tool block");
                assert_eq!(json, r#"{"cmd":""#);
            },
            other => panic!("expected InputJsonDelta, got {other:?}"),
        }
    }

    // -- Test 7: tool_calls index advance (D-10) --

    #[test]
    fn test_07_tool_calls_index_advance_closes_old_opens_new() {
        let mut t = OpenAITranslator::new();
        // Open tool at oi=0 (block index 1).
        let _ = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"Bash","arguments":""}}]},"finish_reason":null}]}"#,
        );
        // Advance to oi=1 (block index 2).
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_xyz","type":"function","function":{"name":"Read","arguments":""}}]},"finish_reason":null}]}"#,
        );
        // Must emit: ContentBlockStop{1} + ContentBlockStart{2, ToolUse{Read}} + ToolUseStart{2, ..., "Read"}
        assert_eq!(events.len(), 3, "expected 3 events, got {events:?}");
        assert!(
            matches!(events[0], StreamEvent::ContentBlockStop { index: 1 }),
            "event 0: {:?}",
            events[0]
        );
        match &events[1] {
            StreamEvent::ContentBlockStart {
                index,
                block: ContentBlockStart::ToolUse { name, .. },
            } => {
                assert_eq!(*index, 2);
                assert_eq!(name, "Read");
            },
            other => panic!("event 1: {other:?}"),
        }
        match &events[2] {
            StreamEvent::ToolUseStart { index, name, .. } => {
                assert_eq!(*index, 2);
                assert_eq!(name, "Read");
            },
            other => panic!("event 2: {other:?}"),
        }
    }

    // -- Test 8: reasoning content for o-series --

    #[test]
    fn test_08_reasoning_content_opens_reasoning_block_and_emits_delta() {
        let mut t = OpenAITranslator::new();
        let chunk = r#"{"model":"o3","choices":[{"delta":{"role":"assistant","reasoning_content":"let me think"},"finish_reason":null}]}"#;
        let events = run_chunk(&mut t, chunk);
        assert_eq!(events.len(), 3);
        assert!(matches!(events[0], StreamEvent::MessageStart { .. }));
        assert!(
            matches!(
                &events[1],
                StreamEvent::ContentBlockStart {
                    index: 0,
                    block: ContentBlockStart::Reasoning,
                }
            ),
            "event 1: {:?}",
            events[1]
        );
        match &events[2] {
            StreamEvent::ReasoningDelta { index, text } => {
                assert_eq!(*index, 0);
                assert_eq!(text, "let me think");
            },
            other => panic!("event 2: {other:?}"),
        }
    }

    // -- Test 9: finish_reason=tool_calls terminal --

    #[test]
    fn test_09_finish_reason_tool_calls_emits_tool_use_stop_reason_and_closes_tool_block() {
        let mut t = OpenAITranslator::new();
        // Prime with tool call at index 0.
        let _ = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"Bash","arguments":""}}]},"finish_reason":null}]}"#,
        );
        // Terminal chunk.
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":20,"completion_tokens":8}}"#,
        );
        assert_eq!(events.len(), 3);
        assert!(
            matches!(events[0], StreamEvent::ContentBlockStop { index: 1 }),
            "event 0: {:?}",
            events[0]
        );
        match &events[1] {
            StreamEvent::MessageDelta { stop_reason, usage } => {
                assert_eq!(*stop_reason, Some(StopReason::ToolUse));
                let u = usage.as_ref().expect("usage must be Some");
                assert_eq!(u.prompt_tokens, 20);
                assert_eq!(u.completion_tokens, 8);
            },
            other => panic!("event 1: {other:?}"),
        }
        assert!(matches!(events[2], StreamEvent::MessageStop));
    }

    // -- Test 10: malformed JSON --

    #[test]
    fn test_10_malformed_json_returns_model_error_with_openai_prefix() {
        let mut t = OpenAITranslator::new();
        let res = t.translate_chunk("{not-valid-json");
        match res {
            Err(helios_core::error::HeliosError::Model(e)) => {
                assert!(e.0.contains("provider=openai"), "missing prefix: {}", e.0);
                assert!(e.0.contains("bad_json"), "missing bad_json code: {}", e.0);
            },
            other => panic!("expected HeliosError::Model, got {other:?}"),
        }
    }

    // -- Test 11: cache_read tokens from prompt_tokens_details --

    #[test]
    fn test_11_cache_read_tokens_parsed_from_prompt_tokens_details() {
        let mut t = OpenAITranslator::new();
        // Prime with text.
        let _ = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","content":"x"},"finish_reason":null}]}"#,
        );
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":50}}}"#,
        );
        let message_delta = events
            .iter()
            .find_map(|e| match e {
                StreamEvent::MessageDelta { usage, .. } => usage.as_ref(),
                _ => None,
            })
            .expect("MessageDelta with usage must be present");
        assert_eq!(message_delta.prompt_tokens, 100);
        assert_eq!(message_delta.completion_tokens, 5);
        assert_eq!(
            message_delta.cache_read_tokens, 50,
            "cached_tokens -> cache_read_tokens"
        );
        assert_eq!(message_delta.cache_creation_tokens, 0);
    }

    // -- Test 16: unknown finish_reason maps to Error --

    #[test]
    fn test_12_unknown_finish_reason_maps_to_stop_reason_error() {
        let mut t = OpenAITranslator::new();
        let _ = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","content":"x"},"finish_reason":null}]}"#,
        );
        let events = run_chunk(
            &mut t,
            r#"{"choices":[{"delta":{},"finish_reason":"future_unknown_reason"}],"usage":{"prompt_tokens":1,"completion_tokens":1}}"#,
        );
        let stop = events
            .iter()
            .find_map(|e| match e {
                StreamEvent::MessageDelta { stop_reason, .. } => *stop_reason,
                _ => None,
            })
            .expect("MessageDelta must be present");
        assert_eq!(stop, StopReason::Error);
    }

    // -- Test 13: empty initial delta with only role doesn't emit text block --

    #[test]
    fn test_13_initial_role_only_delta_does_not_emit_text_block() {
        let mut t = OpenAITranslator::new();
        // OpenAI's first chunk often has role:assistant + content:"". We should
        // emit MessageStart but NOT open a text block yet.
        let events = run_chunk(
            &mut t,
            r#"{"model":"gpt-5","choices":[{"delta":{"role":"assistant","content":""},"finish_reason":null}]}"#,
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, StreamEvent::MessageStart { .. }))
        );
        assert!(
            !events.iter().any(|e| matches!(
                e,
                StreamEvent::ContentBlockStart {
                    block: ContentBlockStart::Text,
                    ..
                }
            )),
            "empty content must not open text block: {events:?}"
        );
    }
}
