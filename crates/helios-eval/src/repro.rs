//! `Reproducibility` — run metadata captured into every scorecard so the
//! Helios replay path (07-03) can reconstruct an identical execution.
//!
//! Fingerprint sources per CONTEXT §F / D-27 / D-29:
//! - `rng_seed` — caller-provided `Some(u64)` OR derived from wall-clock
//!   ms at capture time (R-2 substitution for D-16's `hlc.physical_ms()`
//!   which does not exist — HlcStamp has a `wall_ms` field, not a method).
//! - `lunaris_fingerprint` — compile-time derived from the `lunaris`
//!   package version (0.0.1 as of 2026-04-23) + `HELIOS_LUNARIS_SHA`
//!   injected by `build.rs` (D-29 substitution for D-17's fictitious
//!   `lunaris.version() + lunaris.commit_sha()` methods).
//! - `helios_git_sha` — compile-time `option_env!("HELIOS_GIT_SHA")` with
//!   `"unknown"` fallback. CI sets this.
//! - `cargo_version` — MSRV from `CARGO_PKG_RUST_VERSION` at compile time.

use std::time::{SystemTime, UNIX_EPOCH};

use helios_core::id::HlcStamp;
use helios_core::model::ModelSpec;
use serde::{Deserialize, Serialize};

/// Per-run reproducibility metadata. Serialized verbatim into every
/// scorecard under the `reproducibility` key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reproducibility {
    /// RNG seed fed to `StdRng::seed_from_u64`.
    pub rng_seed: u64,
    /// Target model for the run.
    pub model: ModelSpec,
    /// Provider-reported model version string (e.g. a snapshot id). `None`
    /// until the provider adapter exposes one via `Model::version()`
    /// (v0.2.0 surface addition).
    pub model_version: Option<String>,
    /// Sampling temperature used for the run. `None` until the `Model`
    /// trait gains a temperature surface (v0.2.0).
    pub temperature: Option<f32>,
    /// Lunaris fingerprint — shape `"lunaris-<version>+sha:<sha>"`.
    pub lunaris_fingerprint: String,
    /// Helios git SHA captured at build time.
    pub helios_git_sha: String,
    /// Rust toolchain version (MSRV) the run was built against.
    pub cargo_version: String,
    /// HLC stamp at capture — zero by default; the runner overwrites this
    /// with the real HLC when it constructs `Reproducibility` at task
    /// start.
    pub timestamp: HlcStamp,
    /// TB-2 harness git SHA (captured from `tb --version` output or
    /// `pip show terminal-bench`). `None` for non-TB-2 runs. Serialized
    /// only when `Some` so existing scorecard snapshots remain stable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tb2_harness_sha: Option<String>,
    /// TB-2 dataset version (read from upstream `dataset-version.json`).
    /// `None` for non-TB-2 runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tb2_dataset_version: Option<String>,
}

impl Reproducibility {
    /// Capture run metadata. `seed = None` derives the RNG seed from the
    /// current wall-clock millisecond count (per D-27 substitution for the
    /// non-existent `HlcStamp::physical_ms()` method the original D-16
    /// spec referenced).
    ///
    /// # Behavior on clock anomalies
    ///
    /// If `SystemTime::now() < UNIX_EPOCH` (impossibly rare but
    /// theoretically possible on misconfigured hosts), we fall back to a
    /// constant non-zero sentinel (`1`) rather than `0` so downstream
    /// consumers can still distinguish "intentionally seeded zero" from
    /// "derivation failure".
    #[must_use]
    pub fn capture(seed: Option<u64>, model: ModelSpec) -> Self {
        let rng_seed = seed.unwrap_or_else(|| {
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| {
                let ms = d.as_millis() as u64;
                if ms == 0 { 1 } else { ms }
            })
        });
        Self {
            rng_seed,
            model,
            model_version: None,
            temperature: None,
            lunaris_fingerprint: lunaris_fingerprint(),
            helios_git_sha: option_env!("HELIOS_GIT_SHA")
                .unwrap_or("unknown")
                .to_owned(),
            cargo_version: env!("CARGO_PKG_RUST_VERSION").to_owned(),
            timestamp: HlcStamp::ZERO,
            tb2_harness_sha: None,
            tb2_dataset_version: None,
        }
    }

    /// Construct a deterministic instance for tests. Bypasses wall-clock /
    /// build-env capture so snapshots are stable.
    #[must_use]
    pub fn new_for_test(seed: u64, model: ModelSpec) -> Self {
        Self {
            rng_seed: seed,
            model,
            model_version: None,
            temperature: None,
            lunaris_fingerprint: "lunaris-0.0.1+sha:test".to_owned(),
            helios_git_sha: "test-sha".to_owned(),
            cargo_version: "1.94.0".to_owned(),
            timestamp: HlcStamp::ZERO,
            tb2_harness_sha: None,
            tb2_dataset_version: None,
        }
    }
}

/// Assemble the lunaris fingerprint string from compile-time env vars.
///
/// Upstream `lunaris::Lunaris` facade does not expose a `version()` or
/// `commit_sha()` method (R-4 — D-17 assumption invalid). We substitute a
/// build-time derivation: `lunaris-<pkg-version>+sha:<build.rs sha>`.
/// Pkg version is hard-coded to `0.0.1` (current `lunaris/crates/lunaris/
/// Cargo.toml:3`) since that crate is not a `cargo add` dep of Helios —
/// it's a path dep to a vendored checkout whose version moves with
/// upstream. When the lunaris version bumps, update this string.
fn lunaris_fingerprint() -> String {
    let sha = option_env!("HELIOS_LUNARIS_SHA").unwrap_or("unknown");
    format!("lunaris-0.0.1+sha:{sha}")
}

#[cfg(test)]
mod tests {
    use super::Reproducibility;
    use helios_core::model::{ModelSpec, Provider};

    fn anth() -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        }
    }

    #[test]
    fn seed_default_derives_from_wall_clock() {
        let r = Reproducibility::capture(None, anth());
        assert_ne!(r.rng_seed, 0, "seed must not be zero");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("positive wall")
            .as_millis() as u64;
        let delta = now_ms.saturating_sub(r.rng_seed);
        // 10s window; CI executors are slow but capturing + checking the
        // clock back-to-back should be much faster than that.
        assert!(
            delta < 10_000,
            "seed too far from wall-clock: seed={} now={} delta={}",
            r.rng_seed,
            now_ms,
            delta
        );
    }

    #[test]
    fn seed_explicit_overrides_wall_clock() {
        let r = Reproducibility::capture(Some(42), anth());
        assert_eq!(r.rng_seed, 42);
    }

    #[test]
    fn scorecard_roundtrip_preserves_metadata() {
        let r = Reproducibility::new_for_test(42, anth());
        let j = serde_json::to_string(&r).expect("serialize");
        let back: Reproducibility = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(r, back);
    }

    #[test]
    fn lunaris_fingerprint_has_expected_shape() {
        let r = Reproducibility::capture(Some(1), anth());
        assert!(
            r.lunaris_fingerprint.starts_with("lunaris-0.0.1+sha:"),
            "unexpected fingerprint shape: {}",
            r.lunaris_fingerprint
        );
    }
}
