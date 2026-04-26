/**
 * Agent surface type definitions for Phase 10.
 *
 * Pure type contracts consumed by all Phase 10 UI components:
 * - `stores/agent-store.ts` -- Zustand state management
 * - Permission mode components (AGT-01)
 * - Subagent pill components (AGT-04, AGT-05)
 * - Todo panel / phase groups (AGT-06, AGT-14, AGT-16)
 * - Checkpoint / rewind (AGT-07, AGT-08)
 * - Cost ticker (AGT-12)
 * - Approval cascade (AGT-11)
 * - Spend cap (AGT-13)
 *
 * No runtime dependencies -- pure types and constants only.
 */

// ---------------------------------------------------------------------------
// Permission modes (AGT-01)
// ---------------------------------------------------------------------------

/** Permission mode controlling agent autonomy level. */
export type PermissionMode = "normal" | "plan" | "accept-edits";

/** Ordered cycle for Shift+Tab permission mode cycling. */
export const PERMISSION_MODE_CYCLE: readonly PermissionMode[] = [
  "normal",
  "plan",
  "accept-edits",
] as const;

// ---------------------------------------------------------------------------
// Subagent (AGT-04, AGT-05)
// ---------------------------------------------------------------------------

/** Lifecycle status of a spawned subagent. */
export type SubagentStatus = "running" | "done" | "error";

/** A spawned subagent (task tool invocation). */
export interface Subagent {
  /** Unique identifier for this subagent. */
  id: string;
  /** Display name for the subagent pill. */
  name: string;
  /** Truncated prompt preview shown in collapsed pill. */
  promptPreview: string;
  /** Completion summary (set when status transitions to "done"). */
  summary?: string;
  /** Current lifecycle status. */
  status: SubagentStatus;
  /** Rotating hue index (0-5) for pill color assignment. */
  hueIndex: number;
  /** Unix ms when the subagent was spawned. */
  startedAt: number;
  /** Unix ms when the subagent completed (done or error). */
  completedAt?: number;
  /** Elapsed duration in milliseconds. */
  elapsedMs?: number;
}

// ---------------------------------------------------------------------------
// Todo / phase groups (AGT-06, AGT-14, AGT-16)
// ---------------------------------------------------------------------------

/** State of a todo item derived from phase group state. */
export type TodoState = "pending" | "in-progress" | "complete" | "error";

/** A todo item shown in the right-rail todo panel. */
export interface TodoItem {
  /** Unique identifier. */
  id: string;
  /** Display label. */
  label: string;
  /** Current state. */
  state: TodoState;
  /** ID of the phase group this todo item belongs to. */
  phaseGroupId: string;
}

/** A single tool call within a phase group. */
export interface ToolCallEntry {
  /** Unique call identifier. */
  callId: string;
  /** Name of the tool invoked. */
  toolName: string;
  /** Truncated preview of tool input arguments. */
  inputPreview: string;
  /** Lifecycle status of this tool call. */
  status: "running" | "done" | "error";
  /** Completion summary. */
  summary?: string;
  /** Whether this tool call card is expanded in the UI. AGT-16: errors auto-expand. */
  expanded: boolean;
}

/** Lifecycle state of a phase group. */
export type PhaseState = "active" | "complete" | "error";

/** A group of related tool calls under a named phase. */
export interface PhaseGroup {
  /** Unique identifier. */
  id: string;
  /** Phase key (e.g. "plan", "act", "verify", "reflect", "research"). */
  phase: string;
  /** Human-readable display name (e.g. "Planning", "Research"). */
  displayName: string;
  /** Singular noun for tool count (e.g. "search", "edit"). */
  nounSingular: string;
  /** Plural noun for tool count (e.g. "searches", "edits"). */
  nounPlural: string;
  /** Current lifecycle state. */
  state: PhaseState;
  /** Tool calls belonging to this phase group. */
  toolCalls: ToolCallEntry[];
  /** Whether this phase group is expanded in the UI. */
  expanded: boolean;
}

// ---------------------------------------------------------------------------
// Checkpoints (AGT-07, AGT-08)
// ---------------------------------------------------------------------------

/** A per-turn checkpoint snapshot for rewind support. */
export interface Checkpoint {
  /** Unique checkpoint identifier. */
  id: string;
  /** Turn index this checkpoint was created at. */
  turnIndex: number;
  /** Message IDs captured in this checkpoint. */
  messageIds: string[];
  /** Artifact version IDs captured in this checkpoint. */
  artifactVersionIds: string[];
  /** Unix ms when this checkpoint was created. */
  createdAt: number;
}

// ---------------------------------------------------------------------------
// Cost (AGT-12)
// ---------------------------------------------------------------------------

/** Accumulated cost state for the cost ticker. */
export interface CostState {
  /** Total input tokens consumed. */
  inputTokens: number;
  /** Total output tokens consumed. */
  outputTokens: number;
  /** Total cost in USD. */
  costUsd: number;
  /** Number of agent steps completed. */
  steps: number;
  /** Elapsed seconds since agent started. */
  elapsedSeconds: number;
  /** Context window usage as percentage (0-100). */
  contextWindowPercent: number;
}

// ---------------------------------------------------------------------------
// Approval (AGT-11)
// ---------------------------------------------------------------------------

/** Permission tier for tool approval cascade. */
export type ApprovalTier = "auto" | "default" | "critical";

/** Decision options for an approval request. */
export type ApprovalDecision =
  | "allow"
  | "allow-session"
  | "always-allow"
  | "deny";

/** A pending approval request in the queue. */
export interface ApprovalRequest {
  /** Unique request identifier. */
  requestId: string;
  /** Name of the tool requesting approval. */
  toolName: string;
  /** Permission tier determining UI treatment. */
  tier: ApprovalTier;
  /** Human-readable description of what the tool wants to do. */
  description: string;
  /** Serialized tool arguments for review. */
  toolArgs?: string;
  /** Unix ms when this request was created. */
  createdAt: number;
  /** Unix ms deadline for critical tier (auto-reject after). */
  deadlineAt?: number;
}

// ---------------------------------------------------------------------------
// Spend cap (AGT-13)
// ---------------------------------------------------------------------------

/** Spend cap configuration for session cost limits. */
export interface SpendCapConfig {
  /** Whether spend cap enforcement is active. */
  enabled: boolean;
  /** Maximum spend in USD before action is taken. */
  capUsd: number;
  /** Optional fallback model ID for graceful downgrade. */
  fallbackModelId?: string;
}

// ---------------------------------------------------------------------------
// Phase display mapping
// ---------------------------------------------------------------------------

/** Display metadata for a phase name. */
export interface PhaseDisplayInfo {
  /** Human-readable phase name. */
  displayName: string;
  /** Singular noun for tool count. */
  nounSingular: string;
  /** Plural noun for tool count. */
  nounPlural: string;
  /** Lucide icon name. */
  icon: string;
}

/** Phase name to display metadata mapping. */
export const PHASE_DISPLAY_MAP: Record<string, PhaseDisplayInfo> = {
  plan: {
    displayName: "Planning",
    nounSingular: "step",
    nounPlural: "steps",
    icon: "Workflow",
  },
  act: {
    displayName: "Execution",
    nounSingular: "call",
    nounPlural: "calls",
    icon: "Zap",
  },
  verify: {
    displayName: "Verification",
    nounSingular: "test run",
    nounPlural: "test runs",
    icon: "FlaskConical",
  },
  reflect: {
    displayName: "Reflection",
    nounSingular: "step",
    nounPlural: "steps",
    icon: "Workflow",
  },
  research: {
    displayName: "Research",
    nounSingular: "search",
    nounPlural: "searches",
    icon: "Microscope",
  },
  implementation: {
    displayName: "Implementation",
    nounSingular: "edit",
    nounPlural: "edits",
    icon: "Code",
  },
  reading: {
    displayName: "Reading",
    nounSingular: "read",
    nounPlural: "reads",
    icon: "BookOpen",
  },
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Number of rotating hues for subagent pill colors. */
export const SUBAGENT_HUE_COUNT = 6;

/** Deadline duration for CRITICAL tier approval requests (5 minutes). */
export const CRITICAL_APPROVAL_DEADLINE_MS = 300_000;

/** Default model context window limit (Opus 4.7 = 200k tokens). */
export const DEFAULT_MODEL_CONTEXT_LIMIT = 200_000;

/** Maximum number of phase groups before overflow (T-10-04 mitigation). */
export const MAX_PHASE_GROUPS = 100;

/** Maximum tool calls per phase group before overflow (T-10-04 mitigation). */
export const MAX_TOOL_CALLS_PER_GROUP = 500;

/** Spend cap warning threshold (80% of cap). */
export const SPEND_CAP_WARNING_THRESHOLD = 0.8;
