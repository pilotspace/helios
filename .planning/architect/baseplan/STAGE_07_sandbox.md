# STAGE 07 — `helios-sandbox` Bubblewrap + Local-PTY

**Paste into Claude Code after Stage 06 is green.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 06 shipped the policy cascade. Now we build the sandbox layer — the last infrastructure piece before the agent loop.

## What exists

- `helios-core`: `Sandbox` trait (from Stage 00), `SandboxKind` enum, `Limits` struct, `SandboxedCommand`, `ExecResult`.
- `helios-tools`: `Bash` tool that will delegate to `Sandbox::exec()` when one is configured.

Read `helios-blueprint.md` §11 (sandbox) before planning.

## Your mission for this stage

Build `helios-sandbox` with:

1. **`BubblewrapSandbox`** — rootless, fast, overlayfs-based. Linux only. Default for Linux deployments.
2. **`LocalPtySandbox`** — no real isolation, just a process running in `cwd` with env filtering. For local dev and tests. Prints a WARN log on creation.
3. **`Sandbox::from_env()`** — auto-selection: bubblewrap if available, else local-pty.
4. **Snapshot/restore** via overlayfs (bubblewrap) or a no-op (local-pty).

## Explicit scope

### `crates/helios-sandbox/src/lib.rs`
Public re-exports. `SandboxFactory::detect()` for auto-selection. Module declarations behind `#[cfg(target_os = "linux")]` for bubblewrap.

### `crates/helios-sandbox/src/bubblewrap.rs` (Linux only)

```rust
#[cfg(target_os = "linux")]
pub struct BubblewrapSandbox {
    bwrap_path:  PathBuf,
    root:        PathBuf,         // overlayfs upper dir
    work:        PathBuf,
    lower:       PathBuf,         // the "real" filesystem we're overlaying
    merged:      PathBuf,         // where bwrap sees the filesystem
    net:         NetworkPolicy,
    snapshot_id: AtomicU64,
}

#[cfg(target_os = "linux")]
impl BubblewrapSandbox {
    pub async fn new(cwd: &Path, net: NetworkPolicy) -> Result<Self, SandboxError> {
        // 1. Find `bwrap` binary; fail with BwrapNotFound if missing.
        // 2. Create temp directory for overlayfs with {lower, upper, work, merged}.
        // 3. Mount overlayfs: lower={cwd}, upper={tmp}/upper, work={tmp}/work, target={tmp}/merged
        //    (requires CAP_SYS_ADMIN; on rootless-only systems, fall back to "fuse-overlayfs" or error)
        // 4. Return the sandbox; Drop impl unmounts and cleans up.
    }
}

#[async_trait]
impl Sandbox for BubblewrapSandbox {
    async fn exec(&self, cmd: &SandboxedCommand, limits: &Limits) -> Result<ExecResult, SandboxError> {
        // Assemble bwrap args:
        //   bwrap --die-with-parent --ro-bind / / \
        //         --bind {merged} {cwd} \
        //         --tmpfs /tmp --proc /proc --dev /dev \
        //         --unshare-all [--share-net if policy allows] \
        //         --chdir {cwd} \
        //         [--setenv K V for each env var] \
        //         {cmd} {args...}
        //
        // Then tokio::process::Command to spawn, capture stdout+stderr, wait with timeout.
    }
    async fn snapshot(&self) -> Result<SnapshotHandle, SandboxError> { /* copy overlayfs upper to snapshots/N */ }
    async fn restore(&self, h: &SnapshotHandle) -> Result<(), SandboxError> { /* rsync upper from snapshot */ }
    fn kind(&self) -> SandboxKind { SandboxKind::Bubblewrap }
}
```

### `crates/helios-sandbox/src/local_pty.rs` (all platforms)

```rust
pub struct LocalPtySandbox {
    cwd: PathBuf,
    env_allowlist: Vec<String>,  // only these env vars pass through
}

impl LocalPtySandbox {
    pub fn new(cwd: PathBuf) -> Self {
        tracing::warn!(
            "LocalPtySandbox provides NO isolation. For dev/test only. \
             Install bubblewrap on Linux for production."
        );
        Self { cwd, env_allowlist: default_env_allowlist() }
    }
}

#[async_trait]
impl Sandbox for LocalPtySandbox {
    async fn exec(&self, cmd: &SandboxedCommand, limits: &Limits) -> Result<ExecResult, SandboxError> {
        // tokio::process::Command with cwd, filtered env, timeout
        // Kill on drop
        // No isolation
    }
    async fn snapshot(&self) -> Result<SnapshotHandle, SandboxError> {
        Ok(SnapshotHandle::NoOp) // snapshots unsupported in local mode
    }
    async fn restore(&self, _h: &SnapshotHandle) -> Result<(), SandboxError> {
        Err(SandboxError::SnapshotUnsupported(self.kind()))
    }
    fn kind(&self) -> SandboxKind { SandboxKind::LocalPty }
}
```

### `crates/helios-sandbox/src/factory.rs`

```rust
pub struct SandboxFactory;

impl SandboxFactory {
    /// Picks the best available sandbox for this host.
    pub async fn detect(cwd: &Path, net: NetworkPolicy) -> Result<Box<dyn Sandbox>, SandboxError> {
        #[cfg(target_os = "linux")]
        {
            if which::which("bwrap").is_ok() {
                return Ok(Box::new(BubblewrapSandbox::new(cwd, net).await?));
            }
        }
        Ok(Box::new(LocalPtySandbox::new(cwd.to_path_buf())))
    }
}
```

## Hard constraints

- **Docker, Firecracker, E2B are out of scope for this stage** — they're separate impls under the same trait, added later.
- **Windows support** — sandbox is `cfg(target_os = "linux")` for bubblewrap; on macOS and Windows only `LocalPtySandbox` is available. Tests for bubblewrap are `#[cfg(target_os = "linux")]` and skipped elsewhere.
- **Snapshots on bubblewrap** use overlayfs `upperdir` copy — this is the only snapshot mechanism we expose. No tarball fallback (that's a Stage 15 enhancement).
- **Process `kill_on_drop` is mandatory.** Document it.
- **`limits.network` is enforced:**
  - `NetworkPolicy::None` → `--unshare-net` (bubblewrap) or env `NO_NETWORK=1` (pty + runtime check)
  - `NetworkPolicy::Allowlist(hosts)` → Stage 07 supports but with a warn "allowlist not enforced at syscall level in Stage 07" — proper enforcement comes later via an iptables helper or a proxy.
  - `NetworkPolicy::All` → `--share-net`
- **Every `exec()` wall-clock-timeouts.** Default 300s. Configurable per-call via `Limits`.

## Out of scope

- Docker backend.
- Firecracker microVM.
- E2B remote sandbox.
- iptables-based network allowlist.
- cgroups v2 CPU/memory limits (we specify in `Limits` but enforcement is Stage 15).
- Tarball-based snapshots for non-overlayfs filesystems.

## Process

1. **ExitPlanMode** with file layout and which platforms will be tested.
2. Build `LocalPtySandbox` first — it's platform-universal and the tests prove the trait contract works.
3. Build `BubblewrapSandbox` — ideally on a Linux CI runner; if not available locally, write the code and run tests in Docker.
4. Build `SandboxFactory::detect()` last with platform-gated tests.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-sandbox --all-targets -- -D warnings
cargo test -p helios-sandbox --all-features
```

Additional requirements:

- `LocalPtySandbox` passes: happy-path `echo hello`, timeout kills, exit code propagation, stdin closure.
- `BubblewrapSandbox` passes (on Linux): happy-path, network isolation verified (`curl example.com` fails with `NetworkPolicy::None`), filesystem overlay verified (`touch /foo` in sandbox doesn't affect host), snapshot/restore roundtrip.
- Factory detection test: on macOS/Windows, returns `LocalPty`. On Linux with `bwrap`, returns `Bubblewrap`.
- ≥15 unit/integration tests total.
- No `unsafe` code.
- Every test cleans up its temp directories (use `tempfile` crate).

## Handoff to Stage 08

Stage 08 (agent loop) will own an `Arc<dyn Sandbox>` that `ToolCtx` exposes to tools. The `Bash` tool from Stage 04 currently runs via `tokio::process::Command` directly; in Stage 08, we'll refactor it to delegate to `ctx.sandbox().exec()` when the sandbox is present.

Stage 08 will also call `sandbox.snapshot()` before every side-effecting tool and store the `SnapshotHandle` in a `Checkpoint`. Make sure `SnapshotHandle` is `Clone + Send + Sync` and serializable so checkpoints can be persisted.

---

**Begin with ExitPlanMode.**
