# CubeSandbox Install & Validation Runbook

**Purpose:** validate that CubeSandbox is a viable Day-0 sandbox backend for Helios Phase 6 **before** Phase 6 execution starts. Produces a reproducible install procedure an operator (or Helios CI Linux runner) can follow to get a working daemon on `http://127.0.0.1:3000`, plus a pre-flight smoke test that Helios's `CubeSandbox` HTTP client will be able to drive it.

**Source of truth:** `.planning/architect/traces/cubesandbox-api-trace.md` §5 / §6 — live-verified 2026-04-21 against the upstream [TencentCloud/CubeSandbox](https://github.com/TencentCloud/CubeSandbox) repository.

**Status:** reference runbook, not yet executed. Track results under §5 when the first operator runs it end-to-end. Helios v0.1.0-alpha Phase 6 should not start without a successful run of §1 – §4 on at least one Linux host.

---

## 1. Prerequisites

### Hardware

| Component | Minimum (dev / single-node CI) | Recommended (production) |
|---|---|---|
| CPU | 8+ cores, x86_64 | 32+ cores, x86_64 |
| RAM | 16 GB | 64 GB |
| Disk | 50 GB free | 500 GB NVMe SSD |
| Virtualisation | Intel VT-x or AMD-V enabled in BIOS | Same + nested virtualisation enabled if host is itself a VM |
| KVM device | `/dev/kvm` exists and is read/write for the runbook user | Same |

Check KVM availability before anything else:

```bash
# Should output "kvm_intel" or "kvm_amd"
lsmod | grep kvm

# Should exist and be readable
ls -l /dev/kvm

# Should print 1 if your CPU supports virtualisation
egrep -c '(vmx|svm)' /proc/cpuinfo
```

If `/dev/kvm` is missing on a cloud VM, the instance itself likely does not have nested virtualisation enabled. On AWS use a metal instance type (`.metal` suffix) or enable nested virt on a supported hypervisor. On TencentCloud the CVM metal types ship with nested virt out of the box.

### OS

**Officially supported** (per upstream README 2026-04-21):
- OpenCloud OS 9 (recommended by upstream)
- Ubuntu 22.04 LTS or newer

**Expected to work** (community-reported, not officially validated):
- RHEL/CentOS Stream 9, Debian 12, Fedora 39+.

**Not supported:**
- macOS (no KVM). Helios falls back to `LocalPtySandbox` here.
- Windows (no KVM). Same fallback.
- Non-x86_64 (aarch64, riscv64). Not supported in v0.1.0-alpha; track as v0.2.0 scope.

### Network

- Outbound HTTPS to GitHub releases (for the one-click installer).
- Outbound HTTPS to whatever package manager the host uses (apt / dnf / zypper).
- Localhost-only exposure of port `3000` (default CubeAPI listen port) — **do not bind to 0.0.0.0 on shared hosts** until Helios is configured with the auth callback (§4).

---

## 2. Install

Upstream ships a single one-click installer that bundles all components (CubeMaster, Cubelet, network-agent, CubeShim, MySQL, Redis, CubeProxy, CoreDNS).

```bash
curl -sSL https://github.com/TencentCloud/CubeSandbox/releases/download/v0.x/install.sh | bash
```

> **Security note.** Before piping to `bash`, pin the release tag and inspect the script:
>
> ```bash
> curl -sSL https://github.com/TencentCloud/CubeSandbox/releases/download/v0.x/install.sh -o /tmp/cube-install.sh
> less /tmp/cube-install.sh           # review what it does
> sha256sum /tmp/cube-install.sh      # record for audit
> bash /tmp/cube-install.sh
> ```

The installer creates the following files (verify after install):

| Path | Purpose |
|---|---|
| `/usr/local/bin/cubeapi` | CubeSandbox API daemon binary |
| `/usr/local/bin/cubemastercli` | Admin CLI |
| `/etc/cubesandbox/cubeapi.env` | Environment defaults (`BIND=0.0.0.0:3000`, `LOG_LEVEL=info`, …) |
| `/etc/systemd/system/cubeapi.service` | systemd unit for the API daemon |
| `/var/lib/cubesandbox/` | State directory (images, templates, snapshots-when-GA) |

Start the daemon:

```bash
sudo systemctl enable --now cubeapi.service
systemctl status cubeapi.service
journalctl -u cubeapi.service -f            # follow logs in another terminal
```

---

## 3. Smoke test — verify the daemon is reachable

Once `cubeapi.service` is `active (running)`, run the two-step smoke test:

### 3.1 Health endpoint (unauthenticated)

```bash
curl -sS http://127.0.0.1:3000/health | jq .
```

Expected response (200 OK):

```json
{
  "status":  "ok",
  "version": "0.x.x",
  "uptime":  123456
}
```

If this fails, `cubeapi.service` is not running or is bound to a different port. Check:

```bash
sudo ss -lntp | grep 3000
sudo journalctl -u cubeapi.service | tail -n 50
```

### 3.2 Admin CLI (optional, cross-check)

```bash
cubemastercli status
```

Expected output: cluster is `ready`, at least one cubelet registered, pool size ≥ 1.

### 3.3 End-to-end create+exec+destroy (the real test Phase 6 will automate)

This is the canonical lifecycle Helios's `CubeSandbox` struct will drive via HTTP:

```bash
# Step 1 — create sandbox (replace <TEMPLATE_ID> with an installed template, default is "default")
SANDBOX=$(curl -sS -X POST http://127.0.0.1:3000/sandboxes \
  -H 'Content-Type: application/json' \
  -d '{
        "templateId": "default",
        "timeout":    120000,
        "envs":       { "FOO": "bar" },
        "allowInternetAccess": false,
        "networkConfig": { "egress": [], "ingress": [] }
      }')
echo "$SANDBOX" | jq .

SANDBOX_ID=$(echo "$SANDBOX" | jq -r '.sandboxId')
ACCESS_TOKEN=$(echo "$SANDBOX" | jq -r '.accessToken')

# Step 2 — exec a command
curl -sS -X POST http://127.0.0.1:3000/sandboxes/$SANDBOX_ID/exec \
  -H "Authorization: Bearer $ACCESS_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{ "cmd": "echo hello from sandbox && uname -a", "timeoutMs": 5000 }' \
  | jq .

# Step 3 — tear down
curl -sS -X DELETE http://127.0.0.1:3000/sandboxes/$SANDBOX_ID \
  -H "Authorization: Bearer $ACCESS_TOKEN"
```

Expected: step 1 returns a `sandboxId` + `accessToken` within ~100 ms; step 2 returns `{ "exitCode": 0, "stdout": "hello from sandbox\nLinux ...", "stderr": "" }`; step 3 returns 204.

### 3.4 Cold-start timing (Phase 6 BENCH-03 pre-check)

Run the full lifecycle 10 times and record wall-clock times; upstream benchmark claims 67 ms p95, 137 ms p99 under 50-concurrent load. Helios allows 100 ms p95 end-to-end for HTTP overhead.

```bash
for i in $(seq 1 10); do
  /usr/bin/time -f '%e' curl -sS -X POST http://127.0.0.1:3000/sandboxes \
    -H 'Content-Type: application/json' \
    -d '{ "templateId": "default", "timeout": 30000 }' >/dev/null
done 2>&1 | sort -n
```

If p95 is >= 150 ms on the bare host, escalate — Helios's overhead budget assumes < 100 ms p95 here. Cheapest next move is to check whether nested virtualisation is enabled (adds ~30 ms per cold start if it is).

---

## 4. Configure for Helios

### 4.1 Bind address

Default is `0.0.0.0:3000`, which is a security risk on shared hosts. For Helios local use, rebind to loopback:

```bash
sudo mkdir -p /etc/systemd/system/cubeapi.service.d
sudo tee /etc/systemd/system/cubeapi.service.d/override.conf >/dev/null <<'EOF'
[Service]
Environment="BIND=127.0.0.1:3000"
EOF
sudo systemctl daemon-reload
sudo systemctl restart cubeapi.service
```

### 4.2 Auth callback (recommended on any non-loopback deployment)

CubeSandbox default is no auth. Turn it on via the callback-URL pattern:

1. Run a tiny local validator (can be a 20-line HTTP server). It receives `Authorization: Bearer <token>` and the original request path, returns 200 if the token is in your allowlist, 401 otherwise.
2. Point CubeAPI at it:

```bash
sudo tee -a /etc/systemd/system/cubeapi.service.d/override.conf >/dev/null <<'EOF'
Environment="AUTH_CALLBACK_URL=http://127.0.0.1:9000/validate"
EOF
sudo systemctl daemon-reload
sudo systemctl restart cubeapi.service
```

3. Client calls must now carry `Authorization: Bearer <your-token>` on every request (CubeSandbox forwards to the validator). Helios's `CubeSandbox` struct will expose this via a `ClientBuilder::auth_token(SecretString)` in Phase 6.

**Skip this on loopback-only developer workstations** — not useful and adds latency.

### 4.3 Helios environment variables

```bash
export HELIOS_SANDBOX_URL=http://127.0.0.1:3000    # default; only set if non-default
export HELIOS_SANDBOX_INTEGRATION=1                # gates the Linux-only cargo test integration suite
```

Helios's `SandboxFactory::detect()` probes `HELIOS_SANDBOX_URL` with a 1 s timeout; on success returns `CubeSandbox`, else falls back to `LocalPtySandbox` with a WARN log.

---

## 5. Known blockers and risks

From the trace (`cubesandbox-api-trace.md` §9):

1. **Snapshot / restore is "coming soon" upstream** — not shipped as of 2026-04-21. Helios Phase 6 `CubeSandbox::snapshot()` and `restore()` return `SandboxError::SnapshotUnsupported` until upstream GA. Verify-failed plan steps therefore tear down and recreate the sandbox rather than rolling back. Tracked as v0.2.0 SAND-09.

2. **Rate limits are undocumented.** No mention of how many concurrent sandbox creates the daemon can service. Helios Phase 6 client defaults to ≤ 10 in-flight creates and adds exponential backoff on HTTP 429. Revisit limits after the first real SWE-Bench Pro run — the suite spins up one sandbox per task (100 sequential by default), so concurrent load is low, but `helios eval swe-pro --parallel 8` would push it up.

3. **No IP ACL** on the CubeAPI listener. The bind-to-loopback step in §4.1 is the only local defense. Do not expose port 3000 to the internet.

4. **Auth off by default.** §4.2 is optional for loopback dev but mandatory for anything accessible over a network.

5. **Install is a single bash pipe.** SHA-pinning the release script (§2 sidebar) is the minimum audit discipline. Helios CI runner images should bake this into the image rather than fetching on each CI run.

6. **Nested virtualisation required in dev VMs.** Many cloud VMs (default EC2 types, Compute Engine n2-standard) do **not** expose `/dev/kvm`. Use metal / nested-virt-enabled SKUs. TencentCloud CVM metal types work out of the box per upstream.

7. **Upstream versioning is pre-1.0.** The `v0.x` range in the installer URL means breaking API changes are possible between minor versions. Helios's `CubeSandbox` client pins on the compatibility envelope of a specific CubeSandbox version in `Cargo.toml` comments (not literal semver, since it's HTTP). Re-validate this runbook on each CubeSandbox upgrade.

---

## 6. What "pass" looks like for Phase 6 planning

Before `/gsd-plan-phase 6` runs, the runbook operator should be able to report back:

- [ ] §3.1 `GET /health` returns `{"status":"ok", ...}` with version recorded.
- [ ] §3.3 end-to-end create + exec + destroy cycle succeeds on the host.
- [ ] §3.4 cold-start p95 < 100 ms over 10 lifecycle runs (record the measured number).
- [ ] §4.1 bind is rebound to `127.0.0.1:3000`.
- [ ] §4.3 Helios env vars resolve correctly; `curl -sS $HELIOS_SANDBOX_URL/health` works.

If any of these fail, Phase 6 scope adjustments land in `/gsd-plan-phase 6`:
- Snapshot/restore unavailability is already known; no adjustment needed (planned as `NYI`).
- Cold-start > 100 ms: escalate to §5 risk item, possibly bump Helios's sandbox-cold-start gate from p95 ≤ 100 ms to whatever the bare daemon actually hits.
- Host can't enable KVM: Helios runs on `LocalPtySandbox` only on this host. Integration tests stay gated out.

---

## 7. Ops follow-up tracked from this runbook

- **Run the runbook on a clean Linux x86_64 host before Phase 6 kickoff.** Record results in the checklist under §6.
- **Bake the install into a Helios CI runner image.** Once a reproducible image exists, CI can run §3 and §5 as a health check on every PR that touches `helios-sandbox` under `HELIOS_SANDBOX_INTEGRATION=1`.
- **Track upstream v1.0.0 GA.** CubeSandbox 1.0 is when the `v0.x` caveats in §5.7 stop applying; re-audit at that time.

---

*Runbook generated: 2026-04-21 — post-memory-first-pivot, pre-Phase-6. Based on `.planning/architect/traces/cubesandbox-api-trace.md`.*
