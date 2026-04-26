/**
 * Resilience / chaos scenario tests for Helios Studio stores.
 *
 * These tests verify graceful degradation at the STORE LAYER — not at the
 * IPC or UI rendering layer. Each scenario simulates what an upstream
 * failure (network error, 5xx, timeout, disconnect, cap breach, crash) would
 * cause the stores to surface, and asserts the stores land in a clean,
 * recoverable state.
 *
 * Key design decisions (from advisor review):
 * - The stores (stream-store, agent-store, etc.) do NOT call invoke() directly.
 *   They are pure state containers driven by IPC hooks. Chaos tests therefore
 *   drive stores via their own action APIs, simulating what an IPC hook would
 *   dispatch on failure — not by mocking invoke() at the module level.
 * - stream-store has no built-in watchdog or error field. The watchdog lives in
 *   the consumer hook (Wave 2). R3 tests that interrupt() — the action the
 *   watchdog calls — cleanly terminates an in-progress stream and that
 *   message-store receives the "interrupted" status, which is the correct
 *   user-visible degradation path.
 * - R5 (spend cap): agent-store provides isCapReached() / isCapWarning()
 *   predicates plus spendCap.fallbackModelId for caller-driven downgrade.
 *   There is no internal auto-downgrade action; the test pins the predicate
 *   contract callers rely on.
 * - R6 (session recovery): session-store is in-memory only; recovery is
 *   loadSessions() round-trip. Test asserts data-integrity after serialize /
 *   reset / reload.
 *
 * Scenarios:
 *   R1 — API offline: stream-store surfacing rate-limit + message-store error
 *   R2 — API 5xx: circuit-breaker "open" state propagation
 *   R3 — Stream timeout: watchdog interrupt path, message lands "interrupted"
 *   R4 — Tool call failure (MCP disconnect proxy): error tool-call auto-expand
 *   R5 — Spend cap breach: predicates fire, fallback model readable
 *   R6 — Session crash + recovery: loadSessions() round-trip data integrity
 */

// IPC mock must precede store imports; artifact-store does a dynamic
// import("../ipc/bindings") in its fire-and-forget content fetcher.
import { vi, describe, it, expect, beforeEach, afterEach } from "vitest";

vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactGet: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_chaos",
        kind: "code",
        title: "Chaos Test Artifact",
        content: "content",
        version_id: "ver_001",
        version_number: 1,
        created_by: "agent",
      },
    }),
  },
}));

import { useStreamStore } from "../stream-store";
import { useMessageStore } from "../message-store";
import { useAgentStore } from "../agent-store";
import { useSessionStore } from "../session-store";
import { useMemoryStore } from "../memory-store";
import type { SessionMetadata } from "../../types/session";

// ---------------------------------------------------------------------------
// Shared reset helpers
// ---------------------------------------------------------------------------

function resetAllStores() {
  // stream-store: no getInitialState — use setState directly
  useStreamStore.setState({
    state: "idle",
    activeMessageId: null,
    buffer: "",
    rateLimit: null,
    circuitBreaker: null,
  });
  useMessageStore.getState().clearMessages();
  // agent-store exposes getInitialState() via Zustand v5 / safety-net
  useAgentStore.getState().stopCostTimer();
  useAgentStore.setState(useAgentStore.getInitialState());
  useSessionStore.getState().clearSessions();
  useMemoryStore.getState().clearMemory();
}

// ---------------------------------------------------------------------------
// R1: API offline — rate limit event propagated, error message written
// ---------------------------------------------------------------------------

describe("R1: API offline → rate-limit surfaced, no crash", () => {
  beforeEach(resetAllStores);
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("setRateLimit() populates rateLimit state with active=true and retryAfterMs", () => {
    // Arrange: stream is in-progress
    useMessageStore.getState().addAssistantMessage("msg-r1", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r1");
    expect(useStreamStore.getState().state).toBe("streaming");

    // Act: upstream IPC hook receives a rate-limit event (simulating API offline / 429)
    useStreamStore.getState().setRateLimit(30_000);

    // Assert: rate limit is surfaced in store — no exception thrown, state coherent
    const { rateLimit, state: streamState } = useStreamStore.getState();
    expect(rateLimit).not.toBeNull();
    expect(rateLimit!.active).toBe(true);
    expect(rateLimit!.retryAfterMs).toBe(30_000);
    // Streaming continues (rate-limit does not auto-kill the stream)
    expect(streamState).toBe("streaming");
  });

  it("clearRateLimit() removes rate-limit state — retry available", () => {
    useStreamStore.getState().setRateLimit(5_000);
    expect(useStreamStore.getState().rateLimit).not.toBeNull();

    // Act: user retries or timer fires
    useStreamStore.getState().clearRateLimit();

    // Assert: retry is available (no rate-limit block)
    expect(useStreamStore.getState().rateLimit).toBeNull();
  });

  it("stopStreaming() after API-offline event clears rate-limit and lands in idle", () => {
    useMessageStore.getState().addAssistantMessage("msg-r1b", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r1b");
    useStreamStore.getState().bufferChunk("partial response");
    useStreamStore.getState().setRateLimit(10_000);

    // Act: IPC hook decides to terminate the stream (API is fully offline)
    useStreamStore.getState().stopStreaming();

    // Assert: store is clean idle — no stale rate-limit
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    expect(s.rateLimit).toBeNull();
    expect(s.activeMessageId).toBeNull();
    // message-store received the partial content and is complete
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("expected assistant message");
    expect(msg.status).toBe("complete");
    expect(msg.content).toBe("partial response");
  });
});

// ---------------------------------------------------------------------------
// R2: API 5xx — circuit breaker "open" state propagated
// ---------------------------------------------------------------------------

describe("R2: API 5xx → circuit breaker state surfaced, retry model available", () => {
  beforeEach(resetAllStores);
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("setCircuitBreaker() populates circuitBreaker with open state and fallback", () => {
    // Arrange: streaming in progress
    useMessageStore.getState().addAssistantMessage("msg-r2", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r2");

    // Act: backend emits CircuitState{open} on repeated 5xx responses
    useStreamStore
      .getState()
      .setCircuitBreaker("anthropic", "open", "openai-gpt4o", 45_000);

    // Assert: circuit breaker surfaced, fallback is readable
    const { circuitBreaker } = useStreamStore.getState();
    expect(circuitBreaker).not.toBeNull();
    expect(circuitBreaker!.active).toBe(true);
    expect(circuitBreaker!.provider).toBe("anthropic");
    expect(circuitBreaker!.state).toBe("open");
    expect(circuitBreaker!.fallback).toBe("openai-gpt4o");
    expect(circuitBreaker!.probeInMs).toBe(45_000);
  });

  it("circuit breaker 'exhausted' state is surfaced without crash", () => {
    // Arrange
    useStreamStore.getState().startStreaming("msg-r2b");

    // Act: all fallbacks have been exhausted
    useStreamStore.getState().setCircuitBreaker("anthropic", "exhausted", null, null);

    // Assert: exhausted state readable, probeInMs is null (no more retries)
    const { circuitBreaker } = useStreamStore.getState();
    expect(circuitBreaker!.state).toBe("exhausted");
    expect(circuitBreaker!.fallback).toBeNull();
    expect(circuitBreaker!.probeInMs).toBeNull();
  });

  it("stopStreaming() after 5xx event clears circuit breaker and resets to idle", () => {
    useMessageStore.getState().addAssistantMessage("msg-r2c", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r2c");
    useStreamStore.getState().setCircuitBreaker("anthropic", "open", "openai", 30_000);

    // Act: IPC terminates the stream
    useStreamStore.getState().stopStreaming();

    // Assert: clean idle, no stale circuit breaker
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    expect(s.circuitBreaker).toBeNull();
    expect(s.activeMessageId).toBeNull();
  });

  it("message-store errorMessage() transitions message to error status, not silently swallowed", () => {
    // Arrange: assistant message created for this stream
    useMessageStore.getState().addAssistantMessage("msg-r2d", "claude-opus");
    // Message starts in streaming status
    const initial = useMessageStore.getState().messages[0];
    if (initial?.role !== "assistant") throw new Error("expected assistant message");
    expect(initial.status).toBe("streaming");

    // Act: IPC hook surfaces the HTTP 500 error into message-store.
    // Note: errorMessage() ignores the error string parameter (_error) — the store
    // only tracks the status transition. The error string is available to callers
    // via the IPC event and can be displayed by the UI hook that called errorMessage().
    useMessageStore.getState().errorMessage("msg-r2d", "HTTP 500 Internal Server Error");

    // Assert: message is in error state — not silently left in streaming
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("expected assistant message");
    expect(msg.status).toBe("error");
    // The message is not removed from the store — it remains visible to the user
    expect(useMessageStore.getState().messages).toHaveLength(1);
  });
});

// ---------------------------------------------------------------------------
// R3: Stream timeout — watchdog interrupt path
// ---------------------------------------------------------------------------

describe("R3: Stream timeout → interrupt() terminates stream, message marked interrupted", () => {
  beforeEach(resetAllStores);
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("interrupt() on an active stream marks message interrupted and resets store to idle", () => {
    // Arrange: stream has been active for a while with buffered content
    useMessageStore.getState().addAssistantMessage("msg-r3", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r3");
    useStreamStore.getState().bufferChunk("token1 ");
    useStreamStore.getState().bufferChunk("token2 ");
    // At this point no new chunks arrive — simulating a hung/timed-out stream

    // Act: watchdog consumer calls interrupt() after the idle timeout elapses
    useStreamStore.getState().interrupt();

    // Assert: store is clean idle
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    expect(s.activeMessageId).toBeNull();
    expect(s.buffer).toBe("");

    // Message-store received the buffered content AND is marked interrupted
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("expected assistant message");
    expect(msg.status).toBe("interrupted");
    expect(msg.content).toBe("token1 token2 ");
  });

  it("interrupt() on idle store is a safe no-op (double-interrupt guard)", () => {
    // Arrange: no active stream
    expect(useStreamStore.getState().state).toBe("idle");

    // Act: interrupt called with no active message (spurious watchdog fire)
    expect(() => useStreamStore.getState().interrupt()).not.toThrow();

    // Assert: still idle, message-store unaffected
    expect(useStreamStore.getState().state).toBe("idle");
    expect(useMessageStore.getState().messages).toHaveLength(0);
  });

  it("timeout scenario: fake timer advances, interrupt() called at deadline fires cleanly", () => {
    vi.useFakeTimers();

    // Arrange: streaming started
    useMessageStore.getState().addAssistantMessage("msg-r3t", "claude-opus");
    useStreamStore.getState().startStreaming("msg-r3t");
    useStreamStore.getState().bufferChunk("hello");

    // Simulate: no chunks for 45 seconds (watchdog timeout)
    let watchdogFired = false;
    const WATCHDOG_TIMEOUT_MS = 45_000;
    const timerId = setTimeout(() => {
      useStreamStore.getState().interrupt();
      watchdogFired = true;
    }, WATCHDOG_TIMEOUT_MS);

    // Stream is still active before timeout
    expect(useStreamStore.getState().state).toBe("streaming");

    // Advance timer past watchdog deadline
    vi.advanceTimersByTime(WATCHDOG_TIMEOUT_MS + 1);
    clearTimeout(timerId);

    // Assert: watchdog fired, stream terminated
    expect(watchdogFired).toBe(true);
    expect(useStreamStore.getState().state).toBe("idle");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("expected assistant message");
    expect(msg.status).toBe("interrupted");
  });
});

// ---------------------------------------------------------------------------
// R4: Tool call failure (MCP disconnect / tool error)
// ---------------------------------------------------------------------------

describe("R4: Tool call failure → error tool-calls auto-expand, phase lands in error state", () => {
  beforeEach(resetAllStores);

  it("addToolCall with status='error' auto-expands the entry", () => {
    // Arrange: start a phase (simulating an MCP tool call sequence)
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;

    // Act: MCP server disconnects mid-call → IPC hook adds a failed tool call
    useAgentStore.getState().addToolCall(phaseId, {
      callId: "call-mcp-001",
      toolName: "mcp_bash",
      inputPreview: "ls /workspace",
      status: "error",
      summary: "MCP server disconnected",
    });

    // Assert: error entry is auto-expanded (AGT-16 invariant)
    const group = useAgentStore.getState().phaseGroups.find((g) => g.id === phaseId);
    expect(group).toBeDefined();
    const entry = group!.toolCalls.find((t) => t.callId === "call-mcp-001");
    expect(entry).toBeDefined();
    expect(entry!.status).toBe("error");
    expect(entry!.expanded).toBe(true); // auto-expand on error
  });

  it("updateToolCall transitioning to status='error' auto-expands (reconnect attempt fails)", () => {
    // Arrange: tool call starts as pending, then MCP reconnect fails
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().addToolCall(phaseId, {
      callId: "call-mcp-002",
      toolName: "mcp_read_file",
      inputPreview: "read src/main.rs",
      status: "running",
    });

    // Verify initial: running tool call is NOT expanded
    const beforeGroup = useAgentStore
      .getState()
      .phaseGroups.find((g) => g.id === phaseId);
    expect(beforeGroup!.toolCalls[0]!.expanded).toBe(false);

    // Act: reconnect attempt fails → update to error
    useAgentStore
      .getState()
      .updateToolCall(phaseId, "call-mcp-002", { status: "error", summary: "Reconnect failed" });

    // Assert: auto-expands to show error details
    const afterGroup = useAgentStore
      .getState()
      .phaseGroups.find((g) => g.id === phaseId);
    const entry = afterGroup!.toolCalls.find((t) => t.callId === "call-mcp-002");
    expect(entry!.status).toBe("error");
    expect(entry!.expanded).toBe(true);
  });

  it("endPhase(phaseId, false) marks phase as error state after tool failure", () => {
    // Arrange: phase with a failed tool call
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().addToolCall(phaseId, {
      callId: "call-mcp-003",
      toolName: "mcp_exec",
      inputPreview: "cargo test",
      status: "error",
    });

    // Act: phase ends with failure (MCP disconnect caused task abort)
    useAgentStore.getState().endPhase(phaseId, false);

    // Assert: phase group is in error state — UI can display failure gracefully
    const group = useAgentStore.getState().phaseGroups.find((g) => g.id === phaseId);
    expect(group!.state).toBe("error");
    // activePhaseGroupId cleared — no dangling active phase
    expect(useAgentStore.getState().activePhaseGroupId).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// R5: Spend cap breach during stream
// ---------------------------------------------------------------------------

describe("R5: Spend cap breach → predicates fire, fallback model readable for caller downgrade", () => {
  beforeEach(resetAllStores);

  it("isCapWarning() fires when cost reaches warning threshold (80% of cap)", () => {
    // Arrange: set a $1 cap with haiku as fallback
    useAgentStore.getState().setSpendCap(1.00, "claude-haiku-4-5");
    expect(useAgentStore.getState().isCapWarning()).toBe(false);

    // Act: accumulate cost to 80% of cap
    useAgentStore.getState().updateCost({
      inputTokens: 1000,
      outputTokens: 500,
      costUsd: 0.80,
      steps: 5,
    });

    // Assert: warning threshold crossed
    expect(useAgentStore.getState().isCapWarning()).toBe(true);
    // But cap not yet reached
    expect(useAgentStore.getState().isCapReached()).toBe(false);
  });

  it("isCapReached() fires when cost reaches or exceeds cap — caller must downgrade", () => {
    // Arrange: $0.50 cap with explicit fallback
    useAgentStore.getState().setSpendCap(0.50, "claude-haiku-4-5");

    // Act: accumulate cost past the cap
    useAgentStore.getState().updateCost({
      inputTokens: 5000,
      outputTokens: 2000,
      costUsd: 0.51,
      steps: 10,
    });

    // Assert: cap reached — caller must switch to fallback model
    expect(useAgentStore.getState().isCapReached()).toBe(true);

    // Fallback model is readable for caller-driven downgrade
    const { spendCap } = useAgentStore.getState();
    expect(spendCap.fallbackModelId).toBe("claude-haiku-4-5");
  });

  it("isCapReached() returns false when spend cap is disabled (no enforcement)", () => {
    // Arrange: cap configured but disabled
    useAgentStore.getState().setSpendCap(0.01, "claude-haiku-4-5");
    useAgentStore.getState().setSpendCapEnabled(false);

    // Act: massive cost accumulation
    useAgentStore.getState().updateCost({
      inputTokens: 100_000,
      outputTokens: 50_000,
      costUsd: 999.99,
      steps: 100,
    });

    // Assert: cap not enforced when disabled
    expect(useAgentStore.getState().isCapReached()).toBe(false);
    expect(useAgentStore.getState().isCapWarning()).toBe(false);
  });

  it("cumulative cost updates across multiple chunks correctly cross warning and cap thresholds", () => {
    // Arrange: $1 cap
    useAgentStore.getState().setSpendCap(1.00, "claude-haiku-4-5");

    // Act: simulate multiple token events accumulating cost
    const chunks = [
      { inputTokens: 200, outputTokens: 100, costUsd: 0.25, steps: 1 },
      { inputTokens: 200, outputTokens: 100, costUsd: 0.25, steps: 1 },
      { inputTokens: 200, outputTokens: 100, costUsd: 0.25, steps: 1 },
      // This chunk pushes past warning (0.75 total > 0.80 threshold)
      { inputTokens: 200, outputTokens: 100, costUsd: 0.10, steps: 1 },
    ];
    for (const chunk of chunks) {
      useAgentStore.getState().updateCost(chunk);
    }
    expect(useAgentStore.getState().isCapWarning()).toBe(true);
    expect(useAgentStore.getState().isCapReached()).toBe(false);

    // One more chunk pushes past cap (0.85 + 0.20 = 1.05 > 1.00)
    useAgentStore.getState().updateCost({
      inputTokens: 200,
      outputTokens: 100,
      costUsd: 0.20,
      steps: 1,
    });

    // Assert: cap reached
    expect(useAgentStore.getState().isCapReached()).toBe(true);
    expect(useAgentStore.getState().cost.costUsd).toBeGreaterThan(1.00);
  });
});

// ---------------------------------------------------------------------------
// R6: App crash + restart → session state recoverable
// ---------------------------------------------------------------------------

describe("R6: Crash + restart → session state recoverable via loadSessions()", () => {
  beforeEach(resetAllStores);

  it("serialize + reset + reload preserves all session metadata", () => {
    // Arrange: add several sessions as if app was running
    const now = Date.now();
    const sessions: SessionMetadata[] = [
      {
        id: "sess-001",
        title: "Debug memory leak",
        pinned: true,
        createdAt: now - 3_600_000,
        updatedAt: now - 1_800_000,
        projectId: "proj-helios",
        parentSessionId: null,
      },
      {
        id: "sess-002",
        title: "Refactor engine loop",
        pinned: false,
        createdAt: now - 7_200_000,
        updatedAt: now - 3_600_000,
        projectId: "proj-helios",
        parentSessionId: null,
      },
      {
        id: "sess-003",
        title: "Debug memory leak (fork)",
        pinned: false,
        createdAt: now - 900_000,
        updatedAt: now - 600_000,
        projectId: "proj-helios",
        parentSessionId: "sess-001",
      },
    ];
    for (const s of sessions) {
      useSessionStore.getState().addSession(s);
    }
    useSessionStore.getState().pinSession("sess-002"); // flip pinned state

    // Capture pre-crash state (simulate serialization to disk)
    const preCrashSessions = [...useSessionStore.getState().sessions];

    // Simulate crash: reset all stores
    useSessionStore.getState().clearSessions();
    expect(useSessionStore.getState().sessions).toHaveLength(0);
    expect(useSessionStore.getState().activeSessionId).toBeNull();

    // Act: restart + reload from persisted state
    useSessionStore.getState().loadSessions(preCrashSessions);

    // Assert: all sessions restored with full fidelity
    const restoredSessions = useSessionStore.getState().sessions;
    expect(restoredSessions).toHaveLength(3);

    const restored001 = restoredSessions.find((s) => s.id === "sess-001");
    expect(restored001).toBeDefined();
    expect(restored001!.title).toBe("Debug memory leak");
    expect(restored001!.pinned).toBe(true);
    expect(restored001!.projectId).toBe("proj-helios");

    const restored003 = restoredSessions.find((s) => s.id === "sess-003");
    expect(restored003).toBeDefined();
    expect(restored003!.parentSessionId).toBe("sess-001");
  });

  it("searchSessions() works correctly after restore — no stale index corruption", () => {
    // Arrange: restore sessions after a simulated crash
    const sessions: SessionMetadata[] = [
      {
        id: "search-001",
        title: "Fix stream timeout",
        pinned: false,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        projectId: null,
        parentSessionId: null,
      },
      {
        id: "search-002",
        title: "Implement spend cap UI",
        pinned: false,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        projectId: null,
        parentSessionId: null,
      },
    ];
    useSessionStore.getState().loadSessions(sessions);

    // Act: search after restore
    const results = useSessionStore.getState().searchSessions("timeout");

    // Assert: search returns the correct session
    expect(results).toHaveLength(1);
    expect(results[0]!.id).toBe("search-001");
  });

  it("memory-store citations are NOT restored from crashed session (expected: clean slate)", () => {
    // This validates the ABSENCE of stale citation data after restart.
    // Citations are ephemeral (not persisted); after restart they start empty.
    const citations = useMemoryStore.getState().getCitations("msg-from-before-crash");
    expect(citations).toHaveLength(0);
  });

  it("incognito session state is NOT leaked after restart (privacy guarantee)", () => {
    // Arrange: session was in incognito before crash
    useSessionStore.getState().addSession({
      id: "incognito-sess",
      title: "Private session",
      pinned: false,
      createdAt: Date.now(),
      updatedAt: Date.now(),
      projectId: null,
      parentSessionId: null,
    });
    useSessionStore.getState().toggleIncognito("incognito-sess");
    expect(useSessionStore.getState().isIncognito("incognito-sess")).toBe(true);

    // Simulate crash: clearSessions() resets incognito state
    const preCrashSessions = [...useSessionStore.getState().sessions];
    useSessionStore.getState().clearSessions();

    // Restore: loadSessions() does NOT restore incognito flags
    useSessionStore.getState().loadSessions(preCrashSessions);

    // Assert: incognito flag is gone — privacy preserved across restart
    expect(useSessionStore.getState().isIncognito("incognito-sess")).toBe(false);
  });
});
