# Helios Studio v1.0 — Validation Plan

**Author:** Tin Dang (project lead)
**Date:** 2026-04-26
**Status:** Draft — review before execution

---

## 0 · Current State (honest baseline)

| Layer | Tests | Pass | Fail | Notes |
|---|---|---|---|---|
| **UI (vitest)** | 434 | 433 | 1 | `session-store.test.ts:368` — `getGroupedSessions` missing `'today'` bucket (clock-relative bug) |
| **Rust (cargo test)** | ~410 | ~409 | 1 | `helios-eval/tests/perf_collector_fixture.rs:82` — `test_perf_collector_parses_all_four_benches` panic |
| **E2E** | 0 | — | — | No playwright/cypress/tauri-driver infrastructure exists |
| **Integration (cross-store)** | 0 | — | — | All vitest mocks `invoke()` — no real IPC tested |
| **Visual regression** | 0 | — | — | No screenshot baseline |
| **Performance benchmarks** | partial | — | — | Criterion benches exist in helios-engine; PRD SLOs not measured |

**First order of business:** fix the 2 failing tests before any validation work. They indicate regressions, not flaky infra.

---

## 1 · Validation Dimensions

### Matrix

| # | Dimension | What it proves | Exit gate | Owner | Blocks ship? |
|---|---|---|---|---|---|
| D1 | Static analysis | Compiles, lints, types | `cargo clippy -D warnings` + `tsc --noEmit` both green | CI | Yes |
| D2 | Unit — UI | Component logic in isolation | 100% green, 0 skips, 0 `.todo()` | CI | Yes |
| D3 | Unit — Rust | Service/crate logic | 100% green, 0 `#[ignore]` without tracking issue | CI | Yes |
| D4 | Integration — Rust | IPC command round-trips, cross-service flows | 8 new integration tests in `studio/src-tauri/tests/` | Dev | Yes |
| D5 | Integration — UI | Cross-store flows with real Zustand (no mock `invoke`) | 5 new tests wiring ≥2 stores together | Dev | Yes |
| D6 | E2E — Desktop | App boots, IPC works, user journeys complete | `tauri-driver` + WebdriverIO, 8 scenarios (§3 below) | Dev | Yes |
| D7 | Visual QA | Matches 12-UI-SPEC design contracts | Manual sign-off checklist on 12 screens (§4 below) | Design/Dev | Ship-gate (checklist, not automation) |
| D8 | Accessibility | WCAG 2.1 AA compliance | axe-core 0 violations on all routes + manual VoiceOver pass on 5 flows | Dev | Yes (P0 per PRD §9.4) |
| D9 | Performance | PRD §9.1 SLOs met | Each metric measured and logged (§5 below) | Dev | Yes (kill-switch thresholds) |
| D10 | Security | Keys safe, XSS blocked, IPC hardened | Threat checklist pass (§6 below) | Dev | Yes |
| D11 | Cross-platform | macOS + Linux x86_64 | Smoke test on Linux with KVM | Dev | Yes (binary ships for both) |
| D12 | Resilience | Failure modes degrade gracefully | 6 chaos scenarios pass (§7 below) | Dev | P1 (ship with known issues if documented) |

---

## 2 · Fix Existing Failures (D2 + D3 prerequisite)

### 2.1 UI: `session-store.test.ts:368`

**Symptom:** `getGroupedSessions` returns `['pinned', 'yesterday']` but test expects `'today'`.
**Root cause hypothesis:** Test creates a session with `new Date()` but the grouping logic uses a different timezone or the test ran past midnight.
**Fix:** Use `vi.useFakeTimers()` to freeze the clock at a known datetime. Or fix the grouping logic if it's actually wrong.
**Validation:** `pnpm test -- --reporter=verbose | grep getGroupedSessions` → PASS.

### 2.2 Rust: `perf_collector_fixture.rs:82`

**Symptom:** Panic in `test_perf_collector_parses_all_four_benches`.
**Fix:** Read the test, identify the assertion, fix the parser or fixture data.
**Validation:** `cargo test -p helios-eval test_perf_collector_parses_all_four_benches` → PASS.

---

## 3 · E2E Scenarios — Desktop (D6)

Derived from PRD §7 user journeys. Each scenario = preconditions → steps → expected → fail indicator.

### E2E-01: First Launch → First Artifact (PRD §7.1 "Priya")

| | |
|---|---|
| **Preconditions** | Fresh install, no prior sessions, no API keys |
| **Steps** | 1. Launch app → 2. See time-aware greeting + 4 suggestion chips → 3. Click "Write a React component" chip → 4. Composer pre-fills → 5. Add BYOK key via FirstLaunchScreen → 6. Submit → 7. Artifact appears with streaming → 8. Celebration toast fires |
| **Expected** | Total wall time ≤ 5 minutes. Toast says "Your first artifact!" Artifact renders in right pane. |
| **Fail** | No greeting, chips don't insert, BYOK screen errors, no artifact, no toast, >5 min total |
| **PRD ref** | §7.1, SESS-05, counter-metric: time-to-first-artifact p50 < 5 min |

### E2E-02: Artifact Create → Edit → Version → Restore (PRD §7.2 "Marcus")

| | |
|---|---|
| **Preconditions** | BYOK key configured, empty session |
| **Steps** | 1. Type "Build a pricing page with Tailwind" → 2. Artifact renders in Preview → 3. Click element picker → 4. Select element → 5. Type edit instruction → 6. Diff view shows change → 7. Accept → 8. Open version timeline → 9. Revert to version 1 |
| **Expected** | Each version in timeline. Revert shows original content. Diff is per-hunk, not full replace. |
| **Fail** | Preview blank, picker non-functional, diff is full-file, revert loses data |
| **PRD ref** | §7.2, ART-1/2/3/7 |

### E2E-03: Cross-Session Memory Recall (PRD §7.3 "Priya returns")

| | |
|---|---|
| **Preconditions** | Prior session with ≥3 memory items stored in a Project |
| **Steps** | 1. Open new session in same Project → 2. Ask question referencing prior context → 3. Response includes memory citation chips → 4. Click chip → expand → 5. Verify cited items match stored memories |
| **Expected** | Citation chips visible. Expanded view shows source + timestamp. Content is accurate. |
| **Fail** | No citations, wrong memories, citation click does nothing, memory from wrong project leaks |
| **PRD ref** | §7.3, MEM-S requirements |

### E2E-04: Agent Plan Mode → Approval → Execution (PRD §7.4 "Ana")

| | |
|---|---|
| **Preconditions** | BYOK key, Plan permission mode selected |
| **Steps** | 1. Type multi-step request → 2. Plan approval dialog appears with 4 options → 3. Pick "Approve & auto-accept" → 4. Todo panel shows progress → 5. Wait for completion → 6. Verify artifacts created → 7. Cost ticker shows spend |
| **Expected** | Plan dialog renders correctly. Todo panel updates in real-time. Cost ticker increments. Artifacts exist at end. |
| **Fail** | No plan dialog, todo doesn't update, cost shows $0.00, agent hangs, no artifacts |
| **PRD ref** | §7.4, AGT-01/02/03 |

### E2E-05: Settings → API Key Management

| | |
|---|---|
| **Preconditions** | App running, no keys configured |
| **Steps** | 1. Press ⌘, → Settings opens → 2. Navigate to API Keys → 3. Add Anthropic key → 4. Key validation runs → 5. Success indicator → 6. Close settings → 7. Send chat message → 8. Streaming works |
| **Expected** | Key stored in OS keychain (not localStorage). Validation feedback <3s. Chat works immediately after. |
| **Fail** | Key visible in plain text, validation hangs, chat fails after adding key |
| **PRD ref** | SET-03, BYOK setup <60s counter-metric |

### E2E-06: Command Palette + Keyboard Navigation

| | |
|---|---|
| **Preconditions** | App running, ≥2 sessions exist |
| **Steps** | 1. Press ⌘K → palette opens → 2. Type session name → fuzzy matches → 3. Arrow-key select → Enter → 4. Session loads → 5. Press "?" → shortcut overlay opens → 6. Escape closes → 7. Tab through main layout (sidebar → chat → artifacts) |
| **Expected** | Palette fuzzy-searches all sections. Focus ring visible on every interactive element. Tab order matches visual layout. |
| **Fail** | Palette doesn't open, no fuzzy match, tab order skips regions, no focus indicators |
| **PRD ref** | SET-01/02/08 |

### E2E-07: Session Export (Markdown + JSON)

| | |
|---|---|
| **Preconditions** | Session with ≥5 messages and ≥1 artifact |
| **Steps** | 1. Open session → 2. Settings → Export → Markdown → 3. Save dialog appears → 4. File saved → 5. Verify Markdown has headers, code blocks, artifact refs → 6. Repeat for JSON export → 7. Verify JSON has metadata, message array, artifact references |
| **Expected** | Both formats complete and parseable. Markdown renders correctly in any viewer. JSON is valid and round-trippable. |
| **Fail** | Save dialog doesn't appear, file empty, Markdown malformed, JSON invalid |
| **PRD ref** | SET-07 |

### E2E-08: Spend Cap Breach → Graceful Downgrade

| | |
|---|---|
| **Preconditions** | Spend cap set to $0.01, expensive model selected |
| **Steps** | 1. Set spend cap in Settings → 2. Send chat messages until cap approaches → 3. Warning toast at 80% → 4. At 100% model downgrades automatically → 5. Verify cheaper model in use → 6. Chat still works |
| **Expected** | Warning at threshold. Downgrade is silent (no crash). User informed of model change. Chat functional. |
| **Fail** | No warning, app crashes at cap, chat stops entirely, no model change notification |
| **PRD ref** | AGT-10 |

---

## 4 · Visual QA Checklist (D7)

Manual sign-off. Each screen: does it match the UI-SPEC? Rate Pass/Fail/Partial.

| # | Screen | What to check |
|---|---|---|
| V1 | Empty state (first launch) | Greeting text, chip alignment, BYOK card prominence, warm-dark palette |
| V2 | Chat — streaming | Token animation, pulsing caret, bubble alignment, stop button placement |
| V3 | Chat — with artifacts | Two-pane layout, tab strip ≤6 visible, overflow dropdown, pane resize handle |
| V4 | Artifact — Markdown | Prose rendering, code blocks, heading hierarchy, scroll behavior |
| V5 | Artifact — React Preview | Live render, element picker overlay, selection highlight |
| V6 | Artifact — Diff view | Per-hunk coloring, accept/reject buttons, line numbers |
| V7 | Version timeline | Badge stack, restore action, tooltip with metadata |
| V8 | Settings panel | Left-nav 200px, section slide animation, search filtering, disabled MCP item |
| V9 | Command palette | Fuzzy results, section grouping, keyboard highlight |
| V10 | Memory citation chips | Chip inline in message, expand panel, source + timestamp |
| V11 | Agent — plan approval dialog | 4-option layout, todo rail, cost ticker |
| V12 | Onboarding — dark + light theme | Token contrast ≥4.5:1, accent color (#E8833A dark / #C06020 light), theme toggle |

**Method:** `cargo tauri dev`, manually walk each screen, record Pass/Fail in a copy of this table.

---

## 5 · Performance Validation (D9)

From PRD §9.1. Each metric needs a measured number, not a "looks fast."

| PRD Metric | Target | Kill-switch | How to measure |
|---|---|---|---|
| Time to first token (p50) | ≤ 800ms | > 2.5s | Instrument `stream-store.ts` — timestamp from send to first `delta` event. Run 20 chats, take p50. |
| Time to first token (p95) | ≤ 2s | > 5s | Same dataset, p95. |
| Artifact pane open (p50) | ≤ 150ms | > 500ms | `performance.mark()` in artifact store `openPane` → first render. 10 trials. |
| Session history load (100 sessions, p50) | ≤ 300ms | > 1s | Seed 100 sessions. Time `loadSessions()` IPC round-trip. 5 trials. |
| Artifact rendering — React (p50) | ≤ 400ms | > 1.5s | Time from artifact data received to iframe `load` event. 10 artifacts of varying complexity. |
| Memory search (1000 episodes, p50) | ≤ 200ms | > 1s | Seed 1000 memory items. Time `recallMemory()` IPC. 10 queries. |
| Streaming FPS | ≥ 40 fps sustained | < 20 fps sustained | Chrome DevTools Performance panel during 2000-token stream. |
| Desktop binary size | ≤ 100 MB | > 150 MB | `ls -lh` on release `.dmg` / `.AppImage`. |
| Desktop cold start (p50) | ≤ 1.5s | > 4s | Kill process, `time` from launch to window visible. 5 trials. |

**Also from CLAUDE.md (Rust engine SLOs — separate validation track):**

| Engine Metric | Target | How to measure |
|---|---|---|
| Tool dispatch overhead (p50) | ≤ 15ms | Criterion bench `engine_tool_dispatch` |
| Hybrid RRF recall (p99, 10k episodes) | ≤ 200ms | Criterion bench `memory_rrf_recall` |
| Sandbox cold start (p95) | ≤ 100ms | Criterion bench `sandbox_cold_start` (CubeSandbox, requires KVM) |
| Stream watchdog detection | 45s, 0 false positives / 10k runs | Chaos test harness in `helios-engine` |
| Consolidation freshness | ≤ 60s ingest→available | Integration test with Lunaris |

---

## 6 · Security Checklist (D10)

| # | Check | Method | Pass criteria |
|---|---|---|---|
| S1 | BYOK keys in OS keychain | Inspect macOS Keychain Access after adding key | Key present in keychain, NOT in `~/.config/helios/`, NOT in localStorage |
| S2 | Keys never in logs | `grep -r` for key pattern in log output during session | Zero matches |
| S3 | Artifact iframe sandboxing | Inspect iframe CSP headers | `sandbox` attribute present, no access to parent IPC |
| S4 | XSS in Markdown rendering | Inject `<script>alert(1)</script>` in chat message | Script does not execute |
| S5 | XSS in artifact content | Create artifact with malicious HTML | Renders safely, no parent-frame access |
| S6 | IPC command validation | Send malformed payloads via Tauri `invoke` | Returns structured error, doesn't crash |
| S7 | Memory isolation | Query memory from Project A while in Project B context | Returns only Project B memories |
| S8 | Secrets redaction | Enable verbose logging, use API key | Key pattern masked in all log lines |

---

## 7 · Resilience / Chaos Scenarios (D12)

| # | Scenario | Steps | Expected behavior |
|---|---|---|---|
| R1 | API offline | Disconnect network mid-chat | Error toast with retry button. No crash. Retry works on reconnect. |
| R2 | API 5xx | Mock 500 response from provider | Error displayed in chat. Retry after backoff. No infinite loop. |
| R3 | Stream timeout | Provider stops sending tokens mid-stream | Watchdog fires after 45s. User sees "Stream timed out" with retry option. |
| R4 | MCP server disconnect | Kill MCP server process during tool call | Connection state → Failed. Reconnect with backoff. User notified. |
| R5 | Spend cap breach during stream | Cap hit while tokens streaming | Stream completes current response (grace). Next request uses downgraded model. |
| R6 | App crash + restart | Kill app process mid-session | Reopen → session list intact. Current session recoverable (last-known state). No data loss beyond RPO (60s per PRD §9.2). |

---

## 8 · Accessibility Audit (D8)

### 8.1 Automated (axe-core)

Run `axe` on every route/state:

| Route | States to test |
|---|---|
| Empty state (first launch) | Default |
| Chat (streaming) | During stream, after stream, with artifacts |
| Settings panel | Each section (Appearance, API Keys, Memory, etc.) |
| Command palette | Open, with results |
| Shortcut overlay | Open |
| Plan approval dialog | Visible |

**Gate:** 0 critical or serious violations. Moderate violations documented with tracking issues.

### 8.2 Manual — VoiceOver (macOS)

5 flows tested with VoiceOver enabled:

| # | Flow | Check |
|---|---|---|
| A1 | Send a message | Composer label announced, send button labeled, streaming announced via aria-live |
| A2 | Navigate sidebar | Session list navigable, selection announced, create-new labeled |
| A3 | Open settings, switch sections | Dialog announced, section nav works via arrow keys, content read per section |
| A4 | Artifact tabs | Tab strip navigable, active tab announced, content pane labeled |
| A5 | Skip-to-content | Tab from page load → skip link visible → activates → main content focused |

### 8.3 Colorblind check

Use Chrome DevTools color vision simulation (Protanopia, Deuteranopia, Tritanopia) on:
- Agent status indicators (must have shape + color)
- Connection states (circle/X/key icons, not just green/red/yellow)
- Diff view (add/remove must differ by more than just green/red — use +/- prefix or background pattern)

---

## 9 · Cross-Platform Smoke Test (D11)

| Platform | Method | Checks |
|---|---|---|
| macOS (arm64) | `cargo tauri dev` on M-series Mac | All E2E scenarios |
| macOS (x86_64) | Build + run on Intel Mac (if available) or Rosetta | App launches, chat works |
| Linux x86_64 | `cargo tauri build` → `.AppImage` on Ubuntu 22.04 | App launches, chat works, keychain (Secret Service) stores keys |
| Linux + KVM | Same as above + CubeSandbox | Sandbox cold start measured, tool execution works |

---

## 10 · Integration Tests to Write (D4 + D5)

### 10.1 Rust — IPC integration (`studio/src-tauri/tests/`)

| Test | What it covers |
|---|---|
| `ipc_send_chat_message` | Message → store → stream setup → first token IPC event |
| `ipc_artifact_create_version` | Create artifact → edit → version created → list versions returns 2 |
| `ipc_memory_store_recall` | Store memory item → recall with query → returns stored item |
| `ipc_agent_permission_check` | Set permission mode → tool call → approval required/auto-approved based on mode |
| `ipc_mcp_connect_disconnect` | Register MCP server → connect → status=Connected → disconnect → status=Disconnected |
| `ipc_keychain_round_trip` | Store key → retrieve key → delete key → retrieve returns None |
| `ipc_export_markdown` | Create session with messages → export as Markdown → verify content |
| `ipc_spend_cap_enforcement` | Set cap → accumulate cost → verify downgrade triggered at threshold |

### 10.2 UI — Cross-store integration (vitest, no mock `invoke`)

| Test | Stores involved |
|---|---|
| `message_triggers_stream` | message-store → stream-store |
| `stream_creates_artifact` | stream-store → artifact-store |
| `artifact_version_updates_timeline` | artifact-store (edit flow → version increment) |
| `session_switch_resets_messages` | session-store → message-store |
| `memory_toggle_affects_recall` | memory-store → settings-store |

---

## 11 · Execution Cadence

| Phase | When | What | Duration |
|---|---|---|---|
| **Phase A: Fix** | Day 1 | Fix 2 failing tests (§2). Green baseline. | 0.5 day |
| **Phase B: Infra** | Day 1–2 | Set up `tauri-driver` + WebdriverIO scaffold. Write first E2E (E2E-01). | 1.5 days |
| **Phase C: Integration** | Day 2–3 | Write Rust IPC tests (§10.1) + UI cross-store tests (§10.2). | 1.5 days |
| **Phase D: E2E Suite** | Day 3–5 | Implement E2E-02 through E2E-08. | 2 days |
| **Phase E: Performance** | Day 5–6 | Instrument and measure all PRD §9.1 metrics. Record numbers. | 1.5 days |
| **Phase F: Security + A11y** | Day 6–7 | Run security checklist. Run axe-core. Manual VoiceOver pass. | 1 day |
| **Phase G: Visual QA** | Day 7 | Walk all 12 screens with `cargo tauri dev`. Sign off checklist. | 0.5 day |
| **Phase H: Cross-platform** | Day 7–8 | Linux smoke test. KVM sandbox validation. | 1 day |
| **Phase I: Resilience** | Day 8 | Run 6 chaos scenarios. Document results. | 0.5 day |
| **Phase J: Ship decision** | Day 8 | All exit gates reviewed. Go/no-go call. | 0.5 day |

**Total:** ~10 engineer-days. Parallelize B+C if two developers available.

---

## 12 · Ship Decision Criteria

Ship if ALL of the following are true:

- [ ] D1: `cargo clippy -D warnings` + `tsc --noEmit` green
- [ ] D2: 100% UI tests green (434/434+)
- [ ] D3: 100% Rust tests green
- [ ] D4: 8 Rust integration tests pass
- [ ] D5: 5 UI integration tests pass
- [ ] D6: 8/8 E2E scenarios pass
- [ ] D7: 12/12 visual QA screens signed off (≥10 Pass, ≤2 Partial with tracking issues)
- [ ] D8: axe-core 0 critical/serious + VoiceOver 5/5 flows navigable
- [ ] D9: All PRD §9.1 metrics below kill-switch thresholds (all below target = ideal; between target and kill-switch = ship with perf tracking issue)
- [ ] D10: 8/8 security checks pass
- [ ] D11: macOS arm64 + Linux x86_64 smoke pass
- [ ] D12: ≥4/6 chaos scenarios pass (remaining 2 documented as known issues)

**If any D1–D6 or D9 (kill-switch breached) or D10 fail: NO SHIP.**
D7, D8, D11, D12 can ship with documented known issues if ≤2 items are Partial/Fail.
