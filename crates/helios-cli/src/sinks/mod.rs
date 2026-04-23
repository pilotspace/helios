//! `AgentEvent` fan-out sinks.
//!
//! Wave 1 declares the four sink submodules so `lib.rs` + `sinks/mod.rs`
//! are locked after this plan. Wave 2 (plan 08-01) populates the sink
//! bodies + adds a `FanOutSink` helper type here (function-level only —
//! no new `pub mod` lines).

pub mod buffered;
pub mod ndjson;
pub mod pretty_text;
pub mod stream_json;
