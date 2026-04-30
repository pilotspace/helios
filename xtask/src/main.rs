#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `xtask` — workspace maintenance commands.
//!
//! # `cargo xtask check-layers`
//!
//! Phase 1 Plan 04 ships the real implementation that replaces the Plan 01
//! STUB. The subcommand parses the workspace root `Cargo.toml` and every
//! member manifest via the `cargo_toml` crate, then enforces the tier rules
//! locked by D-20 / RESEARCH §10.1.
//!
//! ## Tier mapping (D-20)
//!
//! | Tier | Crate(s)                                                      |
//! |------|---------------------------------------------------------------|
//! | 0    | `helios-core`                                                 |
//! | 1    | `helios-memory`, `helios-provider`, `helios-tools`, `helios-sandbox` |
//! | 2    | `helios-engine`                                               |
//! | 3    | `helios-eval`                                                 |
//! | 4    | `helios-cli`, `helios-tui`, `helios-sdk-py`                   |
//! | 5    | `helios-studio`                                               |
//! | —    | `xtask` — no helios-\* deps permitted                         |
//!
//! Rule: a crate at tier `N` may depend on `helios-*` crates at tier `< N`.
//! `helios-core` (tier 0) MUST NOT depend on any other helios crate.
//! Violations are reported to `stderr` and the process exits with code 1.
//! Fuzz safety (RESEARCH §10.3): malformed member manifests produce a SOFT
//! violation (string describing the parse failure) rather than a panic, so
//! adversarial inputs cannot crash the linter.
//!
//! ## Resolution root
//!
//! The workspace root defaults to the process's current working directory
//! (cargo sets this to the workspace root when running `cargo xtask`). Tests
//! point the binary at a fixture directory by setting the
//! `HELIOS_WORKSPACE_ROOT` environment variable.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use cargo_toml::Manifest;

/// Map a crate name to its enforcement tier. Returns `None` for crates
/// outside the `helios-*` family (e.g., `xtask`), which are skipped by the
/// linter.
#[must_use]
fn tier_for(crate_name: &str) -> Option<u8> {
    match crate_name {
        "helios-core" => Some(0),
        "helios-memory"
        | "helios-provider"
        | "helios-tools"
        | "helios-tools-artifact"
        | "helios-sandbox"
        | "helios-mcp" => Some(1),
        "helios-engine" => Some(2),
        "helios-eval" => Some(3),
        "helios-cli" | "helios-tui" | "helios-sdk-py" => Some(4),
        "helios-studio" => Some(5),
        _ => None,
    }
}

/// Expand a workspace-member path pattern (possibly a glob like
/// `crates/helios-*`) into the concrete directories that contain a manifest.
/// Non-existent entries and glob errors are silently skipped — the caller
/// handles missing manifests via the fuzz-safe [`Manifest::from_path`] path.
fn expand_member(workspace_root: &Path, member_pattern: &str) -> Vec<PathBuf> {
    let joined = workspace_root.join(member_pattern);
    let pattern = joined.to_string_lossy().to_string();
    let mut out = Vec::new();
    let Ok(iter) = glob::glob(&pattern) else {
        return out;
    };
    for entry in iter {
        if let Ok(path) = entry
            && path.is_dir()
        {
            out.push(path);
        }
    }
    if out.is_empty() && joined.is_dir() {
        // No glob wildcards; fall back to the literal path so plain entries
        // like `"crates/helios-core"` still resolve without a match.
        out.push(joined);
    }
    out
}

/// Run the tier-violation check against `workspace_root`. Returns
/// [`ExitCode::SUCCESS`] when every member manifest satisfies the tier rule,
/// exit code `1` when one or more violations are found (including soft parse
/// failures per RESEARCH §10.3), and bubbles up [`anyhow::Error`] when the
/// workspace root itself is malformed (missing `[workspace]`).
fn check_layers(workspace_root: &Path) -> Result<ExitCode> {
    let root_manifest_path = workspace_root.join("Cargo.toml");
    let root_manifest = Manifest::from_path(&root_manifest_path).with_context(|| {
        format!(
            "parse workspace root manifest {}",
            root_manifest_path.display()
        )
    })?;
    let ws = root_manifest
        .workspace
        .as_ref()
        .ok_or_else(|| anyhow!("root Cargo.toml has no [workspace] table"))?;

    let mut violations: Vec<String> = Vec::new();
    let mut checked: u32 = 0;

    for member_pattern in &ws.members {
        let dirs = expand_member(workspace_root, member_pattern);
        for dir in dirs {
            let manifest_path = dir.join("Cargo.toml");
            let manifest = match Manifest::from_path(&manifest_path) {
                Ok(m) => m,
                Err(e) => {
                    // FUZZ SAFETY: malformed manifest -> soft violation.
                    violations.push(format!("parse {}: {e}", manifest_path.display()));
                    continue;
                },
            };
            let Some(pkg) = &manifest.package else {
                // Virtual manifests (no [package]) are legitimate; skip.
                continue;
            };
            let name = &pkg.name;
            let Some(my_tier) = tier_for(name) else {
                // Non-helios crate (e.g., xtask itself); skip.
                continue;
            };
            checked += 1;

            for dep_name in manifest.dependencies.keys() {
                if !dep_name.starts_with("helios-") {
                    continue;
                }
                let Some(dep_tier) = tier_for(dep_name) else {
                    // helios-* crate we don't know about — flag as violation
                    // so the tier map stays complete.
                    violations.push(format!(
                        "{name} (tier {my_tier}) depends on unknown helios-* crate \
                         {dep_name} — update tier_for()"
                    ));
                    continue;
                };
                if dep_tier >= my_tier {
                    violations.push(format!(
                        "{name} (tier {my_tier}) depends on {dep_name} \
                         (tier {dep_tier}) — forbidden"
                    ));
                }
            }
        }
    }

    if violations.is_empty() {
        println!(
            "xtask check-layers: OK ({checked} helios-* crate(s) checked, \
             {members} workspace member(s))",
            members = ws.members.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        for v in &violations {
            eprintln!("layer violation: {v}");
        }
        eprintln!("{} layer violation(s)", violations.len());
        Ok(ExitCode::from(1))
    }
}

/// Entry point: dispatch to the requested subcommand.
fn main() -> ExitCode {
    let cmd = std::env::args().nth(1);
    let root = std::env::var("HELIOS_WORKSPACE_ROOT")
        .map(PathBuf::from)
        .or_else(|_| std::env::current_dir())
        .unwrap_or_else(|e| {
            eprintln!("xtask: cannot determine workspace root: {e}");
            std::process::exit(2);
        });

    match cmd.as_deref() {
        Some("check-layers") => match check_layers(&root) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("xtask error: {e:#}");
                ExitCode::from(2)
            },
        },
        Some(other) => {
            eprintln!("xtask: unknown subcommand `{other}`");
            eprintln!("available: check-layers");
            ExitCode::from(2)
        },
        None => {
            eprintln!("xtask: no subcommand given; try `cargo xtask check-layers`");
            ExitCode::from(2)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::tier_for;

    #[test]
    fn tier_map_matches_locked_decision_d20() {
        assert_eq!(tier_for("helios-core"), Some(0));
        for c in [
            "helios-memory",
            "helios-provider",
            "helios-tools",
            "helios-tools-artifact",
            "helios-sandbox",
            "helios-mcp",
        ] {
            assert_eq!(tier_for(c), Some(1), "expected tier 1 for {c}");
        }
        assert_eq!(tier_for("helios-engine"), Some(2));
        assert_eq!(tier_for("helios-eval"), Some(3));
        for c in ["helios-cli", "helios-tui", "helios-sdk-py"] {
            assert_eq!(tier_for(c), Some(4), "expected tier 4 for {c}");
        }
        assert_eq!(tier_for("helios-studio"), Some(5));
    }

    #[test]
    fn tier_map_returns_none_for_non_helios_crates() {
        assert_eq!(tier_for("xtask"), None);
        assert_eq!(tier_for("serde"), None);
        assert_eq!(tier_for(""), None);
        // Unknown helios-* crate is still None — the main loop flags it as
        // a violation so tier_for stays in sync.
        assert_eq!(tier_for("helios-newtier"), None);
    }
}
