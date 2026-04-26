/**
 * useMemoryList -- data-fetching hook for the Settings Memory panel.
 *
 * Fetches memory entries and settings via IPC, manages CRUD operations,
 * and exposes the security warning state driven by backend's
 * `override_attempted` flag (MEM-S09 proactive enforcement).
 *
 * The hook reads entries into the Zustand memory store for reactive
 * filtering, and returns the filtered or full list depending on
 * search query presence.
 *
 * Security banner (MEM-S09): The `securityWarning` boolean is set from
 * `MemorySettingsResponse.override_attempted` on settings load. The
 * backend records this flag when a project config calls
 * `set_storage_path` with `SettingsSource::Project`. The banner shows
 * immediately on settings load -- no need to wait for a user action.
 */
import { useEffect, useCallback, useState } from "react";
import { useMemoryStore } from "../stores/memory-store";
import type { MemorySettingsResponse } from "../ipc/bindings";
import type { MemoryEntry } from "../types/memory";

// ---------------------------------------------------------------------------
// Return type
// ---------------------------------------------------------------------------

export interface MemoryListResult {
  /** Filtered or full entries list (depends on search query). */
  entries: MemoryEntry[];
  /** Whether the initial data fetch is in progress. */
  loading: boolean;
  /** Memory settings from the backend (null before first load). */
  settings: MemorySettingsResponse | null;
  /** True when backend reports a project-config storage path override attempt. */
  securityWarning: boolean;
  /** Delete a memory entry by ID (IPC + store sync). */
  deleteEntry: (entryId: string) => Promise<void>;
  /** Update a memory entry's content (IPC + store sync). */
  updateEntry: (entryId: string, content: string) => Promise<void>;
  /** Re-fetch entries and settings from backend. */
  refresh: () => Promise<void>;
}

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------

export function useMemoryList(projectId: string | null): MemoryListResult {
  const [loading, setLoading] = useState(false);
  const [settings, setSettings] = useState<MemorySettingsResponse | null>(null);
  // securityWarning is set proactively from the override_attempted flag in
  // MemorySettingsResponse (Plan 04 Option A). The backend records the attempt
  // when a project config calls set_storage_path with SettingsSource::Project.
  // On settings load this flag is read and the banner shown immediately --
  // no need to wait for a user-triggered write attempt (MEM-S09).
  const [securityWarning, setSecurityWarning] = useState(false);
  const entries = useMemoryStore((s) => s.entries);
  const filteredEntries = useMemoryStore((s) => s.getFilteredEntries());
  const searchQuery = useMemoryStore((s) => s.searchQuery);

  const loadEntries = useCallback(async () => {
    if (!projectId) return;
    setLoading(true);
    try {
      const { commands } = await import("../ipc/bindings");
      const listResult = await commands.memoryList(projectId);
      if (listResult.status === "ok") {
        useMemoryStore.getState().loadEntries(listResult.data as unknown as MemoryEntry[]);
      }
      const settingsResult = await commands.memoryGetSettings(projectId);
      if (settingsResult.status === "ok") {
        setSettings(settingsResult.data);
        // Drive the security banner from the backend-reported override_attempted
        // flag. This covers the case where a project config already attempted
        // a redirect before the user opened Settings.
        setSecurityWarning(settingsResult.data.override_attempted);
      }
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void loadEntries();
  }, [loadEntries]);

  const deleteEntry = useCallback(
    async (entryId: string) => {
      const { commands } = await import("../ipc/bindings");
      const result = await commands.memoryDelete(entryId);
      if (result.status === "ok") {
        useMemoryStore.getState().removeEntry(entryId);
      }
    },
    [],
  );

  const updateEntry = useCallback(
    async (entryId: string, content: string) => {
      const { commands } = await import("../ipc/bindings");
      const result = await commands.memoryUpdate(entryId, content);
      if (result.status === "ok") {
        useMemoryStore.getState().updateEntry(entryId, content);
      }
    },
    [],
  );

  return {
    entries: searchQuery ? filteredEntries : entries,
    loading,
    settings,
    securityWarning,
    deleteEntry,
    updateEntry,
    refresh: loadEntries,
  };
}
