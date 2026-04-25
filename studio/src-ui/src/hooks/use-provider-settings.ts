/**
 * Hook for managing BYOK provider settings: add/remove keys,
 * validate keys, and set endpoints.
 *
 * Wraps IPC commands (addProvider, removeProvider, validateProvider)
 * and manages per-provider loading + validation state. After each
 * mutation, refreshes the model store via listProviders.
 *
 * Security: API key state is cleared from React memory after a
 * successful save (T-05-12). Validation errors never contain key
 * material (T-05-07).
 */
import { useState, useCallback, useRef } from "react";
import { commands } from "../ipc/bindings";
import type { ProviderEntry, ValidationResult } from "../ipc/bindings";
import { useModelStore } from "../stores/model-store";
import type { ProviderConfig } from "../types/model";

// ---------------------------------------------------------------------------
// Validation state discriminated union
// ---------------------------------------------------------------------------

export type ValidationState =
  | { status: "idle" }
  | { status: "pending" }
  | { status: "success"; models: string[] }
  | { status: "failure"; error: string };

// ---------------------------------------------------------------------------
// Return type
// ---------------------------------------------------------------------------

export interface ProviderSettingsActions {
  /** Add/update a cloud provider's API key via keychain. */
  addKey: (providerId: string, apiKey: string) => Promise<boolean>;
  /** Remove a provider's key from keychain and deactivate. */
  removeKey: (providerId: string) => Promise<boolean>;
  /** Validate a provider's API key with a test call. */
  validateKey: (
    providerId: string,
    apiKey: string,
  ) => Promise<ValidationResult | null>;
  /** Set a local provider's endpoint URL. */
  setEndpoint: (providerId: string, endpoint: string) => Promise<boolean>;
  /** Per-provider loading state. */
  loading: Map<string, boolean>;
  /** Per-provider validation state. */
  validation: Map<string, ValidationState>;
  /** Reset validation state for a provider to idle. */
  resetValidation: (providerId: string) => void;
  /** All providers from IPC backend. */
  providers: ProviderEntry[];
  /** Refresh providers from backend. */
  refreshProviders: () => Promise<void>;
}

// ---------------------------------------------------------------------------
// Map ProviderEntry (IPC) -> ProviderConfig (store) for model-store sync
// ---------------------------------------------------------------------------

function toProviderConfig(entry: ProviderEntry): ProviderConfig {
  return {
    id: entry.id,
    name: entry.name,
    kind: entry.kind,
    status: entry.status,
    endpoint: entry.endpoint ?? undefined,
    models: entry.models.map((m) => ({
      id: m.id,
      name: m.name,
      descriptor: m.descriptor,
      providerId: entry.id,
      providerName: entry.name,
      costTier: m.cost_tier,
      contextWindow: m.context_window,
      supportsVision: m.supports_vision,
      supportsTools: m.supports_tools,
    })),
  };
}

// ---------------------------------------------------------------------------
// Hook implementation
// ---------------------------------------------------------------------------

export function useProviderSettings(): ProviderSettingsActions {
  const [loading, setLoading] = useState<Map<string, boolean>>(new Map());
  const [validation, setValidation] = useState<Map<string, ValidationState>>(
    new Map(),
  );
  const [providers, setProviders] = useState<ProviderEntry[]>([]);

  // Avoid stale closures in async callbacks
  const loadingRef = useRef(loading);
  loadingRef.current = loading;
  const validationRef = useRef(validation);
  validationRef.current = validation;

  // -------------------------------------------------------------------------
  // Loading state helpers
  // -------------------------------------------------------------------------

  const setProviderLoading = useCallback(
    (providerId: string, isLoading: boolean) => {
      setLoading((prev: Map<string, boolean>) => {
        const next = new Map(prev);
        next.set(providerId, isLoading);
        return next;
      });
    },
    [],
  );

  const setProviderValidation = useCallback(
    (providerId: string, state: ValidationState) => {
      setValidation((prev: Map<string, ValidationState>) => {
        const next = new Map(prev);
        next.set(providerId, state);
        return next;
      });
    },
    [],
  );

  // -------------------------------------------------------------------------
  // Refresh providers from backend + sync model store
  // -------------------------------------------------------------------------

  const refreshProviders = useCallback(async () => {
    const result = await commands.listProviders();
    if (result.status === "ok") {
      setProviders(result.data);
      // Sync model store with fresh provider data
      const configs = result.data.map(toProviderConfig);
      useModelStore.getState().setProviders(configs);
    }
  }, []);

  // -------------------------------------------------------------------------
  // Add key (cloud provider)
  // -------------------------------------------------------------------------

  const addKey = useCallback(
    async (providerId: string, apiKey: string): Promise<boolean> => {
      setProviderLoading(providerId, true);
      try {
        const result = await commands.addProvider(providerId, apiKey, null);
        if (result.status === "ok") {
          await refreshProviders();
          return true;
        }
        return false;
      } finally {
        setProviderLoading(providerId, false);
      }
    },
    [setProviderLoading, refreshProviders],
  );

  // -------------------------------------------------------------------------
  // Remove key
  // -------------------------------------------------------------------------

  const removeKey = useCallback(
    async (providerId: string): Promise<boolean> => {
      setProviderLoading(providerId, true);
      try {
        const result = await commands.removeProvider(providerId);
        if (result.status === "ok") {
          setProviderValidation(providerId, { status: "idle" });
          await refreshProviders();
          return true;
        }
        return false;
      } finally {
        setProviderLoading(providerId, false);
      }
    },
    [setProviderLoading, setProviderValidation, refreshProviders],
  );

  // -------------------------------------------------------------------------
  // Validate key
  // -------------------------------------------------------------------------

  const validateKey = useCallback(
    async (
      providerId: string,
      apiKey: string,
    ): Promise<ValidationResult | null> => {
      setProviderValidation(providerId, { status: "pending" });
      try {
        const result = await commands.validateProvider(providerId, apiKey);
        if (result.status === "ok") {
          const data = result.data;
          if (data.success) {
            setProviderValidation(providerId, {
              status: "success",
              models: data.models,
            });
          } else {
            setProviderValidation(providerId, {
              status: "failure",
              error: data.error ?? "Validation failed",
            });
          }
          return data;
        }
        setProviderValidation(providerId, {
          status: "failure",
          error: "Internal error during validation",
        });
        return null;
      } catch {
        setProviderValidation(providerId, {
          status: "failure",
          error: "Unexpected error during validation",
        });
        return null;
      }
    },
    [setProviderValidation],
  );

  // -------------------------------------------------------------------------
  // Set endpoint (local provider)
  // -------------------------------------------------------------------------

  const setEndpoint = useCallback(
    async (providerId: string, endpoint: string): Promise<boolean> => {
      setProviderLoading(providerId, true);
      try {
        const result = await commands.addProvider(providerId, null, endpoint);
        if (result.status === "ok") {
          await refreshProviders();
          return true;
        }
        return false;
      } finally {
        setProviderLoading(providerId, false);
      }
    },
    [setProviderLoading, refreshProviders],
  );

  // -------------------------------------------------------------------------
  // Reset validation
  // -------------------------------------------------------------------------

  const resetValidation = useCallback(
    (providerId: string) => {
      setProviderValidation(providerId, { status: "idle" });
    },
    [setProviderValidation],
  );

  return {
    addKey,
    removeKey,
    validateKey,
    setEndpoint,
    loading,
    validation,
    resetValidation,
    providers,
    refreshProviders,
  };
}
