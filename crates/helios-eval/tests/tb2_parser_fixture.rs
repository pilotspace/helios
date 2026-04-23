//! Plan 08-5-02 Task 1b — TB-2 result parser + forbidden-override guard
//! fixture tests.
//!
//! Pins the D-14 `result.json` schema via three checked-in fixtures under
//! `tests/fixtures/tb2/results/run-sample/tasks/{task-a,task-b,task-c}/`.
//! Also exercises the D-18 whitelist enforcement in
//! `TerminalBenchTwo::build_tb_command` so any future flag-normalization
//! regression trips CI.

use std::path::PathBuf;

use helios_eval::EvalError;
use helios_eval::suite::tb2::{Tb2Flags, TerminalBenchTwo};

fn fixtures_run_sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tb2/results/run-sample")
}

#[test]
fn test_tb2_parse_results_happy_path() {
    let suite = TerminalBenchTwo::new();
    let results = suite
        .parse_results(&fixtures_run_sample())
        .expect("parse 3 fixture files");
    assert_eq!(results.len(), 3, "expected 3 result rows");

    // Task IDs in sorted directory order: task-a, task-b, task-c.
    let by_id: std::collections::BTreeMap<_, _> =
        results.iter().map(|r| (r.task_id.clone(), r)).collect();

    let a = by_id.get("simple-web-server").expect("simple-web-server");
    assert!(a.passed, "simple-web-server must be passed");
    assert!((a.duration_s - 42.3).abs() < 1e-9);
    assert_eq!(a.image_digest.as_deref(), Some("sha256:aaaa1111"));

    let b = by_id.get("log-parser").expect("log-parser");
    assert!(!b.passed, "log-parser must be failed");
    assert!((b.duration_s - 18.7).abs() < 1e-9);
    assert_eq!(b.image_digest.as_deref(), Some("sha256:bbbb2222"));

    let c = by_id.get("db-migration").expect("db-migration");
    assert!(c.passed, "db-migration must be passed");
    assert!((c.duration_s - 77.1).abs() < 1e-9);
    assert_eq!(c.image_digest.as_deref(), Some("sha256:cccc3333"));

    // 2 passed + 1 failed — the aggregate the scorecard will record.
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = results.iter().filter(|r| !r.passed).count();
    assert_eq!(passed, 2);
    assert_eq!(failed, 1);
}

#[test]
fn test_tb2_parse_results_schema_drift_fallback() {
    // Inject a malformed result.json into a fresh tempdir and assert the
    // parser surfaces TB2SchemaDrift with a useful reason.
    let tmp = tempfile::tempdir().expect("tempdir");
    let task_dir = tmp.path().join("tasks").join("broken");
    std::fs::create_dir_all(&task_dir).expect("mkdir");
    // Missing the required `passed` field.
    std::fs::write(
        task_dir.join("result.json"),
        r#"{"task_id": "broken", "duration_s": 1.0}"#,
    )
    .expect("write malformed fixture");

    let suite = TerminalBenchTwo::new();
    let err = suite
        .parse_results(tmp.path())
        .expect_err("schema drift must surface TB2SchemaDrift");
    match err {
        EvalError::TB2SchemaDrift { path, reason } => {
            assert!(path.contains("broken"), "path must reference file: {path}");
            assert!(
                reason.contains("passed"),
                "reason must mention missing field: {reason}"
            );
        },
        other => panic!("wrong error variant: {other:?}"),
    }
}

#[test]
fn test_tb2_build_tb_command_rejects_forbidden_flag() {
    let suite = TerminalBenchTwo::new();
    let flags = Tb2Flags {
        forbidden: vec!["--timeout".to_owned()],
        ..Tb2Flags::default()
    };
    let err = suite
        .build_tb_command(&flags)
        .expect_err("must reject --timeout");
    match err {
        EvalError::TB2ForbiddenOverride { flag } => {
            assert_eq!(flag, "--timeout");
        },
        other => panic!("wrong error variant: {other:?}"),
    }
}

#[test]
fn test_tb2_build_tb_command_accepts_whitelist() {
    let suite = TerminalBenchTwo::new();
    let flags = Tb2Flags {
        subset: Some(3),
        planner_executor: Some(("opus-4.7".to_owned(), "haiku-4.5".to_owned())),
        forbidden: vec![
            "--subset".to_owned(),
            "--agent".to_owned(),
            "--two-tier".to_owned(),
        ],
        ..Tb2Flags::default()
    };
    let cmd = suite
        .build_tb_command(&flags)
        .expect("whitelisted flag set must succeed");
    // Inspect the assembled argv — must include `--n 3` and `--agent
    // <shim>` to satisfy the plan acceptance criterion.
    let args: Vec<String> = cmd
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.contains(&"--n".to_owned()),
        "must include --n: {args:?}"
    );
    assert!(
        args.contains(&"3".to_owned()),
        "must include subset value 3: {args:?}"
    );
    assert!(
        args.contains(&"--agent".to_owned()),
        "must include --agent: {args:?}"
    );
    // Env vars carry the two-tier planner/executor selection.
    let envs: Vec<(String, String)> = cmd
        .as_std()
        .get_envs()
        .filter_map(|(k, v)| {
            v.map(|val| {
                (
                    k.to_string_lossy().into_owned(),
                    val.to_string_lossy().into_owned(),
                )
            })
        })
        .collect();
    assert!(
        envs.iter()
            .any(|(k, v)| k == "HELIOS_TB2_PLANNER" && v == "opus-4.7"),
        "must set HELIOS_TB2_PLANNER: {envs:?}"
    );
    assert!(
        envs.iter()
            .any(|(k, v)| k == "HELIOS_TB2_EXECUTOR" && v == "haiku-4.5"),
        "must set HELIOS_TB2_EXECUTOR: {envs:?}"
    );
}
