#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! `xtask` — workspace maintenance commands.
//!
//! **Wave 0 status:** STUB. The `check-layers` subcommand currently exits 0
//! unconditionally so `cargo build --workspace` succeeds in Plans 02 and 03.
//! Plan 04 (`04-traits-xtask-doc-PLAN.md`) replaces this body with real
//! manifest parsing + tier enforcement + fuzz tests.

use std::process::ExitCode;

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1);
    match cmd.as_deref() {
        Some("check-layers") => {
            println!("xtask check-layers: STUB (Plan 04 will implement)");
            ExitCode::SUCCESS
        },
        Some(other) => {
            eprintln!("xtask: unknown subcommand `{other}`");
            ExitCode::from(2)
        },
        None => {
            eprintln!("xtask: no subcommand given; try `cargo xtask check-layers`");
            ExitCode::from(2)
        },
    }
}
