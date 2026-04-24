//! Theme — six-color palette + terminal-capability probe + no-unicode fallback.
//!
//! Design Brief §Palette (amber, warm-white, warm-gray, lichen, copper, fog).
//! Truecolor → 256 → 16 fallback ladder keeps the brand amber recognizable
//! on every terminal we target. No-unicode table pre-computes ASCII
//! replacements for the glyphs used by the Radiance Gutter, Sun Prompt,
//! and plan-tree branches so `HELIOS_NO_UNICODE=1` degrades gracefully.

use ratatui::style::Color;

/// Terminal color capability — detected via `COLORTERM` / `TERM` env vars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorCapability {
    /// 24-bit truecolor (`COLORTERM=truecolor` or `24bit`).
    TrueColor,
    /// 256 colors (TERM contains `256color`).
    Ansi256,
    /// 16 ANSI colors — safe fallback.
    Ansi16,
}

/// Environment facade for capability detection. Pure input → pure output
/// keeps the probe unit-testable without touching the real process env.
#[derive(Debug, Default, Clone)]
pub struct Env {
    /// Value of `COLORTERM` (may be empty).
    pub colorterm: String,
    /// Value of `TERM` (may be empty).
    pub term: String,
    /// Value of `HELIOS_NO_UNICODE` — any non-empty string disables unicode.
    pub no_unicode: String,
}

impl Env {
    /// Read the process environment into an [`Env`] snapshot.
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            colorterm: std::env::var("COLORTERM").unwrap_or_default(),
            term: std::env::var("TERM").unwrap_or_default(),
            no_unicode: std::env::var("HELIOS_NO_UNICODE").unwrap_or_default(),
        }
    }
}

/// Detect color capability from env. Pure function — caller supplies env.
#[must_use]
pub fn detect_capability(env: &Env) -> ColorCapability {
    let c = env.colorterm.to_ascii_lowercase();
    if c.contains("truecolor") || c.contains("24bit") {
        return ColorCapability::TrueColor;
    }
    if env.term.contains("256color") {
        return ColorCapability::Ansi256;
    }
    ColorCapability::Ansi16
}

/// High-contrast / colorblind modes toggled by CLI flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContrastMode {
    /// Normal brand palette.
    #[default]
    Normal,
    /// High-contrast: swap mid-luminance grays for white/black.
    High,
}

/// The six-color palette, resolved for the current capability tier.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Color capability in effect.
    pub capability: ColorCapability,
    /// Contrast mode in effect.
    pub contrast: ContrastMode,
    /// Colorblind-safe palette toggle (swap copper→fog for red/green axis).
    pub colorblind: bool,
    /// Unicode permitted (false → use ASCII fallback table).
    pub unicode: bool,
    /// Brand amber (`#FFA03C`).
    pub amber: Color,
    /// Warm white (`#ECE4D7`).
    pub warm_white: Color,
    /// Warm gray (`#6B625A`).
    pub warm_gray: Color,
    /// Lichen green (`#7FB877`).
    pub lichen: Color,
    /// Copper red (`#C85A3F`).
    pub copper: Color,
    /// Fog blue (`#7E9AA8`).
    pub fog: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_env(&Env::default())
    }
}

impl Theme {
    /// Resolve theme from an [`Env`] snapshot.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        Self::resolve(
            detect_capability(env),
            ContrastMode::Normal,
            false,
            env.no_unicode.is_empty(),
        )
    }

    /// Resolve theme with explicit flags — used by CLI wiring.
    #[must_use]
    pub fn resolve(
        capability: ColorCapability,
        contrast: ContrastMode,
        colorblind: bool,
        unicode: bool,
    ) -> Self {
        let (amber, warm_white, warm_gray, lichen, copper, fog) = match capability {
            ColorCapability::TrueColor => (
                Color::Rgb(0xFF, 0xA0, 0x3C),
                Color::Rgb(0xEC, 0xE4, 0xD7),
                Color::Rgb(0x6B, 0x62, 0x5A),
                Color::Rgb(0x7F, 0xB8, 0x77),
                Color::Rgb(0xC8, 0x5A, 0x3F),
                Color::Rgb(0x7E, 0x9A, 0xA8),
            ),
            ColorCapability::Ansi256 => (
                Color::Indexed(208), // amber → 208 (orange)
                Color::Indexed(230), // warm-white
                Color::Indexed(242), // warm-gray
                Color::Indexed(108), // lichen
                Color::Indexed(167), // copper
                Color::Indexed(109), // fog
            ),
            ColorCapability::Ansi16 => (
                Color::Yellow,
                Color::White,
                Color::DarkGray,
                Color::Green,
                Color::Red,
                Color::Cyan,
            ),
        };

        let mut theme = Self {
            capability,
            contrast,
            colorblind,
            unicode,
            amber,
            warm_white,
            warm_gray,
            lichen,
            copper,
            fog,
        };

        if colorblind {
            // Red/green is the classic deuteranopia failure — remap copper
            // (red channel) to fog so pass/fail stays distinguishable on
            // hue + luminance, not hue alone.
            theme.copper = theme.fog;
        }
        if matches!(contrast, ContrastMode::High) {
            theme.warm_gray = match capability {
                ColorCapability::TrueColor => Color::Rgb(0xA0, 0x98, 0x90),
                _ => Color::Gray,
            };
        }
        theme
    }

    /// Outer pane border style — single-line warm-gray.
    #[must_use]
    pub fn outer_border(self) -> Color {
        self.warm_gray
    }

    /// Inner widget border — amber when focused, warm-gray when idle.
    /// Callers pass `focused` to pick.
    #[must_use]
    pub fn inner_border(self, focused: bool) -> Color {
        if focused { self.amber } else { self.warm_gray }
    }

    /// Map a glyph to its rendering form. When `unicode` is false, route
    /// through the ASCII fallback table (`⊙→@`, `●→*`, box-drawing→ASCII).
    #[must_use]
    pub fn glyph(self, g: &str) -> &str {
        if self.unicode {
            return g;
        }
        ascii_fallback(g)
    }
}

/// Static ASCII fallback table — bound by the six-signature-element brief.
#[must_use]
pub fn ascii_fallback(g: &str) -> &str {
    match g {
        // Warning glyph.
        "⚠" => "!",
        // Sun prompt glyphs.
        "⊙" => "@",
        "⊚" => "o",
        "⊛" => "O",
        "⊕" => "@",
        "●" => "*",
        "◉" => "@",
        // Radiance gutter.
        "╎" => ":",
        "│" => "|",
        "┃" => "|",
        // Tree branches.
        "├─" => "|-",
        "└─" => "`-",
        // Rounded box corners.
        "╭" => "+",
        "╮" => "+",
        "╰" => "+",
        "╯" => "+",
        "─" => "-",
        // Sparkline blocks.
        "▁" | "▂" | "▃" | "▄" | "▅" | "▆" | "▇" | "█" => "#",
        "·" => ".",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truecolor_env_picks_rgb_amber() {
        let env = Env {
            colorterm: "truecolor".into(),
            term: "xterm-256color".into(),
            no_unicode: String::new(),
        };
        let t = Theme::from_env(&env);
        assert_eq!(t.capability, ColorCapability::TrueColor);
        assert_eq!(t.amber, Color::Rgb(0xFF, 0xA0, 0x3C));
    }

    #[test]
    fn ansi256_env_picks_indexed_208() {
        let env = Env {
            colorterm: String::new(),
            term: "xterm-256color".into(),
            no_unicode: String::new(),
        };
        let t = Theme::from_env(&env);
        assert_eq!(t.capability, ColorCapability::Ansi256);
        assert_eq!(t.amber, Color::Indexed(208));
    }

    #[test]
    fn ansi16_fallback_picks_yellow() {
        let env = Env {
            colorterm: String::new(),
            term: "dumb".into(),
            no_unicode: String::new(),
        };
        let t = Theme::from_env(&env);
        assert_eq!(t.capability, ColorCapability::Ansi16);
        assert_eq!(t.amber, Color::Yellow);
    }

    #[test]
    fn no_unicode_env_routes_glyphs_to_ascii() {
        let env = Env {
            colorterm: "truecolor".into(),
            term: "xterm".into(),
            no_unicode: "1".into(),
        };
        let t = Theme::from_env(&env);
        assert!(!t.unicode);
        assert_eq!(t.glyph("⊙"), "@");
        assert_eq!(t.glyph("╎"), ":");
        assert_eq!(t.glyph("├─"), "|-");
    }

    #[test]
    fn colorblind_remaps_copper_to_fog() {
        let t = Theme::resolve(ColorCapability::TrueColor, ContrastMode::Normal, true, true);
        assert_eq!(t.copper, t.fog);
    }

    #[test]
    fn inner_border_focused_uses_amber() {
        let t = Theme::default();
        assert_eq!(t.inner_border(true), t.amber);
        assert_eq!(t.inner_border(false), t.warm_gray);
    }
}
