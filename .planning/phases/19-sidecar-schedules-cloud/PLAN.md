# Phase 19 — Sidecar Daemon / Schedules / Telegram / Cloud Sync

**Milestone:** v1.1 — Background Runtime & Sync  
**Status:** Decision-blocked — resolve D1–D6 before execution begins.  
**Estimated effort:** 12–16 engineer-days (after decisions locked)  
**Rust MSRV:** 1.94, edition 2024, `#![forbid(unsafe_code)]`

---

## Goal

Helios continues working when Studio is closed. Users receive schedule results and can chat
with their agent via Telegram. Projects and user settings sync across machines without a
Helios-hosted backend.

Specifically:
1. A `helios-daemon` process survives Studio close, fires cron schedules, runs the
   Plan→Act→Verify→Reflect loop headless, and persists results to Lunaris + Moon.
2. The existing `Scheduler` service in `studio/src-tauri/src/services/scheduler.rs`
   (one-shot timestamp tasks, no cron parser, in-process only) is superseded or promoted
   into the daemon.
3. A Telegram bridge lets users read results and approve pending tool calls from their
   phone.
4. `~/.helios/` and `<proj>/.helios/` sync to a user-configured Git remote — no
   Helios-hosted cloud.

---

## Decisions Required

**Block execution until every D-item below has a chosen option.**

---

### D1 — Daemon process model

Three options. The blueprint (§17) says "Tauri sidecar" but ADR-0001 explicitly notes
that in-Studio loop stays embedded; daemon is for schedules + Telegram only.

| | Option | Pros | Cons |
|---|---|---|---|
| **A** | **Tauri sidecar** — `helios-daemon` binary shipped inside the `.app` bundle; Tauri lifecycle API (`tauri-plugin-shell` sidecar) starts / kills it; Studio communicates over Unix socket | Single ship artifact, signed together, Tauri manages PID; survives Studio minimize | Killed when Studio quits unless detached; Tauri sidecar default IS lifecycle-tied — requires explicit `detach()` + PID file trick; macOS sandboxing complicates socket path |
| **B** | **OS-native daemon** — standalone `helios-daemon` binary registered as `launchd` plist (macOS) / `systemd` user unit (Linux); IPC over `~/.helios/daemon.sock` | True survive-Studio-close; auto-start on login without Studio; OS restart recovery | Two signed binaries to distribute/update; launchd plist installation requires helper or post-install script; Windows needs NSSM or Task Scheduler; cross-platform complexity high |
| **C** _(recommended)_ | **Hybrid: Tauri sidecar with detach + launchd/systemd self-registration** — ship as Tauri sidecar for first-launch, daemon calls `launchd load` / `systemctl --user enable` to register itself as a login item after first successful start | Ship one bundle, Studio controls first launch; daemon self-registers for persist-on-login; well-trodden pattern (Dropbox, Syncthing) | Complexity in self-registration code; requires `launchd` / `systemctl` permission on macOS 13+ (user-domain launchd — no sudo needed); Windows path still needs Task Scheduler |

**Recommendation: C.** Blueprint §17 says "auto-launches as a login item on first install
(user opt-out)". Option C matches that phrasing with minimum ship overhead. macOS user-domain
launchd needs no elevated permissions. Provide opt-out checkbox in Settings → Background.

**Pick:** A / B / **C** (circle one, or describe a variant)

---

### D2 — Telegram bot token strategy

| | Option | Pros | Cons |
|---|---|---|---|
| **A** | **Per-user BYO token** — user creates a bot via `@BotFather`, pastes token into Settings → Notifications → Telegram; stored in OS keychain | Zero Helios backend; no privacy leakage of messages; established pattern (self-hosted bots) | Setup friction (3-step @BotFather flow); no push notifications without polling worker |
| **B** | **Shared Helios-hosted bot** — Helios runs one bot; users authenticate via OAuth-like flow (share bot with their account) | Zero setup for users | Requires Helios backend (violates local-first BYOK posture in v1.x); messages transit Helios servers; rejected by blueprint §17 |

**Recommendation: A.** Blueprint §17 explicitly says "BYO bot token in user settings
(encrypted, OS keychain)." Option B is out of scope for v1.x per blueprint §17 and the
"No Helios-hosted cloud in v1.x" constraint.

**Pick:** **A** / B

---

### D3 — Telegram library

| | Option | Pros | Cons |
|---|---|---|---|
| **A** | **`teloxide`** (latest stable, ~0.13) | High-level framework; native async, bot FSM, inline keyboards built-in; active community | Heavier dep tree; framework opinion on update routing; overkill if scope is notifications-only |
| **B** | **`frankenstein`** | Thin sync/async client, close to raw Bot API, small dep footprint | Less ergonomic for long-poll loops; less community activity |
| **C** _(recommended)_ | **`reqwest` raw HTTP** — implement only `getUpdates` (long-poll), `sendMessage`, `answerCallbackQuery` | Zero extra deps beyond existing `reqwest`; minimal surface; trivial to audit | Must reimplement any Bot API change manually; inline keyboards require manual JSON |

**Recommendation: C for v1.1 notifications-only scope.** Scope is: (1) outbound
notifications + schedule results, (2) inbound approval `Approve`/`Deny` inline keyboard.
That is 3 API methods. Adding `teloxide` for 3 methods is over-engineering. If v1.2
promotes bidirectional chat, promote to `teloxide` at that point.

**Pick:** A / B / **C**

---

### D4 — Cloud sync provider / mechanism

The blueprint is unambiguous: "user configures a Git remote for `~/.helios/`; project
sync is the project's own git remote; no Helios-hosted cloud in v1.x."

| | Option | Pros | Cons |
|---|---|---|---|
| **A** _(recommended)_ | **Git remote (gitoxide)** — `~/.helios/` is a git repo; user configures any HTTPS/SSH remote (GitHub private repo, Gitea, self-hosted); daemon runs `gix push` on a background interval | Pure local-first; zero new infrastructure; gitoxide already in workspace (ADR-0002); conflict resolution via git merge | User must create and configure a remote (1-time setup); binary blobs in Lunaris Moon DB are not synced via git (episodes stored in Moon are out of scope) |
| **B** | **S3-compatible** (R2/B2/MinIO/AWS) | Works without git knowledge; large binary support | Requires credentials management; multi-machine conflict resolution needs custom logic; violates blueprint's explicit Git-remote choice |
| **C** | **CRDT (Automerge)** | Automatic conflict resolution | Immature for file-system sync; requires Helios-hosted relay for peer discovery; violates local-first posture |

**Recommendation: A.** The blueprint locked this: "optional encrypted sync of `~/.helios/`
via user-configured Git remote." gitoxide is already in the workspace for artifact MVCC.
Reuse it. This is not a decision — it is a confirmation that the blueprint choice stands.

**Pick:** **A** / B / C (if B or C, provide rationale overriding blueprint)

---

### D5 — Cloud sync scope

What gets synced via the git remote?

| | Option | Description | Risk |
|---|---|---|---|
| **A** _(recommended)_ | **Settings + skills + agents + hooks** only | `~/.helios/settings.json`, `~/.helios/skills/`, `~/.helios/agents/`, `~/.helios/hooks/` — no secrets, no Moon DB blobs | Low. These are text files. No PII unless user puts it in skills. |
| **B** | A + Lunaris episode index | Sync the episode manifest (metadata) but not Moon blobs | Moderate. Episodes may contain sensitive prompts. Encrypted-at-rest only if user sets git-crypt or similar. |
| **C** | Full `~/.helios/` minus keychain refs and `.cache/` | Max cross-machine fidelity | High. Moon DB files are large binary and may grow unboundedly; git LFS required or repo explodes. |

**Recommendation: A.** Phase 19 ships settings + skills + agents. Phase 20 (Recipes 6-11)
can extend to episode metadata sync once the 6 remaining recipes are shaped. Project-level
`<proj>/.helios/` sync is the user's own git remote and is already handled by project git
workflows — no Helios code needed.

**Pick:** **A** / B / C

---

### D6 — Conflict resolution strategy

Conflicts arise when two machines modify the same file before syncing.

| | Option | Description | Risk |
|---|---|---|---|
| **A** _(recommended)_ | **HLC last-writer-wins on text files** | Each file carries an HLC timestamp in a sidecar `.meta` file or embedded frontmatter; on merge conflict, the higher HLC wins; losing version is tagged as a git branch `helios/conflict/<ts>` for user inspection | Low complexity; deterministic; user can recover from `conflict/` branch |
| **B** | **Git merge (default git conflict markers)** | Let git handle it; surface unresolved conflicts as a Studio notification | Low complexity for Helios; pushes conflict to user; unfriendly for non-git users |
| **C** | **CRDT merge** | Automerge / Yjs per-file | High complexity; dep weight; overkill for settings files |

**Recommendation: A** for structured files (settings.json, TOML), **B** for plain-text
skill/agent markdown files (let git merge handle prose). Reject C entirely for v1.1.

**Pick:** **A** / B / C

---

## What Already Exists (do not re-implement)

| Component | Location | State |
|-----------|----------|-------|
| `Scheduler` service | `studio/src-tauri/src/services/scheduler.rs` | One-shot timestamp tasks, in-process, no cron, no recurrence. **Extend** into daemon rather than replace. |
| Schedule IPC commands | `studio/src-tauri/src/ipc/schedule.rs` | `add_schedule`, `list_schedules`, `cancel_schedule` — bound to Studio process. Wire to daemon IPC in T4. |
| Scheduled task frontend | `studio/src-ui/src/hooks/use-schedule-executor.ts` | `useEffect` polling fallback (already superseded by backend scheduler). Remove in T5. |
| gitoxide integration | `crates/helios-vcs/` | gix backend for artifact MVCC (ADR-0002). Reuse for `~/.helios/` sync in T10. |
| OS keychain | `tauri-plugin-keychain` | BYOK keys stored here; Telegram token goes here in T7. |

---

## Task Breakdown

_Assumes D1=C, D2=A, D3=C (reqwest), D4=A (git remote), D5=A (settings+skills), D6=A+B._

### Wave 1 — Daemon foundation (T1–T3)

**T1 — `helios-daemon` binary crate**
- New Cargo workspace member: `daemon/` (or `crates/helios-daemon/`)
- Tokio `main`, single multi-thread runtime
- Reads config from `~/.helios/daemon.toml` (port-free; everything via socket)
- Exposes `~/.helios/daemon.sock` (Unix) / `\\.\pipe\helios-daemon` (Windows)
- JSON-lines framing over socket; message types: `ScheduleEvent`, `TelegramEvent`, `SyncEvent`, `Ping`/`Pong`
- Self-registration as login item: `launchd` plist write on macOS, `systemctl --user` on Linux, Task Scheduler XML on Windows (best-effort)
- Tests: socket connect/disconnect, ping/pong, daemon starts with empty config

**T2 — Daemon IPC client in Studio**
- `daemon_client.rs` in `studio/src-tauri/src/services/`
- Async connect with retry (exponential backoff, 3 attempts, 500ms base)
- Circuit breaker: after 5 consecutive failures, surface "daemon offline" banner in UI
- Reconnect loop on socket drop
- Tests: reconnect on drop, circuit breaker trips at threshold, message round-trip

**T3 — Daemon lifecycle IPC commands**
- `get_daemon_status` → Online / Offline / Starting
- `start_daemon` (spawns process if not running)
- `stop_daemon` (sends graceful shutdown message)
- Emit `DaemonStatusChanged` event to frontend
- Settings panel: Background section with daemon on/off toggle + opt-out of login item

### Wave 2 — Cron schedules (T4–T6)

**T4 — Cron parser + recurring schedule model**
- Add `cron` field (standard 5-field cron expression) to `ScheduledTask`
- Integrate `cron` crate (latest stable; parses standard 5-field expressions)
- Daemon's scheduler loop: `tokio::time::sleep_until(next_fire)` computed from cron
- Next-fire computed via `cron::Schedule::upcoming(chrono::Utc).next()`
- Persist schedule definitions to `~/.helios/schedules.toml` (TOML, git-tracked)
- Migrate existing `schedules.json` (Scheduler service) to TOML on first daemon start
- Tests: cron parsing, next-fire computation, migration from JSON

**T5 — Headless session execution in daemon**
- Daemon spawns `helios-engine::run` in headless mode (no Tauri event channel)
- Uses `schedule` compaction policy: load only task spec + project `HELIOS.md` + relevant recipes (no chat history)
- Result persisted as Episode to Lunaris (daemon has its own `LunarisPort` handle)
- CRITICAL-tier tool calls: queue approval in `~/.helios/pending_approvals.json`; notify via Telegram if configured
- Remove `use-schedule-executor.ts` setInterval fallback; frontend polls `get_daemon_status` instead
- Tests: ≥3 unit tests; integration test: schedule fires, session completes, episode persisted

**T6 — Schedule management UI**
- Chat command: `/schedule run <prompt> every <cron>` — parsed in composer, routed to `add_schedule` IPC
- Schedule list in Settings → Background → Schedules
- Last-run status + result summary per schedule
- "Run now" override button

### Wave 3 — Telegram bridge (T7–T9)

**T7 — Bot token setup + keychain storage**
- Settings → Notifications → Telegram: token input, stored via `tauri-plugin-keychain`
- Daemon reads token from keychain on start
- Validate token on save: call `getMe` API, display bot username confirmation
- Tests: token round-trip through keychain mock, invalid token rejected

**T8 — Telegram polling worker**
- `telegram_worker.rs` in daemon: `reqwest` client, `getUpdates` long-poll (timeout=25s)
- Outbound: `sendMessage` with Markdown parse_mode for schedule result summaries
- Inline keyboard: `Approve` / `Deny` buttons for pending approvals; `answerCallbackQuery` on tap
- Per-message rate limit: 1 message/sec global (Telegram Bot API limit)
- Error handling: 429 → exponential backoff; 5xx → circuit breaker (3-fail / 30s open); network loss → reconnect loop
- Tests: outbound message format, approval callback routing, rate limit enforcement, 429 backoff

**T9 — Inbound chat routing** _(scope-limited to v1.1 trigger-only, no bidirectional conversation)_
- Inbound messages from a whitelisted Telegram user ID (user sets their own ID in settings) trigger a schedule run with the message text as the prompt
- No bidirectional chat session in v1.1; full bidirectional is v1.2
- Reply with "Task queued: <task_id>" confirmation
- Tests: whitelist enforced, non-whitelisted message dropped, queued task created

### Wave 4 — Cloud sync (T10–T11)

**T10 — `~/.helios/` git repo initialization**
- On first daemon start: `git init ~/.helios/` if not already a repo (via gitoxide)
- `.helios/.gitignore`: exclude `daemon.sock`, `.cache/`, `*.keychain-ref`, `schedules.lock`
- Commit all settings + skills + agents + hooks on change (debounced 5s)
- User configures remote in Settings → Sync → Git Remote (URL + optional SSH key path)
- `gix push` on configurable interval (default: on schedule fire completion)
- Tests: init idempotent, gitignore exclusions, push retry on network failure

**T11 — Conflict resolution + pull**
- On daemon start: `gix fetch` + attempt fast-forward merge
- Non-fast-forward: HLC sidecar check on `settings.json` / TOML files → higher HLC wins; losers tagged `helios/conflict/<hlc>` branch
- Plain-text skill/agent markdown: let git produce conflict markers; surface in Studio as "Sync conflict — resolve in Settings → Sync"
- Tests: fast-forward succeeds, HLC LWW resolves settings conflict, conflict branch created on unresolvable

---

## Dependencies

| Dependency | Crate | Note |
|------------|-------|-------|
| Cron parsing | `cron` (latest stable) | 5-field standard cron expressions |
| Telegram HTTP | `reqwest` | Already in workspace; no new dep |
| gitoxide | `gix` | Already in `helios-vcs`; reuse for `~/.helios/` sync |
| OS login items | `tauri-plugin-autostart` or native plist/systemd write | Evaluate: tauri-plugin-autostart covers macOS/Windows/Linux |
| IPC framing | `tokio::net::UnixListener` + `serde_json` | No new dep |

---

## Test Strategy

- **Unit tests (≥3 per module):** cron parser, daemon IPC message framing, Telegram rate-limiter, HLC conflict resolver, gitignore generation.
- **Integration tests:** schedule fires end-to-end in daemon (headless engine, episode persisted); Telegram approval round-trip with `wiremock` mocking the Bot API.
- **Failure injection:** socket drop mid-task → reconnect; Bot API 429 → backoff; git push network failure → retry with backoff.
- **TDD order:** write failing test for each T-task, implement to green, then refactor.

---

## Integration Points

| System | Touch point |
|--------|-------------|
| `helios-engine` | Daemon calls `helios_engine::run` in headless mode; no Tauri involved |
| `LunarisPort` | Daemon gets its own handle; concurrent access safe via Moon MVCC |
| `helios-vcs` (gitoxide) | Reuse `gix` client for `~/.helios/` repo operations |
| Studio `DaemonStatusChanged` event | Frontend polls daemon health; shown in status bar |
| `tauri-plugin-keychain` | Telegram token + (optional) SSH key passphrase stored here |
| Settings cascade | `~/.helios/settings.json` extended with `[daemon]` and `[telegram]` sections |

---

## Out of Scope (Phase 19)

- Bidirectional Telegram conversation (v1.2)
- Remaining 6 memory recipes: SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall (Phase 20)
- Plugin Wasm runtime (v1.1 later)
- Marketplace publishing
- Episode / Moon DB sync over git (binary blobs; deferred to Phase 20 or v1.2)
- Windows Named Pipe (best-effort; Unix socket is primary for v1.1)
- S3/R2/B2 cloud storage (not in blueprint for v1.x)

---

## Acceptance Criteria

- [ ] `helios-daemon` binary builds under MSRV 1.94, edition 2024, `clippy -D warnings` clean.
- [ ] Daemon survives Studio close on macOS (verified by quit Studio → check PID still alive).
- [ ] Daemon auto-starts after login on macOS (launchd plist registered; verified by reboot test).
- [ ] Cron schedule fires within ±5s of scheduled time (verified by unit test with mock clock).
- [ ] Headless session runs Plan→Act→Verify→Reflect and persists Episode to Lunaris.
- [ ] CRITICAL-tier approval queued and delivered as Telegram inline keyboard within 10s of fire.
- [ ] Telegram `Approve` button approves pending tool call; `Deny` cancels it.
- [ ] `~/.helios/` git repo initializes idempotently; push/pull round-trip verified in integration test.
- [ ] HLC conflict on `settings.json` resolved deterministically (higher HLC wins, losers branched).
- [ ] Studio Settings panel shows daemon status (Online / Offline / Starting).
- [ ] All IPC commands return within 500ms when daemon is online.
- [ ] `cargo test --all-features -p helios-daemon` passes with ≥3 tests per module.

---

## Estimated Effort

| Task group | Days |
|------------|------|
| T1–T3: Daemon foundation | 3 |
| T4–T6: Cron schedules | 3 |
| T7–T9: Telegram bridge | 3 |
| T10–T11: Cloud sync | 2.5 |
| Integration, tests, CI | 1.5 |
| **Total** | **~13 days** |

Parallelizable: Wave 2 and Wave 3 can run concurrently after T1–T2 land.

---

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| macOS 13+ launchd plist self-registration has sandbox restrictions inside `.app` | Medium | High | Test early on a real macOS 13 + 14 + 15 device; fallback is Settings "Launch at Login" checkbox invoking `tauri-plugin-autostart` |
| `cron` crate doesn't support non-standard expressions (e.g., `@weekly`) | Low | Low | Document supported syntax; map `@weekly` → `0 0 * * 0` in parser wrapper |
| Telegram Bot API long-poll conflicts with daemon shutdown | Low | Medium | Graceful shutdown: cancel outstanding `getUpdates` request via `CancellationToken` propagation |
| `gix push` to SSH remote requires key agent forwarding inside daemon | Medium | Medium | Support HTTPS first; SSH is opt-in with explicit key path setting; document limitation |
| Concurrent Moon MVCC writes from daemon + Studio produce clock skew | Low | Medium | Lunaris HLC is designed for this; test with two simultaneous writers in integration suite |
| Windows Named Pipe path conflicts with multiple Studio instances | Low | Low | Out of scope for v1.1 (Unix socket primary); track as known limitation |
