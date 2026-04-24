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
