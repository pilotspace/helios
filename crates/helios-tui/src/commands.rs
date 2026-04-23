//! Static slash-command registry (D-40 — exactly 5 alpha commands).
//!
//! Commands are resolved from typed input in the slash palette (UI-SPEC §8).
//! Names and help text are the authoritative alpha set — adding a command
//! is a breaking change to the palette and the snapshot tests.

/// A registered slash command.
#[derive(Debug, Clone, Copy)]
pub struct Command {
    /// Command name, `/`-prefixed.
    pub name: &'static str,
    /// One-line help text rendered on the palette row.
    pub help: &'static str,
}

/// Alpha command registry (D-40 — verbatim 5 entries, in the order shown in
/// the palette).
pub const ALPHA_COMMANDS: &[Command] = &[
    Command {
        name: "/clear",
        help: "Clear transcript",
    },
    Command {
        name: "/help",
        help: "Show keybindings",
    },
    Command {
        name: "/model",
        help: "Switch model",
    },
    Command {
        name: "/plan",
        help: "Toggle plan mode",
    },
    Command {
        name: "/replay",
        help: "Replay session",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_commands_has_exactly_five_entries() {
        assert_eq!(ALPHA_COMMANDS.len(), 5);
    }

    #[test]
    fn alpha_commands_names_match_spec() {
        let names: Vec<&str> = ALPHA_COMMANDS.iter().map(|c| c.name).collect();
        assert_eq!(names, vec!["/clear", "/help", "/model", "/plan", "/replay"]);
    }
}
