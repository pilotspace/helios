//! `TerminalBypassConsent` — interactive CLI impl of
//! [`helios_sandbox::consent::BypassConsent`].
//!
//! In a TTY we prompt on stderr and read one line from stdin, matching
//! `y`/`yes` (case-insensitive). In headless mode (stdin is not a TTY),
//! the implementation returns `false` unconditionally — matching the
//! CLI-04 "`ask_user()` in headless returns `false`" contract.

use async_trait::async_trait;
use helios_sandbox::consent::BypassConsent;
use helios_sandbox::unavailable::SandboxUnavailable;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, stderr, stdin};

/// Interactive terminal consent for sandbox bypass.
#[derive(Clone, Copy, Debug, Default)]
pub struct TerminalBypassConsent;

#[async_trait]
impl BypassConsent for TerminalBypassConsent {
    async fn ask(&self, reason: &SandboxUnavailable) -> bool {
        use std::io::IsTerminal;
        if !std::io::stdin().is_terminal() {
            // Headless — deny by contract (CLI-04).
            tracing::debug!(
                reason = %reason.reason,
                "TerminalBypassConsent: stdin is not a TTY; denying bypass"
            );
            return false;
        }

        let prompt = format!(
            "Sandbox unavailable ({}). Fall through to HostExecSandbox? [y/N] ",
            reason.reason
        );

        let mut err = stderr();
        if let Err(e) = err.write_all(prompt.as_bytes()).await {
            tracing::warn!(error = %e, "TerminalBypassConsent: failed to write prompt");
            return false;
        }
        if let Err(e) = err.flush().await {
            tracing::warn!(error = %e, "TerminalBypassConsent: failed to flush prompt");
            return false;
        }

        let mut line = String::new();
        let mut reader = BufReader::new(stdin());
        match reader.read_line(&mut line).await {
            Ok(0) => false,
            Ok(_) => matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes"),
            Err(e) => {
                tracing::warn!(error = %e, "TerminalBypassConsent: failed to read stdin");
                false
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TerminalBypassConsent;
    use helios_sandbox::consent::BypassConsent;
    use helios_sandbox::unavailable::SandboxUnavailable;

    fn reason() -> SandboxUnavailable {
        SandboxUnavailable::new("kvm-unavailable", "linux-x86_64", Some(false))
    }

    #[tokio::test]
    async fn headless_denies() {
        // `cargo test` never runs with a TTY on stdin — the branch returns
        // `false` immediately. This exercises the headless-deny contract.
        let consent = TerminalBypassConsent;
        let r = reason();
        assert!(!consent.ask(&r).await);
    }

    #[test]
    fn is_send_sync_static() {
        fn assert_send_sync_static<T: Send + Sync + 'static>() {}
        assert_send_sync_static::<TerminalBypassConsent>();
    }

    #[test]
    fn trait_object_safe() {
        let _: Box<dyn BypassConsent> = Box::new(TerminalBypassConsent);
    }
}
