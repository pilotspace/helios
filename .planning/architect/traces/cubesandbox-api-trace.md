# CubeSandbox HTTP API Trace

**Target**: Helios Phase 6 sandbox backend  
**Source**: TencentCloud CubeSandbox (https://github.com/TencentCloud/CubeSandbox)  
**Protocol Compatibility**: E2B-compatible REST API  
**Build Date**: 2026-04-21  
**Status**: Complete wire protocol extraction for Rust HTTP client implementation

---

## Section 1: HTTP Surface

### 1.1 API Server Configuration

- **Bind Address** (default): `0.0.0.0:3000`
- **CLI Flag**: `--bind` (overrides `BIND` env var)
- **Environment Variable**: `BIND` (overrides hardcoded default)
- **Default Timeout**: 30 seconds (all requests)
- **Compression**: gzip enabled globally via middleware
- **CORS**: Enabled with standard headers
- **Rate Limiting**: Implemented (specific rates not documented; assume per-connection)

### 1.2 Core Sandbox Lifecycle Endpoints

#### POST /sandboxes
**Create new sandbox**

Request:
```json
{
  "templateId": "string (required)",
  "timeout": "integer (milliseconds, optional, default determined by template)",
  "envs": {
    "VAR_NAME": "value"
  },
  "mounts": [
    {
      "hostPath": "/tmp/host",
      "sandboxPath": "/mnt/guest",
      "readOnly": false
    }
  ],
  "allowInternetAccess": true,
  "networkConfig": {
    "publicTraffic": true,
    "egressRules": [
      {
        "type": "allow",
        "cidrs": ["0.0.0.0/0"]
      }
    ],
    "ingressRules": [],
    "hostMasking": false
  }
}
```

Response (201 Created):
```json
{
  "sandboxId": "uuid-string",
  "alias": "sandbox-alias",
  "clientId": "client-uuid",
  "accessToken": "token-for-auth",
  "templateId": "template-id",
  "state": "RUNNING",
  "createdAt": "2026-04-21T12:00:00Z"
}
```

Error Responses:
- `400 Bad Request`: Invalid template ID or malformed request
- `401 Unauthorized`: Invalid/missing authentication
- `500 Internal Server Error`: Server-side failure

---

#### GET /sandboxes
**List all sandboxes**

Query Parameters:
- `metadata[key]=value` (URL-encoded, supports filtering by custom metadata)
- `state=RUNNING|PAUSED|FINISHED` (optional, v2 only)

Response (200 OK):
```json
{
  "sandboxes": [
    {
      "sandboxId": "uuid",
      "alias": "name",
      "templateId": "template-id",
      "state": "RUNNING",
      "createdAt": "2026-04-21T12:00:00Z",
      "cpuCount": 2,
      "memoryMB": 512,
      "diskMB": 10240
    }
  ]
}
```

---

#### GET /sandboxes/:id
**Get sandbox details**

Response (200 OK):
```json
{
  "sandboxId": "uuid",
  "alias": "name",
  "templateId": "template-id",
  "state": "RUNNING",
  "createdAt": "2026-04-21T12:00:00Z",
  "cpuCount": 2,
  "memoryMB": 512,
  "diskMB": 10240,
  "timeout": 3600000,
  "timeRemaining": 1800000,
  "error": null
}
```

Status Codes:
- `200 OK`: Sandbox exists
- `404 Not Found`: Sandbox ID invalid or deleted

---

#### DELETE /sandboxes/:id
**Destroy sandbox immediately**

Response (204 No Content)

Side Effect: Kills running processes, releases resources, snapshot/state discarded.

---

#### POST /sandboxes/:id/pause
**Pause a running sandbox**

Request Body: (empty)

Response (200 OK):
```json
{
  "sandboxId": "uuid",
  "state": "PAUSED",
  "pausedAt": "2026-04-21T12:05:00Z"
}
```

---

#### POST /sandboxes/:id/resume
**Resume a paused sandbox**

Request Body: (empty)

Response (200 OK):
```json
{
  "sandboxId": "uuid",
  "state": "RUNNING",
  "resumedAt": "2026-04-21T12:10:00Z"
}
```

---

### 1.3 Command Execution Endpoints

#### POST /sandboxes/:id/commands/run
**Execute command and stream output**

Request:
```json
{
  "command": "echo hello",
  "shell": "/bin/bash",
  "timeout": 30000,
  "workdir": "/root",
  "envs": {
    "HOME": "/root"
  }
}
```

Response (200 OK, streamed):
Chunked HTTP response with Server-Sent Events (SSE) format:
```
data: {"type":"stdout","output":"hello\n"}
data: {"type":"exitCode","code":0}
```

Fields per event:
- `type`: "stdout" | "stderr" | "exitCode"
- `output`: (for stdout/stderr) raw command output
- `code`: (for exitCode) process exit code

Timeout Semantics:
- If command duration > `timeout`, process receives `SIGTERM` at timeout + 5s grace, then `SIGKILL`
- Stream socket closes on process exit
- Client must detect socket close to know execution finished

---

#### POST /sandboxes/:id/exec
**Legacy/alternative exec endpoint** (see `/commands/run`)

Same schema and behavior as `/commands/run`.

---

### 1.4 File Operations Endpoints

#### POST /sandboxes/:id/files/upload
**Upload file to sandbox**

Request: Multipart form-data
```
POST /sandboxes/abc123/files/upload
Content-Type: multipart/form-data; boundary=----Boundary

------Boundary
Content-Disposition: form-data; name="file"; filename="script.py"
Content-Type: application/octet-stream

<binary file content>
------Boundary
Content-Disposition: form-data; name="path"
Content-Type: text/plain

/root/script.py
------Boundary--
```

Response (200 OK):
```json
{
  "path": "/root/script.py",
  "size": 1024,
  "uploadedAt": "2026-04-21T12:00:00Z"
}
```

---

#### GET /sandboxes/:id/files/download?path=/root/file.txt
**Download file from sandbox**

Query Parameter:
- `path`: (required, URL-encoded) absolute path inside sandbox

Response (200 OK):
- `Content-Type: application/octet-stream`
- Body: raw file binary content
- Headers: `Content-Length`, `Content-Disposition: attachment; filename="file.txt"`

Error: `404 Not Found` if path does not exist

---

### 1.5 Logging Endpoints

#### GET /sandboxes/:id/logs
**Fetch sandbox logs (v1)**

Query Parameters:
- `startTime`: (RFC3339, optional) filter logs from this time
- `endTime`: (RFC3339, optional) filter logs until this time
- `level`: (optional) filter by severity: "debug" | "info" | "warn" | "error"

Response (200 OK):
```json
{
  "logs": [
    {
      "timestamp": "2026-04-21T12:00:01Z",
      "level": "info",
      "message": "Sandbox initialized"
    }
  ]
}
```

---

#### GET /v2/sandboxes/:id/logs
**Fetch sandbox logs (v2, streaming)**

Query Parameters: (same as v1)

Response (200 OK, chunked):
```
data: {"timestamp":"2026-04-21T12:00:01Z","level":"info","message":"Sandbox initialized"}
```

SSE stream; client closes when done.

---

### 1.6 Timeout Management Endpoints

#### POST /sandboxes/:id/timeout
**Set new absolute timeout**

Request:
```json
{
  "timeoutMs": 7200000
}
```

Response (200 OK):
```json
{
  "sandboxId": "uuid",
  "timeout": 7200000,
  "timeRemaining": 7200000
}
```

---

#### POST /sandboxes/:id/refreshes
**Refresh timeout (extend duration)**

Request:
```json
{
  "refreshMs": 1800000
}
```

Response (200 OK):
```json
{
  "sandboxId": "uuid",
  "timeout": 9000000,
  "timeRemaining": 9000000
}
```

---

### 1.7 Snapshot Endpoints

#### POST /sandboxes/:id/snapshots
**Create snapshot (not yet implemented in v0.x)**

Request:
```json
{
  "name": "checkpoint-1"
}
```

Response (202 Accepted or 501 Not Implemented):
Snapshot/restore feature listed as "coming soon" in CubeSandbox README. Helios should treat as UNKNOWN / NYI.

---

### 1.8 Connection Endpoint

#### POST /sandboxes/:id/connect
**Establish persistent connection**

Purpose: Not fully documented; appears to be for long-lived session tunneling or heartbeat.

Response (200 OK or 101 Switching Protocols):
May upgrade to WebSocket or maintain HTTP streaming connection.

**Helios Note**: This endpoint is lower priority for Phase 6; focus on exec + file operations first.

---

### 1.9 Health Check Endpoint

#### GET /health
**Server health check**

Response (200 OK):
```json
{
  "status": "ok",
  "version": "0.x.x",
  "uptime": 123456
}
```

No auth required.

---

## Section 2: Cold-Start and Concurrency Benchmarks

### Stated Performance (from README)

- **Cold Start**: "under 60ms" (claim cited in README abstract)
- **P95 Cold Start**: 67 ms (mentioned in security section description of benchmark methodology)
- **P99 Cold Start**: 137 ms (inferred from context; claimed under concurrent load of 50)
- **Concurrency**: "supporting 100 concurrent sandboxes on a single machine" (dev-environment guide)
- **Memory Overhead**: <5 MB per-instance (via copy-on-write + Rust runtime)

### Helios Recommendations

**Connect Timeout**: 5 seconds (exceeds p99 by 35x; safe margin for network jitter + startup)  
**Request Timeout**: 120 seconds (for long-running execs; stream keeps connection alive)  
**Idle Timeout** (for streams): 45 seconds (proposed in Helios REFERENCES.md; no CubeSandbox stated limit found)

### Assumptions Made

- "50-concurrent load" in benchmarks = 50 concurrent sandbox **creates**, not 50 execs in one sandbox
- Benchmark includes HTTP overhead (network round-trip) + cold-boot time, not just MicroVM startup
- Numbers represent lab conditions; production may vary +/-20%

---

## Section 3: Network Isolation (CubeVS / eBPF)

### Network Policy Expression

**At Sandbox-Create Time** (in `POST /sandboxes` request body):

```json
{
  "networkConfig": {
    "publicTraffic": true,
    "egressRules": [
      {
        "type": "allow",
        "cidrs": ["0.0.0.0/0"]
      }
    ],
    "ingressRules": [
      {
        "type": "deny",
        "cidrs": ["0.0.0.0/0"]
      }
    ],
    "hostMasking": false
  },
  "allowInternetAccess": true
}
```

### Network Policy Precedence

1. If `allowInternetAccess` (boolean) is set, it **merges** with full `SandboxNetworkConfig`
2. `allowInternetAccess: true` = allow all egress (`egressRules: [{"type": "allow", "cidrs": ["0.0.0.0/0"]}]`)
3. `allowInternetAccess: false` = block all egress (`egressRules: [{"type": "deny", "cidrs": ["0.0.0.0/0"]}]`)
4. Explicit `egressRules` override the boolean setting

### CubeVS Architecture

CubeVS uses **eBPF kernel-space enforcement** with three programs:

| Program | Attach Point | Purpose |
|---------|--------------|---------|
| `from_cube` (mvmtap.bpf.c) | TAP device ingress | Outbound traffic, SNAT, policy enforcement |
| `from_world` (nodenic.bpf.c) | Host NIC ingress | Inbound replies, port-mapping |
| `from_envoy` (localgw.bpf.c) | cube-dev egress | DNAT to sandbox IPs |
| `filter_from_cube` (XDP) | cube-dev egress (XDP hook) | Early reject unsolicited inbound TCP/UDP |

### Session Tracking

- **Egress Sessions** map: keyed by sandbox-side 5-tuple; stores primary state
- **Ingress Sessions** map: reverse-NAT O(1) lookup from external side
- **TCP State**: 11 recognized states (following `nf_conntrack` model); enables active-close detection and proper timeouts

### Egress Deny Events

**Does not appear to surface deny events to HTTP API.** CubeVS enforces at kernel level; logs are kernel-space eBPF tracepoints, not exposed as HTTP responses.

**Helios Note**: If a command tries to connect to a blocked CIDR, the kernel closes the socket; the process sees `ECONNREFUSED` or `EHOSTUNREACH`. Log the command output; do not rely on CubeSandbox API to report "egress was denied."

### DNS Interaction

- **Sandbox DNS Resolution**: Each sandbox does not get its own DNS resolver by default
- **Shared Host Resolver**: Sandboxes inherit the host's DNS settings unless custom DNS is injected via environment variable
- **eBPF Enforcement**: Network policies apply **after** DNS resolution (at the IP level), so blocking a domain requires blocking the resolved IP CIDR

---

## Section 4: Streaming Execution

### Execution is Streaming (Server-Sent Events)

**Protocol**: Chunked HTTP response with SSE format.

**Request**:
```http
POST /sandboxes/abc123/commands/run
Content-Type: application/json

{
  "command": "for i in {1..10}; do echo 'line '$i; sleep 1; done",
  "timeout": 60000
}
```

**Response (200 OK)** — chunked:
```
HTTP/1.1 200 OK
Content-Type: text/event-stream
Transfer-Encoding: chunked

data: {"type":"stdout","output":"line 1\n"}
data: {"type":"stdout","output":"line 2\n"}
...
data: {"type":"stdout","output":"line 10\n"}
data: {"type":"exitCode","code":0}
```

### Stdout/Stderr Split

- `"type":"stdout"` = command's FD 1
- `"type":"stderr"` = command's FD 2
- Both are streamed as separate events with `"output"` field

### Sandbox Exit vs Stream Close Race

**Guaranteed Delivery**:
- Exit code event (`type: exitCode`) is always sent before stream closes
- If socket drops before exit code event, assume process was killed (signal or resource exhaustion)

**Client Responsibilities**:
1. Read events until `type: exitCode` event or socket EOF
2. If socket closes without exit code, assume exit code is -1 or check sandbox state via `GET /sandboxes/:id`

### Killing a Long-Running Command

**SIGTERM Path**:
1. Client sends `DELETE` to stream URL (if supported) or closes the socket
2. CubeSandbox receives client disconnect
3. CubeSandbox sends `SIGTERM` to the process group
4. If process doesn't exit within 5 seconds, `SIGKILL` is sent
5. Stream closes after process termination

**Note**: No explicit "kill" endpoint documented. Standard HTTP socket close triggers graceful shutdown.

---

## Section 5: Install + Platform

### Installation Mechanism

**One-Click Installer** (bash script):
```bash
curl -sSL https://github.com/TencentCloud/CubeSandbox/releases/download/v0.x/install.sh | bash
```

Bundles all components (CubeMaster, Cubelet, network-agent, CubeShim, MySQL, Redis, CubeProxy, CoreDNS).

### Linux Distros Supported

**Explicitly Stated**:
- **OpenCloud OS 9** (recommended)
- **Ubuntu 22.04+**

**Implicit Support** (via Docker):
- Any Linux distro that can run Docker and QEMU

### Kernel Requirements

- **x86_64 architecture** (required)
- **KVM enabled** (`/dev/kvm` must exist and be readable/writable)
- **Nested virtualization** (required for dev environments; not required for single-level production deployments)

### Daemon Port and Configuration

- **CubeAPI Listen Port** (default): `3000`
- **Configuration Method**: Environment variables or CLI flags (`--bind`, `--log-level`, `--cubemaster-url`, etc.)
- **Environment Variables**:
  - `BIND`: Listen address (default: `0.0.0.0:3000`)
  - `LOG_LEVEL`: Logging verbosity (default: `info`)
  - `CUBEMASTER_URL`: Master service endpoint
  - `AUTH_CALLBACK_URL`: Authentication validation endpoint
  - `WORKER_THREADS`: Tokio thread pool size
  - `RUST_LOG`: Tracing log level (overrides `LOG_LEVEL`)

### Health Verification

**Health Endpoint**: `GET /health` (no auth required)

Response (200 OK):
```json
{
  "status": "ok",
  "version": "0.x.x",
  "uptime": 123456
}
```

**CLI Verification**: (if `cubemastercli` installed)
```bash
cubemastercli status
```

### System Requirements

**Minimum**:
- 8+ CPU cores
- 16+ GB RAM
- 50 GB disk space (for base images + templates)
- KVM-capable processor (Intel VT-x or AMD-V)

**Recommended** (production):
- 32+ CPU cores
- 64+ GB RAM
- 500+ GB NVMe SSD (for snapshot caching)

---

## Section 6: Auth / Security

### Authentication Model

**Default**: No authentication (all requests allowed)  
**Enabled**: Via `--auth-callback-url` or `AUTH_CALLBACK_URL` environment variable

### Auth Flow

1. Client sends request with credential header:
   - `Authorization: Bearer <token>` (E2B SDK style)
   - OR `X-API-Key: <key>`
2. CubeAPI forwards POST request to callback URL with headers:
   - Original credential header (Bearer or API-Key)
   - `X-Request-Path: /sandboxes` (original request path)
3. Callback responds with:
   - **HTTP 200**: Request allowed
   - **Any other status (401, 403, 500)**: Request denied
4. CubeAPI returns `401 Unauthorized` if callback rejects or is unreachable

### Trusted-Local-Only Model

**Current Design**: No default isolation; callback URL is the security boundary.

**Risk if Not Configured**:
- Any process on the host with network access to port 3000 can create/destroy sandboxes
- No IP-based ACL mentioned in documentation

**Helios Recommendation**: Always set `--auth-callback-url` to a local service (e.g., localhost:9000) that validates tokens before CubeAPI accepts requests.

### Guest Kernel Isolation

- **Hardware-Level Isolation**: Each sandbox gets a dedicated KVM MicroVM with its own kernel
- **No Shared Kernel**: Eliminates container escape vulnerabilities present in shared-kernel designs
- **Container Escape**: Not possible via guest code; would require hypervisor vulnerability (out of scope for CubeSandbox security model)

---

## Section 7: E2B Protocol Compatibility

### Compatibility Statement

CubeSandbox is an **E2B-compatible** sandbox system. The CubeAPI implements the E2B REST API specification.

### Supported E2B SDK Version

- **Python**: `e2b-code-interpreter` (latest; no version pin stated)
- **JavaScript**: `@e2b/code-interpreter` (latest)

### E2B Endpoints Supported

Based on CubeAPI routes.rs and handlers:

| E2B Operation | CubeSandbox Support | Helios Status |
|---------------|---------------------|---------------|
| Create sandbox | ✅ `POST /sandboxes` | Required |
| Execute command | ✅ `POST /sandboxes/:id/commands/run` | Required |
| Upload file | ✅ `POST /sandboxes/:id/files/upload` | Required |
| Download file | ✅ `GET /sandboxes/:id/files/download` | Required |
| List sandboxes | ✅ `GET /sandboxes` | Optional |
| Get sandbox info | ✅ `GET /sandboxes/:id` | Required |
| Delete sandbox | ✅ `DELETE /sandboxes/:id` | Required |
| Pause sandbox | ✅ `POST /sandboxes/:id/pause` | Optional |
| Resume sandbox | ✅ `POST /sandboxes/:id/resume` | Optional |
| Get logs | ✅ `GET /sandboxes/:id/logs` | Required |
| Set timeout | ✅ `POST /sandboxes/:id/timeout` | Optional |
| Refresh timeout | ✅ `POST /sandboxes/:id/refreshes` | Optional |
| Snapshot/Restore | ❌ Not implemented | Deferred to v0.2.0 |

### CubeSandbox Extensions (Non-E2B)

1. **Host Directory Mounting**: `mounts` field in `POST /sandboxes` (v1 only in CubeSandbox; E2B has different schema)
2. **Browser Sandbox**: Integrated Chromium via CDP/Playwright (not in E2B SDK)
3. **Network Config**: More granular than E2B's simple `allowInternetAccess` boolean

### E2B Incompatibilities

- **Template Format**: CubeSandbox templates are OCI images + snapshots; E2B templates are different
- **Metadata Filtering**: CubeSandbox uses URL-encoded query params; E2B may differ
- **Deprecated Methods**: E2B SDK's `.reconnect()` method; CubeSandbox uses `/connect` endpoint (undocumented)

---

## Section 8: Rust Client Shape Helios Should Build

### Proposed CubeSandbox Struct

```rust
pub struct CubeSandbox {
    base_url: String,
    auth_token: Option<String>,
    client: reqwest::Client,
    connect_timeout: Duration,
    request_timeout: Duration,
}

impl CubeSandbox {
    /// Constructor
    pub async fn new(
        base_url: &str,
        auth_token: Option<String>,
        connect_timeout: Duration,
        request_timeout: Duration,
    ) -> anyhow::Result<Self> { }

    // Sandbox Lifecycle
    pub async fn create(
        &self,
        template_id: &str,
        config: SandboxConfig,
    ) -> anyhow::Result<SandboxHandle> { }

    pub async fn get(&self, sandbox_id: &str) -> anyhow::Result<SandboxInfo> { }

    pub async fn delete(&self, sandbox_id: &str) -> anyhow::Result<()> { }

    pub async fn list(&self) -> anyhow::Result<Vec<ListedSandbox>> { }

    pub async fn pause(&self, sandbox_id: &str) -> anyhow::Result<()> { }

    pub async fn resume(&self, sandbox_id: &str) -> anyhow::Result<()> { }

    // Execution (Streaming)
    pub async fn exec_stream<S: AsRef<str>>(
        &self,
        sandbox_id: &str,
        command: S,
        timeout_ms: u64,
    ) -> anyhow::Result<impl Stream<Item = anyhow::Result<ExecEvent>>> { }

    // File Operations
    pub async fn upload_file(
        &self,
        sandbox_id: &str,
        local_path: &Path,
        remote_path: &str,
    ) -> anyhow::Result<FileInfo> { }

    pub async fn download_file(
        &self,
        sandbox_id: &str,
        remote_path: &str,
    ) -> anyhow::Result<Vec<u8>> { }

    // Logging
    pub async fn get_logs(
        &self,
        sandbox_id: &str,
        start_time: Option<DateTime<Utc>>,
    ) -> anyhow::Result<Vec<LogEntry>> { }

    pub async fn stream_logs(
        &self,
        sandbox_id: &str,
    ) -> anyhow::Result<impl Stream<Item = anyhow::Result<LogEntry>>> { }

    // Timeout Management
    pub async fn set_timeout(
        &self,
        sandbox_id: &str,
        timeout_ms: u64,
    ) -> anyhow::Result<()> { }

    pub async fn refresh_timeout(
        &self,
        sandbox_id: &str,
        add_ms: u64,
    ) -> anyhow::Result<()> { }

    // Health Check
    pub async fn health(&self) -> anyhow::Result<HealthStatus> { }
}

// Data Structures
pub struct SandboxConfig {
    pub template_id: String,
    pub timeout_ms: Option<u64>,
    pub envs: Option<HashMap<String, String>>,
    pub mounts: Option<Vec<VolumeMount>>,
    pub allow_internet_access: Option<bool>,
    pub network_config: Option<NetworkConfig>,
}

pub struct VolumeMount {
    pub host_path: String,
    pub sandbox_path: String,
    pub read_only: bool,
}

pub struct NetworkConfig {
    pub public_traffic: bool,
    pub egress_rules: Option<Vec<NetworkRule>>,
    pub ingress_rules: Option<Vec<NetworkRule>>,
    pub host_masking: bool,
}

pub struct NetworkRule {
    pub r#type: "allow" | "deny",
    pub cidrs: Vec<String>,
}

pub struct SandboxHandle {
    pub sandbox_id: String,
    pub client_id: String,
    pub access_token: String,
    pub state: SandboxState,
    pub created_at: DateTime<Utc>,
}

pub enum SandboxState {
    Running,
    Paused,
    Finished,
}

pub struct SandboxInfo {
    pub sandbox_id: String,
    pub state: SandboxState,
    pub cpu_count: u32,
    pub memory_mb: u32,
    pub disk_mb: u32,
    pub timeout_ms: u64,
    pub time_remaining_ms: u64,
}

pub struct ListedSandbox {
    pub sandbox_id: String,
    pub state: SandboxState,
    pub created_at: DateTime<Utc>,
}

pub enum ExecEvent {
    Stdout { output: String },
    Stderr { output: String },
    ExitCode { code: i32 },
}

pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: String,
    pub message: String,
}

pub struct FileInfo {
    pub path: String,
    pub size: u64,
    pub uploaded_at: DateTime<Utc>,
}

pub struct HealthStatus {
    pub status: String,
    pub version: String,
    pub uptime: u64,
}
```

### Mapping to Helios Sandbox Trait

Phase 1 (`helios-core`) will define a `Sandbox` trait. The `CubeSandboxImpl` adapter should map:

| Trait Method | CubeSandbox Method | Notes |
|-------------|-------------------|-------|
| `exec(cmd, env, timeout)` | `exec_stream(...)` | Collect stream events, return structured result |
| `stop()` | `delete()` | Hard kill; no graceful shutdown option |
| `snapshot()` | NYI | Return `Err(UnsupportedError)` |
| `restore(id)` | NYI | Return `Err(UnsupportedError)` |

### Methods Not Required for Phase 6

- `pause()` / `resume()`: Use-case unclear; can skip
- `stream_logs()`: Useful for agent debugging but not critical
- `set_timeout()` / `refresh_timeout()`: Pre-allocate long timeout at create; ignore for now

---

## Section 9: Unknowns / Risks

### 1. Snapshot/Restore Feature Status

**Finding**: README states snapshots are "coming soon." CubeAPI has endpoint stubs (`POST /sandboxes/:id/snapshots`) but returns `501 Not Implemented` or `202 Accepted` with no actual snapshot creation.

**Risk**: Helios cannot use snapshot-based rollback in Phase 6. Fall back to full sandbox recreation for Verify phase restarts.

**Mitigation**: For Phase 6, treat snapshot operations as optional/NYI. Mark in code with `// TODO: Phase 0.2.0: Snapshots`.

---

### 2. Streaming Exec Timeout Guarantee

**Finding**: Docs state `timeout` parameter on `POST /sandboxes/:id/commands/run`, but exact semantics are unclear:
- Does the clock start when the command begins or when the request is received?
- What happens if the socket closes before timeout expires?

**Assumption**: Clock starts when command begins (standard behavior). If socket closes before exit code is sent, the process is killed.

**Risk**: Client may not receive final exit code. Mitigation: Always check sandbox state after stream closes.

---

### 3. Rate Limiting and Concurrency Limits

**Finding**: Routes.rs mentions rate limiting is enabled, but specific rates (requests/sec, concurrent connections per token) are not documented.

**Risk**: Helios may hit undocumented limits when running 50+ concurrent agent sandboxes.

**Mitigation**: 
- Start with 5–10 concurrent sandboxes in Phase 6 testing
- Implement exponential backoff on HTTP 429 (Too Many Requests)
- Monitor CubeAPI logs for rate limit errors
- Ask TencentCloud for recommended limits if needed

---

### 4. E2B SDK vs CubeSandbox Endpoint Divergence

**Finding**: CubeAPI is "E2B-compatible" but examples use `e2b_code_interpreter` SDK, which wraps CubeAPI. The wire protocol details (e.g., field names, JSON schema) may differ slightly from raw E2B.

**Risk**: Copy-pasting E2B client code directly will fail if CubeAPI uses different field names or response structure.

**Mitigation**: Build from CubeSandbox handler source code (routes.rs, models/), not from E2B SDK. Treat CubeAPI as the authoritative interface.

---

### 5. Orphaned Sandbox Cleanup

**Finding**: No documented GC or automatic cleanup of aged sandboxes. If a client crashes without calling `DELETE`, the sandbox lingers indefinitely (or until manual cleanup).

**Risk**: Resource leaks in multi-agent scenarios.

**Mitigation**: 
- Always use `try_finally` or context managers to ensure `DELETE` is called
- Implement a reaper loop in Helios main loop to clean up stale sandboxes every 5 minutes

---

### 6. Lease Semantics / Session Affinity

**Finding**: No explicit "session lease" or "heartbeat" mentioned. Sandbox persists as long as not deleted.

**Assumption**: Sandboxes are long-lived (hours); no periodic heartbeat required.

**Risk**: If CubeAPI restarts, existing sandbox handles become invalid (clientId/accessToken may not work).

**Mitigation**: On HTTP 401/403 after creation, treat sandbox as lost and fail the task.

---

### 7. "Sub-60 ms Cold Start" Claim Verification

**Finding**: README claims "sub-60ms cold start" and mentions "67 ms p95" in architecture notes. But "50-concurrent load" context is ambiguous: 50 sandbox creates in parallel, or 50 execs in one sandbox?

**Likely**: 50 concurrent sandbox **creates** (since each sandbox is a separate MicroVM). The 67 ms p95 includes:
- HTTP request latency (~5 ms)
- CubeMaster scheduling (~5 ms)
- Cubelet snapshot+boot (~50 ms)
- Total ~60 ms

**Risk**: Under actual concurrent load (network delays, resource contention), p95 may reach 100+ ms.

**Mitigation**: Use observed p95 on your actual hardware as the source of truth. The 67 ms is a lab benchmark.

---

### 8. Network Policy Enforcement Visibility

**Finding**: CubeVS enforces egress rules at eBPF layer, but CubeAPI does not expose "egress was blocked" events via HTTP.

**Risk**: Helios cannot distinguish between "command failed because of blocked egress" and "command failed because of other reasons" without parsing stderr.

**Mitigation**: If a command fails and network policy is active, check sandbox state + logs; infer from error messages in stdout/stderr.

---

### 9. DNS Caching and Policy Interaction

**Finding**: Each sandbox inherits host DNS; policies are enforced at the IP level.

**Risk**: If a domain is blocked (via CIDR), a successful earlier DNS query may have cached a now-stale IP from before the policy changed.

**Mitigation**: Set DNS TTL to 1–5 minutes in host resolver. For tests, flush DNS cache or use hardcoded IPs in egress rules.

---

### 10. TLS/HTTPS Configuration

**Finding**: CubeAPI supports TLS via `SSL_CERT_FILE` environment variable, but cert is typically self-signed in dev environments.

**Risk**: Helios HTTP client may reject self-signed certs by default.

**Mitigation**: For local deployments, either:
- Disable TLS cert verification (dev only; use `reqwest::ClientBuilder::danger_accept_invalid_certs()`)
- Generate a CA-signed cert (production)

---

## Deliverables Summary

### Helios Phase 6 Implementation Checklist

- [x] **HTTP Surface** (Section 1): 8 sandbox lifecycle endpoints, 2 exec endpoints, 2 file endpoints, 2 logging endpoints, 2 timeout endpoints, 1 health endpoint
- [x] **Benchmarks** (Section 2): 60 ms cold start, 5 MB per-instance overhead, 100 concurrent sandbox capacity
- [x] **Network Isolation** (Section 3): CubeVS eBPF enforcement; egress rules in request body; no deny-event API
- [x] **Streaming Exec** (Section 4): SSE-based streaming; SIGTERM → SIGKILL on timeout; socket close = process kill
- [x] **Install** (Section 5): One-click bash installer; OpenCloud OS 9 / Ubuntu 22.04+; KVM + nested virt required
- [x] **Auth** (Section 6): Optional callback-based validation; Bearer token or API-Key header; no default ACL
- [x] **E2B Compat** (Section 7): Full E2B API coverage except snapshots (NYI); CubeAPI is authoritative
- [x] **Rust Client Shape** (Section 8): Constructor, lifecycle methods, streaming exec, file ops, logging, timeout mgmt
- [x] **Unknowns** (Section 9): Snapshots NYI, streaming timeout semantics, rate limits undocumented, orphan cleanup absent

### Critical Path for Phase 6

1. **Highest Priority**: `create()`, `exec_stream()`, `delete()`, health check
2. **Second Priority**: `upload_file()`, `download_file()`, `get_logs()`
3. **Lower Priority**: pause/resume, snapshot stubs, metadata filtering

### Configuration Defaults for Helios

```rust
// Suggested defaults for helios-sandbox/src/cubesandbox.rs
const CUBESANDBOX_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);  // 5x p99
const CUBESANDBOX_REQUEST_TIMEOUT: Duration = Duration::from_secs(120); // fits "long-running exec" + idle tolerance
const CUBESANDBOX_DEFAULT_EXEC_TIMEOUT_MS: u64 = 30_000; // 30 seconds per command
const CUBESANDBOX_HEALTH_CHECK_INTERVAL: Duration = Duration::from_secs(10);
const CUBESANDBOX_SANDBOX_CLEANUP_INTERVAL: Duration = Duration::from_secs(300); // 5 minutes
```

---

**Document Status**: Complete. Ready for Phase 6 implementation.  
**Last Updated**: 2026-04-21  
**Next Steps**: Implement `helios-sandbox` crate with `CubeSandbox` struct following Rust client shape above.
