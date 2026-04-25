/**
 * Model type contracts for Phase 5 BYOK model provider system.
 *
 * Defines the type hierarchy for model metadata, provider configuration,
 * auto-selection logic, and cost tier rendering. All downstream UI plans
 * (05-05 ModelPicker, 05-06 SettingsPanel, 05-07 ErrorHandling) build
 * against these stable types.
 *
 * Pure types and functions only -- no runtime dependencies, no side effects.
 */

// ---------------------------------------------------------------------------
// Cost tier
// ---------------------------------------------------------------------------

/** Runtime constant for CostTier values. Type is derived from this. */
export const COST_TIERS = ["light", "medium", "heavy"] as const;

/** Cost tier classification for model pricing/capability. */
export type CostTier = (typeof COST_TIERS)[number];

// ---------------------------------------------------------------------------
// Provider kind and status
// ---------------------------------------------------------------------------

/** Whether the provider is a cloud API or a local inference server. */
export type ProviderKind = "cloud" | "local";

/** Current operational status of a configured provider. */
export type ProviderStatus = "active" | "error" | "disabled" | "unconfigured";

// ---------------------------------------------------------------------------
// Task complexity (auto-selection input)
// ---------------------------------------------------------------------------

/** Complexity classification for auto-selection routing. */
export type TaskComplexity = "light" | "general" | "heavy";

// ---------------------------------------------------------------------------
// Model metadata
// ---------------------------------------------------------------------------

/** Metadata for a single model available via a provider. */
export interface ModelInfo {
  /** Unique model identifier (e.g. "claude-sonnet-4-20250514"). */
  id: string;
  /** Human-readable display name (e.g. "Claude Sonnet 4"). */
  name: string;
  /** Short capability descriptor (e.g. "Balanced speed and intelligence"). */
  descriptor: string;
  /** Provider this model belongs to (e.g. "anthropic"). */
  providerId: string;
  /** Provider display name (e.g. "Anthropic"). */
  providerName: string;
  /** Cost/capability tier for badge rendering. */
  costTier: CostTier;
  /** Maximum context window in tokens. */
  contextWindow: number;
  /** Whether the model supports vision/image inputs. */
  supportsVision: boolean;
  /** Whether the model supports tool/function calling. */
  supportsTools: boolean;
}

// ---------------------------------------------------------------------------
// Provider configuration
// ---------------------------------------------------------------------------

/** Configuration for a single model provider (cloud or local). */
export interface ProviderConfig {
  /** Unique provider identifier (e.g. "anthropic"). */
  id: string;
  /** Human-readable provider name (e.g. "Anthropic"). */
  name: string;
  /** Whether this is a cloud API or local inference server. */
  kind: ProviderKind;
  /** Current operational status. */
  status: ProviderStatus;
  /** Endpoint URL for local providers (optional for cloud). */
  endpoint?: string;
  /** Models available through this provider. */
  models: ModelInfo[];
}

// ---------------------------------------------------------------------------
// Model selection discriminated union
// ---------------------------------------------------------------------------

/**
 * How the user has chosen their model:
 * - "auto": system picks based on task complexity
 * - "explicit": user has manually selected a specific model
 */
export type ModelSelection =
  | { mode: "auto" }
  | { mode: "explicit"; modelId: string };

// ---------------------------------------------------------------------------
// Auto-selection result
// ---------------------------------------------------------------------------

/** Result of the auto-selection algorithm. */
export interface AutoSelection {
  /** The complexity class that drove the selection. */
  taskComplexity: TaskComplexity;
  /** The model that was selected. */
  selectedModel: ModelInfo;
}

// ---------------------------------------------------------------------------
// Pure functions
// ---------------------------------------------------------------------------

/**
 * Return a visual glyph for the cost tier badge.
 *
 * - light: open circle (low cost/capability)
 * - medium: half-filled circle
 * - heavy: filled circle (high cost/capability)
 */
export function costTierGlyph(tier: CostTier): string {
  switch (tier) {
    case "light":
      return "○"; // ○
    case "medium":
      return "◐"; // ◐
    case "heavy":
      return "●"; // ●
  }
}

/**
 * Return an accessible label string for the cost tier (for aria-label).
 */
export function costTierLabel(tier: CostTier): string {
  return tier;
}

/**
 * Auto-select a model based on task complexity.
 *
 * Mapping:
 * - "light"   -> model whose name contains "haiku" (case-insensitive)
 * - "general" -> model whose name contains "sonnet" (case-insensitive)
 * - "heavy"   -> model whose name contains "opus" (case-insensitive)
 *
 * If no matching model is found, falls back to the first available model.
 * Returns null if the available models list is empty.
 */
export function selectAutoModel(
  complexity: TaskComplexity,
  availableModels: ModelInfo[],
): ModelInfo | null {
  if (availableModels.length === 0) return null;

  const patternMap: Record<TaskComplexity, string> = {
    light: "haiku",
    general: "sonnet",
    heavy: "opus",
  };

  const pattern = patternMap[complexity];
  const match = availableModels.find((m) =>
    m.name.toLowerCase().includes(pattern),
  );

  // Fallback to first available model if no pattern match
  return match ?? availableModels[0] ?? null;
}

/**
 * Group an array of ModelInfo by their providerId.
 *
 * Returns a Record keyed by providerId, with values being arrays
 * of ModelInfo belonging to that provider. Preserves input order
 * within each group.
 */
export function groupModelsByProvider(
  models: ModelInfo[],
): Record<string, ModelInfo[]> {
  const result: Record<string, ModelInfo[]> = {};

  for (const model of models) {
    const existing = result[model.providerId];
    if (existing !== undefined) {
      existing.push(model);
    } else {
      result[model.providerId] = [model];
    }
  }

  return result;
}
