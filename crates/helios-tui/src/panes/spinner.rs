//! The Helios Phase Wheel — signature spinner system (D-39 v2).
//!
//! Brand-load-bearing STUB (Task 1 RED gate). Real frame sets + tick logic
//! land in the GREEN gate; this stub exists so the RED tests compile, fail
//! for the right reasons, and demonstrate the TDD fail-fast invariant.

#![allow(dead_code, missing_docs)]

use std::time::Instant;

use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinnerKind {
    Helios,
    Plan,
    Act,
    Verify,
    Reflect,
}

// Deliberately-wrong stub frames so the RED brand-regression guards fail.
pub(crate) const HELIOS_FRAMES: &[char] = &['?'];
pub(crate) const PLAN_FRAMES: &[char] = &['?'];
pub(crate) const ACT_FRAMES: &[char] = &['?'];
pub(crate) const VERIFY_FRAMES: &[char] = &['?'];
pub(crate) const REFLECT_FRAMES: &[char] = &['?'];

impl SpinnerKind {
    pub const fn color_hint(self) -> Color {
        Color::Reset
    }
}

#[derive(Debug, Clone)]
pub struct Spinner {
    kind: SpinnerKind,
    frame: usize,
    last_advance: Instant,
}

impl Spinner {
    pub fn new(now: Instant) -> Self {
        Self {
            kind: SpinnerKind::Helios,
            frame: 0,
            last_advance: now,
        }
    }

    pub fn with_kind(kind: SpinnerKind, now: Instant) -> Self {
        Self {
            kind,
            frame: 0,
            last_advance: now,
        }
    }

    pub fn kind(&self) -> SpinnerKind {
        self.kind
    }

    pub fn set_kind(&mut self, _kind: SpinnerKind) {
        // stub: intentionally no-op so RED test catches missing reset.
    }

    pub fn glyph(&self) -> char {
        '?'
    }

    pub fn color_hint(&self) -> Color {
        Color::Reset
    }

    pub fn tick(&mut self, _now: Instant) {
        // stub: intentionally no-op.
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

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
            assert!(
                !('⠀'..='⣿').contains(c),
                "{c:?} is in the braille block"
            );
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

    #[test]
    fn helios_eye_advances_eight_frames_then_wraps() {
        let t0 = Instant::now();
        let mut s = Spinner::new(t0);
        let g0 = s.glyph();
        for i in 1..=8 {
            s.tick(t0 + Duration::from_millis(80 * i));
        }
        assert_eq!(s.glyph(), g0, "8 ticks → wrapped to frame 0");
        // also require that we moved *somewhere* in the middle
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
