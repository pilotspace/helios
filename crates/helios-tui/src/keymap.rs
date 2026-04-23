//! Data-driven keybindings (D-36). Event dispatch = `Keymap::lookup(key).map(dispatch)`.
//!
//! **RED STUB** — filled in by the Task 1 GREEN commit.

#![allow(dead_code, missing_docs)]

use std::collections::HashMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Hashable key combo (stub).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

impl KeyCombo {
    #[must_use]
    pub const fn new(code: KeyCode, mods: KeyModifiers) -> Self {
        Self { code, mods }
    }
    #[must_use]
    pub fn from_event(ev: &KeyEvent) -> Self {
        Self {
            code: ev.code,
            mods: ev.modifiers,
        }
    }
}

/// Dispatchable action (stub).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Submit,
    Cancel,
    QuitTap,
    CycleMode,
    OpenPalette,
    StubToast(&'static str),
    Approve,
    Deny,
    PaletteUp,
    PaletteDown,
    PaletteConfirm,
    PaletteCancel,
}

/// Cycle-mode keys — stub returns empty slice.
#[must_use]
pub fn cycle_mode_keys() -> &'static [(KeyCode, KeyModifiers)] {
    &[]
}

/// Locked alpha keymap (stub — empty bindings).
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: HashMap<KeyCombo, Action>,
}

impl Keymap {
    #[must_use]
    pub fn alpha() -> Self {
        Self {
            bindings: HashMap::new(),
        }
    }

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
