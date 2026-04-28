/**
 * useModelPicker -- fetches provider data via IPC, maps IPC types to
 * frontend model types, and hydrates the model store.
 *
 * # IPC type mapping
 *
 * The Tauri Specta-generated types use snake_case fields (e.g. `cost_tier`,
 * `context_window`) while the frontend `ModelInfo` / `ProviderConfig` types
 * use camelCase. This hook owns the transform so no other module needs to
 * know about the wire format.
 *
 * # Stale-while-revalidate
 *
 * On mount and on window focus, refetches providers via `commands.listProviders()`.
 * Only `active` providers are forwarded to the store -- unconfigured/disabled/error
 * providers are filtered out so the dropdown doesn't show empty groups.
 *
 * @module
 */
import { useEffect, useCallback, useState, useRef } from "react";
import { commands, events } from "@/ipc/bindings";
import type {
  ProviderEntry,
  ModelInfo as IpcModelInfo,
} from "@/ipc/bindings";
import type { ProviderConfig, ModelInfo } from "@/types/model";
import { useModelStore } from "@/stores/model-store";

// ---------------------------------------------------------------------------
// IPC -> Frontend type mappers
// ---------------------------------------------------------------------------

/** Map a single IPC ModelInfo (snake_case) to the frontend ModelInfo (camelCase). */
function mapModel(m: IpcModelInfo, providerId: string, providerName: string): ModelInfo {
  return {
    id: m.id,
    name: m.name,
    descriptor: m.descriptor,
    providerId,
    providerName,
    costTier: m.cost_tier,
    contextWindow: m.context_window,
    supportsVision: m.supports_vision,
    supportsTools: m.supports_tools,
  };
}

/** Map a ProviderEntry from IPC to the frontend ProviderConfig shape. */
function mapProviderEntry(entry: ProviderEntry): ProviderConfig {
  return {
    id: entry.id,
    name: entry.name,
    kind: entry.kind,
    status: entry.status,
    endpoint: entry.endpoint ?? undefined,
    models: entry.models.map((m) => mapModel(m, entry.id, entry.name)),
  };
}

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------

export interface UseModelPickerReturn {
  /** Mapped providers (active only). */
  providers: ProviderConfig[];
  /** Flat list of all available models (from active providers). */
  models: ModelInfo[];
  /** Whether the initial fetch is in progress. */
  loading: boolean;
  /** Error message from the last fetch attempt, if any. */
  error: string | null;
  /** Manually trigger a refetch. */
  refresh: () => Promise<void>;
}

export function useModelPicker(): UseModelPickerReturn {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const mountedRef = useRef(true);

  const setProviders = useModelStore((s) => s.setProviders);
  const providers = useModelStore((s) => s.providers);
  const models = useModelStore((s) => s.availableModels);

  const fetchProviders = useCallback(async () => {
    try {
      setLoading(true);
      setError(null);

      const result = await commands.listProviders();

      if (!mountedRef.current) return;

      if (result.status === "ok") {
        // Filter to active providers only -- unconfigured/disabled providers
        // would show empty model groups in the dropdown.
        const activeEntries = result.data.filter(
          (entry) => entry.status === "active",
        );
        const mapped = activeEntries.map(mapProviderEntry);
        setProviders(mapped);
      } else {
        setError(String(result.error));
      }
    } catch (err) {
      if (!mountedRef.current) return;
      setError(err instanceof Error ? err.message : "Failed to fetch providers");
    } finally {
      if (mountedRef.current) {
        setLoading(false);
      }
    }
  }, [setProviders]);

  // Initial fetch on mount
  useEffect(() => {
    mountedRef.current = true;
    void fetchProviders();
    return () => {
      mountedRef.current = false;
    };
  }, [fetchProviders]);

  // Stale-while-revalidate: refetch on window focus
  useEffect(() => {
    const handleFocus = () => {
      void fetchProviders();
    };
    window.addEventListener("focus", handleFocus);
    return () => {
      window.removeEventListener("focus", handleFocus);
    };
  }, [fetchProviders]);

  // Listen for backend ProvidersChanged event (e.g., after env-var auto-detection)
  useEffect(() => {
    let unlisten: (() => void) | undefined;

    const setup = async () => {
      try {
        unlisten = await events.studioEvent.listen((event) => {
          if (event.payload.type === "providers_changed") {
            void fetchProviders();
          }
        });
      } catch {
        // Events not available (e.g., running in browser without Tauri)
      }
    };

    void setup();

    return () => {
      unlisten?.();
    };
  }, [fetchProviders]);

  return {
    providers,
    models,
    loading,
    error,
    refresh: fetchProviders,
  };
}
