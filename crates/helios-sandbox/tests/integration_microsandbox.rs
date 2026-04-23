//! Gated integration test — boots a real microsandbox microVM.
//!
//! **Skipped unless:**
//!
//! - Build target is Linux (any arch with KVM) OR macOS on aarch64, AND
//! - The `HELIOS_SANDBOX_INTEGRATION=1` env var is set at test time.
//!
//! On macOS-Intel / Windows the `#![cfg(...)]` gate compile-excludes the
//! entire test module so `cargo test --test integration_microsandbox`
//! becomes a no-op binary (0 tests, exit 0). On Linux-without-KVM the
//! compile gate lets the test through but the env-var gate short-circuits
//! to a "skipped" log and early return, keeping cross-platform CI green.
//!
//! First real run may pull the alpine image — the 120 s tokio timeout
//! budget accommodates the pull. Subsequent runs hit the SDK's image cache.
//!
//! See .planning/phases/06-sandbox-cubesandbox-day-0/06-VALIDATION.md row
//! 06-01-07 for the manual-run command.

#![cfg(any(
    target_os = "linux",
    all(target_os = "macos", target_arch = "aarch64")
))]

use std::path::PathBuf;
use std::time::Duration;

use futures::StreamExt;
use helios_core::tool::OutputStream;
use helios_core::traits::{Sandbox, SandboxCommand, SandboxEvent, SandboxLimits};
use helios_sandbox::{MicrosandboxConfig, MicrosandboxSandbox, NetworkPolicy};

fn integration_enabled() -> bool {
    std::env::var("HELIOS_SANDBOX_INTEGRATION").as_deref() == Ok("1")
}

#[tokio::test(flavor = "multi_thread")]
async fn integration_microsandbox_echo() {
    if !integration_enabled() {
        eprintln!(
            "integration_microsandbox_echo: skipped - set \
             HELIOS_SANDBOX_INTEGRATION=1 on a KVM-enabled Linux or \
             Apple-Silicon macOS host to run"
        );
        return;
    }

    let cfg = MicrosandboxConfig {
        image: "alpine".into(),
        memory_mb: 256,
        cpu_quota: Some(1),
        env: Vec::new(),
        network: NetworkPolicy::None,
        default_wall_timeout_ms: 10_000,
        secret_env: Vec::new(),
    };

    // Budget: 120 s to cover image pull on first run, then microVM boot +
    // echo. Subsequent runs complete in < 5 s (SDK image cache).
    let run = tokio::time::timeout(Duration::from_secs(120), async {
        let sb = MicrosandboxSandbox::create(cfg)
            .await
            .expect("microVM create should succeed on KVM / Apple-Silicon host");

        let cmd = SandboxCommand {
            cmd: "echo".into(),
            args: vec!["hi".into()],
            env: Vec::new(),
            cwd: Option::<PathBuf>::None,
        };
        let mut stream = sb
            .exec(cmd, SandboxLimits::default())
            .await
            .expect("exec should return a stream handle");

        let mut saw_started = false;
        let mut saw_hi = false;
        let mut finished_code: Option<i32> = None;
        while let Some(ev) = stream.next().await {
            match ev {
                SandboxEvent::Started => saw_started = true,
                SandboxEvent::Line {
                    stream: OutputStream::Stdout,
                    text,
                } if text == "hi" => saw_hi = true,
                SandboxEvent::Finished { exit_code, .. } => {
                    finished_code = Some(exit_code);
                    break;
                },
                _ => {},
            }
        }
        (saw_started, saw_hi, finished_code)
    })
    .await
    .expect("integration_microsandbox_echo exceeded 120s budget");

    let (saw_started, saw_hi, finished_code) = run;
    assert!(saw_started, "Started event missing");
    assert!(saw_hi, "expected stdout line 'hi'");
    assert_eq!(finished_code, Some(0), "expected exit 0");
}
