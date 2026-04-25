//! HELIOS.md composer contract tests (ENG-08, D-24, D-25).
//!
//! Feature-gated: 05-06a ships the scaffold; 05-06b implements
//! `helios_engine::helios_md::{HeliosMd, MAX_COMPOSED_BYTES}` and enables
//! `wave5-green` so these tests run.

#![cfg(feature = "wave5-green")]

use helios_engine::helios_md::{HeliosMd, MAX_COMPOSED_BYTES};
use tempfile::tempdir;

#[test]
fn test_composer_order() {
    // Two layers both defining `# Overview` — last-wins merge.
    let dir = tempdir().expect("tempdir");
    let user_dir = dir.path().join("home");
    std::fs::create_dir_all(user_dir.join(".helios")).expect("mk user dir");
    std::fs::write(
        user_dir.join(".helios/HELIOS.md"),
        "# Overview\nuser body\n",
    )
    .expect("write user");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# Overview\nproject body\n").expect("write project");
    let md = HeliosMd::default();
    let s = md.compose(&project, &user_dir).expect("compose");
    assert!(
        s.contains("project body"),
        "project layer must win on last-write"
    );
}

#[test]
fn test_200kib_truncation() {
    let dir = tempdir().expect("tempdir");
    let big = "a".repeat(300_000);
    std::fs::write(dir.path().join("HELIOS.md"), &big).expect("write big");
    let md = HeliosMd::default();
    let s = md.compose(dir.path(), dir.path()).expect("compose");
    assert!(s.len() <= MAX_COMPOSED_BYTES, "200 KiB cap enforced");
}

#[test]
fn test_missing_file_tolerance() {
    let dir = tempdir().expect("tempdir");
    let md = HeliosMd::default();
    let s = md.compose(dir.path(), dir.path()).expect("compose");
    assert!(s.is_empty(), "missing layers compose to empty");
}

#[test]
fn test_section_header_merge() {
    let dir = tempdir().expect("tempdir");
    let user_dir = dir.path().join("home");
    std::fs::create_dir_all(user_dir.join(".helios")).expect("mk user dir");
    std::fs::write(
        user_dir.join(".helios/HELIOS.md"),
        "# A\nuser a\n# B\nuser b\n",
    )
    .expect("write user");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# B\nproject b\n").expect("write project");
    let md = HeliosMd::default();
    let s = md.compose(&project, &user_dir).expect("compose");
    assert!(s.contains("user a"), "non-overridden section preserved");
    assert!(s.contains("project b"), "overridden section wins");
}

// ---- paths: frontmatter glob-conditional gating tests (01-01) ----

#[test]
fn test_paths_frontmatter_matching_glob_includes_file() {
    // HELIOS.md with `paths:` frontmatter listing `**/*.rs`.
    // cwd contains a `.rs` file, so the HELIOS.md MUST be included.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.rs\"\n---\n# Rules\nrust rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Create a .rs file in the project dir so the glob matches.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("rust rules"),
        "HELIOS.md with matching glob pattern must be included, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_non_matching_glob_excludes_file() {
    // HELIOS.md with `paths:` frontmatter listing `**/*.py`.
    // cwd has no `.py` files, so the HELIOS.md MUST be excluded.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.py\"\n---\n# Rules\npython rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // No .py files in the project dir — glob should NOT match.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        !s.contains("python rules"),
        "HELIOS.md with non-matching glob pattern must be excluded, got: {s}"
    );
}

#[test]
fn test_no_frontmatter_always_included() {
    // HELIOS.md with no frontmatter — always included (backward compat).
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "# Rules\nalways rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("always rules"),
        "HELIOS.md without frontmatter must always be included, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_multiple_globs_any_match() {
    // HELIOS.md with two glob patterns: `**/*.rs` and `**/*.toml`.
    // cwd contains a `.toml` file but no `.rs` — any-match means included.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content =
        "---\npaths:\n  - \"**/*.rs\"\n  - \"**/*.toml\"\n---\n# Rules\nmulti rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Only a .toml file — second glob matches.
    std::fs::write(project.join("Cargo.toml"), "[package]").expect("write toml");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("multi rules"),
        "HELIOS.md must be included when any glob pattern matches, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_strips_frontmatter_from_body() {
    // The composed output must NOT contain YAML frontmatter delimiters or
    // the `paths:` key — only the markdown body after the closing `---`.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.rs\"\n---\n# Rules\nstripped body\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Create matching file so the HELIOS.md is included.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("stripped body"),
        "body content must be present, got: {s}"
    );
    assert!(
        !s.contains("paths:"),
        "YAML frontmatter key must be stripped from output, got: {s}"
    );
    // Check that the `---` delimiters from frontmatter are not in output.
    // (Note: `---` could appear in a markdown HR, but our test content
    // has no such HR so any `---` in output is leaked frontmatter.)
    assert!(
        !s.contains("---"),
        "frontmatter delimiters must be stripped from output, got: {s}"
    );
}
