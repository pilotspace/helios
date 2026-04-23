//! `SandboxError` taxonomy placeholder — tests-first RED for 06-00-02.
//!
//! Final variants land in the GREEN commit; the test below references
//! `SandboxError::UserDeniedBypass` which does not exist on the placeholder,
//! so the RED compile fails as required by the TDD gate.

/// Placeholder — populated in 06-00-02.
#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    /// Placeholder variant; real taxonomy lands in 06-00-02.
    #[error("placeholder")]
    Placeholder,
}

#[cfg(test)]
mod tests {
    use super::SandboxError;

    #[test]
    fn sandbox_error_into_helios_error() {
        let e: helios_core::HeliosError = SandboxError::UserDeniedBypass.into();
        let msg = e.to_string();
        assert!(
            msg.contains("user-denied-bypass"),
            "expected grep-tag in: {msg}"
        );
    }
}
