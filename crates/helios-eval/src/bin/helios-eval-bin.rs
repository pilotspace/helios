//! Thin Helios eval binary. Body lands in Plan 07-03 (OpenRouter provider
//! wiring, `--provider` / `--model` flags, evidence-run convention).
//!
//! Exits with code `64` (EX_USAGE) when invoked before the 07-03
//! implementation lands — signalling "not yet usable" distinctly from
//! `0` success and `1` generic error.
fn main() {
    eprintln!("helios-eval-bin: not yet implemented (Plan 07-03)");
    std::process::exit(64);
}
