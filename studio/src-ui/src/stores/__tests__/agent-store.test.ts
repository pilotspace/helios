/**
 * TDD RED gate tests for useAgentStore.
 *
 * All assertions here MUST fail before store implementation exists.
 * Tests exercise behavioral invariants for the agent surface store:
 * - Permission mode cycling (AGT-01)
 * - Subagent lifecycle (AGT-04)
 * - Phase groups / todo panel (AGT-06, AGT-14, AGT-16)
 * - Checkpoints / rewind (AGT-07)
 * - Cost accumulation (AGT-12)
 * - Approval queue (AGT-11)
 * - Spend cap (AGT-13)
 * - Agent running state
 * - Overflow protection (T-10-04)
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { useAgentStore } from "../agent-store";

beforeEach(() => {
  useAgentStore.getState().stopCostTimer();
  useAgentStore.setState(useAgentStore.getInitialState());
});

afterEach(() => {
  useAgentStore.getState().stopCostTimer();
  vi.restoreAllMocks();
});

// ---------------------------------------------------------------------------
// Permission Mode (AGT-01)
// ---------------------------------------------------------------------------

describe("Permission Mode (AGT-01)", () => {
  it("Test 1: initial permissionMode is 'normal'", () => {
    expect(useAgentStore.getState().permissionMode).toBe("normal");
  });

  it("Test 2: cyclePermissionMode() transitions normal -> plan -> accept-edits -> normal", () => {
    const store = useAgentStore.getState();
    expect(store.permissionMode).toBe("normal");

    store.cyclePermissionMode();
    expect(useAgentStore.getState().permissionMode).toBe("plan");

    useAgentStore.getState().cyclePermissionMode();
    expect(useAgentStore.getState().permissionMode).toBe("accept-edits");

    useAgentStore.getState().cyclePermissionMode();
    expect(useAgentStore.getState().permissionMode).toBe("normal");
  });

  it("Test 3: setPermissionMode('plan') sets mode directly", () => {
    useAgentStore.getState().setPermissionMode("plan");
    expect(useAgentStore.getState().permissionMode).toBe("plan");
  });
});

// ---------------------------------------------------------------------------
// Subagents (AGT-04)
// ---------------------------------------------------------------------------

describe("Subagents (AGT-04)", () => {
  it("Test 4: addSubagent() creates a subagent with status 'running', increments hue_index mod 6", () => {
    const store = useAgentStore.getState();
    store.addSubagent({ id: "sa-1", name: "Agent A", promptPreview: "Do X" });
    const state = useAgentStore.getState();
    const sa = state.subagents.get("sa-1");
    expect(sa).toBeDefined();
    expect(sa!.status).toBe("running");
    expect(sa!.hueIndex).toBe(0);
    expect(state.nextHueIndex).toBe(1);

    // Second subagent gets next hue
    useAgentStore.getState().addSubagent({ id: "sa-2", name: "Agent B", promptPreview: "Do Y" });
    const sa2 = useAgentStore.getState().subagents.get("sa-2");
    expect(sa2!.hueIndex).toBe(1);

    // After 6 subagents, wraps back to 0
    for (let i = 3; i <= 6; i++) {
      useAgentStore.getState().addSubagent({
        id: `sa-${i}`,
        name: `Agent ${i}`,
        promptPreview: `Do ${i}`,
      });
    }
    const sa7State = useAgentStore.getState();
    expect(sa7State.nextHueIndex).toBe(0);
    const sa6 = sa7State.subagents.get("sa-6");
    expect(sa6!.hueIndex).toBe(5);
  });

  it("Test 5: updateSubagent(id, { status: 'done', summary }) sets done state", () => {
    useAgentStore.getState().addSubagent({ id: "sa-1", name: "A", promptPreview: "p" });
    useAgentStore.getState().updateSubagent("sa-1", {
      status: "done",
      summary: "Completed successfully",
    });
    const sa = useAgentStore.getState().subagents.get("sa-1");
    expect(sa!.status).toBe("done");
    expect(sa!.summary).toBe("Completed successfully");
    expect(sa!.completedAt).toBeDefined();
  });

  it("Test 6: updateSubagent(id, { status: 'error' }) sets error state", () => {
    useAgentStore.getState().addSubagent({ id: "sa-1", name: "A", promptPreview: "p" });
    useAgentStore.getState().updateSubagent("sa-1", { status: "error" });
    const sa = useAgentStore.getState().subagents.get("sa-1");
    expect(sa!.status).toBe("error");
    expect(sa!.completedAt).toBeDefined();
  });

  it("Test 7: clearSubagents() removes all subagents", () => {
    useAgentStore.getState().addSubagent({ id: "sa-1", name: "A", promptPreview: "p" });
    useAgentStore.getState().addSubagent({ id: "sa-2", name: "B", promptPreview: "q" });
    useAgentStore.getState().clearSubagents();
    expect(useAgentStore.getState().subagents.size).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// Todo Panel / Phase Groups (AGT-06, AGT-14, AGT-16)
// ---------------------------------------------------------------------------

describe("Phase Groups (AGT-06, AGT-14, AGT-16)", () => {
  it("Test 8: startPhase('plan') creates a new PhaseGroup entry with state 'active'", () => {
    useAgentStore.getState().startPhase("plan");
    const groups = useAgentStore.getState().phaseGroups;
    expect(groups).toHaveLength(1);
    expect(groups[0]!.phase).toBe("plan");
    expect(groups[0]!.state).toBe("active");
    expect(groups[0]!.displayName).toBe("Planning");
    expect(useAgentStore.getState().activePhaseGroupId).toBe(groups[0]!.id);
  });

  it("Test 9: addToolCall(phaseId, toolCall) adds tool to the active phase group", () => {
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().addToolCall(phaseId, {
      callId: "tc-1",
      toolName: "bash",
      inputPreview: "ls -la",
      status: "running",
    });
    const group = useAgentStore.getState().phaseGroups[0]!;
    expect(group.toolCalls).toHaveLength(1);
    expect(group.toolCalls[0]!.callId).toBe("tc-1");
    expect(group.toolCalls[0]!.expanded).toBe(false);
  });

  it("Test 10: addToolCall with status='error' auto-sets expanded=true (AGT-16)", () => {
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().addToolCall(phaseId, {
      callId: "tc-err",
      toolName: "bash",
      inputPreview: "fail",
      status: "error",
    });
    const group = useAgentStore.getState().phaseGroups[0]!;
    expect(group.toolCalls[0]!.expanded).toBe(true);
  });

  it("Test 11: endPhase(phaseId, true) sets phase state to 'complete'", () => {
    useAgentStore.getState().startPhase("verify");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().endPhase(phaseId, true);
    expect(useAgentStore.getState().phaseGroups[0]!.state).toBe("complete");
    expect(useAgentStore.getState().activePhaseGroupId).toBeNull();
  });

  it("Test 12: endPhase(phaseId, false) sets phase state to 'error'", () => {
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().endPhase(phaseId, false);
    expect(useAgentStore.getState().phaseGroups[0]!.state).toBe("error");
  });

  it("Test 13: todoItems derived from active phases: pending/in-progress/complete/failed mapping", () => {
    // Create three phases in different states
    useAgentStore.getState().startPhase("plan");
    const planId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().endPhase(planId, true);

    useAgentStore.getState().startPhase("act");
    const actId = useAgentStore.getState().activePhaseGroupId!;
    // act is still active

    useAgentStore.getState().startPhase("verify");
    const verifyId = useAgentStore.getState().activePhaseGroupId!;
    useAgentStore.getState().endPhase(verifyId, false);

    const todos = useAgentStore.getState().getTodoItems();
    expect(todos).toHaveLength(3);

    const planTodo = todos.find((t) => t.phaseGroupId === planId)!;
    expect(planTodo.state).toBe("complete");

    const actTodo = todos.find((t) => t.phaseGroupId === actId)!;
    expect(actTodo.state).toBe("in-progress");

    const verifyTodo = todos.find((t) => t.phaseGroupId === verifyId)!;
    expect(verifyTodo.state).toBe("error");
  });
});

// ---------------------------------------------------------------------------
// Checkpoints (AGT-07)
// ---------------------------------------------------------------------------

describe("Checkpoints (AGT-07)", () => {
  it("Test 14: createCheckpoint adds a checkpoint entry", () => {
    useAgentStore.getState().createCheckpoint(0, ["msg-1"], ["art-v1"]);
    const cps = useAgentStore.getState().checkpoints;
    expect(cps).toHaveLength(1);
    expect(cps[0]!.turnIndex).toBe(0);
    expect(cps[0]!.messageIds).toEqual(["msg-1"]);
    expect(cps[0]!.artifactVersionIds).toEqual(["art-v1"]);
  });

  it("Test 15: getCheckpoint(id) returns the checkpoint data", () => {
    useAgentStore.getState().createCheckpoint(0, ["msg-1"], []);
    const cp = useAgentStore.getState().checkpoints[0]!;
    const found = useAgentStore.getState().getCheckpoint(cp.id);
    expect(found).toBeDefined();
    expect(found!.turnIndex).toBe(0);
  });

  it("Test 16: rewindTo(checkpointId) removes all checkpoints after this one", () => {
    useAgentStore.getState().createCheckpoint(0, ["msg-1"], []);
    useAgentStore.getState().createCheckpoint(1, ["msg-2"], []);
    useAgentStore.getState().createCheckpoint(2, ["msg-3"], []);

    const cpId = useAgentStore.getState().checkpoints[0]!.id;
    useAgentStore.getState().rewindTo(cpId);
    expect(useAgentStore.getState().checkpoints).toHaveLength(1);
    expect(useAgentStore.getState().checkpoints[0]!.id).toBe(cpId);
  });
});

// ---------------------------------------------------------------------------
// Cost State (AGT-12)
// ---------------------------------------------------------------------------

describe("Cost State (AGT-12)", () => {
  it("Test 17: updateCost accumulates values", () => {
    useAgentStore.getState().updateCost({
      inputTokens: 100,
      outputTokens: 50,
      costUsd: 0.01,
      steps: 1,
    });
    useAgentStore.getState().updateCost({
      inputTokens: 200,
      outputTokens: 100,
      costUsd: 0.02,
      steps: 1,
    });
    const cost = useAgentStore.getState().cost;
    expect(cost.inputTokens).toBe(300);
    expect(cost.outputTokens).toBe(150);
    expect(cost.costUsd).toBeCloseTo(0.03);
    expect(cost.steps).toBe(2);
  });

  it("Test 18: resetCost() zeros everything", () => {
    useAgentStore.getState().updateCost({
      inputTokens: 500,
      outputTokens: 250,
      costUsd: 0.05,
      steps: 3,
    });
    useAgentStore.getState().resetCost();
    const cost = useAgentStore.getState().cost;
    expect(cost.inputTokens).toBe(0);
    expect(cost.outputTokens).toBe(0);
    expect(cost.costUsd).toBe(0);
    expect(cost.steps).toBe(0);
    expect(cost.elapsedSeconds).toBe(0);
  });

  it("Test 19: elapsedSeconds incremented by startCostTimer / stopCostTimer", () => {
    vi.useFakeTimers();
    useAgentStore.getState().startCostTimer();

    vi.advanceTimersByTime(3000); // 3 seconds
    useAgentStore.getState().stopCostTimer();

    expect(useAgentStore.getState().cost.elapsedSeconds).toBe(3);
    vi.useRealTimers();
  });

  it("Test 20: contextWindowPercent derived from token count vs model limit", () => {
    useAgentStore.getState().updateCost({
      inputTokens: 100_000,
      outputTokens: 0,
      costUsd: 0,
      steps: 0,
    });
    // 100_000 / 200_000 = 50%
    expect(useAgentStore.getState().cost.contextWindowPercent).toBe(50);
  });
});

// ---------------------------------------------------------------------------
// Approval Queue (AGT-11)
// ---------------------------------------------------------------------------

describe("Approval Queue (AGT-11)", () => {
  it("Test 21: enqueueApproval(request) adds to queue", () => {
    useAgentStore.getState().enqueueApproval({
      requestId: "req-1",
      toolName: "bash",
      tier: "default",
      description: "Execute command",
      createdAt: Date.now(),
    });
    expect(useAgentStore.getState().approvalQueue).toHaveLength(1);
    expect(useAgentStore.getState().approvalQueue[0]!.requestId).toBe("req-1");
  });

  it("Test 22: resolveApproval(requestId, 'allow') removes from queue", () => {
    useAgentStore.getState().enqueueApproval({
      requestId: "req-1",
      toolName: "bash",
      tier: "default",
      description: "Execute command",
      createdAt: Date.now(),
    });
    useAgentStore.getState().resolveApproval("req-1", "allow");
    expect(useAgentStore.getState().approvalQueue).toHaveLength(0);
  });

  it("Test 23: resolveApproval(requestId, 'deny') removes from queue", () => {
    useAgentStore.getState().enqueueApproval({
      requestId: "req-1",
      toolName: "bash",
      tier: "default",
      description: "Execute command",
      createdAt: Date.now(),
    });
    useAgentStore.getState().resolveApproval("req-1", "deny");
    expect(useAgentStore.getState().approvalQueue).toHaveLength(0);
  });

  it("Test 24: CRITICAL tier approvals have a deadline_at field (5 min from creation)", () => {
    const now = Date.now();
    useAgentStore.getState().enqueueApproval({
      requestId: "req-crit",
      toolName: "dangerous_tool",
      tier: "critical",
      description: "Delete everything",
      createdAt: now,
    });
    const req = useAgentStore.getState().approvalQueue[0]!;
    expect(req.deadlineAt).toBeDefined();
    expect(req.deadlineAt).toBe(now + 300_000);
  });
});

// ---------------------------------------------------------------------------
// Spend Cap (AGT-13)
// ---------------------------------------------------------------------------

describe("Spend Cap (AGT-13)", () => {
  it("Test 25: setSpendCap(5.00) configures the cap", () => {
    useAgentStore.getState().setSpendCap(5.0);
    const cap = useAgentStore.getState().spendCap;
    expect(cap.enabled).toBe(true);
    expect(cap.capUsd).toBe(5.0);
  });

  it("Test 26: isCapReached() returns true when cost_usd >= cap_usd", () => {
    useAgentStore.getState().setSpendCap(1.0);
    useAgentStore.getState().updateCost({
      inputTokens: 0,
      outputTokens: 0,
      costUsd: 1.0,
      steps: 0,
    });
    expect(useAgentStore.getState().isCapReached()).toBe(true);
  });

  it("Test 27: isCapWarning() returns true when cost_usd >= cap_usd * 0.8", () => {
    useAgentStore.getState().setSpendCap(10.0);
    useAgentStore.getState().updateCost({
      inputTokens: 0,
      outputTokens: 0,
      costUsd: 8.0,
      steps: 0,
    });
    expect(useAgentStore.getState().isCapWarning()).toBe(true);

    // Below 80% should be false
    useAgentStore.getState().resetCost();
    useAgentStore.getState().updateCost({
      inputTokens: 0,
      outputTokens: 0,
      costUsd: 7.99,
      steps: 0,
    });
    expect(useAgentStore.getState().isCapWarning()).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// Agent Running State
// ---------------------------------------------------------------------------

describe("Agent Running State", () => {
  it("Test 28: setAgentRunning(true) / setAgentRunning(false) tracks whether agent is active", () => {
    expect(useAgentStore.getState().agentRunning).toBe(false);
    useAgentStore.getState().setAgentRunning(true);
    expect(useAgentStore.getState().agentRunning).toBe(true);
    useAgentStore.getState().setAgentRunning(false);
    expect(useAgentStore.getState().agentRunning).toBe(false);
  });

  it("Test 29: isAgentRunning used by kill switch visibility", () => {
    useAgentStore.getState().setAgentRunning(true);
    expect(useAgentStore.getState().agentRunning).toBe(true);
    useAgentStore.getState().setAgentRunning(false);
    expect(useAgentStore.getState().agentRunning).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// Overflow Protection (T-10-04)
// ---------------------------------------------------------------------------

describe("Overflow Protection (T-10-04)", () => {
  it("caps phaseGroups at 100 entries, dropping oldest on overflow", () => {
    for (let i = 0; i < 105; i++) {
      useAgentStore.getState().startPhase(`phase-${i}`);
      const pid = useAgentStore.getState().activePhaseGroupId!;
      useAgentStore.getState().endPhase(pid, true);
    }
    expect(useAgentStore.getState().phaseGroups.length).toBeLessThanOrEqual(100);
  });

  it("caps toolCalls per group at 500, dropping oldest on overflow", () => {
    useAgentStore.getState().startPhase("act");
    const phaseId = useAgentStore.getState().activePhaseGroupId!;
    for (let i = 0; i < 505; i++) {
      useAgentStore.getState().addToolCall(phaseId, {
        callId: `tc-${i}`,
        toolName: "bash",
        inputPreview: `cmd-${i}`,
        status: "done",
      });
    }
    const group = useAgentStore
      .getState()
      .phaseGroups.find((g) => g.id === phaseId)!;
    expect(group.toolCalls.length).toBeLessThanOrEqual(500);
  });
});
