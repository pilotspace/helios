//! Private token-budget helpers used by the (forthcoming) `LunarisPort::build_context`
//! (Plan 02-02) and `InMemoryPort::build_context` (Plan 02-03).
//!
//! Per CONTEXT.md D-04: char-count × 0.25 approximation. Isolated here so
//! v0.2.0 can swap in a provider-aware estimator (when `helios-provider`
//! exposes per-`ModelSpec` tokenizers) without touching either adapter.
//!
//! Both helpers are `pub(crate)` + currently unused at Plan 02-01 scope —
//! Wave 2 (Plans 02-02 and 02-03) is the first consumer. The module-level
//! `#![allow(dead_code)]` silences the landing-zone warnings until the first
//! call site lands; unit tests already exercise the functions so coverage is
//! preserved. Remove the allow once `LunarisPort::build_context` lands.

#![allow(dead_code)]

/// Approximate the token count for `s`.
///
/// Heuristic: 1 token ≈ 4 chars (GPT/Claude tokenizer ballpark). Ceils the
/// product so a partial-char tail still consumes a token slot.
///
/// # Edge cases
///
/// - Empty string → 0 tokens.
/// - Strings whose byte length × 0.25 lands between integers → ceiled up.
/// - `.len()` counts bytes, not codepoints; for English + code corpora
///   that's the same ballpark as chars (D-04 accepts the approximation).
#[must_use]
pub(crate) fn approx_tokens(s: &str) -> u32 {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    {
        (s.len() as f32 * 0.25).ceil() as u32
    }
}

/// Greedy budget-fill over reranked episodes.
///
/// Returns the prefix of `episodes` whose cumulative approx-token count stays
/// at or below `budget`. Does NOT reorder — upstream (`LunarisPort` +
/// `InMemoryPort`) has already reranked.
///
/// `content_of` projects each episode-like element to the `&str` whose tokens
/// contribute to the budget; keeping it generic means `LunarisPort` and
/// `InMemoryPort` both consume this helper against their own episode-wrapper
/// shapes without a shared trait surface.
#[must_use]
pub(crate) fn fit_under_budget<E, F>(episodes: Vec<E>, budget: u32, content_of: F) -> Vec<E>
where
    F: Fn(&E) -> &str,
{
    let mut used: u32 = 0;
    let mut out: Vec<E> = Vec::with_capacity(episodes.len());
    for ep in episodes {
        let toks = approx_tokens(content_of(&ep));
        if used.saturating_add(toks) > budget {
            break;
        }
        used = used.saturating_add(toks);
        out.push(ep);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{approx_tokens, fit_under_budget};

    #[test]
    fn empty_string_is_zero_tokens() {
        assert_eq!(approx_tokens(""), 0);
    }

    #[test]
    fn four_char_ascii_is_one_token() {
        // 4 bytes * 0.25 = 1.0 → ceil = 1
        assert_eq!(approx_tokens("four"), 1);
    }

    #[test]
    fn budget_is_ceil_not_floor() {
        // 7 bytes * 0.25 = 1.75 → ceil = 2
        assert_eq!(approx_tokens("seven!!"), 2);
    }

    #[test]
    fn single_byte_input_is_one_token() {
        // 1 byte * 0.25 = 0.25 → ceil = 1 (partial-tail consumes a slot)
        assert_eq!(approx_tokens("x"), 1);
    }

    #[test]
    fn large_input_uses_ceil_arithmetic() {
        // 1024 bytes * 0.25 = 256.0 → ceil = 256
        let s = "x".repeat(1024);
        assert_eq!(approx_tokens(&s), 256);
        // 1025 bytes * 0.25 = 256.25 → ceil = 257
        let s = "x".repeat(1025);
        assert_eq!(approx_tokens(&s), 257);
    }

    #[test]
    fn fit_under_budget_returns_prefix_fitting_limit() {
        // Each string is 8 bytes → 2 tokens. Budget 5 tokens fits 2 items
        // (4 tokens), not 3 (6 tokens).
        let items: Vec<String> = vec!["AAAAAAAA".into(), "BBBBBBBB".into(), "CCCCCCCC".into()];
        let kept = fit_under_budget(items, 5, |s| s.as_str());
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0], "AAAAAAAA");
        assert_eq!(kept[1], "BBBBBBBB");
    }

    #[test]
    fn fit_under_budget_empty_input_returns_empty() {
        let kept: Vec<String> = fit_under_budget(Vec::<String>::new(), 1024, |s| s.as_str());
        assert!(kept.is_empty());
    }

    #[test]
    fn fit_under_budget_zero_budget_drops_everything() {
        let items: Vec<String> = vec!["x".into(), "y".into()];
        let kept = fit_under_budget(items, 0, |s| s.as_str());
        // Each 1-byte string is 1 token; budget 0 admits zero items.
        assert!(kept.is_empty());
    }

    #[test]
    fn fit_under_budget_preserves_upstream_order() {
        // Upstream already reranked; helper must not sort or reorder.
        let items: Vec<String> = vec!["zzzz".into(), "aaaa".into(), "mmmm".into()];
        let kept = fit_under_budget(items, 2, |s| s.as_str());
        // Each is 4 bytes → 1 token; budget 2 fits the first two entries in
        // their original (reranked) order.
        assert_eq!(kept, vec!["zzzz".to_string(), "aaaa".to_string()]);
    }
}
