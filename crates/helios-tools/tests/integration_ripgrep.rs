//! Live-`rg` subprocess integration tests for the `Grep` tool's FS branch.
//!
//! **Gated by `HELIOS_RIPGREP_INTEGRATION=1` + ambient `rg` binary.** All
//! tests are `#[ignore]`-marked so `cargo test` (no `--ignored`) skips them;
//! `cargo test -- --ignored` runs them but early-returns when the env gate
//! is absent or `which rg` fails — CI without ripgrep installed stays green.
//!
//! Why a separate gate (vs. the Phase 2 LUNARIS gate): ripgrep is optional
//! infrastructure, so developers opt in explicitly rather than implicitly
//! via the broader live-Lunaris gate.
//!
//! ## Running
//!
//! ```bash
//! HELIOS_RIPGREP_INTEGRATION=1 \
//!     cargo test -p helios-tools --test integration_ripgrep -- --ignored
//! ```

use std::path::PathBuf;

use futures::StreamExt;
use helios_core::id::SessionId;
use helios_core::permission::PermissionMode;
use helios_core::tool::{SessionSnapshot, ToolCtx, ToolEvent};
use helios_core::traits::{CancellationToken, Tool};
use helios_tools::tools::Grep;
use serde_json::json;
use tempfile::TempDir;

fn ripgrep_available() -> bool {
    which::which("rg").is_ok()
}

fn integration_enabled() -> bool {
    std::env::var("HELIOS_RIPGREP_INTEGRATION").ok().as_deref() == Some("1") && ripgrep_available()
}

async fn temp_ctx(cwd: PathBuf) -> ToolCtx {
    let session = SessionSnapshot {
        id: SessionId::new(),
        cwd,
        permission_mode: PermissionMode::Default,
        depth: 0,
    };
    ToolCtx::for_test(session, CancellationToken::new())
}

async fn drain_finished(
    stream: futures::stream::BoxStream<'static, ToolEvent>,
) -> helios_core::tool::ToolResult {
    let events: Vec<ToolEvent> = stream.collect().await;
    match events
        .into_iter()
        .rev()
        .find(|e| matches!(e, ToolEvent::Finished { .. }))
    {
        Some(ToolEvent::Finished { result, .. }) => result,
        _ => panic!("stream must yield Finished"),
    }
}

#[tokio::test]
#[ignore = "requires HELIOS_RIPGREP_INTEGRATION=1 and `rg` on PATH"]
async fn test_ripgrep_subprocess_finds_matches() {
    if !integration_enabled() {
        eprintln!("SKIP: HELIOS_RIPGREP_INTEGRATION != 1 or `rg` not on PATH");
        return;
    }

    let tmp = TempDir::new().expect("tempdir");
    let tmp_path = tokio::fs::canonicalize(tmp.path())
        .await
        .expect("canonicalize tempdir");
    tokio::fs::write(
        tmp_path.join("a.rs"),
        "// TODO: implement a\nfn main() {}\n",
    )
    .await
    .expect("write a.rs");
    tokio::fs::write(tmp_path.join("b.rs"), "// TODO: implement b\nfn bar() {}\n")
        .await
        .expect("write b.rs");
    tokio::fs::write(tmp_path.join("c.rs"), "fn baz() {}\n")
        .await
        .expect("write c.rs");

    let ctx = temp_ctx(tmp_path).await;
    let stream = Grep
        .run(
            json!({"pattern": "TODO", "path": ".", "output_mode": "files"}),
            ctx,
        )
        .await
        .expect("Grep.run ok");
    let result = drain_finished(stream).await;
    assert!(!result.is_error, "Grep must succeed, got {result:?}");
    let files = result.output["files"].as_array().expect("files array");
    let names: Vec<String> = files
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    // Both a.rs and b.rs contain TODO; c.rs does not.
    assert!(
        names.iter().any(|n| n.ends_with("a.rs")),
        "expected a.rs in matches, got {names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("b.rs")),
        "expected b.rs in matches, got {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.ends_with("c.rs")),
        "c.rs MUST NOT appear — no TODO in it; got {names:?}"
    );
}

#[tokio::test]
#[ignore = "requires HELIOS_RIPGREP_INTEGRATION=1 and `rg` on PATH"]
async fn test_ripgrep_subprocess_respects_glob() {
    if !integration_enabled() {
        eprintln!("SKIP: HELIOS_RIPGREP_INTEGRATION != 1 or `rg` not on PATH");
        return;
    }

    let tmp = TempDir::new().expect("tempdir");
    let tmp_path = tokio::fs::canonicalize(tmp.path())
        .await
        .expect("canonicalize tempdir");
    tokio::fs::write(tmp_path.join("a.rs"), "TODO rust\n")
        .await
        .expect("write a.rs");
    tokio::fs::write(tmp_path.join("b.py"), "# TODO python\n")
        .await
        .expect("write b.py");

    let ctx = temp_ctx(tmp_path).await;
    let stream = Grep
        .run(
            json!({
                "pattern": "TODO",
                "path": ".",
                "glob": "*.rs",
                "output_mode": "files",
            }),
            ctx,
        )
        .await
        .expect("Grep.run ok");
    let result = drain_finished(stream).await;
    assert!(!result.is_error, "Grep must succeed, got {result:?}");
    let files = result.output["files"].as_array().expect("files array");
    let names: Vec<String> = files
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    assert!(
        names.iter().any(|n| n.ends_with("a.rs")),
        "a.rs must match the *.rs glob, got {names:?}"
    );
    assert!(
        !names.iter().any(|n| n.ends_with("b.py")),
        "b.py MUST be excluded by glob=*.rs, got {names:?}"
    );
}
