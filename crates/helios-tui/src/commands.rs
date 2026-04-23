//! Static slash-command registry (D-40 — exactly 5 alpha commands).
//!
//! **RED STUB** — filled in by the Task 1 GREEN commit.

#![allow(dead_code, missing_docs)]

/// A registered slash command.
#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub name: &'static str,
    pub help: &'static str,
}

/// Alpha command registry (D-40). STUB is empty — populated in GREEN.
pub const ALPHA_COMMANDS: &[Command] = &[];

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
