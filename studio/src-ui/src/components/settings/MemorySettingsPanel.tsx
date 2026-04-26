/**
 * MemorySettingsPanel -- full Settings Memory panel with search, list,
 * pause toggle, reset, global toggle, and security banner.
 *
 * Per UI-SPEC Component 5 (MEM-S06):
 * - Header: "Project Memory" in 20px/600 --fg-primary
 * - Search: Input with Search icon, debounced 150ms
 * - List: virtualized rows via @tanstack/react-virtual (44px row height)
 * - Pause toggle, reset button, global memory toggle
 * - Empty state: "No memories yet" heading + description
 *
 * Security banner (MEM-S09):
 * - ShieldAlert icon + "Memory storage path cannot be overridden by project settings."
 * - Appears proactively on settings load when backend reports override_attempted
 *
 * Threat mitigations:
 * - T-09-01: Storage path read-only when override detected
 * - T-09-09: Virtualized rendering via @tanstack/react-virtual
 */
import { useState, useCallback, useRef, useMemo, useEffect } from "react";
import { Search, ShieldAlert } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Separator } from "@/components/ui/separator";
import { useVirtualizer } from "@tanstack/react-virtual";
import { MemoryRow } from "./MemoryRow";
import { GlobalMemoryToggle } from "./GlobalMemoryToggle";
import { useMemoryList } from "../../hooks/use-memory-list";
import { useMemoryStore } from "../../stores/memory-store";
import { useSessionStore } from "../../stores/session-store";

// ---------------------------------------------------------------------------
// Debounce helper
// ---------------------------------------------------------------------------

function useDebouncedCallback(
  callback: (value: string) => void,
  delayMs: number,
) {
  const timerRef = useRef<ReturnType<typeof setTimeout>>(undefined);

  return useCallback(
    (value: string) => {
      if (timerRef.current !== undefined) {
        clearTimeout(timerRef.current);
      }
      timerRef.current = setTimeout(() => {
        callback(value);
      }, delayMs);
    },
    [callback, delayMs],
  );
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function MemorySettingsPanel() {
  // Derive projectId from active session
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const sessions = useSessionStore((s) => s.sessions);
  const activeSession = useMemo(
    () => sessions.find((s) => s.id === activeSessionId),
    [sessions, activeSessionId],
  );
  const projectId = activeSession?.projectId ?? null;

  const {
    entries,
    loading,
    settings,
    securityWarning,
    deleteEntry,
    updateEntry,
  } = useMemoryList(projectId);

  const setSearchQuery = useMemoryStore((s) => s.setSearchQuery);

  // Local state for search input (debounced to store)
  const [searchInput, setSearchInput] = useState("");
  const debouncedSetSearch = useDebouncedCallback(setSearchQuery, 150);

  const handleSearchChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const value = e.target.value;
      setSearchInput(value);
      debouncedSetSearch(value);
    },
    [debouncedSetSearch],
  );

  // Pause toggle state (driven by settings.is_paused when available)
  const [isPaused, setIsPaused] = useState(false);
  useEffect(() => {
    if (settings?.is_paused !== undefined) {
      setIsPaused(settings.is_paused);
    }
  }, [settings?.is_paused]);

  const handleTogglePause = useCallback(
    async (checked: boolean) => {
      setIsPaused(checked);
      // Wire to backend when memoryUpdateSettings supports is_paused.
      // Currently memoryUpdateSettings(projectId, globalMemoryEnabled, storagePath, source)
      // does not include is_paused -- this is an optimistic UI update.
      // TODO: Wire pause toggle to backend when IPC supports is_paused parameter.
    },
    [],
  );

  // Global memory toggle
  const [globalEnabled, setGlobalEnabled] = useState(false);
  useEffect(() => {
    if (settings?.global_memory_enabled !== undefined) {
      setGlobalEnabled(settings.global_memory_enabled);
    }
  }, [settings?.global_memory_enabled]);

  const handleGlobalToggle = useCallback(
    async (enabled: boolean) => {
      setGlobalEnabled(enabled);
      if (projectId) {
        try {
          const { commands } = await import("../../ipc/bindings");
          await commands.memoryUpdateSettings(projectId, enabled, null, null);
        } catch {
          // Revert on failure
          setGlobalEnabled(!enabled);
        }
      }
    },
    [projectId],
  );

  // Reset confirmation state
  const [showResetConfirm, setShowResetConfirm] = useState(false);

  const handleResetAll = useCallback(async () => {
    // Delete all entries one by one (no bulk reset IPC exists)
    for (const entry of entries) {
      await deleteEntry(entry.id);
    }
    setShowResetConfirm(false);
  }, [entries, deleteEntry]);

  // -------------------------------------------------------------------------
  // Virtualized list
  // -------------------------------------------------------------------------

  const scrollParentRef = useRef<HTMLDivElement>(null);

  const virtualizer = useVirtualizer({
    count: entries.length,
    getScrollElement: () => scrollParentRef.current,
    estimateSize: () => 44,
    overscan: 5,
  });

  // -------------------------------------------------------------------------
  // Render
  // -------------------------------------------------------------------------

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Security banner (MEM-S09) */}
      {securityWarning && (
        <div
          className="flex items-center gap-[8px] px-[12px] py-[8px] rounded-md"
          style={{
            backgroundColor: "color-mix(in srgb, var(--color-error) 10%, transparent)",
          }}
        >
          <ShieldAlert
            size={16}
            strokeWidth={1.5}
            style={{ color: "var(--color-error)", flexShrink: 0 }}
          />
          <span
            style={{
              fontSize: "12px",
              fontWeight: 450,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-error)",
            }}
          >
            Memory storage path cannot be overridden by project settings.
          </span>
        </div>
      )}

      {/* Header row */}
      <div className="flex items-center justify-between">
        <h2
          style={{
            fontSize: "20px",
            fontWeight: 600,
            lineHeight: 1.3,
            letterSpacing: "-0.01em",
            color: "var(--color-fg-primary)",
            margin: 0,
          }}
        >
          Project Memory
        </h2>

        <div className="flex items-center gap-[12px]">
          {/* Pause toggle */}
          <div className="flex items-center gap-[8px]">
            <Switch
              checked={isPaused}
              onCheckedChange={(checked: boolean) => void handleTogglePause(checked)}
              aria-label="Pause memory for this project"
            />
            <span
              style={{
                fontSize: "13px",
                fontWeight: 450,
                lineHeight: 1.45,
                color: "var(--color-fg-primary)",
              }}
            >
              Pause memory for this project
            </span>
          </div>

          {/* Reset button */}
          {!showResetConfirm ? (
            <Button
              variant="destructive"
              size="sm"
              onClick={() => setShowResetConfirm(true)}
              disabled={entries.length === 0}
              style={{ fontSize: "13px", fontWeight: 600 }}
            >
              Reset project memory
            </Button>
          ) : null}
        </div>
      </div>

      {/* Reset confirmation (inline expansion, not modal) */}
      {showResetConfirm && (
        <div
          className="flex items-center justify-between px-[16px] py-[12px] rounded-md"
          style={{
            backgroundColor: "color-mix(in srgb, var(--color-error) 8%, transparent)",
            transition:
              "max-height 200ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        >
          <span
            style={{
              fontSize: "13px",
              fontWeight: 450,
              color: "var(--color-fg-primary)",
            }}
          >
            Reset all {entries.length} memories? This cannot be undone.
          </span>
          <div className="flex items-center gap-[8px]">
            <Button
              variant="destructive"
              size="sm"
              onClick={() => void handleResetAll()}
              style={{ fontSize: "13px", fontWeight: 600 }}
            >
              Reset all memories
            </Button>
            <button
              type="button"
              onClick={() => setShowResetConfirm(false)}
              style={{
                fontSize: "13px",
                fontWeight: 450,
                color: "var(--color-fg-secondary)",
                background: "none",
                border: "none",
                cursor: "pointer",
                padding: 0,
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {/* Search input */}
      <div className="relative">
        <Search
          size={16}
          strokeWidth={1.5}
          className="absolute left-[12px] top-1/2 -translate-y-1/2 pointer-events-none"
          style={{ color: "var(--color-fg-secondary)" }}
        />
        <Input
          type="text"
          placeholder="Search memory..."
          value={searchInput}
          onChange={handleSearchChange}
          className="bg-[var(--color-bg-raised)] border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)]"
          style={{
            height: "44px",
            paddingLeft: "36px",
            fontSize: "13px",
          }}
        />
      </div>

      {/* Memory list or empty state */}
      {loading ? (
        <div
          className="flex items-center justify-center"
          style={{
            height: "120px",
            color: "var(--color-fg-tertiary)",
            fontSize: "13px",
          }}
        >
          Loading memories...
        </div>
      ) : entries.length === 0 ? (
        /* Empty state */
        <div
          className="flex flex-col items-center justify-center text-center py-[48px]"
          style={{ gap: "12px" }}
        >
          <h3
            style={{
              fontSize: "28px",
              fontWeight: 600,
              lineHeight: 1.2,
              letterSpacing: "-0.02em",
              color: "var(--color-fg-primary)",
              margin: 0,
            }}
          >
            No memories yet
          </h3>
          <p
            style={{
              fontSize: "15px",
              fontWeight: 400,
              lineHeight: 1.55,
              color: "var(--color-fg-secondary)",
              margin: 0,
              maxWidth: "400px",
            }}
          >
            Helios will automatically save preferences and context from your
            conversations.
          </p>
        </div>
      ) : (
        /* Virtualized memory list (T-09-09 mitigation) */
        <ScrollArea style={{ maxHeight: "400px" }}>
          <div
            ref={scrollParentRef}
            style={{ maxHeight: "400px", overflow: "auto" }}
          >
            <div
              style={{
                height: `${String(virtualizer.getTotalSize())}px`,
                width: "100%",
                position: "relative",
              }}
            >
              {virtualizer.getVirtualItems().map((virtualRow) => {
                const entry = entries[virtualRow.index];
                if (!entry) return null;
                return (
                  <div
                    key={entry.id}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      transform: `translateY(${String(virtualRow.start)}px)`,
                    }}
                  >
                    <MemoryRow
                      entry={entry}
                      onDelete={(id: string) => void deleteEntry(id)}
                      onUpdate={(id: string, content: string) =>
                        void updateEntry(id, content)
                      }
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </ScrollArea>
      )}

      {/* Separator + Global memory toggle */}
      <Separator className="bg-[var(--color-border-subtle)]" />
      <GlobalMemoryToggle
        enabled={globalEnabled}
        onToggle={(enabled: boolean) => void handleGlobalToggle(enabled)}
      />
    </div>
  );
}
