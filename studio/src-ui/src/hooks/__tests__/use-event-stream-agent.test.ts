/**
 * RED/GREEN gate tests for Phase 10 agent event handler wiring (10-04 Task 1).
 *
 * Tests that handleEvent dispatches new Phase 10 StudioEvent variants
 * into the agent-store. Uses the same pure-factory pattern as the existing
 * use-event-stream.test.ts — tests call handleEvent(stopTimer) directly,
 * no React rendering required.
 *
 * Behaviours under test:
 * 1.  cost_update dispatches to useAgentStore.updateCost with mapped field names
 * 2.  phase_start dispatches to useAgentStore.startPhase + setAgentRunning(true)
 * 3.  phase_complete dispatches to useAgentStore.endPhase
 * 4.  tool_dispatch dispatches to useAgentStore.addToolCall
 * 5.  tool_result dispatches to useAgentStore.updateToolCall
 * 6.  subagent_spawned dispatches to useAgentStore.addSubagent
 * 7.  checkpoint_created dispatches to useAgentStore.createCheckpoint
 * 8.  approval_request dispatches to useAgentStore.enqueueApproval
 * 9.  spend_cap_warning at >= 80% fires sonner warning toast
 * 10. spend_cap_warning at >= 100% fires sonner error toast with persistent duration
 * 11. assistant_message calls useAgentStore.setAgentRunning(false) after stopping
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { useStreamStore } from "../../stores/stream-store";
import { useMessageStore } from "../../stores/message-store";
import { useAgentStore } from "../../stores/agent-store";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core — jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => {
  class FakeChannel<T> {
    onmessage: ((event: T) => void) | null = null;
    __emit(event: T) {
      this.onmessage?.(event);
    }
  }
  return { Channel: FakeChannel, invoke: vi.fn() };
});

// ---------------------------------------------------------------------------
// Hoisted mocks
// ---------------------------------------------------------------------------
const {
  mockSendMessage,
  mockStopSession,
  mockMemoryDelete,
  mockShowMemoryWriteToast,
  mockToast,
} = vi.hoisted(() => {
  const toastFn = Object.assign(vi.fn(), {
    error: vi.fn(),
    dismiss: vi.fn(),
    custom: vi.fn(),
    success: vi.fn(),
    warning: vi.fn(),
  });
  return {
    mockSendMessage: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockStopSession: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockMemoryDelete: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockShowMemoryWriteToast: vi.fn(),
    mockToast: toastFn,
  };
});

// ---------------------------------------------------------------------------
// Mock IPC bindings
// ---------------------------------------------------------------------------
vi.mock("../../ipc/bindings", () => ({
  commands: {
    sendMessage: mockSendMessage,
    stopSession: mockStopSession,
    memoryDelete: mockMemoryDelete,
  },
}));

// ---------------------------------------------------------------------------
// Mock memory-toast
// ---------------------------------------------------------------------------
vi.mock("../../lib/memory-toast", () => ({
  showMemoryWriteToast: mockShowMemoryWriteToast,
}));

// ---------------------------------------------------------------------------
// Mock sonner toast — includes warning for spend_cap_warning tests
// ---------------------------------------------------------------------------
vi.mock("sonner", () => ({
  toast: mockToast,
}));

// ---------------------------------------------------------------------------
// Import the hook
// ---------------------------------------------------------------------------
import { handleEvent } from "../use-event-stream";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Store the initial state for reset between tests. */
const agentInitial = useAgentStore.getInitialState
  ? useAgentStore.getInitialState()
  : {
      permissionMode: "normal" as const,
      agentRunning: false,
      subagents: new Map(),
      nextHueIndex: 0,
      phaseGroups: [],
      activePhaseGroupId: null,
      checkpoints: [],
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
    };

function resetStores() {
  useMessageStore.getState().clearMessages();
  useStreamStore.setState({ state: "idle", activeMessageId: null, buffer: "" });
  useAgentStore.setState(agentInitial);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("useEventStream — Phase 10 agent event handler wiring", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetStores();
    mockToast.mockClear();
    mockToast.error.mockClear();
    mockToast.warning.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("1. cost_update dispatches to useAgentStore.updateCost with mapped field names", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "cost_update",
      input_tokens: 100,
      output_tokens: 50,
      cost_usd: 0.002,
      steps: 1,
    });

    const cost = useAgentStore.getState().cost;
    expect(cost.inputTokens).toBe(100);
    expect(cost.outputTokens).toBe(50);
    expect(cost.costUsd).toBeCloseTo(0.002);
    expect(cost.steps).toBe(1);
  });

  it("2. phase_start dispatches to useAgentStore.startPhase and setAgentRunning(true)", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({ type: "phase_start", phase: "plan" });

    expect(useAgentStore.getState().agentRunning).toBe(true);
    expect(useAgentStore.getState().phaseGroups).toHaveLength(1);
    expect(useAgentStore.getState().phaseGroups[0]?.phase).toBe("plan");
    expect(useAgentStore.getState().phaseGroups[0]?.state).toBe("active");
    expect(useAgentStore.getState().activePhaseGroupId).toBeTruthy();
  });

  it("3. phase_complete dispatches to useAgentStore.endPhase", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    // First start a phase so there is an active phase group
    onmsg({ type: "phase_start", phase: "act" });
    const phaseGroupId = useAgentStore.getState().activePhaseGroupId;
    expect(phaseGroupId).toBeTruthy();

    onmsg({ type: "phase_complete", phase: "act", success: true });

    const group = useAgentStore.getState().phaseGroups.find(
      (g) => g.id === phaseGroupId,
    );
    expect(group?.state).toBe("complete");
    // Active phase group should be cleared after endPhase
    expect(useAgentStore.getState().activePhaseGroupId).toBeNull();
  });

  it("4. tool_dispatch dispatches to useAgentStore.addToolCall", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    // Start a phase first so addToolCall has a target
    onmsg({ type: "phase_start", phase: "act" });
    const phaseGroupId = useAgentStore.getState().activePhaseGroupId!;

    onmsg({
      type: "tool_dispatch",
      call_id: "tc-001",
      tool_name: "Read",
      input_preview: '{"path": "foo.ts"}',
    });

    const group = useAgentStore.getState().phaseGroups.find(
      (g) => g.id === phaseGroupId,
    );
    expect(group?.toolCalls).toHaveLength(1);
    expect(group?.toolCalls[0]?.callId).toBe("tc-001");
    expect(group?.toolCalls[0]?.toolName).toBe("Read");
    expect(group?.toolCalls[0]?.inputPreview).toBe('{"path": "foo.ts"}');
    expect(group?.toolCalls[0]?.status).toBe("running");
  });

  it("5. tool_result dispatches to useAgentStore.updateToolCall", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    // Start a phase and dispatch a tool first
    onmsg({ type: "phase_start", phase: "act" });
    const phaseGroupId = useAgentStore.getState().activePhaseGroupId!;
    onmsg({
      type: "tool_dispatch",
      call_id: "tc-002",
      tool_name: "Write",
      input_preview: '{"path": "bar.ts"}',
    });

    onmsg({
      type: "tool_result",
      call_id: "tc-002",
      success: true,
      summary: "File written successfully",
    });

    const group = useAgentStore.getState().phaseGroups.find(
      (g) => g.id === phaseGroupId,
    );
    expect(group?.toolCalls[0]?.status).toBe("done");
    expect(group?.toolCalls[0]?.summary).toBe("File written successfully");
  });

  it("6. subagent_spawned dispatches to useAgentStore.addSubagent", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "subagent_spawned",
      subagent_id: "sa-001",
      name: "@researcher",
      prompt_preview: "Research Rust async patterns...",
      hue_index: 2,
    });

    const subagents = useAgentStore.getState().subagents;
    expect(subagents.size).toBe(1);
    const sa = subagents.get("sa-001");
    expect(sa).toBeDefined();
    expect(sa?.name).toBe("@researcher");
    expect(sa?.promptPreview).toBe("Research Rust async patterns...");
    expect(sa?.status).toBe("running");
  });

  it("7. checkpoint_created dispatches to useAgentStore.createCheckpoint", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "checkpoint_created",
      checkpoint_id: "cp-001",
      turn_index: 3,
      message_ids: ["m1", "m2", "m3"],
      artifact_version_ids: ["v1"],
      created_at: 1714000000000,
    });

    const checkpoints = useAgentStore.getState().checkpoints;
    expect(checkpoints).toHaveLength(1);
    expect(checkpoints[0]?.turnIndex).toBe(3);
    expect(checkpoints[0]?.messageIds).toEqual(["m1", "m2", "m3"]);
    expect(checkpoints[0]?.artifactVersionIds).toEqual(["v1"]);
  });

  it("8. approval_request dispatches to useAgentStore.enqueueApproval", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "approval_request",
      request_id: "req-001",
      tool_name: "Write",
      tier: "default",
      description: "Write to /etc/hosts",
    });

    const queue = useAgentStore.getState().approvalQueue;
    expect(queue).toHaveLength(1);
    expect(queue[0]?.requestId).toBe("req-001");
    expect(queue[0]?.toolName).toBe("Write");
    expect(queue[0]?.tier).toBe("default");
    expect(queue[0]?.description).toBe("Write to /etc/hosts");
  });

  it("9. spend_cap_warning at percentage >= 80 fires sonner warning toast", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "spend_cap_warning",
      current_cost_usd: 4.0,
      cap_usd: 5.0,
      percentage: 80.0,
    });

    expect(mockToast.warning).toHaveBeenCalledOnce();
    expect(mockToast.warning).toHaveBeenCalledWith(
      expect.stringContaining("80"),
      expect.objectContaining({ duration: 5000 }),
    );
  });

  it("10. spend_cap_warning at percentage >= 100 fires sonner error toast with persistent duration", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);

    onmsg({
      type: "spend_cap_warning",
      current_cost_usd: 5.5,
      cap_usd: 5.0,
      percentage: 110.0,
    });

    expect(mockToast.error).toHaveBeenCalledOnce();
    expect(mockToast.error).toHaveBeenCalledWith(
      expect.stringContaining("Spend cap reached"),
      expect.objectContaining({ duration: Infinity }),
    );
    // Warning should NOT fire when >= 100%
    expect(mockToast.warning).not.toHaveBeenCalled();
  });

  it("11. assistant_message calls useAgentStore.setAgentRunning(false) after stopping", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    // Simulate agent was running
    useAgentStore.getState().setAgentRunning(true);
    expect(useAgentStore.getState().agentRunning).toBe(true);

    const onmsg = handleEvent(stopTimer);
    onmsg({
      type: "assistant_message",
      message_id: msgId,
      content: "full response",
      model: "mock-studio",
    });

    expect(useStreamStore.getState().state).toBe("idle");
    expect(stopTimer).toHaveBeenCalledOnce();
    expect(useAgentStore.getState().agentRunning).toBe(false);
  });
});
