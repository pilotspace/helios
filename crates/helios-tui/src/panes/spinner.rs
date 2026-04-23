//! The Helios Phase Wheel — signature spinner system (D-39 v2).
//!
//! Brand-load-bearing. Helios has no app icon; the Phase Wheel is the project's
//! visual identity. Five glyph sequences mirror the Plan → Act → Verify → Reflect
//! loop and let users read the agent's state from a single character. The peak
//! frame of [`SpinnerKind::Helios`] (`'⊙'`, astrological sun symbol) is THE
//! Helios logo glyph.
//!
//! The frame sets are verbatim from CONTEXT.md D-39 v2 and must not be
//! weakened without product approval — brand-regression guards in the test
//! module exist specifically to catch silent drift.

use std::time::{Duration, Instant};

use ratatui::style::Color;

/// Loop-phase indicator. Each variant has its own glyph sequence and color.
/// `Helios` is the default — used when no specific phase context exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinnerKind {
    /// "The Helios Eye" — iris opening to the astrological sun symbol `⊙` then closing.
    Helios,
    /// Clock-with-hour-hand cardinals — "deliberation through time".
    Plan,
    /// Quadrant blocks rotating — bold work, deliberately not braille.
    Act,
    /// Single dot orbiting the cell perimeter — scanner / radar.
    Verify,
    /// Sparkle breath ending at Helios frame 0 — visually bridges Reflect → Helios.
    Reflect,
}

/// "The Helios Eye." Peak frame `⊙` = astrological sun symbol (THE Helios logo).
pub(crate) const HELIOS_FRAMES: &[char] = &['◌', '◯', '◎', '◉', '⊙', '◉', '◎', '◯'];
/// Clock-with-hour-hand cardinals (NW, NE, SE, SW) — U+25F4..25F7.
pub(crate) const PLAN_FRAMES: &[char] = &['◴', '◷', '◶', '◵'];
/// Quadrant blocks (lower-left, upper-left, upper-right, lower-right) — U+2596..2597.
pub(crate) const ACT_FRAMES: &[char] = &['▖', '▘', '▝', '▗'];
/// Single braille dot traveling around the cell perimeter.
pub(crate) const VERIFY_FRAMES: &[char] = &['⡀', '⠄', '⠂', '⠁', '⠈', '⠐', '⠠', '⢀'];
/// Sparkle breath: dot → 4-pt → 6-pt → 8-pt `✺` → 6-pt → 4-pt → dot → Helios closed eye `◌`.
pub(crate) const REFLECT_FRAMES: &[char] = &['·', '✦', '✧', '✺', '✧', '✦', '·', '◌'];

/// Canonical tick interval. Matches the 80 ms cadence in CONTEXT.md D-39 v2.
const ADVANCE: Duration = Duration::from_millis(80);

impl SpinnerKind {
    const fn frames(self) -> &'static [char] {
        match self {
            Self::Helios => HELIOS_FRAMES,
            Self::Plan => PLAN_FRAMES,
            Self::Act => ACT_FRAMES,
            Self::Verify => VERIFY_FRAMES,
            Self::Reflect => REFLECT_FRAMES,
        }
    }

    /// Semantic palette tie-in (UI-SPEC §3). Renderers SHOULD honor this hint.
    /// `NO_COLOR=1` callers should collapse the result to [`Color::Reset`] at
    /// the draw boundary, not here.
    ///
    /// Note: `Plan` and `Verify` intentionally share `Color::Yellow` per
    /// UI-SPEC §3 — they are distinct phases but share the "caution / thinking"
    /// hue. The explicit match arms are retained for readability.
    #[must_use]
    #[allow(clippy::match_same_arms)]
    pub const fn color_hint(self) -> Color {
        match self {
            Self::Helios => Color::Rgb(255, 176, 0),
            Self::Plan => Color::Yellow,
            Self::Act => Color::Cyan,
            Self::Verify => Color::Yellow,
            Self::Reflect => Color::Magenta,
        }
    }
}

/// Phase-aware spinner. Glyph + color reflect the current loop phase.
///
/// Advance policy: [`Self::tick`] advances the frame cursor if ≥ 80 ms have
/// elapsed since `last_advance`; otherwise it is a no-op. Switching kind via
/// [`Self::set_kind`] resets the frame cursor to 0 so phase transitions feel
/// intentional rather than jagged.
#[derive(Debug, Clone)]
pub struct Spinner {
    kind: SpinnerKind,
    frame: usize,
    last_advance: Instant,
}

impl Spinner {
    /// Construct a spinner defaulted to [`SpinnerKind::Helios`].
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self::with_kind(SpinnerKind::Helios, now)
    }

    /// Construct a spinner with an explicit kind.
    #[must_use]
    pub fn with_kind(kind: SpinnerKind, now: Instant) -> Self {
        Self {
            kind,
            frame: 0,
            last_advance: now,
        }
    }

    /// Current kind.
    #[must_use]
    pub fn kind(&self) -> SpinnerKind {
        self.kind
    }

    /// Switch kind. Resets the frame cursor to 0 so transitions feel
    /// intentional, not jagged. A no-op if `kind` is unchanged.
    pub fn set_kind(&mut self, kind: SpinnerKind) {
        if kind != self.kind {
            self.kind = kind;
            self.frame = 0;
        }
    }

    /// Current glyph.
    #[must_use]
    pub fn glyph(&self) -> char {
        self.kind.frames()[self.frame]
    }

    /// Current color hint (delegates to [`SpinnerKind::color_hint`]).
    #[must_use]
    pub fn color_hint(&self) -> Color {
        self.kind.color_hint()
    }

    /// Advance the frame cursor if ≥ 80 ms elapsed since the last advance.
    /// Wraps at `frames().len()`.
    pub fn tick(&mut self, now: Instant) {
        if now.duration_since(self.last_advance) >= ADVANCE {
            self.frame = (self.frame + 1) % self.kind.frames().len();
            self.last_advance = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1. BRAND REGRESSION GUARDS — do not weaken without product approval.

    #[test]
    fn helios_eye_peaks_at_astrological_sun_glyph() {
        assert_eq!(
            HELIOS_FRAMES[4], '⊙',
            "the Helios logo character must be at frame 4"
        );
    }

    #[test]
    fn plan_clock_cycles_four_cardinal_dials() {
        assert_eq!(PLAN_FRAMES, &['◴', '◷', '◶', '◵']);
    }

    #[test]
    fn act_quadrant_blocks_rotate_not_braille() {
        assert_eq!(
            ACT_FRAMES,
            &['▖', '▘', '▝', '▗'],
            "Act spinner MUST NOT be braille (anti-brand)"
        );
        for c in ACT_FRAMES {
            assert!(!('⠀'..='⣿').contains(c), "{c:?} is in the braille block");
        }
    }

    #[test]
    fn verify_dot_sweeps_eight_perimeter_points() {
        assert_eq!(VERIFY_FRAMES.len(), 8);
        let unique: std::collections::HashSet<_> = VERIFY_FRAMES.iter().collect();
        assert_eq!(unique.len(), 8, "all 8 perimeter points must be distinct");
    }

    #[test]
    fn reflect_breath_ends_at_helios_closed_eye() {
        assert_eq!(
            REFLECT_FRAMES[7], '◌',
            "Reflect's last frame must equal Helios frame 0 (cycle bridge)"
        );
        assert_eq!(REFLECT_FRAMES[7], HELIOS_FRAMES[0]);
    }

    // 2. STATE-MACHINE CORRECTNESS.

    #[test]
    fn helios_eye_advances_eight_frames_then_wraps() {
        let t0 = Instant::now();
        let mut s = Spinner::new(t0);
        let g0 = s.glyph();
        for i in 1..=8 {
            s.tick(t0 + Duration::from_millis(80 * i));
        }
        assert_eq!(s.glyph(), g0, "8 ticks → wrapped to frame 0");
        let mut s2 = Spinner::new(t0);
        s2.tick(t0 + Duration::from_millis(80));
        assert_ne!(s2.glyph(), g0, "one tick should advance frame");
    }

    #[test]
    fn set_kind_resets_frame_to_zero() {
        let t0 = Instant::now();
        let mut s = Spinner::new(t0);
        s.tick(t0 + Duration::from_millis(80));
        s.tick(t0 + Duration::from_millis(160));
        s.tick(t0 + Duration::from_millis(240));
        assert_ne!(s.glyph(), HELIOS_FRAMES[0], "moved off frame 0");
        s.set_kind(SpinnerKind::Act);
        assert_eq!(s.glyph(), '▖', "set_kind resets to Act frame 0");
    }

    #[test]
    fn tick_below_eighty_ms_does_not_advance() {
        let t0 = Instant::now();
        let mut s = Spinner::new(t0);
        let g0 = s.glyph();
        s.tick(t0 + Duration::from_millis(79));
        assert_eq!(s.glyph(), g0, "below threshold → no advance");
        s.tick(t0 + Duration::from_millis(80));
        assert_ne!(s.glyph(), g0, "at threshold → advance");
    }
}
