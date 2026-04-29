/**
 * Zustand store for agent surface state management.
 *
 * Single source of truth for all Phase 10 agent surface UI state:
 * - Permission mode cycling (AGT-01)
 * - Subagent lifecycle tracking (AGT-04, AGT-05)
 * - Phase-grouped tool call rendering (AGT-06, AGT-14, AGT-16)
 * - Per-turn checkpoints and rewind (AGT-07, AGT-08)
 * - Cost accumulation and timer (AGT-12)
 * - Approval queue with tier-based deadlines (AGT-11)
 * - Spend cap with warning threshold (AGT-13)
 * - Agent running state for kill switch visibility (AGT-10)
 *
 * All mutations produce new object references so React re-renders correctly.
 * Overflow protection per T-10-04: phaseGroups capped at MAX_PHASE_GROUPS,
 * toolCalls per group capped at MAX_TOOL_CALLS_PER_GROUP.
 */
import { create } from "zustand";
import type {
  PermissionMode,
  Subagent,
  PhaseGroup,
  PhaseState,
  ToolCallEntry,
  Checkpoint,
  CostState,
  ApprovalRequest,
  ApprovalDecision,
  SpendCapConfig,
  TodoItem,
  TodoState,
} from "../types/agent";
import {
  PERMISSION_MODE_CYCLE,
  PHASE_DISPLAY_MAP,
  SUBAGENT_HUE_COUNT,
  CRITICAL_APPROVAL_DEADLINE_MS,
  DEFAULT_MODEL_CONTEXT_LIMIT,
  MAX_PHASE_GROUPS,
  MAX_TOOL_CALLS_PER_GROUP,
  SPEND_CAP_WARNING_THRESHOLD,
} from "../types/agent";

// ---------------------------------------------------------------------------
// Input types for store actions
// ---------------------------------------------------------------------------

/** Input for addSubagent — fields that the caller provides. */
interface AddSubagentInput {
  id: string;
  name: string;
  promptPreview: string;
}

/** Partial update for an existing subagent. */
interface UpdateSubagentInput {
  status?: Subagent["status"];
  summary?: string;
  elapsedMs?: number;
}

/** Input for addToolCall — fields that the caller provides. */
interface AddToolCallInput {
  callId: string;
  toolName: string;
  inputPreview: string;
  status: ToolCallEntry["status"];
  summary?: string;
}

/** Input for updateCost — incremental cost data from a token event. */
interface CostUpdateInput {
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  steps: number;
}

/** Input for enqueueApproval — fields the caller provides. */
interface EnqueueApprovalInput {
  requestId: string;
  toolName: string;
  tier: ApprovalRequest["tier"];
  description: string;
  toolArgs?: string;
  createdAt: number;
}

// ---------------------------------------------------------------------------
// Store state shape
// ---------------------------------------------------------------------------

/** Agent store state and action signatures. */
interface AgentState {
  // -- Permission mode (AGT-01) --
  permissionMode: PermissionMode;
  cyclePermissionMode(): void;
  setPermissionMode(mode: PermissionMode): void;

  // -- Agent running state (AGT-10) --
  agentRunning: boolean;
  setAgentRunning(running: boolean): void;

  // -- Active skill (Phase 16) --
  /** Skill name shown in SkillChip on the last assistant bubble. Null when no skill is active. */
  activeSkillName: string | null;
  setActiveSkill(skillName: string | null): void;

  // -- Subagents (AGT-04, AGT-05) --
  subagents: Map<string, Subagent>;
  nextHueIndex: number;
  addSubagent(input: AddSubagentInput): void;
  updateSubagent(id: string, update: UpdateSubagentInput): void;
  clearSubagents(): void;

  // -- Phase groups (AGT-06, AGT-14, AGT-16) --
  phaseGroups: PhaseGroup[];
  activePhaseGroupId: string | null;
  startPhase(phase: string): void;
  addToolCall(phaseId: string, tool: AddToolCallInput): void;
  updateToolCall(
    phaseId: string,
    callId: string,
    update: Partial<Pick<ToolCallEntry, "status" | "summary" | "expanded">>,
  ): void;
  endPhase(phaseId: string, success: boolean): void;
  getTodoItems(): TodoItem[];

  // -- Checkpoints (AGT-07, AGT-08) --
  checkpoints: Checkpoint[];
  createCheckpoint(
    turnIndex: number,
    messageIds: string[],
    artifactVersionIds: string[],
  ): void;
  getCheckpoint(id: string): Checkpoint | undefined;
  rewindTo(checkpointId: string): void;

  // -- Cost state (AGT-12) --
  cost: CostState;
  costTimerRef: ReturnType<typeof setInterval> | null;
  updateCost(input: CostUpdateInput): void;
  resetCost(): void;
  startCostTimer(): void;
  stopCostTimer(): void;

  // -- Approval queue (AGT-11) --
  approvalQueue: ApprovalRequest[];
  enqueueApproval(input: EnqueueApprovalInput): void;
  resolveApproval(requestId: string, decision: ApprovalDecision): void;

  // -- Spend cap (AGT-13) --
  spendCap: SpendCapConfig;
  setSpendCap(capUsd: number, fallbackModelId?: string): void;
  /** Enable or disable the spend cap without changing its amount. */
  setSpendCapEnabled(enabled: boolean): void;
  isCapReached(): boolean;
  isCapWarning(): boolean;
}

// ---------------------------------------------------------------------------
// Initial state factory
// ---------------------------------------------------------------------------

/** Produce a fresh initial state (used by create + test resets). */
function makeInitialState(): Pick<
  AgentState,
  | "permissionMode"
  | "agentRunning"
  | "subagents"
  | "nextHueIndex"
  | "phaseGroups"
  | "activePhaseGroupId"
  | "checkpoints"
  | "cost"
  | "costTimerRef"
  | "approvalQueue"
  | "spendCap"
  | "activeSkillName"
> {
  return {
    permissionMode: "normal",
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
    activeSkillName: null,
  };
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Map PhaseState to TodoState. */
function phaseStateToTodoState(state: PhaseState): TodoState {
  switch (state) {
    case "active":
      return "in-progress";
    case "complete":
      return "complete";
    case "error":
      return "error";
  }
}

/** Get display info for a phase name. */
function getPhaseDisplay(phase: string) {
  const info = PHASE_DISPLAY_MAP[phase];
  if (info) return info;
  // Fallback: capitalize the phase name
  const displayName = phase.charAt(0).toUpperCase() + phase.slice(1);
  return {
    displayName,
    nounSingular: "call",
    nounPlural: "calls",
    icon: "Zap",
  };
}

/** Generate a unique ID. */
function uid(): string {
  return crypto.randomUUID();
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

export const useAgentStore = create<AgentState>()((set, get) => ({
  ...makeInitialState(),

  // -- Permission mode (AGT-01) --

  cyclePermissionMode() {
    set((state) => {
      const idx = PERMISSION_MODE_CYCLE.indexOf(state.permissionMode);
      const next =
        PERMISSION_MODE_CYCLE[(idx + 1) % PERMISSION_MODE_CYCLE.length]!;
      return { permissionMode: next };
    });
  },

  setPermissionMode(mode) {
    set({ permissionMode: mode });
  },

  // -- Agent running state --

  setAgentRunning(running) {
    set({ agentRunning: running });
  },

  // -- Active skill (Phase 16) --

  setActiveSkill(skillName) {
    set({ activeSkillName: skillName });
  },

  // -- Subagents (AGT-04, AGT-05) --

  addSubagent(input) {
    set((state) => {
      const next = new Map(state.subagents);
      const subagent: Subagent = {
        id: input.id,
        name: input.name,
        promptPreview: input.promptPreview,
        status: "running",
        hueIndex: state.nextHueIndex,
        startedAt: Date.now(),
      };
      next.set(input.id, subagent);
      return {
        subagents: next,
        nextHueIndex: (state.nextHueIndex + 1) % SUBAGENT_HUE_COUNT,
      };
    });
  },

  updateSubagent(id, update) {
    set((state) => {
      const existing = state.subagents.get(id);
      if (!existing) return state;

      const next = new Map(state.subagents);
      const now = Date.now();
      const updated: Subagent = {
        ...existing,
        ...update,
        ...(update.status === "done" || update.status === "error"
          ? { completedAt: now }
          : {}),
      };
      next.set(id, updated);
      return { subagents: next };
    });
  },

  clearSubagents() {
    set({ subagents: new Map(), nextHueIndex: 0 });
  },

  // -- Phase groups (AGT-06, AGT-14, AGT-16) --

  startPhase(phase) {
    set((state) => {
      const display = getPhaseDisplay(phase);
      const group: PhaseGroup = {
        id: uid(),
        phase,
        displayName: display.displayName,
        nounSingular: display.nounSingular,
        nounPlural: display.nounPlural,
        state: "active",
        toolCalls: [],
        expanded: true,
      };

      let groups = [...state.phaseGroups, group];

      // T-10-04: cap at MAX_PHASE_GROUPS, drop oldest on overflow
      if (groups.length > MAX_PHASE_GROUPS) {
        groups = groups.slice(groups.length - MAX_PHASE_GROUPS);
      }

      return {
        phaseGroups: groups,
        activePhaseGroupId: group.id,
      };
    });
  },

  addToolCall(phaseId, tool) {
    set((state) => {
      const idx = state.phaseGroups.findIndex((g) => g.id === phaseId);
      if (idx === -1) return state;

      const group = state.phaseGroups[idx]!;
      const entry: ToolCallEntry = {
        callId: tool.callId,
        toolName: tool.toolName,
        inputPreview: tool.inputPreview,
        status: tool.status,
        summary: tool.summary,
        // AGT-16: error tool calls auto-expand
        expanded: tool.status === "error",
      };

      let toolCalls = [...group.toolCalls, entry];

      // T-10-04: cap at MAX_TOOL_CALLS_PER_GROUP, drop oldest on overflow
      if (toolCalls.length > MAX_TOOL_CALLS_PER_GROUP) {
        toolCalls = toolCalls.slice(
          toolCalls.length - MAX_TOOL_CALLS_PER_GROUP,
        );
      }

      const updated: PhaseGroup = { ...group, toolCalls };
      const groups = [
        ...state.phaseGroups.slice(0, idx),
        updated,
        ...state.phaseGroups.slice(idx + 1),
      ];
      return { phaseGroups: groups };
    });
  },

  updateToolCall(phaseId, callId, update) {
    set((state) => {
      const groupIdx = state.phaseGroups.findIndex((g) => g.id === phaseId);
      if (groupIdx === -1) return state;

      const group = state.phaseGroups[groupIdx]!;
      const tcIdx = group.toolCalls.findIndex((t) => t.callId === callId);
      if (tcIdx === -1) return state;

      const existing = group.toolCalls[tcIdx]!;
      const updatedTc: ToolCallEntry = {
        ...existing,
        ...update,
        // AGT-16: if status transitions to error, auto-expand
        expanded:
          update.expanded ??
          (update.status === "error" ? true : existing.expanded),
      };
      const toolCalls = [
        ...group.toolCalls.slice(0, tcIdx),
        updatedTc,
        ...group.toolCalls.slice(tcIdx + 1),
      ];
      const updatedGroup: PhaseGroup = { ...group, toolCalls };
      const groups = [
        ...state.phaseGroups.slice(0, groupIdx),
        updatedGroup,
        ...state.phaseGroups.slice(groupIdx + 1),
      ];
      return { phaseGroups: groups };
    });
  },

  endPhase(phaseId, success) {
    set((state) => {
      const idx = state.phaseGroups.findIndex((g) => g.id === phaseId);
      if (idx === -1) return state;

      const group = state.phaseGroups[idx]!;
      const updated: PhaseGroup = {
        ...group,
        state: success ? "complete" : "error",
      };
      const groups = [
        ...state.phaseGroups.slice(0, idx),
        updated,
        ...state.phaseGroups.slice(idx + 1),
      ];
      return {
        phaseGroups: groups,
        activePhaseGroupId:
          state.activePhaseGroupId === phaseId
            ? null
            : state.activePhaseGroupId,
      };
    });
  },

  getTodoItems() {
    return get().phaseGroups.map((group) => ({
      id: group.id,
      label: group.displayName,
      state: phaseStateToTodoState(group.state),
      phaseGroupId: group.id,
    }));
  },

  // -- Checkpoints (AGT-07, AGT-08) --

  createCheckpoint(turnIndex, messageIds, artifactVersionIds) {
    set((state) => ({
      checkpoints: [
        ...state.checkpoints,
        {
          id: uid(),
          turnIndex,
          messageIds,
          artifactVersionIds,
          createdAt: Date.now(),
        },
      ],
    }));
  },

  getCheckpoint(id) {
    return get().checkpoints.find((cp) => cp.id === id);
  },

  rewindTo(checkpointId) {
    set((state) => {
      const idx = state.checkpoints.findIndex((cp) => cp.id === checkpointId);
      if (idx === -1) return state;
      return { checkpoints: state.checkpoints.slice(0, idx + 1) };
    });
  },

  // -- Cost state (AGT-12) --

  updateCost(input) {
    set((state) => {
      const totalInput = state.cost.inputTokens + input.inputTokens;
      const totalOutput = state.cost.outputTokens + input.outputTokens;
      const contextWindowPercent = Math.round(
        ((totalInput + totalOutput) / DEFAULT_MODEL_CONTEXT_LIMIT) * 100,
      );
      return {
        cost: {
          ...state.cost,
          inputTokens: totalInput,
          outputTokens: totalOutput,
          costUsd: state.cost.costUsd + input.costUsd,
          steps: state.cost.steps + input.steps,
          contextWindowPercent,
        },
      };
    });
  },

  resetCost() {
    const timer = get().costTimerRef;
    if (timer !== null) {
      clearInterval(timer);
    }
    set({
      cost: {
        inputTokens: 0,
        outputTokens: 0,
        costUsd: 0,
        steps: 0,
        elapsedSeconds: 0,
        contextWindowPercent: 0,
      },
      costTimerRef: null,
    });
  },

  startCostTimer() {
    // Prevent double-start
    const existing = get().costTimerRef;
    if (existing !== null) return;

    const ref = setInterval(() => {
      set((state) => ({
        cost: {
          ...state.cost,
          elapsedSeconds: state.cost.elapsedSeconds + 1,
        },
      }));
    }, 1000);
    set({ costTimerRef: ref });
  },

  stopCostTimer() {
    const timer = get().costTimerRef;
    if (timer !== null) {
      clearInterval(timer);
      set({ costTimerRef: null });
    }
  },

  // -- Approval queue (AGT-11) --

  enqueueApproval(input) {
    set((state) => {
      const request: ApprovalRequest = {
        requestId: input.requestId,
        toolName: input.toolName,
        tier: input.tier,
        description: input.description,
        toolArgs: input.toolArgs,
        createdAt: input.createdAt,
        // CRITICAL tier: auto-set deadline 5 minutes from creation
        deadlineAt:
          input.tier === "critical"
            ? input.createdAt + CRITICAL_APPROVAL_DEADLINE_MS
            : undefined,
      };
      return { approvalQueue: [...state.approvalQueue, request] };
    });
  },

  resolveApproval(requestId, _decision) {
    set((state) => ({
      approvalQueue: state.approvalQueue.filter(
        (r) => r.requestId !== requestId,
      ),
    }));
  },

  // -- Spend cap (AGT-13) --

  setSpendCap(capUsd, fallbackModelId) {
    set({
      spendCap: {
        enabled: true,
        capUsd,
        fallbackModelId,
      },
    });
  },

  setSpendCapEnabled(enabled) {
    set((state) => ({
      spendCap: { ...state.spendCap, enabled },
    }));
  },

  isCapReached() {
    const { cost, spendCap } = get();
    if (!spendCap.enabled) return false;
    return cost.costUsd >= spendCap.capUsd;
  },

  isCapWarning() {
    const { cost, spendCap } = get();
    if (!spendCap.enabled) return false;
    return cost.costUsd >= spendCap.capUsd * SPEND_CAP_WARNING_THRESHOLD;
  },
}));

// Expose initial state factory for test resets
const _getInitialState = useAgentStore.getInitialState;
if (!_getInitialState) {
  // Zustand v5 exposes getInitialState by default; this is a safety net.
  (useAgentStore as unknown as Record<string, unknown>).getInitialState =
    makeInitialState;
}
