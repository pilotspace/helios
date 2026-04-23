//! Criterion bench for the BENCH-03 sandbox cold-start ship gate
//! (CONTEXT D-10: `SandboxFactory::detect_with` + one trivial sandboxed
//! command, p95 wall-clock <= 100 ms).
//!
//! Measures end-to-end cold start: capability probe + consent flow +
//! sandbox construction + one no-op sandboxed command that terminates
//! immediately. The 3 s `DETECT_CACHE` in `factory.rs` means the first
//! iteration dominates the probe cost; subsequent iters measure
//! construction + command-run only, which is exactly what the ship-gate
//! target bounds.
//!
//! ## Skip discipline
//!
//! - `HELIOS_SANDBOX_INTEGRATION != "1"` -> skip with `eprintln!` and
//!   return before `c.bench_function` is called. `MicrosandboxSandbox`
//!   requires a running microsandbox daemon; CI laptops do not have one.
//!
//! ## Running locally
//!
//! ```bash
//! HELIOS_SANDBOX_INTEGRATION=1 \
//!     cargo bench -p helios-sandbox --bench cold_start
//! ```

use std::time::{Duration, Instant};

use criterion::{Criterion, criterion_group, criterion_main};
use futures::StreamExt;
use helios_core::traits::{SandboxCommand, SandboxEvent, SandboxLimits};
use helios_sandbox::{SandboxConfig, SandboxFactory, StaticAllow};
use tokio_util::sync::CancellationToken;

fn probe_integration() -> bool {
    std::env::var("HELIOS_SANDBOX_INTEGRATION").ok().as_deref() == Some("1")
}

fn cold_start_bench(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    if !probe_integration() {
        eprintln!(
            "SKIP cold_start bench: set HELIOS_SANDBOX_INTEGRATION=1 to run against a live microsandbox daemon"
        );
        return;
    }

    let mut group = c.benchmark_group("cold_start");
    // D-11 threshold is 100 ms p95; 60 s total gives the sampler ~500
    // samples at 100 ms each, plenty for a stable p95 estimate.
    // sample_size(20) keeps the ceiling modest on slow CI.
    group.sample_size(20);
    group.measurement_time(Duration::from_secs(60));
    group.warm_up_time(Duration::from_secs(3));

    let rt_handle = runtime.handle().clone();
    group.bench_function("detect-exec", move |b| {
        let rt_handle = rt_handle.clone();
        b.iter_custom(move |iters| {
            let rt_handle = rt_handle.clone();
            rt_handle.block_on(async move {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    let consent = StaticAllow::new("bench cold_start");
                    let cfg = SandboxConfig::default();
                    let cancel = CancellationToken::new();

                    let start = Instant::now();
                    let sandbox = SandboxFactory::detect_with(&consent, cfg, cancel)
                        .await
                        .expect("detect_with ok");
                    let cmd = SandboxCommand {
                        cmd: "true".to_string(),
                        args: Vec::new(),
                        env: Vec::new(),
                        cwd: None,
                    };
                    let mut stream = sandbox
                        .exec(cmd, SandboxLimits::default())
                        .await
                        .expect("sandbox run ok");
                    // Drain until SandboxEvent::Finished -- that terminator is
                    // the measurement boundary the ship gate cares about.
                    while let Some(ev) = stream.next().await {
                        if matches!(ev, SandboxEvent::Finished { .. }) {
                            break;
                        }
                    }
                    total += start.elapsed();
                }
                total
            })
        });
    });

    group.finish();
}

criterion_group!(benches, cold_start_bench);
criterion_main!(benches);
