/**
 * RED gate tests for useRewind hook and message-store truncateAfter action.
 *
 * Tests for AGT-07/AGT-08: rewind hook that calls IPC and updates stores.
 * All tests MUST fail before implementation exists.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import { useAgentStore } from "../../stores/agent-store";
import { useMessageStore } from "../../stores/message-store";

// Mock IPC bindings -- commands.rewindToCheckpoint must not hit real Tauri
vi.mock("../../ipc/bindings", () => ({
  commands: {
    rewindToCheckpoint: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  },
}));

// Helper: reset both stores before each test
function resetStores() {
  useAgentStore.setState({
    checkpoints: [],
    permissionMode: "normal",
    agentRunning: false,
    subagents: new Map(),
    nextHueIndex: 0,
    phaseGroups: [],
    activePhaseGroupId: null,
    cost: {
      inputTokens: 0,
      outputTokens: 0,
      costUsd: 0,
      steps: 0,
      elapsedSeconds: 0,
      contextWindowPercent: 0,
    },
    costTimerRef: null,
    approvalQueue: [],
    spendCap: { enabled: false, capUsd: 0 },
  });
  useMessageStore.getState().clearMessages();
}

describe("useRewind", () => {
  beforeEach(() => {
    resetStores();
    vi.clearAllMocks();
  });

  it("Test 1: rewindTo(checkpointId, 'conversation') calls IPC rewindToCheckpoint with mode 'conversation'", async () => {
    const { useRewind } = await import("../use-rewind");
    const { rewindTo } = useRewind();

    // Set up a checkpoint in the agent store
    useAgentStore.getState().createCheckpoint(0, ["msg-001", "msg-002"], []);
    const checkpoints = useAgentStore.getState().checkpoints;
    const checkpointId = checkpoints[0]!.id;

    const { commands } = await import("../../ipc/bindings");

    await rewindTo(checkpointId, "conversation");

    expect(commands.rewindToCheckpoint).toHaveBeenCalledWith(checkpointId, "conversation");
  });

  it("Test 2: rewindTo(checkpointId, 'artifacts') calls IPC rewindToCheckpoint with mode 'artifacts'", async () => {
    const { useRewind } = await import("../use-rewind");
    const { rewindTo } = useRewind();

    useAgentStore.getState().createCheckpoint(1, ["msg-001"], ["art-v1"]);
    const checkpoints = useAgentStore.getState().checkpoints;
    const checkpointId = checkpoints[0]!.id;

    const { commands } = await import("../../ipc/bindings");

    await rewindTo(checkpointId, "artifacts");

    expect(commands.rewindToCheckpoint).toHaveBeenCalledWith(checkpointId, "artifacts");
  });

  it("Test 3: rewindTo(checkpointId, 'both') calls IPC rewindToCheckpoint with mode 'both'", async () => {
    const { useRewind } = await import("../use-rewind");
    const { rewindTo } = useRewind();

    useAgentStore.getState().createCheckpoint(2, ["msg-001"], ["art-v1"]);
    const checkpoints = useAgentStore.getState().checkpoints;
    const checkpointId = checkpoints[0]!.id;

    const { commands } = await import("../../ipc/bindings");

    await rewindTo(checkpointId, "both");

    expect(commands.rewindToCheckpoint).toHaveBeenCalledWith(checkpointId, "both");
  });

  it("Test 4: rewindTo(checkpointId, 'summarize') calls IPC rewindToCheckpoint with mode 'summarize'", async () => {
    const { useRewind } = await import("../use-rewind");
    const { rewindTo } = useRewind();

    useAgentStore.getState().createCheckpoint(3, ["msg-001"], []);
    const checkpoints = useAgentStore.getState().checkpoints;
    const checkpointId = checkpoints[0]!.id;

    const { commands } = await import("../../ipc/bindings");

    await rewindTo(checkpointId, "summarize");

    expect(commands.rewindToCheckpoint).toHaveBeenCalledWith(checkpointId, "summarize");
  });

  it("Test 5: After rewind, agent-store.rewindTo is called to remove later checkpoints", async () => {
    const { useRewind } = await import("../use-rewind");
    const { rewindTo } = useRewind();

    // Create 3 checkpoints
    useAgentStore.getState().createCheckpoint(0, ["msg-001"], []);
    useAgentStore.getState().createCheckpoint(1, ["msg-001", "msg-002"], []);
    useAgentStore.getState().createCheckpoint(2, ["msg-001", "msg-002", "msg-003"], []);

    const checkpoints = useAgentStore.getState().checkpoints;
    expect(checkpoints).toHaveLength(3);

    // Rewind to first checkpoint
    const firstCheckpointId = checkpoints[0]!.id;

    await rewindTo(firstCheckpointId, "conversation");

    // After rewind, checkpoints after the first should be removed
    const remainingCheckpoints = useAgentStore.getState().checkpoints;
    expect(remainingCheckpoints).toHaveLength(1);
    expect(remainingCheckpoints[0]!.id).toBe(firstCheckpointId);
  });

  it("Test 6: getLatestCheckpoint returns the most recent checkpoint", async () => {
    const { useRewind } = await import("../use-rewind");
    const { getLatestCheckpoint } = useRewind();

    // No checkpoints yet
    expect(getLatestCheckpoint()).toBeNull();

    // Add checkpoints
    useAgentStore.getState().createCheckpoint(0, ["msg-001"], []);
    useAgentStore.getState().createCheckpoint(1, ["msg-001", "msg-002"], []);

    const checkpoints = useAgentStore.getState().checkpoints;
    const latest = getLatestCheckpoint();
    expect(latest).not.toBeNull();
    expect(latest!.id).toBe(checkpoints[checkpoints.length - 1]!.id);
    expect(latest!.turnIndex).toBe(1);
  });

  it("Test 7 (message-store): truncateAfter retains only messages whose IDs are in keepIds set", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-001", "model");
    store.addAssistantMessage("msg-002", "model");
    store.addAssistantMessage("msg-003", "model");

    expect(useMessageStore.getState().messages).toHaveLength(3);

    store.truncateAfter(["msg-001", "msg-003"]);

    const remaining = useMessageStore.getState().messages;
    expect(remaining).toHaveLength(2);
    expect(remaining.map((m) => m.id)).toEqual(["msg-001", "msg-003"]);
  });

  it("Test 8 (message-store): truncateAfter with empty set clears all messages", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-001", "model");
    store.addAssistantMessage("msg-002", "model");

    expect(useMessageStore.getState().messages).toHaveLength(2);

    store.truncateAfter([]);

    expect(useMessageStore.getState().messages).toHaveLength(0);
  });
});
