//! HostExecSandbox behavior tests — CONTEXT §D D-14..D-18.
//!
//! Five tests required by 06-02 plan:
//! - `host_exec::happy_echo`        — 06-02-01
//! - `host_exec::timeout_kill`      — 06-02-02
//! - `host_exec::exit_code_propagate` — 06-02-03
//! - `host_exec::env_filter_blocks_aws` + `host_exec::env_allowlist_preserves_defaults` — 06-02-04
//! - `host_exec::drop_removes_tempdir` — 06-02-05

#![cfg(unix)]

use std::time::Duration;

use futures::StreamExt;
use helios_core::tool::OutputStream;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits};
use helios_sandbox::{HostExecConfig, HostExecSandbox};

fn default_cmd(cmd: &str, args: &[&str]) -> SandboxCommand {
    SandboxCommand {
        cmd: cmd.into(),
        args: args.iter().map(|s| (*s).to_string()).collect(),
        env: Vec::new(),
        cwd: None,
    }
}

mod host_exec {
    use super::{
        Duration, HostExecConfig, HostExecSandbox, OutputStream, Sandbox, SandboxEvent,
        SandboxLimits, StreamExt, default_cmd,
    };

    #[tokio::test]
    async fn happy_echo() {
        let sb = HostExecSandbox::new(HostExecConfig::default(), "happy-path-test")
            .expect("construct sandbox");

        let stream = sb
            .exec(default_cmd("echo", &["hello"]), SandboxLimits::default())
            .await
            .expect("exec call failed");
        let events: Vec<SandboxEvent> = stream.collect().await;

        let mut started = false;
        let mut line = None;
        let mut finished = None;
        for ev in &events {
            match ev {
                SandboxEvent::Started => started = true,
                SandboxEvent::Line { stream, text } if *stream == OutputStream::Stdout => {
                    line = Some(text.clone());
                },
                SandboxEvent::Finished { exit_code, wall_ms } => {
                    finished = Some((*exit_code, *wall_ms));
                },
                _ => {},
            }
        }
        assert!(started, "missing Started in {events:?}");
        assert_eq!(
            line.as_deref(),
            Some("hello"),
            "missing/wrong Line: {events:?}"
        );
        let (code, _wall) = finished.expect("missing Finished");
        assert_eq!(code, 0, "non-zero exit: {events:?}");
    }

    #[tokio::test]
    async fn timeout_kill() {
        let cfg = HostExecConfig {
            wall_timeout_ms: 200,
            ..HostExecConfig::default()
        };
        let sb = HostExecSandbox::new(cfg, "timeout-test").expect("construct");
        let limits = SandboxLimits {
            wall_timeout_ms: 200,
            memory_mb: 0,
        };

        let t0 = std::time::Instant::now();
        let stream = sb
            .exec(default_cmd("sleep", &["5"]), limits)
            .await
            .expect("exec call failed");
        let events: Vec<SandboxEvent> = stream.collect().await;
        let elapsed = t0.elapsed();

        assert!(
            elapsed < Duration::from_millis(2_000),
            "timeout-kill did not bound wall time: {elapsed:?}"
        );
        let finished = events
            .iter()
            .rev()
            .find_map(|e| match e {
                SandboxEvent::Finished { exit_code, wall_ms } => Some((*exit_code, *wall_ms)),
                _ => None,
            })
            .expect("no Finished emitted");
        assert_eq!(finished.0, -1, "timeout did not produce exit_code -1");
        assert!(
            finished.1 >= 150,
            "wall_ms {} below timeout floor",
            finished.1
        );
    }

    #[tokio::test]
    async fn exit_code_propagate() {
        let sb =
            HostExecSandbox::new(HostExecConfig::default(), "exit-code-test").expect("construct");
        let stream = sb
            .exec(
                default_cmd("sh", &["-c", "exit 7"]),
                SandboxLimits::default(),
            )
            .await
            .expect("exec call failed");
        let events: Vec<SandboxEvent> = stream.collect().await;
        let code = events
            .iter()
            .rev()
            .find_map(|e| match e {
                SandboxEvent::Finished { exit_code, .. } => Some(*exit_code),
                _ => None,
            })
            .expect("no Finished");
        assert_eq!(code, 7, "exit code not propagated verbatim: {events:?}");
    }

    #[tokio::test]
    async fn env_filter_blocks_aws() {
        let parent = vec![
            ("AWS_SECRET_ACCESS_KEY".to_string(), "leaked".to_string()),
            ("GITHUB_TOKEN".to_string(), "x".to_string()),
            ("MY_PASSWORD".to_string(), "y".to_string()),
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("HOME".to_string(), "/tmp".to_string()),
            ("OTHER".to_string(), "ok".to_string()),
        ];
        let sb = HostExecSandbox::new_with_env_snapshot(
            HostExecConfig {
                extra_allowlist: vec!["OTHER".into()],
                ..HostExecConfig::default()
            },
            "env-filter-test",
            parent,
        )
        .expect("construct");

        let stream = sb
            .exec(default_cmd("sh", &["-c", "env"]), SandboxLimits::default())
            .await
            .expect("exec call failed");
        let events: Vec<SandboxEvent> = stream.collect().await;

        let joined = events
            .iter()
            .filter_map(|e| match e {
                SandboxEvent::Line { stream, text } if *stream == OutputStream::Stdout => {
                    Some(text.as_str())
                },
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            !joined.contains("AWS_SECRET_ACCESS_KEY"),
            "AWS secret leaked: {joined}"
        );
        assert!(!joined.contains("GITHUB_TOKEN"), "token leaked: {joined}");
        assert!(!joined.contains("MY_PASSWORD"), "password leaked: {joined}");
        assert!(joined.contains("PATH="), "PATH not preserved: {joined}");
        assert!(joined.contains("HOME="), "HOME not preserved: {joined}");
        assert!(joined.contains("OTHER=ok"), "OTHER not preserved: {joined}");
    }

    #[tokio::test]
    async fn env_allowlist_preserves_defaults() {
        let parent = vec![
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("HOME".to_string(), "/h".to_string()),
            ("LANG".to_string(), "C".to_string()),
            ("LC_ALL".to_string(), "C".to_string()),
            ("TERM".to_string(), "xterm".to_string()),
            ("USER".to_string(), "tester".to_string()),
            ("TMPDIR".to_string(), "/tmp".to_string()),
        ];
        let sb = HostExecSandbox::new_with_env_snapshot(
            HostExecConfig::default(),
            "allowlist-preserves",
            parent,
        )
        .expect("construct");
        let stream = sb
            .exec(default_cmd("/usr/bin/env", &[]), SandboxLimits::default())
            .await
            .expect("exec call failed");
        let events: Vec<SandboxEvent> = stream.collect().await;
        let joined = events
            .iter()
            .filter_map(|e| match e {
                SandboxEvent::Line { stream, text } if *stream == OutputStream::Stdout => {
                    Some(text.as_str())
                },
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        for name in [
            "PATH=", "HOME=", "LANG=", "LC_ALL=", "TERM=", "USER=", "TMPDIR=",
        ] {
            assert!(
                joined.contains(name),
                "default allowlist missing {name}: {joined}"
            );
        }
    }

    #[tokio::test]
    async fn drop_removes_tempdir() {
        let sb = HostExecSandbox::new(HostExecConfig::default(), "drop-test").expect("construct");
        let path = sb.workdir_path().to_path_buf();
        assert!(path.is_dir(), "tempdir missing before drop");
        drop(sb);
        assert!(!path.exists(), "tempdir survived drop: {}", path.display());
    }
}
