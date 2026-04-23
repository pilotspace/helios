//! Exit-code mapper end-to-end (library API) + binary smoke.
//!
//! The per-variant unit tests live in `src/exit.rs::tests`. This file
//! exercises the exported API from an integration-test crate so the
//! public surface is verified as external callers would consume it.

use helios_cli::exit::{VerifyTrackerSnapshot, from_helios_error};
use helios_core::error::{Cancelled, HeliosError, MaxTurns, SandboxError, VerifyFailed};

#[test]
fn public_api_cancelled_is_two() {
    let e: HeliosError = Cancelled.into();
    assert_eq!(from_helios_error(&e, &VerifyTrackerSnapshot::default()), 2);
}

#[test]
fn public_api_max_turns_with_fail_is_five() {
    let e: HeliosError = MaxTurns { limit: 50 }.into();
    let tracker = VerifyTrackerSnapshot {
        last_verify_failed: true,
        verify_exhausted: false,
    };
    assert_eq!(from_helios_error(&e, &tracker), 5);
}

#[test]
fn public_api_verify_failed_is_five() {
    let e: HeliosError = VerifyFailed::TestFailure {
        passed: 2,
        failed: 1,
    }
    .into();
    assert_eq!(from_helios_error(&e, &VerifyTrackerSnapshot::default()), 5);
}

#[test]
fn public_api_sandbox_is_one() {
    let e: HeliosError = SandboxError("boom".into()).into();
    assert_eq!(from_helios_error(&e, &VerifyTrackerSnapshot::default()), 1);
}
