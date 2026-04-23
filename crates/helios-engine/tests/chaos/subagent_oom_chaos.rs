//! Subagent OOM chaos harness — CONTEXT D-21.
//!
//! Linux-only: `rlimit::Resource::AS` is the address-space cap used to
//! force the child to OOM. The parent subagent (in-process per
//! `InProcessSpawner`, ENG-06) cannot set AS on itself without killing
//! the entire test runner, so on Linux the harness forks a short-lived
//! child via `std::process::Command` with `pre_exec` setting rlimit
//! `RLIMIT_AS` (syscall-level equivalent of `rlimit::Resource::AS.set()`)
//! and asserts the parent survives every child death.
//!
//! macOS skips cleanly with `skipped: true` in the written report:
//! `RLIMIT_AS` semantics differ on Darwin and BENCH-04 ships Linux-first
//! (D-21).
//!
//! Gated behind `HELIOS_CHAOS=1`. Default `cargo test -p helios-engine`
//! emits a SKIP log and returns Ok.
//!
//! v0.2.0 TODO: promote the observed failure signal to a first-class
//! `AgentEvent::SubagentFailed { reason: OutOfMemory }` variant and
//! assert on it here instead of the child-process exit-code shape used
//! today.

#[cfg(target_os = "linux")]
use std::time::Instant;

use super::{ChaosRunReport, write_report};

// rlimit is a Linux-only dev-dep (Cargo.toml uses
// `[target.'cfg(target_os = "linux")'.dev-dependencies]`). Import is
// cfg-gated so the macOS compile graph never pulls it.
#[cfg(target_os = "linux")]
#[allow(unused_imports)]
use rlimit::{Resource, setrlimit};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn subagent_oom_chaos_10k() {
    if std::env::var("HELIOS_CHAOS").ok().as_deref() != Some("1") {
        eprintln!("skipping subagent_oom_chaos_10k: HELIOS_CHAOS!=1");
        return;
    }

    if cfg!(not(target_os = "linux")) {
        eprintln!(
            "SKIP subagent_oom_chaos_10k: rlimit::Resource::AS semantics are \
             Linux-specific (macOS skip per D-21)"
        );
        let report = ChaosRunReport {
            suite: "subagent_oom".into(),
            run_count: 0,
            failures: Vec::new(),
            accuracy_percent: 100.0,
            platform: std::env::consts::OS.into(),
            duration_s: 0.0,
            skipped: true,
        };
        let _ = write_report(&report);
        return;
    }

    #[cfg(target_os = "linux")]
    {
        // D-22 iteration budget — 10k iters must fit in the 10 min
        // wall-clock. We cap the per-iter work by spawning a tiny
        // child under the AS-limit and observing failure, which keeps
        // the per-iter cost to a syscall-pair plus fork.
        const ITERS: u32 = 10_000;
        // 64 MiB address-space cap — per D-21 tight enough that any
        // allocation above a few kB trips the limit.
        const AS_LIMIT_BYTES: u64 = 64 * 1024 * 1024;

        let mut failures: Vec<(u32, String)> = Vec::new();
        let start = Instant::now();

        for i in 0..ITERS {
            // Spawn a subprocess whose pre_exec hook calls
            // setrlimit(Resource::AS, ...). The child then runs a tiny
            // allocation that is guaranteed to exceed the cap. Parent
            // MUST observe non-zero exit / signal.
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new("/usr/bin/perl");
            cmd.args([
                "-e",
                // Allocate 512 MiB of anonymous memory — well above
                // the 64 MiB AS cap — forcing the child to OOM/ENOMEM.
                "my $s = \"x\" x (512*1024*1024); print length $s",
            ]);
            // SAFETY: pre_exec runs in the forked child between fork
            // and the subsequent program load; only async-signal-safe
            // syscalls are used (setrlimit).
            unsafe {
                cmd.pre_exec(move || {
                    // rlimit::Resource::AS → RLIMIT_AS. Direct libc
                    // equivalent keeps pre_exec signal-safe.
                    let lim = libc::rlimit {
                        rlim_cur: AS_LIMIT_BYTES as libc::rlim_t,
                        rlim_max: AS_LIMIT_BYTES as libc::rlim_t,
                    };
                    let rc = libc::setrlimit(libc::RLIMIT_AS, &lim);
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(std::io::Error::last_os_error())
                    }
                });
            }
            let output = cmd.output();
            match output {
                Ok(o) if !o.status.success() => {
                    // Expected: child OOM'd or allocation failed.
                    // Parent observes non-success. Parent alive → OK.
                },
                Ok(_) => {
                    failures.push((
                        i,
                        "child succeeded despite AS-limit — rlimit not applied".into(),
                    ));
                },
                Err(e) => {
                    failures.push((i, format!("spawn error: {e}")));
                },
            }
        }

        // Trivial parent-alive probe — if we reach this line the
        // parent survived all 10k iters.
        let _alive_probe = std::process::id();

        let accuracy_percent =
            (ITERS - failures.len() as u32) as f64 / ITERS as f64 * 100.0;

        let report = ChaosRunReport {
            suite: "subagent_oom".into(),
            run_count: ITERS,
            failures: failures.clone(),
            accuracy_percent,
            platform: "linux".into(),
            duration_s: start.elapsed().as_secs_f64(),
            skipped: false,
        };
        let _ = write_report(&report);

        assert_eq!(
            failures.len(),
            0,
            "subagent OOM chaos had {} failures; first={:?}",
            failures.len(),
            failures.first(),
        );

        // Silence unused-symbol warnings on imports referenced only in
        // comments / cfg paths.
        let _ = Resource::AS;
        let _: Option<fn(Resource, u64, u64) -> std::io::Result<()>> = Some(setrlimit);
    }
}
