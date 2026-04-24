//! Motion — four named animation patterns.
//!
//! `--motion reduced` collapses every pattern to a single static frame so
//! low-vestibular-tolerance users and CI snapshots both stay still. Each
//! pattern is a pure `fn(tick, mode) -> &'static str` — no `Instant`, no
//! clock; callers pass a monotonically-increasing tick counter driven by
//! the existing 33 ms tick loop.

/// Global motion mode — passed into the App once at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionMode {
    /// Full animation (default).
    #[default]
    Full,
    /// Reduced motion — every pattern locks to frame 0.
    Reduced,
}

impl MotionMode {
    /// Returns frame 0 when reduced, else `tick % len`.
    #[must_use]
    pub fn pick(self, tick: u64, frames: &[&'static str]) -> &'static str {
        if frames.is_empty() {
            return "";
        }
        if matches!(self, Self::Reduced) {
            return frames[0];
        }
        let len = frames.len();
        #[allow(clippy::cast_possible_truncation)]
        let idx = (tick % (len as u64)) as usize;
        frames[idx]
    }
}

/// Gutter pulse — idle→composing→active state glyphs.
pub const GUTTER_IDLE: &str = "╎";
/// Gutter pulse — composing.
pub const GUTTER_COMPOSING: &str = "│";
/// Gutter pulse — active.
pub const GUTTER_ACTIVE: &str = "┃";

/// Sun-prompt rotation frames (thinking state).
pub const SUN_PROMPT_THINKING: &[&str] = &["⊚", "⊛"];
/// Sun-prompt idle.
pub const SUN_PROMPT_IDLE: &str = "⊙";
/// Sun-prompt streaming.
pub const SUN_PROMPT_STREAMING: &str = "⊕";

/// Status-dot breathing (for idle live-indicators).
pub const STATUS_DOT_BREATHING: &[&str] = &["·", "•", "●", "•"];

/// Thinking spinner — braille frames identical to the existing Phase Wheel.
pub const THINKING_SPINNER_BRAILLE: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Minimum tick interval (ms) for sun-prompt rotation per brief (200 ms).
pub const SUN_PROMPT_TICK_MS: u64 = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_returns_frame_zero() {
        let frames = &["a", "b", "c"];
        assert_eq!(MotionMode::Reduced.pick(0, frames), "a");
        assert_eq!(MotionMode::Reduced.pick(1, frames), "a");
        assert_eq!(MotionMode::Reduced.pick(99, frames), "a");
    }

    #[test]
    fn full_motion_cycles_frames() {
        let frames = &["a", "b", "c"];
        assert_eq!(MotionMode::Full.pick(0, frames), "a");
        assert_eq!(MotionMode::Full.pick(1, frames), "b");
        assert_eq!(MotionMode::Full.pick(2, frames), "c");
        assert_eq!(MotionMode::Full.pick(3, frames), "a");
    }

    #[test]
    fn empty_frames_returns_empty() {
        assert_eq!(MotionMode::Full.pick(0, &[]), "");
    }
}
