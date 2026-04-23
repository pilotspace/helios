//! Data-driven keybindings (D-36). Event dispatch = `Keymap::lookup(key).map(dispatch)`.
//!
//! Register every UI-SPEC §6 Idle-state binding in the [`Keymap::alpha`]
//! constructor. Dispatch is a pure `HashMap` lookup — no hand-written match arms
//! in the event loop. Stub keys (Ctrl+R / Ctrl+B / `#`) resolve to
//! [`Action::StubToast`] whose payload is the user-visible toast text.
//!
//! **Layout caveat:** `#` is a shifted key on US layouts — crossterm may emit
//! it with [`KeyModifiers::SHIFT`] in practice. The binding registered here
//! uses `KeyModifiers::NONE` per UI-SPEC §6 verbatim. 09-05 integration tests
//! will surface the shift-modifier variance if it matters; the fix is a 2-line
//! additional binding and is deliberately out of scope for 09-03.

use std::collections::HashMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Hashable key combo — the (code, modifiers) pair that keys into the keymap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    /// Crossterm key code.
    pub code: KeyCode,
    /// Modifier mask (Ctrl/Alt/Shift).
    pub mods: KeyModifiers,
}

impl KeyCombo {
    /// Build a combo from const parts.
    #[must_use]
    pub const fn new(code: KeyCode, mods: KeyModifiers) -> Self {
        Self { code, mods }
    }

    /// Extract the combo from a [`KeyEvent`]. `kind` + `state` are dropped —
    /// the caller is expected to pre-filter on [`ratatui::crossterm::event::KeyEventKind::Press`].
    #[must_use]
    pub fn from_event(ev: &KeyEvent) -> Self {
        Self {
            code: ev.code,
            mods: ev.modifiers,
        }
    }
}

/// A dispatchable action — the semantic intent a keybinding resolves to. The
/// App state machine routes each variant to its handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Submit the current input (Idle → Streaming).
    Submit,
    /// Cancel current stream OR clear input when Idle.
    Cancel,
    /// Register a Ctrl+C tap against [`crate::event::QuitLatch`].
    QuitTap,
    /// Cycle permission mode (default → plan → bypass → default).
    CycleMode,
    /// Open the slash palette modal.
    OpenPalette,
    /// Deferred-feature toast (payload = toast text).
    StubToast(&'static str),
    /// Approve the pending approval request.
    Approve,
    /// Deny the pending approval request.
    Deny,
    /// Move palette highlight up.
    PaletteUp,
    /// Move palette highlight down.
    PaletteDown,
    /// Confirm palette selection.
    PaletteConfirm,
    /// Close the palette.
    PaletteCancel,
}

/// Cycle-mode key alternatives (D-38 — Windows VT falls back to Alt+m when
/// `BackTab` is swallowed by the terminal).
#[must_use]
pub fn cycle_mode_keys() -> &'static [(KeyCode, KeyModifiers)] {
    #[cfg(windows)]
    {
        &[
            (KeyCode::BackTab, KeyModifiers::NONE),
            (KeyCode::Char('m'), KeyModifiers::ALT),
        ]
    }
    #[cfg(not(windows))]
    {
        &[(KeyCode::BackTab, KeyModifiers::NONE)]
    }
}

/// Locked alpha keymap registering every UI-SPEC §6 Idle-state row.
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: HashMap<KeyCombo, Action>,
}

impl Keymap {
    /// Build the alpha keymap.
    #[must_use]
    pub fn alpha() -> Self {
        let mut b = HashMap::new();
        b.insert(
            KeyCombo::new(KeyCode::Enter, KeyModifiers::NONE),
            Action::Submit,
        );
        b.insert(
            KeyCombo::new(KeyCode::Esc, KeyModifiers::NONE),
            Action::Cancel,
        );
        b.insert(
            KeyCombo::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Action::QuitTap,
        );
        for (code, mods) in cycle_mode_keys() {
            b.insert(KeyCombo::new(*code, *mods), Action::CycleMode);
        }
        b.insert(
            KeyCombo::new(KeyCode::Char('/'), KeyModifiers::NONE),
            Action::OpenPalette,
        );
        // Stub keys (D-15): deferred features render a 2 s toast.
        b.insert(
            KeyCombo::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
            Action::StubToast("[ Ctrl+R search ] deferred to v0.2.0"),
        );
        b.insert(
            KeyCombo::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
            Action::StubToast("[ Ctrl+B background subagent ] deferred to v0.2.0"),
        );
        b.insert(
            KeyCombo::new(KeyCode::Char('#'), KeyModifiers::NONE),
            Action::StubToast("[ # HELIOS.md append ] deferred to v0.2.0"),
        );
        Self { bindings: b }
    }

    /// Resolve a `KeyEvent` to an [`Action`], if any binding matches.
    #[must_use]
    pub fn lookup(&self, ev: &KeyEvent) -> Option<Action> {
        self.bindings.get(&KeyCombo::from_event(ev)).copied()
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::alpha()
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyEventKind, KeyEventState};

    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn keymap_lookup_returns_submit_for_enter() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::Enter, KeyModifiers::NONE)),
            Some(Action::Submit)
        );
    }

    #[test]
    fn keymap_lookup_returns_stub_toast_for_ctrl_r() {
        match Keymap::alpha().lookup(&key(KeyCode::Char('r'), KeyModifiers::CONTROL)) {
            Some(Action::StubToast(_)) => {},
            other => panic!("expected StubToast, got {other:?}"),
        }
    }

    #[test]
    fn keymap_lookup_cycle_mode_backtab() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::BackTab, KeyModifiers::NONE)),
            Some(Action::CycleMode)
        );
    }

    #[cfg(windows)]
    #[test]
    fn keymap_lookup_cycle_mode_alt_m_on_windows() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::Char('m'), KeyModifiers::ALT)),
            Some(Action::CycleMode)
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn keymap_no_alt_m_outside_windows() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::Char('m'), KeyModifiers::ALT)),
            None
        );
    }

    #[test]
    fn keymap_lookup_open_palette_on_slash() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::Char('/'), KeyModifiers::NONE)),
            Some(Action::OpenPalette)
        );
    }

    #[test]
    fn keymap_lookup_quit_tap_on_ctrl_c() {
        assert_eq!(
            Keymap::alpha().lookup(&key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Action::QuitTap)
        );
    }
}
