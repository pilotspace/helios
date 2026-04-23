//! Exit-code mapping from [`HeliosError`] to process exit codes.
//!
//! The table lives in `.planning/phases/08-cli-python-sdk/08-RESEARCH.md §12`.
//! CLI-04 contract: code 5 covers both "hard verify-failed" and
//! "MaxTurns with last verdict = Fail" (no engine mutation — the CLI
//! tracks last verdict via [`crate::verify_tracker::VerifyTrackerSink`]
//! and passes a snapshot into [`from_helios_error`]).

use helios_core::error::HeliosError;

/// Snapshot of the CLI-side verify-tracker state at the moment a
/// [`HeliosError`] bubbles up. `main()` observes these flags to
/// disambiguate exit 4 vs. 5 when `MaxTurns` fires.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VerifyTrackerSnapshot {
    /// The most recent `VerifyReport` reported `passed == false`.
    pub last_verify_failed: bool,
    /// The CLI marked the verify budget as exhausted (explicit escalation
    /// point for future wiring; currently advisory).
    pub verify_exhausted: bool,
}

/// Map a [`HeliosError`] to a process exit code.
///
/// Mapping (see 08-RESEARCH §12):
///
/// | Variant                                                    | Code |
/// | ---------------------------------------------------------- | ---- |
/// | `Cancelled`                                                | 2    |
/// | `PolicyDenied` / `PermissionDenied` / `HookVetoed` / `ToolNotAllowed` | 3 |
/// | `MaxTurns` with `tracker.last_verify_failed`               | 5    |
/// | `MaxTurns` otherwise                                       | 4    |
/// | `VerifyFailed`                                             | 5    |
/// | anything else                                              | 1    |
#[must_use]
pub fn from_helios_error(err: &HeliosError, tracker: &VerifyTrackerSnapshot) -> i32 {
    match err {
        HeliosError::Cancelled(_) => 2,
        HeliosError::PolicyDenied { .. }
        | HeliosError::PermissionDenied(_)
        | HeliosError::HookVetoed { .. }
        | HeliosError::ToolNotAllowed { .. } => 3,
        HeliosError::MaxTurns(_) => {
            if tracker.last_verify_failed || tracker.verify_exhausted {
                5
            } else {
                4
            }
        },
        HeliosError::VerifyFailed(_) => 5,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{VerifyTrackerSnapshot, from_helios_error};
    use helios_core::error::{
        Cancelled, HeliosError, MaxTurns, ModelError, PermissionDenied, SandboxError, ToolError,
        VerifyFailed,
    };

    fn default_tracker() -> VerifyTrackerSnapshot {
        VerifyTrackerSnapshot::default()
    }

    #[test]
    fn cancelled_maps_to_two() {
        let e: HeliosError = Cancelled.into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 2);
    }

    #[test]
    fn policy_family_maps_to_three() {
        let denied = HeliosError::PolicyDenied {
            reason: "rule X".into(),
        };
        assert_eq!(from_helios_error(&denied, &default_tracker()), 3);

        let perm: HeliosError = PermissionDenied {
            reason: "mode-plan".into(),
        }
        .into();
        assert_eq!(from_helios_error(&perm, &default_tracker()), 3);

        let hook = HeliosError::HookVetoed {
            reason: "pre_tool_use hook returned block".into(),
        };
        assert_eq!(from_helios_error(&hook, &default_tracker()), 3);

        let tna = HeliosError::ToolNotAllowed {
            tool: "Bash".into(),
        };
        assert_eq!(from_helios_error(&tna, &default_tracker()), 3);
    }

    #[test]
    fn max_turns_without_verify_fail_is_four() {
        let e: HeliosError = MaxTurns { limit: 50 }.into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 4);
    }

    #[test]
    fn max_turns_with_last_verify_fail_is_five() {
        let e: HeliosError = MaxTurns { limit: 50 }.into();
        let tracker = VerifyTrackerSnapshot {
            last_verify_failed: true,
            verify_exhausted: false,
        };
        assert_eq!(from_helios_error(&e, &tracker), 5);
    }

    #[test]
    fn max_turns_with_exhausted_flag_is_five() {
        let e: HeliosError = MaxTurns { limit: 50 }.into();
        let tracker = VerifyTrackerSnapshot {
            last_verify_failed: false,
            verify_exhausted: true,
        };
        assert_eq!(from_helios_error(&e, &tracker), 5);
    }

    #[test]
    fn verify_failed_maps_to_five() {
        let e: HeliosError = VerifyFailed::TestFailure {
            passed: 1,
            failed: 2,
        }
        .into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 5);
    }

    #[test]
    fn model_error_maps_to_one() {
        let e: HeliosError = ModelError("provider down".into()).into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 1);
    }

    #[test]
    fn sandbox_error_maps_to_one() {
        let e: HeliosError = SandboxError("kvm absent".into()).into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 1);
    }

    #[test]
    fn tool_error_maps_to_one() {
        let e: HeliosError = ToolError::RipgrepNotFound.into();
        assert_eq!(from_helios_error(&e, &default_tracker()), 1);
    }
}
