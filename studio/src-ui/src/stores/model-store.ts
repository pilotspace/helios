/**
 * Zustand store for model selection and provider management.
 *
 * Manages the BYOK model system state:
 * - Provider registry with available models
 * - Model selection (auto vs explicit)
 * - Per-session default model
 * - Per-message model overrides
 *
 * Priority chain for getEffectiveModel():
 *   1. Per-message override (if messageId provided and override exists)
 *   2. Session default (if sessionDefaultModelId is set)
 *   3. Auto-selection based on task complexity (default: "general")
 *
 * Follows the same Zustand pattern as session-store.ts and composer-store.ts.
 * All mutations produce new object references for correct React re-renders.
 */
import { create } from "zustand";
import type {
  ModelInfo,
  ProviderConfig,
  ModelSelection,
} from "../types/model";
import { selectAutoModel, groupModelsByProvider } from "../types/model";

interface ModelState {
  /** Configured providers with their available models. */
  providers: ProviderConfig[];
  /** Flat list of all models across all providers (derived from providers). */
  availableModels: ModelInfo[];
  /** Current selection mode: auto or explicit with a specific modelId. */
  selection: ModelSelection;
  /** Per-session default model ID (persists across messages in a session). */
  sessionDefaultModelId: string | null;
  /** Per-message model overrides: messageId -> modelId. */
  messageOverrides: Record<string, string>;

  // -- Actions --

  /** Replace the provider list and rebuild the flat availableModels list. */
  setProviders(providers: ProviderConfig[]): void;
  /** Set the selection mode (auto or explicit). */
  setSelection(sel: ModelSelection): void;
  /** Set the per-session default model by ID. Pass null to clear. */
  setSessionDefault(modelId: string | null): void;
  /** Record a model override for a specific message. */
  setMessageOverride(messageId: string, modelId: string): void;
  /** Clear the per-session default model (shorthand for setSessionDefault(null)). */
  clearSessionDefault(): void;

  // -- Derived --

  /**
   * Get the effective model for a message or the session.
   *
   * Priority: per-message override > session default > auto-selection.
   * When no messageId is provided, skips per-message lookup.
   * Auto-selection defaults to "general" complexity.
   */
  getEffectiveModel(messageId?: string): ModelInfo | null;
  /** Get a display label for the current selection state. */
  getDisplayLabel(): string;
  /** Get available models grouped by provider ID. */
  getGroupedModels(): Record<string, ModelInfo[]>;
  /** Look up the model for a specific message override. Returns null if no override. */
  getMessageModel(messageId: string): ModelInfo | null;
  /** Whether the model picker dropdown is open (shared state for Cmd+P). */
  pickerOpen: boolean;
  /** Toggle the model picker dropdown open/closed. */
  togglePicker(): void;
  /** Set the model picker open state directly. */
  setPickerOpen(open: boolean): void;
}

export const useModelStore = create<ModelState>()((set, get) => ({
  providers: [],
  availableModels: [],
  selection: { mode: "auto" },
  sessionDefaultModelId: null,
  messageOverrides: {},
  pickerOpen: false,

  setProviders(providers) {
    // Flatten all models from all providers into a single list
    const availableModels = providers.flatMap((p) => p.models);
    set({ providers: [...providers], availableModels });
  },

  setSelection(sel) {
    set({ selection: sel });
  },

  setSessionDefault(modelId) {
    set({ sessionDefaultModelId: modelId });
  },

  setMessageOverride(messageId, modelId) {
    set((state) => ({
      messageOverrides: { ...state.messageOverrides, [messageId]: modelId },
    }));
  },

  clearSessionDefault() {
    set({ sessionDefaultModelId: null });
  },

  getEffectiveModel(messageId) {
    const state = get();

    // Priority 1: per-message override
    if (messageId !== undefined) {
      const overrideModelId = state.messageOverrides[messageId];
      if (overrideModelId !== undefined) {
        const model = state.availableModels.find(
          (m) => m.id === overrideModelId,
        );
        if (model !== undefined) return model;
      }
    }

    // Priority 2: explicit picker selection
    // The picker dropdown writes to state.selection via setSelection.
    // This must beat the session default and auto-fallback so a click
    // in the dropdown actually changes which model gets sent.
    const sel = state.selection;
    if (sel.mode === "explicit") {
      const model = state.availableModels.find((m) => m.id === sel.modelId);
      if (model !== undefined) return model;
    }

    // Priority 3: session default
    if (state.sessionDefaultModelId !== null) {
      const model = state.availableModels.find(
        (m) => m.id === state.sessionDefaultModelId,
      );
      if (model !== undefined) return model;
    }

    // Priority 4: auto-selection (default complexity: "general")
    return selectAutoModel("general", state.availableModels);
  },

  getDisplayLabel() {
    const { selection, availableModels } = get();
    if (selection.mode === "auto") return "Auto";

    // Explicit mode: find model name (narrowed via discriminated union)
    const model = availableModels.find(
      (m) => m.id === selection.modelId,
    );
    return model?.name ?? "Unknown";
  },

  getGroupedModels() {
    return groupModelsByProvider(get().availableModels);
  },

  getMessageModel(messageId) {
    const state = get();
    const modelId = state.messageOverrides[messageId];
    if (modelId === undefined) return null;
    return state.availableModels.find((m) => m.id === modelId) ?? null;
  },

  togglePicker() {
    set((s) => ({ pickerOpen: !s.pickerOpen }));
  },

  setPickerOpen(open) {
    set({ pickerOpen: open });
  },
}));
