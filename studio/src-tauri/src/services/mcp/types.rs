//! MCP connection state machine and status payload types.
//!
//! # ConnectionState
//!
//! [`ConnectionState`] models the lifecycle of a single MCP server connection.
//! Transitions are guarded via [`ConnectionState::transition_to`] which returns
//! a [`Result`] — invalid transitions are rejected rather than silently ignored
//! (T-11-01-2 mitigation).
//!
//! Valid transition matrix:
//! ```text
//! Pending  → Connected | Failed | NeedsAuth
//! Failed   → Pending | Disabled
//! NeedsAuth → Pending | Disabled
//! Connected → Pending | Failed | Disabled
//! Disabled  → Pending
//! ```

use serde::{Deserialize, Serialize};
use thiserror::Error;

// ---------------------------------------------------------------------------
// Error
// ---------------------------------------------------------------------------

/// Errors from MCP connection state operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum McpStateError {
    /// A transition that violates the guard matrix was attempted.
    #[error("invalid transition: {from:?} → {to:?}")]
    InvalidTransition {
        /// Source state.
        from: ConnectionState,
        /// Attempted target state.
        to: ConnectionState,
    },
}

// ---------------------------------------------------------------------------
// ConnectionState — stub (RED: tests should fail)
// ---------------------------------------------------------------------------

/// Lifecycle state of a single MCP server connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    /// The server is fully operational and tools are available.
    Connected,
    /// A non-recoverable connection failure occurred.
    Failed,
    /// The server requires OAuth before tools can be used.
    NeedsAuth,
    /// A connection attempt is in progress.
    Pending,
    /// The server has been administratively disabled.
    Disabled,
}

impl ConnectionState {
    /// Returns `true` when the current state allows disabling the server.
    #[must_use]
    pub fn can_disable(&self) -> bool {
        matches!(
            self,
            Self::Connected | Self::Failed | Self::NeedsAuth | Self::Pending
        )
    }

    /// Returns `true` when a reconnect attempt is permitted from this state.
    #[must_use]
    pub fn can_reconnect(&self) -> bool {
        matches!(self, Self::Failed | Self::Disabled)
    }

    /// Returns `true` when the state indicates OAuth is required.
    #[must_use]
    pub fn needs_auth(&self) -> bool {
        matches!(self, Self::NeedsAuth)
    }

    /// Returns `true` when the state is a terminal state that requires explicit
    /// action to leave (no automatic retries apply).
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Disabled)
    }

    /// Attempt a state transition, enforcing the guard matrix.
    ///
    /// # Errors
    ///
    /// Returns [`McpStateError::InvalidTransition`] when the transition is not
    /// permitted by the guard matrix.
    pub fn transition_to(&self, next: Self) -> Result<Self, McpStateError> {
        let allowed = match self {
            Self::Pending => matches!(next, Self::Connected | Self::Failed | Self::NeedsAuth),
            Self::Failed => matches!(next, Self::Pending | Self::Disabled),
            Self::NeedsAuth => matches!(next, Self::Pending | Self::Disabled),
            Self::Connected => matches!(next, Self::Pending | Self::Failed | Self::Disabled),
            Self::Disabled => matches!(next, Self::Pending),
        };

        if allowed {
            Ok(next)
        } else {
            Err(McpStateError::InvalidTransition {
                from: *self,
                to: next,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// McpServerStatusPayload
// ---------------------------------------------------------------------------

/// Payload carried by [`super::super::events::StudioEvent::McpServerStatusChanged`].
///
/// Contains only server name + state + optional error string — no secrets,
/// no PII (T-11-01-3 accepted risk).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct McpServerStatusPayload {
    /// Human-readable server name (matches the MCP config key).
    pub server_name: String,
    /// Current connection state.
    pub state: ConnectionState,
    /// Optional human-readable error context (populated on `Failed` or
    /// `NeedsAuth` states). Never contains secrets.
    pub error_message: Option<String>,
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- Guard method tests ---

    #[test]
    fn connected_can_disable_true_can_reconnect_false() {
        assert!(ConnectionState::Connected.can_disable());
        assert!(!ConnectionState::Connected.can_reconnect());
    }

    #[test]
    fn failed_can_reconnect_true_needs_auth_false() {
        assert!(ConnectionState::Failed.can_reconnect());
        assert!(!ConnectionState::Failed.needs_auth());
    }

    #[test]
    fn needs_auth_needs_auth_true_can_reconnect_false() {
        assert!(ConnectionState::NeedsAuth.needs_auth());
        assert!(!ConnectionState::NeedsAuth.can_reconnect());
    }

    #[test]
    fn pending_is_not_terminal_all_guards_false() {
        let s = ConnectionState::Pending;
        assert!(!s.is_terminal());
        assert!(!s.needs_auth());
        // can_disable is true for Pending (admin can abort a pending connection).
        assert!(s.can_disable());
        // can_reconnect is false for Pending (already mid-connect).
        assert!(!s.can_reconnect());
    }

    #[test]
    fn disabled_is_terminal_can_disable_false() {
        let s = ConnectionState::Disabled;
        assert!(s.is_terminal());
        assert!(!s.can_disable());
    }

    // --- Transition guard matrix tests ---

    #[test]
    fn pending_transitions_to_connected_failed_needsauth() {
        let p = ConnectionState::Pending;
        assert_eq!(
            p.transition_to(ConnectionState::Connected).unwrap(),
            ConnectionState::Connected
        );
        assert_eq!(
            p.transition_to(ConnectionState::Failed).unwrap(),
            ConnectionState::Failed
        );
        assert_eq!(
            p.transition_to(ConnectionState::NeedsAuth).unwrap(),
            ConnectionState::NeedsAuth
        );
        assert!(p.transition_to(ConnectionState::Pending).is_err());
        assert!(p.transition_to(ConnectionState::Disabled).is_err());
    }

    #[test]
    fn failed_transitions_to_pending_disabled_only() {
        let f = ConnectionState::Failed;
        assert_eq!(
            f.transition_to(ConnectionState::Pending).unwrap(),
            ConnectionState::Pending
        );
        assert_eq!(
            f.transition_to(ConnectionState::Disabled).unwrap(),
            ConnectionState::Disabled
        );
        assert!(f.transition_to(ConnectionState::Connected).is_err());
        assert!(f.transition_to(ConnectionState::NeedsAuth).is_err());
        assert!(f.transition_to(ConnectionState::Failed).is_err());
    }

    #[test]
    fn needsauth_transitions_to_pending_disabled_only() {
        let na = ConnectionState::NeedsAuth;
        assert_eq!(
            na.transition_to(ConnectionState::Pending).unwrap(),
            ConnectionState::Pending
        );
        assert_eq!(
            na.transition_to(ConnectionState::Disabled).unwrap(),
            ConnectionState::Disabled
        );
        assert!(na.transition_to(ConnectionState::Connected).is_err());
        assert!(na.transition_to(ConnectionState::Failed).is_err());
        assert!(na.transition_to(ConnectionState::NeedsAuth).is_err());
    }

    #[test]
    fn connected_transitions_to_pending_failed_disabled() {
        let c = ConnectionState::Connected;
        assert_eq!(
            c.transition_to(ConnectionState::Pending).unwrap(),
            ConnectionState::Pending
        );
        assert_eq!(
            c.transition_to(ConnectionState::Failed).unwrap(),
            ConnectionState::Failed
        );
        assert_eq!(
            c.transition_to(ConnectionState::Disabled).unwrap(),
            ConnectionState::Disabled
        );
        assert!(c.transition_to(ConnectionState::Connected).is_err());
        assert!(c.transition_to(ConnectionState::NeedsAuth).is_err());
    }

    #[test]
    fn disabled_transitions_to_pending_only() {
        let d = ConnectionState::Disabled;
        assert_eq!(
            d.transition_to(ConnectionState::Pending).unwrap(),
            ConnectionState::Pending
        );
        assert!(d.transition_to(ConnectionState::Connected).is_err());
        assert!(d.transition_to(ConnectionState::Failed).is_err());
        assert!(d.transition_to(ConnectionState::NeedsAuth).is_err());
        assert!(d.transition_to(ConnectionState::Disabled).is_err());
    }

    #[test]
    fn invalid_transition_error_has_correct_from_to() {
        let err = ConnectionState::Disabled
            .transition_to(ConnectionState::Connected)
            .unwrap_err();
        assert_eq!(
            err,
            McpStateError::InvalidTransition {
                from: ConnectionState::Disabled,
                to: ConnectionState::Connected,
            }
        );
    }

    // --- Payload serde round-trip ---

    #[test]
    fn mcp_server_status_payload_serde_round_trip() {
        let payload = McpServerStatusPayload {
            server_name: "github".to_string(),
            state: ConnectionState::Connected,
            error_message: None,
        };
        let json = serde_json::to_string(&payload).expect("serialize");
        let round_trip: McpServerStatusPayload = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(round_trip.server_name, "github");
        assert_eq!(round_trip.state, ConnectionState::Connected);
        assert!(round_trip.error_message.is_none());
    }

    #[test]
    fn mcp_server_status_payload_with_error_message() {
        let payload = McpServerStatusPayload {
            server_name: "slack".to_string(),
            state: ConnectionState::Failed,
            error_message: Some("connection refused".to_string()),
        };
        let json = serde_json::to_string(&payload).expect("serialize");
        assert!(json.contains("connection refused"));
        let round_trip: McpServerStatusPayload = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            round_trip.error_message.as_deref(),
            Some("connection refused")
        );
    }
}
