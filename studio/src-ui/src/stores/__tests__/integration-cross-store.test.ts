/**
 * Cross-store integration tests for Helios Studio.
 *
 * These tests exercise REAL Zustand store interactions — no stores are mocked.
 * They pin the integration contract between pairs of stores at the seam where
 * data flows from one domain into another.
 *
 * No React rendering required: all stores are accessed via .getState() outside
 * any component tree, which is the documented Zustand vanilla-JS API.
 *
 * IPC bindings are mocked minimally to prevent jsdom crashes from dynamic
 * import("../ipc/bindings") inside artifact-store's fire-and-forget fetcher.
 *
 * Design notes (per advisor review):
 * - Tests (a)–(c) exercise genuine automatic cross-store wires that exist in
 *   the store implementations (stream-store → message-store, artifact-store
 *   self-contained version history).
 * - Tests (d)–(e) exercise the ORCHESTRATION CONTRACT: there is no automatic
 *   wire between session-store and message-store, or between session-store's
 *   incognito flag and memory-store. The orchestration layer (e.g. a React
 *   hook) is responsible for calling both stores when a session switch or
 *   incognito toggle occurs. These tests pin that expected sequence.
 */

// --- IPC mock must come before all store imports ---
// artifact-store.ts does a dynamic import("../ipc/bindings") in its fire-and-
// forget content fetcher (fetchArtifactContent). Without this mock the promise
// would reject in jsdom and produce an unhandled-rejection warning.
import { vi, describe, it, expect, beforeEach } from "vitest";

vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactGet: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_integration",
        kind: "code",
        title: "Integration Test Artifact",
        content: "initial content",
        version_id: "ver_001",
        version_number: 1,
        created_by: "agent",
      },
    }),
  },
}));

import { useMessageStore } from "../message-store";
import { useStreamStore } from "../stream-store";
import { useArtifactStore } from "../artifact-store";
import { useSessionStore } from "../session-store";
import { useMemoryStore } from "../memory-store";
import type { SessionMetadata } from "../../types/session";
import type { MemoryEntry } from "../../types/memory";
import type { VersionInfo } from "../artifact-store";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Reset ALL stores to their empty/idle state between tests. */
function resetAllStores() {
  useMessageStore.getState().clearMessages();
  useStreamStore.setState({
    state: "idle",
    activeMessageId: null,
    buffer: "",
    rateLimit: null,
    circuitBreaker: null,
  });
  useArtifactStore.getState().reset();
  useSessionStore.getState().clearSessions();
  useMemoryStore.getState().clearMemory();
}

/** Build a minimal SessionMetadata fixture. */
function makeSession(overrides: Partial<SessionMetadata> = {}): SessionMetadata {
  const now = Date.now();
  return {
    id: crypto.randomUUID(),
    title: "Test Session",
    pinned: false,
    createdAt: now,
    updatedAt: now,
    projectId: null,
    parentSessionId: null,
    ...overrides,
  };
}

/** Build a minimal VersionInfo fixture. */
function makeVersion(overrides: Partial<VersionInfo>): VersionInfo {
  return {
    version_id: crypto.randomUUID(),
    version_number: 1,
    created_by: "agent",
    created_at: new Date().toISOString(),
    description: null,
    name: null,
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// Test suite
// ---------------------------------------------------------------------------

describe("cross-store integration", () => {
  beforeEach(() => {
    resetAllStores();
    vi.clearAllMocks();
  });

  // -------------------------------------------------------------------------
  // (a) message_triggers_stream
  //
  // Real wire: stream-store.flush() calls
  //   useMessageStore.getState().appendChunk(activeMessageId, buffer)
  // stream-store.stopStreaming() calls
  //   useMessageStore.getState().completeMessage(activeMessageId)
  //
  // Scenario: add a user message → seed an assistant message → start streaming
  // into it → buffer two chunks → flush → assert message content updated →
  // stop streaming → assert status=complete.
  // -------------------------------------------------------------------------
  it("message_triggers_stream: stream flush propagates buffered chunks into message-store", () => {
    // Arrange: add user message to establish conversation context
    const { addUserMessage, addAssistantMessage } = useMessageStore.getState();
    addUserMessage("Please write a Rust function that sorts a Vec<i32>.");

    // Seed the assistant message the backend would create
    const assistantMsgId = "assistant-msg-001";
    addAssistantMessage(assistantMsgId, "claude-opus-4-7");

    // Act: start streaming → buffer two chunks → flush
    const stream = useStreamStore.getState();
    stream.startStreaming(assistantMsgId);
    stream.bufferChunk("Here is ");
    stream.bufferChunk("the implementation.");
    stream.flush();

    // Assert: message content updated via cross-store dispatch
    const messages = useMessageStore.getState().messages;
    const assistantMsg = messages.find((m) => m.id === assistantMsgId);
    expect(assistantMsg).toBeDefined();
    if (assistantMsg?.role !== "assistant") throw new Error("expected assistant role");
    expect(assistantMsg.content).toBe("Here is the implementation.");
    expect(assistantMsg.status).toBe("streaming");

    // Act: finish the stream
    stream.stopStreaming();

    // Assert: stream-store dispatches completeMessage into message-store
    const afterStop = useMessageStore.getState().messages.find((m) => m.id === assistantMsgId);
    if (afterStop?.role !== "assistant") throw new Error("expected assistant role after stop");
    expect(afterStop.status).toBe("complete");

    // Assert: stream-store itself resets to idle
    const streamState = useStreamStore.getState();
    expect(streamState.state).toBe("idle");
    expect(streamState.activeMessageId).toBeNull();
    expect(streamState.buffer).toBe("");
  });

  // -------------------------------------------------------------------------
  // (b) stream_creates_artifact
  //
  // Real wire: artifact-store.handleArtifactCreated() calls openTab() then
  // sets paneVisible=true. The event is delivered by the IPC layer in
  // production; here we call the handler directly to simulate a stream event
  // that produced an artifact.
  //
  // Scenario: simulate that a stream event signalled artifact creation →
  // call handleArtifactCreated → assert artifact appears in artifact-store
  // with correct metadata and pane becomes visible.
  // -------------------------------------------------------------------------
  it("stream_creates_artifact: ArtifactCreated event opens tab in artifact-store and shows pane", () => {
    // Arrange: start a streaming context so there is an active session
    const assistantMsgId = "assistant-msg-002";
    useMessageStore.getState().addAssistantMessage(assistantMsgId, "claude-haiku-4-5");
    useStreamStore.getState().startStreaming(assistantMsgId);

    // Act: simulate the ArtifactCreated IPC event arriving mid-stream
    const artifactEvent = {
      artifact_id: "art_001",
      kind: "code",
      title: "Quicksort.rs",
      version_id: "ver_001",
    };
    useArtifactStore.getState().handleArtifactCreated(artifactEvent);

    // Assert: artifact tab is created with correct metadata
    const artifactState = useArtifactStore.getState();
    const tab = artifactState.tabs.find((t) => t.artifactId === "art_001");
    expect(tab).toBeDefined();
    expect(tab?.kind).toBe("code");
    expect(tab?.title).toBe("Quicksort.rs");
    expect(tab?.versionId).toBe("ver_001");

    // Assert: artifact pane becomes visible automatically
    expect(artifactState.paneVisible).toBe(true);

    // Assert: the artifact is the active tab
    expect(artifactState.activeTabId).toBe("art_001");

    // Assert: stream-store is still streaming (artifact creation does not interrupt it)
    expect(useStreamStore.getState().state).toBe("streaming");
    expect(useStreamStore.getState().activeMessageId).toBe(assistantMsgId);
  });

  // -------------------------------------------------------------------------
  // (c) artifact_version_updates_timeline
  //
  // Real wire: artifact-store.setVersionHistory() auto-selects the latest
  // version by version_number as activeVersionId. artifact-store.handleArtifactUpdated()
  // bumps the tab's versionId field.
  //
  // Scenario: create artifact tab → populate version history with two versions
  // → assert active version points to latest → simulate an update event
  // → assert tab versionId updated to the new version.
  // -------------------------------------------------------------------------
  it("artifact_version_updates_timeline: version history tracks both versions and update bumps active version", () => {
    // Arrange: open artifact tab (simulating initial creation)
    const artifactId = "art_versioned";
    useArtifactStore.getState().openTab({
      artifactId,
      kind: "markdown",
      title: "Changelog.md",
      versionId: "ver_001",
    });

    // Act: populate version history with v1 (initial) and v2 (updated)
    const v1 = makeVersion({ version_id: "ver_001", version_number: 1, created_by: "agent", description: "Initial version" });
    const v2 = makeVersion({ version_id: "ver_002", version_number: 2, created_by: "user", description: "User edit" });
    useArtifactStore.getState().setVersionHistory(artifactId, [v1, v2]);

    // Assert: both versions present in timeline
    const history = useArtifactStore.getState().getVersionHistory(artifactId);
    expect(history).toHaveLength(2);

    // Assert: active version auto-selected to the latest (highest version_number)
    const activeVersionId = useArtifactStore.getState().getActiveVersionId(artifactId);
    expect(activeVersionId).toBe("ver_002");

    // Assert: versions are present with correct numbers
    const v1Entry = history.find((v) => v.version_id === "ver_001");
    const v2Entry = history.find((v) => v.version_id === "ver_002");
    expect(v1Entry?.version_number).toBe(1);
    expect(v2Entry?.version_number).toBe(2);

    // Act: simulate an ArtifactUpdated event arriving (agent produced a v3)
    const updateEvent = { artifact_id: artifactId, version_id: "ver_003" };
    useArtifactStore.getState().handleArtifactUpdated(updateEvent);

    // Assert: tab's versionId is updated to the new version
    const tab = useArtifactStore.getState().tabs.find((t) => t.artifactId === artifactId);
    expect(tab?.versionId).toBe("ver_003");
  });

  // -------------------------------------------------------------------------
  // (d) session_switch_resets_messages
  //
  // Orchestration contract test. There is NO automatic wire between
  // session-store.setActiveSession() and message-store. The orchestration
  // layer (e.g. use-event-stream.ts or a navigation hook) is responsible for:
  //   1. setActiveSession(newSessionId)
  //   2. clearMessages()                  ← clears old session's messages
  //   3. loadMessages(newSessionMessages)  ← loads new session's messages
  //
  // This test pins that expected sequence and asserts the resulting state
  // is consistent — i.e., after the sequence both stores agree on the active
  // session and the message list reflects the new session's content.
  // -------------------------------------------------------------------------
  it("session_switch_resets_messages: orchestrated session switch leaves stores in consistent state", () => {
    // Arrange: session A is active with one user message
    const sessionA = makeSession({ title: "Session A" });
    const sessionB = makeSession({ title: "Session B" });
    useSessionStore.getState().addSession(sessionA);
    useSessionStore.getState().addSession(sessionB);
    useSessionStore.getState().setActiveSession(sessionA.id);

    // Populate session A's messages
    useMessageStore.getState().addUserMessage("Message from session A");
    expect(useMessageStore.getState().messages).toHaveLength(1);
    expect(useSessionStore.getState().activeSessionId).toBe(sessionA.id);

    // Act: orchestration layer switches to session B
    // Step 1: activate new session in session-store
    useSessionStore.getState().setActiveSession(sessionB.id);
    // Step 2: clear old session's messages from message-store
    useMessageStore.getState().clearMessages();
    // Step 3: load session B's messages (empty new session — no prior messages)
    // (no loadMessages call needed for an empty session)

    // Assert: session-store shows session B as active
    expect(useSessionStore.getState().activeSessionId).toBe(sessionB.id);

    // Assert: message-store is empty (reflects new session B with no history)
    expect(useMessageStore.getState().messages).toHaveLength(0);

    // Assert: both sessions still exist in session-store (switch is non-destructive)
    expect(useSessionStore.getState().sessions).toHaveLength(2);

    // Assert: a new message added now belongs to the new session's context
    useMessageStore.getState().addUserMessage("First message in session B");
    const msgs = useMessageStore.getState().messages;
    expect(msgs).toHaveLength(1);
    expect(msgs[0]?.content).toBe("First message in session B");
  });

  // -------------------------------------------------------------------------
  // (e) memory_toggle_affects_recall
  //
  // Orchestration contract test. There is NO automatic wire between
  // session-store.toggleIncognito() and memory-store. The orchestration
  // layer is responsible for:
  //   1. toggleIncognito(sessionId)       ← sets incognito flag in session-store
  //   2. clearMemory()                    ← clears citations from memory-store
  //                                          (since incognito means no recall)
  //
  // This test pins that expected sequence. It also verifies the independent
  // co-existence: that a consumer reading both stores sees a consistent view
  // (isIncognito=true AND no citations in memory-store).
  //
  // Normal-mode path: verifies that turning incognito OFF (toggle back) allows
  // memory entries to be loaded again.
  // -------------------------------------------------------------------------
  it("memory_toggle_affects_recall: orchestrated incognito toggle clears memory-store citations", () => {
    // Arrange: set up a session and pre-load some memory citations
    const session = makeSession({ title: "Incognito Test Session" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().setActiveSession(session.id);

    const assistantMsgId = "assistant-incognito-001";
    useMemoryStore.getState().setCitations(assistantMsgId, [
      { source_title: "Helios RFC", snippet: "Memory is first-class.", hlc_timestamp: 1000, relevance_score: 0.95 },
      { source_title: "Phase 3 Notes", snippet: "Bi-temporal recall.", hlc_timestamp: 2000, relevance_score: 0.87 },
    ]);

    // Also load a memory entry (simulating a populated recall store)
    const entry: MemoryEntry = {
      id: "entry_001",
      content: "Helios uses Lunaris for memory.",
      summary: "Lunaris integration",
      project_id: "proj_001",
      source: "agent",
      valid_time: Date.now(),
      transaction_time: Date.now(),
      superseded_at: null,
    };
    useMemoryStore.getState().addEntry(entry);

    // Verify pre-condition: citations and entries exist in memory-store
    expect(useMemoryStore.getState().getCitations(assistantMsgId)).toHaveLength(2);
    expect(useMemoryStore.getState().entries).toHaveLength(1);
    expect(useSessionStore.getState().isIncognito(session.id)).toBe(false);

    // Act: orchestration layer enables incognito for this session
    // Step 1: toggle incognito in session-store
    const incognitoIsNowOn = useSessionStore.getState().toggleIncognito(session.id);
    // Step 2: clear memory-store (no recall in incognito mode)
    useMemoryStore.getState().clearMemory();

    // Assert: incognito flag is ON in session-store
    expect(incognitoIsNowOn).toBe(true);
    expect(useSessionStore.getState().isIncognito(session.id)).toBe(true);

    // Assert: memory-store is cleared (citations and entries gone)
    expect(useMemoryStore.getState().getCitations(assistantMsgId)).toHaveLength(0);
    expect(useMemoryStore.getState().entries).toHaveLength(0);

    // Assert: consumer reading both stores sees a consistent "incognito + no citations" view
    const isIncognito = useSessionStore.getState().isIncognito(session.id);
    const citations = useMemoryStore.getState().getCitations(assistantMsgId);
    expect(isIncognito).toBe(true);
    expect(citations).toHaveLength(0);

    // Act: orchestration layer disables incognito (toggle back to normal mode)
    useSessionStore.getState().toggleIncognito(session.id);
    // Memory entries can now be loaded again
    useMemoryStore.getState().addEntry(entry);
    useMemoryStore.getState().setCitations(assistantMsgId, [
      { source_title: "Resumed recall", snippet: "Back in normal mode.", hlc_timestamp: 3000, relevance_score: 0.9 },
    ]);

    // Assert: incognito is OFF and memory is populated again
    expect(useSessionStore.getState().isIncognito(session.id)).toBe(false);
    expect(useMemoryStore.getState().entries).toHaveLength(1);
    expect(useMemoryStore.getState().getCitations(assistantMsgId)).toHaveLength(1);
  });
});
