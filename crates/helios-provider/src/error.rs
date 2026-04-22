//! Map provider errors (Anthropic/OpenAI HTTP + decode + SSE parse) into
//! [`helios_core::error::HeliosError::Model`].
//!
//! No new error taxonomy — helios-provider adopts the existing
//! [`helios_core::error::ModelError`] `(pub String)` sub-error. The
//! formatting convention (D-04) is:
//!
//! ```text
//! provider=<name> code=<http_status_or_kind> message=<msg>
//! ```
//!
//! so grep against NDJSON logs + `OTel` spans keys off the `provider=` prefix.

use helios_core::error::{HeliosError, ModelError};

/// Shape an adapter error into a uniform [`HeliosError::Model`].
///
/// `provider` is `"anthropic"` / `"openai"` / `"mock"` / `"custom:<name>"`.
/// `code` is an HTTP status (`"429"`, `"5xx"`) or a decode-error kind tag.
/// `msg` is a free-form human message preserving inner error context.
///
/// # Example
///
/// ```ignore
/// # use helios_provider::error::shape_error;
/// let e = shape_error("anthropic", "429", "too many requests");
/// // -> HeliosError::Model(ModelError("provider=anthropic code=429 message=too many requests"))
/// ```
///
/// `pub(crate)` because adapters share this helper; external callers that
/// need to synthesize an error wrap `ModelError(...)` directly and use
/// `.into()`.
///
/// # Dead-code allowance
///
/// `#[allow(dead_code)]` is intentional for Plan 03-01: the helper ships now
/// so Plans 03-02 (Anthropic adapter) and 03-03 (`OpenAI` adapter) consume it
/// without touching `lib.rs`. Unit tests below exercise it so it is not
/// accidentally broken while unused.
#[must_use]
#[allow(dead_code)]
pub(crate) fn shape_error(provider: &str, code: &str, msg: impl AsRef<str>) -> HeliosError {
    HeliosError::Model(ModelError(format!(
        "provider={provider} code={code} message={}",
        msg.as_ref()
    )))
}

#[cfg(test)]
mod tests {
    use super::shape_error;
    use helios_core::error::HeliosError;

    #[test]
    fn shape_error_produces_model_variant() {
        let e = shape_error("anthropic", "429", "too many requests");
        assert!(
            matches!(e, HeliosError::Model(_)),
            "shape_error must produce HeliosError::Model, got: {e:?}"
        );
    }

    #[test]
    fn shape_error_display_preserves_prefixes_verbatim() {
        let e = shape_error("openai", "500", "upstream failure");
        let s = e.to_string();
        assert!(
            s.contains("provider=openai"),
            "missing provider= prefix: {s}"
        );
        assert!(s.contains("code=500"), "missing code= prefix: {s}");
        assert!(
            s.contains("message=upstream failure"),
            "missing message= prefix + body: {s}"
        );
    }

    #[test]
    fn shape_error_distinct_inputs_produce_distinct_output() {
        let a = shape_error("anthropic", "429", "rate limited");
        let b = shape_error("anthropic", "500", "internal error");
        assert_ne!(
            a.to_string(),
            b.to_string(),
            "distinct codes must produce distinct display strings"
        );
    }

    #[test]
    fn shape_error_accepts_both_str_and_string_msg() {
        // `impl AsRef<str>` must accept &str, String, &String, Cow<str>, etc.
        let a = shape_error("anthropic", "429", "literal");
        let b = shape_error("anthropic", "429", String::from("literal"));
        assert_eq!(a.to_string(), b.to_string());
    }

    #[test]
    fn shape_error_empty_message_still_formats() {
        let e = shape_error("mock", "empty", "");
        let s = e.to_string();
        assert!(s.contains("provider=mock"), "{s}");
        assert!(s.contains("code=empty"), "{s}");
        assert!(s.contains("message="), "{s}");
    }
}
