/**
 * TDD tests for model type contracts, auto-selection logic, and Zustand model store.
 *
 * RED gate: all tests here MUST fail before implementation exists.
 * Tests exercise:
 *   - Pure function contracts (selectAutoModel, costTierGlyph, groupModelsByProvider)
 *   - CostTier runtime values via COST_TIERS constant
 *   - ModelSelection discriminated union narrowing
 *   - Zustand model store mutations and derived state
 */
import { describe, it, expect, beforeEach } from "vitest";
import {
  type ModelInfo,
  type ProviderConfig,
  type CostTier,
  type TaskComplexity,
  type ModelSelection,
  type AutoSelection,
  COST_TIERS,
  selectAutoModel,
  costTierGlyph,
  costTierLabel,
  groupModelsByProvider,
} from "../../types/model";
import { useModelStore } from "../model-store";

// ---------------------------------------------------------------------------
// Test fixtures
// ---------------------------------------------------------------------------

/** Helper to create a ModelInfo with sensible defaults. */
function makeModel(overrides: Partial<ModelInfo> = {}): ModelInfo {
  return {
    id: "test-model-1",
    name: "Test Model",
    descriptor: "A test model",
    providerId: "test-provider",
    providerName: "Test Provider",
    costTier: "medium",
    contextWindow: 200000,
    supportsVision: true,
    supportsTools: true,
    ...overrides,
  };
}

/** Anthropic model fixtures matching real-world model names. */
const SONNET = makeModel({
  id: "claude-sonnet-4-20250514",
  name: "Claude Sonnet 4",
  descriptor: "Balanced speed and intelligence",
  providerId: "anthropic",
  providerName: "Anthropic",
  costTier: "medium",
});

const HAIKU = makeModel({
  id: "claude-haiku-4-20250514",
  name: "Claude Haiku 4",
  descriptor: "Fast and lightweight",
  providerId: "anthropic",
  providerName: "Anthropic",
  costTier: "light",
});

const OPUS = makeModel({
  id: "claude-opus-4-20250514",
  name: "Claude Opus 4",
  descriptor: "Most capable",
  providerId: "anthropic",
  providerName: "Anthropic",
  costTier: "heavy",
});

const GPT4 = makeModel({
  id: "gpt-4o",
  name: "GPT-4o",
  descriptor: "OpenAI multimodal",
  providerId: "openai",
  providerName: "OpenAI",
  costTier: "heavy",
});

const ALL_MODELS: ModelInfo[] = [SONNET, HAIKU, OPUS, GPT4];

function makeProvider(overrides: Partial<ProviderConfig> = {}): ProviderConfig {
  return {
    id: "test-provider",
    name: "Test Provider",
    kind: "cloud",
    status: "active",
    models: [],
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// Task 1: Pure function tests — type contracts and auto-selection
// ---------------------------------------------------------------------------

describe("CostTier runtime values", () => {
  it("Test 5: COST_TIERS has exactly 3 values: light, medium, heavy", () => {
    expect(COST_TIERS).toEqual(["light", "medium", "heavy"]);
    expect(COST_TIERS).toHaveLength(3);
  });
});

describe("costTierGlyph", () => {
  it("Test 6a: costTierGlyph('light') returns circle outline", () => {
    expect(costTierGlyph("light")).toBe("○"); // ○
  });

  it("Test 6b: costTierGlyph('medium') returns half-filled circle", () => {
    expect(costTierGlyph("medium")).toBe("◐"); // ◐
  });

  it("Test 6c: costTierGlyph('heavy') returns filled circle", () => {
    expect(costTierGlyph("heavy")).toBe("●"); // ●
  });
});

describe("costTierLabel", () => {
  it("returns the tier name as an aria-label string", () => {
    expect(costTierLabel("light")).toBe("light");
    expect(costTierLabel("medium")).toBe("medium");
    expect(costTierLabel("heavy")).toBe("heavy");
  });
});

describe("selectAutoModel", () => {
  it("Test 1: general complexity returns a model with 'sonnet' in name", () => {
    const result = selectAutoModel("general", ALL_MODELS);
    expect(result).not.toBeNull();
    expect(result!.name.toLowerCase()).toContain("sonnet");
  });

  it("Test 2: light complexity returns a model with 'haiku' in name", () => {
    const result = selectAutoModel("light", ALL_MODELS);
    expect(result).not.toBeNull();
    expect(result!.name.toLowerCase()).toContain("haiku");
  });

  it("Test 3: heavy complexity returns a model with 'opus' in name", () => {
    const result = selectAutoModel("heavy", ALL_MODELS);
    expect(result).not.toBeNull();
    expect(result!.name.toLowerCase()).toContain("opus");
  });

  it("Test 4: falls back to first available model when no Anthropic models", () => {
    const nonAnthropicModels = [GPT4];
    const result = selectAutoModel("general", nonAnthropicModels);
    expect(result).not.toBeNull();
    expect(result!.id).toBe("gpt-4o");
  });

  it("returns null for empty model list", () => {
    const result = selectAutoModel("general", []);
    expect(result).toBeNull();
  });
});

describe("groupModelsByProvider", () => {
  it("Test 7: groups ModelInfo[] into Record<string, ModelInfo[]> by providerId", () => {
    const grouped = groupModelsByProvider(ALL_MODELS);
    expect(Object.keys(grouped)).toHaveLength(2);
    expect(grouped["anthropic"]).toHaveLength(3);
    expect(grouped["openai"]).toHaveLength(1);
    expect(grouped["anthropic"]![0]!.providerId).toBe("anthropic");
    expect(grouped["openai"]![0]!.id).toBe("gpt-4o");
  });

  it("returns empty object for empty input", () => {
    const grouped = groupModelsByProvider([]);
    expect(Object.keys(grouped)).toHaveLength(0);
  });
});

describe("ModelSelection discriminated union", () => {
  it("Test 8: can construct and narrow auto mode", () => {
    const sel: ModelSelection = { mode: "auto" };
    expect(sel.mode).toBe("auto");

    if (sel.mode === "auto") {
      // In auto mode, no modelId property should exist
      expect("modelId" in sel).toBe(false);
    }
  });

  it("Test 8b: can construct and narrow explicit mode", () => {
    const sel: ModelSelection = { mode: "explicit", modelId: "claude-sonnet-4-20250514" };
    expect(sel.mode).toBe("explicit");

    if (sel.mode === "explicit") {
      expect(sel.modelId).toBe("claude-sonnet-4-20250514");
    }
  });
});

// ---------------------------------------------------------------------------
// Task 2: Zustand model store tests
// ---------------------------------------------------------------------------

describe("useModelStore", () => {
  beforeEach(() => {
    // Reset store between tests
    useModelStore.setState({
      providers: [],
      availableModels: [],
      selection: { mode: "auto" },
      sessionDefaultModelId: null,
      messageOverrides: {},
    });
  });

  it("Test 9: initial state has auto selection, empty providers, null sessionDefault", () => {
    const state = useModelStore.getState();
    expect(state.selection).toEqual({ mode: "auto" });
    expect(state.providers).toEqual([]);
    expect(state.sessionDefaultModelId).toBeNull();
    expect(state.availableModels).toEqual([]);
    expect(state.messageOverrides).toEqual({});
  });

  it("Test 10: setProviders updates providers and rebuilds availableModels flat list", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU, OPUS],
    });
    const openai = makeProvider({
      id: "openai",
      name: "OpenAI",
      models: [GPT4],
    });

    useModelStore.getState().setProviders([anthropic, openai]);

    const state = useModelStore.getState();
    expect(state.providers).toHaveLength(2);
    expect(state.availableModels).toHaveLength(4);
    expect(state.availableModels.map((m) => m.id)).toEqual([
      "claude-sonnet-4-20250514",
      "claude-haiku-4-20250514",
      "claude-opus-4-20250514",
      "gpt-4o",
    ]);
  });

  it("Test 11: setSessionDefault sets sessionDefaultModelId; getEffectiveModel returns it", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU, OPUS],
    });
    useModelStore.getState().setProviders([anthropic]);
    useModelStore.getState().setSessionDefault("claude-haiku-4-20250514");

    const state = useModelStore.getState();
    expect(state.sessionDefaultModelId).toBe("claude-haiku-4-20250514");

    const effective = state.getEffectiveModel();
    expect(effective).not.toBeNull();
    expect(effective!.id).toBe("claude-haiku-4-20250514");
  });

  it("Test 12: clearSessionDefault resets to null; getEffectiveModel returns auto-selected", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU, OPUS],
    });
    useModelStore.getState().setProviders([anthropic]);
    useModelStore.getState().setSessionDefault("claude-haiku-4-20250514");
    useModelStore.getState().clearSessionDefault();

    const state = useModelStore.getState();
    expect(state.sessionDefaultModelId).toBeNull();

    // With mode "auto" and no session default, should auto-select
    // Default complexity is "general" -> sonnet
    const effective = state.getEffectiveModel();
    expect(effective).not.toBeNull();
    expect(effective!.name.toLowerCase()).toContain("sonnet");
  });

  it("Test 13: setMessageOverride records override; getMessageModel returns it", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU, OPUS],
    });
    useModelStore.getState().setProviders([anthropic]);
    useModelStore.getState().setMessageOverride("msg-1", "claude-opus-4-20250514");

    const state = useModelStore.getState();
    expect(state.messageOverrides["msg-1"]).toBe("claude-opus-4-20250514");

    const model = state.getMessageModel("msg-1");
    expect(model).not.toBeNull();
    expect(model!.id).toBe("claude-opus-4-20250514");
  });

  it("Test 14: setSelection switches from auto to explicit", () => {
    useModelStore.getState().setSelection({ mode: "explicit", modelId: "gpt-4o" });

    const state = useModelStore.getState();
    expect(state.selection).toEqual({ mode: "explicit", modelId: "gpt-4o" });
  });

  it("Test 15: getEffectiveModel priority: per-message > session default > auto", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU, OPUS],
    });
    const openai = makeProvider({
      id: "openai",
      name: "OpenAI",
      models: [GPT4],
    });
    useModelStore.getState().setProviders([anthropic, openai]);

    // Set session default to Haiku
    useModelStore.getState().setSessionDefault("claude-haiku-4-20250514");
    // Set per-message override to GPT-4o for msg-1
    useModelStore.getState().setMessageOverride("msg-1", "gpt-4o");

    const state = useModelStore.getState();

    // per-message override wins for msg-1
    const forMsg1 = state.getEffectiveModel("msg-1");
    expect(forMsg1).not.toBeNull();
    expect(forMsg1!.id).toBe("gpt-4o");

    // session default wins when no per-message override
    const forGeneral = state.getEffectiveModel();
    expect(forGeneral).not.toBeNull();
    expect(forGeneral!.id).toBe("claude-haiku-4-20250514");

    // Clear session default -> auto selection returns sonnet
    useModelStore.getState().clearSessionDefault();
    const autoResult = useModelStore.getState().getEffectiveModel();
    expect(autoResult).not.toBeNull();
    expect(autoResult!.name.toLowerCase()).toContain("sonnet");
  });

  it("Test 16: getDisplayLabel returns 'Auto' for auto mode, model name for explicit", () => {
    // Default is auto mode
    expect(useModelStore.getState().getDisplayLabel()).toBe("Auto");

    // Switch to explicit
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET],
    });
    useModelStore.getState().setProviders([anthropic]);
    useModelStore.getState().setSelection({
      mode: "explicit",
      modelId: "claude-sonnet-4-20250514",
    });
    expect(useModelStore.getState().getDisplayLabel()).toBe("Claude Sonnet 4");
  });

  it("getGroupedModels returns models grouped by provider", () => {
    const anthropic = makeProvider({
      id: "anthropic",
      name: "Anthropic",
      models: [SONNET, HAIKU],
    });
    const openai = makeProvider({
      id: "openai",
      name: "OpenAI",
      models: [GPT4],
    });
    useModelStore.getState().setProviders([anthropic, openai]);

    const grouped = useModelStore.getState().getGroupedModels();
    expect(Object.keys(grouped)).toHaveLength(2);
    expect(grouped["anthropic"]).toHaveLength(2);
    expect(grouped["openai"]).toHaveLength(1);
  });

  it("getMessageModel returns null for unknown message ID", () => {
    const result = useModelStore.getState().getMessageModel("nonexistent");
    expect(result).toBeNull();
  });
});
