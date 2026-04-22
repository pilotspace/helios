//! Construction-time configuration for the (forthcoming) `LunarisPort`
//! adapter (Plan 02-02).
//!
//! Per CONTEXT.md D-07 (auto-enable consolidator by default) and D-08
//! (reranker override via `Option<Arc<dyn Reranker>>`; `None` = inherit from
//! whatever reranker the `Arc<lunaris::Lunaris>` handle was built with).
//!
//! `LunarisPortConfig` derives `Default` so callers can spell
//! `LunarisPortConfig::default()`. Test-only constructors that don't want a
//! background consolidator task pass [`ConsolidatorConfig::disabled()`].

use std::sync::Arc;

use lunaris::Reranker;

/// Construction-time configuration for `LunarisPort`.
///
/// # Examples
///
/// Production — inherit every field default (auto-enable consolidator, no
/// reranker override, `audit_recalls` off):
///
/// ```
/// use helios_memory::LunarisPortConfig;
/// let cfg = LunarisPortConfig::default();
/// assert!(cfg.reranker.is_none());
/// assert!(!cfg.audit_recalls);
/// ```
///
/// Test — opt out of the consolidator background worker:
///
/// ```
/// use helios_memory::{ConsolidatorConfig, LunarisPortConfig};
/// let cfg = LunarisPortConfig {
///     consolidator: ConsolidatorConfig::disabled(),
///     ..LunarisPortConfig::default()
/// };
/// assert_eq!(cfg.consolidator, ConsolidatorConfig::Disabled);
/// ```
#[derive(Clone, Default)]
pub struct LunarisPortConfig {
    /// Optional reranker override. `None` → inherit whatever reranker the
    /// `Arc<lunaris::Lunaris>` was built with (BGE on `default-features`,
    /// `NoopReranker` if candle cache absent). Override for CI / low-resource
    /// machines by passing `Some(Arc::new(NoopReranker::default()))`.
    pub reranker: Option<Arc<dyn Reranker>>,

    /// Consolidator-pipeline wiring. Default: [`ConsolidatorConfig::AutoEnable`]
    /// — `LunarisPort::new` calls `ConsolidatorPipelineHandle::enable` at
    /// construction time so consolidation is a loop primitive (D-07), not a
    /// caller concern. Test constructors that don't need the background
    /// worker pass [`ConsolidatorConfig::disabled`].
    pub consolidator: ConsolidatorConfig,

    /// Emit audit episodes for recall / `as_of` (source prefixes
    /// `helios:recall/*` and `helios:asof/*`). Default `false` — too chatty
    /// for benchmark runs. Phase 7 EVAL-04 flips this on when replay traces
    /// are needed.
    pub audit_recalls: bool,
}

impl std::fmt::Debug for LunarisPortConfig {
    /// Manual `Debug` impl — avoids printing the `Arc<dyn Reranker>` pointer /
    /// trait-object internals (T-02-01-02 information-disclosure mitigation).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LunarisPortConfig")
            .field("reranker_override_present", &self.reranker.is_some())
            .field("consolidator", &self.consolidator)
            .field("audit_recalls", &self.audit_recalls)
            .finish()
    }
}

/// Consolidator-pipeline enable policy.
///
/// Per CONTEXT.md D-07: auto-enable is the invariant posture — consolidation
/// is a loop primitive, not a caller concern. Test-only disable is offered
/// so unit tests don't spawn background tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConsolidatorConfig {
    /// Call `lunaris::ConsolidatorPipelineHandle::enable` during
    /// `LunarisPort::new`. Default.
    #[default]
    AutoEnable,
    /// Leave the pipeline off (test-only; avoids spawning background tasks).
    Disabled,
}

impl ConsolidatorConfig {
    /// Opt-out helper for unit tests that don't want a background worker.
    #[must_use]
    pub fn disabled() -> Self {
        Self::Disabled
    }
}

#[cfg(test)]
mod tests {
    use super::{ConsolidatorConfig, LunarisPortConfig};

    #[test]
    fn lunaris_port_config_default_has_auto_enable_consolidator() {
        let c = LunarisPortConfig::default();
        assert_eq!(c.consolidator, ConsolidatorConfig::AutoEnable);
    }

    #[test]
    fn lunaris_port_config_default_reranker_is_none() {
        let c = LunarisPortConfig::default();
        assert!(
            c.reranker.is_none(),
            "default reranker must be None (inherit from Arc<Lunaris>)",
        );
    }

    #[test]
    fn consolidator_config_disabled_differs_from_default() {
        assert_ne!(
            ConsolidatorConfig::disabled(),
            ConsolidatorConfig::default()
        );
        assert_eq!(ConsolidatorConfig::disabled(), ConsolidatorConfig::Disabled);
    }

    #[test]
    fn lunaris_port_config_default_audit_recalls_is_false() {
        let c = LunarisPortConfig::default();
        assert!(!c.audit_recalls);
    }

    #[test]
    fn lunaris_port_config_debug_masks_reranker_pointer() {
        // T-02-01-02 mitigation: Debug must NOT print Arc<dyn Reranker>
        // internals, only a boolean presence field.
        let c = LunarisPortConfig::default();
        let dbg = format!("{c:?}");
        assert!(
            dbg.contains("reranker_override_present: false"),
            "Debug must surface presence-only masking field; got: {dbg}",
        );
        assert!(
            !dbg.contains("Arc<dyn"),
            "Debug must not leak Arc<dyn Reranker> pointer text; got: {dbg}",
        );
    }
}
