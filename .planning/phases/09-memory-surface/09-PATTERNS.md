# Phase 9: Memory Surface - Pattern Map

**Mapped:** 2026-04-26
**Files analyzed:** 26 (new/modified)
**Analogs found:** 20 / 26

---

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|-------------------|------|-----------|----------------|---------------|
| `studio/src-tauri/src/services/memory.rs` | service | CRUD | `studio/src-tauri/src/app_state.rs` `ArtifactManager` | exact |
| `studio/src-tauri/src/ipc/memory.rs` | controller | request-response | `studio/src-tauri/src/ipc/artifact.rs` | exact |
| `studio/src-tauri/src/ipc/mod.rs` (modify) | config | — | `studio/src-tauri/src/ipc/mod.rs` | exact |
| `studio/src-tauri/src/app_state.rs` (modify) | config | — | `studio/src-tauri/src/app_state.rs` | exact |
| `studio/src-tauri/src/services/mod.rs` (modify) | config | — | `studio/src-tauri/src/services/mod.rs` | exact |
| `studio/src-tauri/src/events/mod.rs` (modify) | model | event-driven | `studio/src-tauri/src/events/mod.rs` | exact |
| `studio/src-tauri/src/events/bridge.rs` (modify) | utility | transform | `studio/src-tauri/src/events/bridge.rs` | exact |
| `studio/src-tauri/src/lib.rs` (modify) | config | — | `studio/src-tauri/src/lib.rs` | exact |
| `studio/src-ui/src/stores/memory-store.ts` | store | event-driven | `studio/src-ui/src/stores/session-store.ts` | role-match |
| `studio/src-ui/src/stores/session-store.ts` (modify) | store | — | `studio/src-ui/src/stores/session-store.ts` | exact |
| `studio/src-ui/src/hooks/use-memory-list.ts` | hook | request-response | `studio/src-ui/src/hooks/use-provider-settings.ts` | role-match |
| `studio/src-ui/src/hooks/use-memory-search.ts` | hook | request-response | `studio/src-ui/src/hooks/use-provider-settings.ts` | role-match |
| `studio/src-ui/src/hooks/use-incognito.ts` | hook | event-driven | `studio/src-ui/src/hooks/use-event-stream.ts` | partial-match |
| `studio/src-ui/src/hooks/use-citation.ts` | hook | event-driven | `studio/src-ui/src/hooks/use-event-stream.ts` | partial-match |
| `studio/src-ui/src/hooks/use-event-stream.ts` (modify) | hook | event-driven | `studio/src-ui/src/hooks/use-event-stream.ts` | exact |
| `studio/src-ui/src/lib/memory-toast.ts` | utility | request-response | `studio/src-ui/src/lib/utils.ts` | partial-match |
| `studio/src-ui/src/components/chat/CitationChip.tsx` | component | request-response | none (new composition) | no-analog |
| `studio/src-ui/src/components/chat/CitationExpansionPanel.tsx` | component | request-response | `studio/src-ui/src/components/ui/popover.tsx` (substrate) | no-analog |
| `studio/src-ui/src/components/chat/MessageBubble.tsx` (modify) | component | — | `studio/src-ui/src/components/chat/MessageBubble.tsx` | exact |
| `studio/src-ui/src/components/chat/Composer.tsx` (modify) | component | — | `studio/src-ui/src/components/chat/Composer.tsx` | exact |
| `studio/src-ui/src/components/chat/MentionMenu.tsx` (modify) | component | request-response | `studio/src-ui/src/components/chat/MentionMenu.tsx` | exact |
| `studio/src-ui/src/components/settings/MemorySettingsPanel.tsx` | component | CRUD | `studio/src-ui/src/components/settings/ModelProviders.tsx` | role-match |
| `studio/src-ui/src/components/settings/MemoryRow.tsx` | component | CRUD | `studio/src-ui/src/components/sidebar/DeleteConfirmation.tsx` | role-match |
| `studio/src-ui/src/components/settings/GlobalMemoryToggle.tsx` | component | request-response | `studio/src-ui/src/components/settings/ProviderRow.tsx` | partial-match |
| `studio/src-ui/src/components/memory/BiTemporalTooltip.tsx` | component | request-response | `studio/src-ui/src/components/ui/tooltip.tsx` (substrate) | no-analog |
| `studio/src-ui/src/ipc/bindings.ts` (modify) | config | — | `studio/src-ui/src/ipc/bindings.ts` | exact |

---

## Pattern Assignments

### `studio/src-tauri/src/services/memory.rs` (service, CRUD)

**Analog:** `studio/src-tauri/src/app_state.rs` — `ArtifactManager` struct (lines 154-194)

**CRITICAL NOTE:** `MemoryService` is Studio-local (in `studio/src-tauri/src/services/`). Do NOT add a workspace crate. CONTEXT "Mock-First for Studio v1" places this here. The real Lunaris adapter is a future milestone.

**Service struct pattern** (`app_state.rs` lines 154-188):
```rust
/// Artifact manager wrapping a shared [`ArtifactPort`] implementation.
///
/// Default construction uses [`InMemoryArtifactStore`]. Phase 9 swaps
/// to `LunarisArtifactStore` without changing any consumer code.
pub struct ArtifactManager {
    port: Arc<dyn helios_tools_artifact::ArtifactPort>,
}

impl ArtifactManager {
    pub fn new() -> Self {
        Self {
            port: Arc::new(helios_tools_artifact::InMemoryArtifactStore::new()),
        }
    }

    /// Clone the `Arc<dyn ArtifactPort>` for use outside a lock guard.
    ///
    /// This is the preferred pattern to avoid holding an `RwLock` guard
    /// across `.await` points (clippy `await_holding_lock = "deny"`).
    pub fn arc_port(&self) -> Arc<dyn helios_tools_artifact::ArtifactPort> {
        Arc::clone(&self.port)
    }
}
```

**MemoryService shape to build** (contract from CONTEXT §Backend Approach):
```rust
/// In-memory entry: { id, content, summary, project_id, source,
///   valid_time, transaction_time, superseded_at }
/// Uses HashMap for fast lookup by id; BTreeMap secondary for time ordering.
pub struct MemoryService {
    entries: HashMap<String, MemoryEntry>,
    // BTreeMap<(project_id, valid_time_ms) → id> for project-scoped recall
    by_project_time: BTreeMap<(String, i64), String>,
}
```

**Storage pattern** — `MemoryService` does NOT wrap a trait object at this phase (no `Arc<dyn MemoryPort>`). It holds the `HashMap` directly (like `SessionManager`). This keeps the mock-first design simple while keeping field naming Lunaris-compatible for Phase 9+ drop-in.

**Error handling** — return `Result<T, String>` from all methods, matching IPC expectations from `artifact.rs`.

**Test pattern** (`app_state.rs` lines 290-435):
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_service_list_empty_initially() { ... }

    #[test]
    fn test_memory_service_store_and_recall() { ... }

    #[test]
    fn test_memory_service_delete_returns_entry() { ... }
}
```

---

### `studio/src-tauri/src/ipc/memory.rs` (controller, request-response)

**Analog:** `studio/src-tauri/src/ipc/artifact.rs` (entire file)

**Inner-fn split pattern** (`artifact.rs` lines 156-194):
```rust
// ---------------------------------------------------------------------------
// Inner logic (testable without Tauri State)
// ---------------------------------------------------------------------------

async fn artifact_get_inner(
    port: Arc<dyn ArtifactPort>,
    artifact_id: String,
) -> Result<ArtifactResponse, String> {
    let parsed_id = artifact_id
        .parse::<helios_tools_artifact::ArtifactId>()
        .map_err(|e| format!("Invalid artifact ID: {e}"))?;
    // ...
    Ok(ArtifactResponse { ... })
}

// ---------------------------------------------------------------------------
// Tauri IPC commands
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn artifact_get(
    artifact_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<ArtifactResponse, String> {
    // Pattern: extract Arc, drop RwLock guard, THEN await
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()  // clones Arc, drops guard here
    };
    artifact_get_inner(port, artifact_id).await
}
```

**Lock guard drop pattern** — this is the canonical anti-`await_holding_lock` pattern. Every IPC command that calls an `async` inner function MUST extract its data from the lock first, drop the guard in an inner scope block `{}`, then await. Copy verbatim.

**IPC commands to implement** (from CONTEXT §Backend Approach):
- `memory_list` — list all entries for a project_id
- `memory_search` — search by content substring
- `memory_delete` — delete by id
- `memory_update` — edit content of an existing entry
- `memory_toggle_incognito` — set session incognito flag
- `memory_get_settings` — read global toggle + storage path
- `memory_update_settings` — update global toggle (blocked for project-committed configs per MEM-S09)

**Security guard pattern for `memory_update_settings`** (`artifact.rs` T-08-02 lines 252-260):
```rust
// Only "user" is accepted from the IPC bridge.
let author = match created_by.as_str() {
    "user" => CreatedBy::User,
    other => {
        return Err(format!(
            "Invalid created_by value '{other}': IPC updates must use created_by: \"user\""
        ));
    },
};
```
Apply same guard: if `source == "project"` attempts to set `autoMemoryDirectory`, return `Err("Memory storage path cannot be overridden by project settings.")`.

**Test pattern** (`artifact.rs` lines 576-1049):
```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn test_service() -> MemoryService { MemoryService::new() }

    #[tokio::test]
    async fn test_memory_list_returns_entries() { ... }

    #[tokio::test]
    async fn test_memory_delete_removes_entry() { ... }

    #[tokio::test]
    async fn test_memory_update_settings_blocks_project_override() { ... }
}
```

---

### `studio/src-tauri/src/events/mod.rs` (modify — add new variants)

**File:** `studio/src-tauri/src/events/mod.rs`

**BREAKING CHANGE:** `StudioEvent::Recalled` schema must change. Current (lines 116-121):
```rust
Recalled {
    hits: u32,
    budget_used: u32,
},
```

Required (CONTEXT MEM-S03):
```rust
Recalled {
    hits: Vec<CitationHit>,
    budget_used: u32,
},
```

Where `CitationHit` is:
```rust
#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct CitationHit {
    pub source_title: String,
    pub snippet: String,
    pub hlc_timestamp: String,   // ISO-8601 string representation
    pub relevance_score: f32,
}
```

**New variant** — `MemoryWritten` (no existing variant; template from `SessionTitled` lines 157-163):
```rust
/// A session title was auto-generated (CHAT-14).
SessionTitled {
    /// Session identifier.
    session_id: String,
    /// The auto-generated title.
    title: String,
},
```

Apply same pattern:
```rust
/// A memory entry was written (MEM-S05 — fires toast).
MemoryWritten {
    /// AI-generated summary of the saved memory, max 48 chars.
    summary: String,
    /// Opaque entry id (for Undo via memory_delete).
    entry_id: String,
},
```

**Serde format** — match existing `#[serde(tag = "type", rename_all = "snake_case")]` on the enum. `MemoryWritten` will serialize as `{"type":"memory_written","summary":"...","entry_id":"..."}`.

**Update round-trip test** (lines 198-316) — add both new variants to the `variants` vec and update the `assert_eq!(variants.len(), ...)` count.

---

### `studio/src-tauri/src/events/bridge.rs` (modify)

**File:** `studio/src-tauri/src/events/bridge.rs`

**BREAKING:** update the `AgentEvent::Recalled` arm (lines 79-84):
```rust
AgentEvent::Recalled {
    hits, budget_used, ..
} => Some(StudioEvent::Recalled {
    hits: *hits,          // was u32 scalar
    budget_used: *budget_used,
}),
```

After schema change, `hits` becomes `Vec<CitationHit>`. The bridge must map from `helios_core::event::RecalledHit` to `StudioEvent`'s `CitationHit`. Pattern from the existing `AssistantMessage` arm (lines 44-59) — iterate `.content` blocks and transform.

**New arm** for `AgentEvent::MemoryWritten` — copy arm structure from `AgentEvent::SessionFinished` (lines 99-103):
```rust
AgentEvent::SessionFinished { usage } => Some(StudioEvent::CostUpdate {
    input_tokens: usage.prompt_tokens,
    output_tokens: usage.completion_tokens,
    cost_usd: 0.0,
    steps: 0,
}),
```

---

### `studio/src-ui/src/stores/memory-store.ts` (store, event-driven)

**Analog:** `studio/src-ui/src/stores/session-store.ts`

**Zustand store pattern** (`session-store.ts` lines 1-253):
```typescript
import { create } from "zustand";

interface MemoryState {
  entries: MemoryEntry[];
  isLoading: boolean;
  searchQuery: string;

  // Mutations — all produce new object references (no in-place mutation)
  setEntries(entries: MemoryEntry[]): void;
  addEntry(entry: MemoryEntry): void;
  removeEntry(id: string): void;
  updateEntry(id: string, content: string): void;
  setSearchQuery(query: string): void;
  clearEntries(): void;
}

export const useMemoryStore = create<MemoryState>()((set, get) => ({
  entries: [],
  isLoading: false,
  searchQuery: "",

  setEntries(entries) {
    set({ entries });
  },

  removeEntry(id) {
    set((state) => ({
      entries: state.entries.filter((e) => e.id !== id),
    }));
  },
  // ...
}));
```

**No-op guard pattern** (`session-store.ts` lines 130-133, T-04-01):
```typescript
removeSession(id) {
  set((state) => {
    const exists = state.sessions.some((s) => s.id === id);
    if (!exists) return state;  // no-op if not found
    // ...
  });
},
```

**MemoryEntry type** (from CONTEXT):
```typescript
export interface MemoryEntry {
  id: string;
  content: string;
  summary: string;
  project_id: string;
  source: string;
  valid_time: string;        // ISO-8601
  transaction_time: string;  // ISO-8601
  superseded_at: string | null;
}
```

**CitationHit type** (from CONTEXT MEM-S03):
```typescript
export interface CitationHit {
  source_title: string;
  snippet: string;
  hlc_timestamp: string;
  relevance_score: number;
}
```

Memory-store also holds the last citation hits array (set by `use-event-stream` on `recalled` events):
```typescript
interface MemoryState {
  // ...
  citationHitsByMessageId: Record<string, CitationHit[]>;
  setCitationHits(messageId: string, hits: CitationHit[]): void;
}
```

**Test pattern** (`stores/__tests__/session-store.test.ts` pattern — vitest with `describe/it/expect`).

---

### `studio/src-ui/src/stores/session-store.ts` (modify — add incognito flag)

**File:** `studio/src-ui/src/stores/session-store.ts`

Add to the existing `SessionState` interface (after line 110):
```typescript
/** Whether the current session is in incognito mode. */
isIncognito: boolean;
/** Toggle incognito mode for the active session. */
setIncognito(value: boolean): void;
```

Add to the `create` body:
```typescript
isIncognito: false,
setIncognito(value) {
  set({ isIncognito: value });
},
```

**State belongs in session-store, not memory-store** — per CONTEXT MEM-S02: "State lives in session-store (not memory-store) — scoped to active session lifetime."

---

### `studio/src-ui/src/hooks/use-event-stream.ts` (modify — add recalled/memory_written handlers)

**File:** `studio/src-ui/src/hooks/use-event-stream.ts`

**Current default branch** (lines 141-147) swallows `recalled`:
```typescript
default: {
  // Other events (tool_dispatch, tool_result, recalled, etc.) not
  // consumed by the chat pipeline in Phase 3.
  break;
}
```

**Replace** with explicit `recalled` and `memory_written` cases (pattern from `artifact_created` arm lines 127-129):
```typescript
case "artifact_created": {
  useArtifactStore.getState().handleArtifactCreated(event);
  break;
}
```

New arms:
```typescript
case "recalled": {
  // event.hits: CitationHit[], event.budget_used: number
  const activeId = useStreamStore.getState().activeMessageId;
  if (activeId && event.hits.length > 0) {
    useMemoryStore.getState().setCitationHits(activeId, event.hits);
  }
  break;
}

case "memory_written": {
  // event.summary: string, event.entry_id: string
  showMemoryWrittenToast(event.summary, event.entry_id);
  break;
}
```

`showMemoryWrittenToast` is imported from `../../lib/memory-toast`.

---

### `studio/src-ui/src/lib/memory-toast.ts` (utility, request-response)

**Analog:** `studio/src-ui/src/lib/utils.ts` (utility module pattern — exports named functions, no default export)

Uses `sonner` `toast.custom()` (CONTEXT §Specific Ideas). The existing `components/ui/sonner.tsx` shows the Toaster wrapper — this helper calls `toast` directly.

**Pattern:**
```typescript
import { toast } from "sonner";

/**
 * Fire the memory-write toast per MEM-S05.
 * 4px accent left-border, Undo + Manage actions, 6s auto-dismiss.
 */
export function showMemoryWrittenToast(summary: string, entryId: string): void {
  toast.custom(
    (id) => (
      <MemoryWrittenToast
        toastId={id}
        summary={summary}
        entryId={entryId}
        onUndo={() => handleUndo(entryId, id)}
        onManage={() => handleManage(id)}
      />
    ),
    { duration: 6000 },
  );
}
```

The internal `MemoryWrittenToast` JSX element is a local React component in the same file — not exported. Keep public API to `showMemoryWrittenToast` only.

---

### `studio/src-ui/src/hooks/use-memory-list.ts` (hook, request-response)

**Analog:** `studio/src-ui/src/hooks/use-provider-settings.ts` (lines 1-60)

**Pattern — IPC call wrapper with loading state:**
```typescript
import { useState, useCallback, useRef } from "react";
import { commands } from "../ipc/bindings";
import { useMemoryStore } from "../stores/memory-store";

export interface MemoryListActions {
  load: (projectId: string) => Promise<void>;
  deleteEntry: (id: string) => Promise<boolean>;
  updateEntry: (id: string, content: string) => Promise<boolean>;
  loading: boolean;
}

export function useMemoryList(): MemoryListActions {
  const [loading, setLoading] = useState(false);

  const load = useCallback(async (projectId: string) => {
    setLoading(true);
    try {
      const result = await commands.memoryList(projectId);
      if (result.status === "ok") {
        useMemoryStore.getState().setEntries(result.data);
      }
    } finally {
      setLoading(false);
    }
  }, []);
  // ...
}
```

**IPC call pattern** (`use-provider-settings.ts` lines 60+):
```typescript
const result = await commands.listProviders();
if (result.status === "ok") {
  // update store
}
```

---

### `studio/src-ui/src/hooks/use-incognito.ts` (hook, event-driven)

**Analog:** `studio/src-ui/src/hooks/use-event-stream.ts` (partial match — IPC call + store update pattern)

```typescript
import { useCallback } from "react";
import { commands } from "../ipc/bindings";
import { useSessionStore } from "../stores/session-store";

export function useIncognito() {
  const isIncognito = useSessionStore((s) => s.isIncognito);

  const toggle = useCallback(async () => {
    const next = !useSessionStore.getState().isIncognito;
    try {
      const result = await commands.memoryToggleIncognito(next);
      if (result.status === "ok") {
        useSessionStore.getState().setIncognito(next);
      }
    } catch {
      // IPC failure: no state change
    }
  }, []);

  return { isIncognito, toggle };
}
```

---

### `studio/src-ui/src/hooks/use-citation.ts` (hook, event-driven)

**Analog:** `studio/src-ui/src/hooks/use-event-stream.ts` (partial — reads store slice per message)

```typescript
import { useMemoryStore } from "../stores/memory-store";
import type { CitationHit } from "../stores/memory-store";

/**
 * Returns citation hits for a specific message ID.
 * Used by MessageBubble to decide whether to render a CitationChip.
 */
export function useCitation(messageId: string): CitationHit[] {
  return useMemoryStore((s) => s.citationHitsByMessageId[messageId] ?? []);
}
```

---

### `studio/src-ui/src/components/chat/MessageBubble.tsx` (modify)

**File:** `studio/src-ui/src/components/chat/MessageBubble.tsx`

**Insertion point:** in `AssistantBubble` (lines 110-203), after the branch navigation block (line 196-200):

```tsx
{/* Citation chip — 8px below reply when memory was used (MEM-S03) */}
{citations.length > 0 && (
  <div className="mt-[8px]">
    <CitationChip hits={citations} messageId={message.id} />
  </div>
)}
```

`citations` comes from `useCitation(message.id)` imported from `../../hooks/use-citation`.

**Import addition** at the top of the file:
```typescript
import { useCitation } from "../../hooks/use-citation";
import { CitationChip } from "./CitationChip";
```

---

### `studio/src-ui/src/components/chat/Composer.tsx` (modify)

**File:** `studio/src-ui/src/components/chat/Composer.tsx`

**Incognito visual treatment** (MEM-S02). Read `isIncognito` from session-store:
```typescript
import { useSessionStore } from "../../stores/session-store";
// ...
const isIncognito = useSessionStore((s) => s.isIncognito);
```

**Conditional border + tint on composer wrapper** (style pattern from existing wrapper in Composer.tsx):
```tsx
<div
  ref={composerWrapperRef}
  style={{
    border: isIncognito
      ? "1px solid var(--color-border-strong)"
      : "1px solid var(--color-border-subtle)",
    background: isIncognito ? "var(--color-incognito-tint)" : undefined,
    transition: "border-color 150ms, background-color 150ms",
  }}
>
```

**Ghost icon + label** inserted beside the `@` region (left inside composer), visible only when `isIncognito`:
```tsx
{isIncognito && (
  <div className="flex items-center gap-[4px]" style={{ opacity: 1, transition: "opacity 120ms" }}>
    <Ghost className="w-[16px] h-[16px]" style={{ color: "var(--color-fg-secondary)" }} />
    <span className="text-[12px] font-[450]" style={{ color: "var(--color-fg-secondary)" }}>
      Incognito
    </span>
  </div>
)}
```

---

### `studio/src-ui/src/components/chat/MentionMenu.tsx` (modify — extend @artifact for memory recall)

**File:** `studio/src-ui/src/components/chat/MentionMenu.tsx`

The `memory` category is already in `MENTION_CATEGORIES` (line 72) and uses `MOCK_ITEMS.memory` mock data (lines 93-95). Phase 9 replaces the mock with a real IPC call via `commands.memorySearch(query, projectId)`.

**Pattern to follow** — copy the `artifacts` category fetch pattern (lines 152-183):
```typescript
useEffect(() => {
  if (selectedCategory !== "artifacts") return;
  let cancelled = false;
  setArtifactLoading(true);
  void (async () => {
    try {
      const { commands } = await import("../../ipc/bindings");
      const { useSessionStore } = await import("../../stores/session-store");
      const sessionId = useSessionStore.getState().activeSessionId;
      if (!sessionId || cancelled) { setArtifactLoading(false); return; }
      const result = await commands.artifactList(sessionId);
      if (cancelled) return;
      if (result.status === "ok") {
        setArtifactItems(result.data.slice(0, MAX_ARTIFACT_RESULTS));
      }
    } catch {
    } finally {
      if (!cancelled) setArtifactLoading(false);
    }
  })();
  return () => { cancelled = true; };
}, [selectedCategory]);
```

Apply same pattern for `memory` category with `commands.memorySearch(query, projectId)` — debounce 150ms (CONTEXT MEM-S07). Use a separate `memoryItems` state and `memoryLoading` flag.

**@artifact picker** (MEM-S07) is a direct trigger path in MentionMenu via `initialCategory="artifacts"`. Phase 9 extends this with `initialCategory="memory"` support for `@artifact:[title]` style triggers.

---

### `studio/src-ui/src/components/settings/MemorySettingsPanel.tsx` (component, CRUD)

**Analog:** `studio/src-ui/src/components/settings/ModelProviders.tsx`

**Section structure pattern** (`ModelProviders.tsx` lines 40-80):
```tsx
export function ModelProviders() {
  const { providers, loading, ... } = useProviderSettings();

  useEffect(() => {
    void refreshProviders();
  }, [refreshProviders]);

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Section heading */}
      <h2 style={{ fontSize: "20px", fontWeight: 600, ... }}>
        Model Providers
      </h2>

      {/* Empty state */}
      {!anyConfigured && providers.length > 0 && (
        <EmptyState ... />
      )}

      {/* Populated state */}
      ...
    </div>
  );
}
```

**MemorySettingsPanel structure:**
```tsx
export function MemorySettingsPanel() {
  const { entries, loading, load, deleteEntry, updateEntry } = useMemoryList();
  const projectId = useSessionStore((s) => s.activeSessionId);

  useEffect(() => {
    if (projectId) void load(projectId);
  }, [projectId, load]);

  const isEmpty = entries.length === 0 && !loading;

  return (
    <div className="flex flex-col gap-[var(--spacing-xl)]">
      <h2 style={{ fontSize: "20px", fontWeight: 600, ... }}>
        Project Memory
      </h2>

      {/* Search */}
      <Input ... />

      {/* Empty state */}
      {isEmpty && <MemoryEmptyState />}

      {/* Virtualized list */}
      {!isEmpty && (
        <MemoryList entries={entries} ... />
      )}

      {/* Global toggle section */}
      <GlobalMemoryToggle />

      {/* Reset project memory */}
      <ResetProjectMemory projectId={projectId} />
    </div>
  );
}
```

**Virtualized list** — use `@tanstack/react-virtual` (already in deps, referenced in CONTEXT §Specific Ideas). Copy pattern from `SessionList.tsx` if it uses virtualization, or follow tanstack docs.

---

### `studio/src-ui/src/components/settings/MemoryRow.tsx` (component, CRUD)

**Analog:** `studio/src-ui/src/components/sidebar/DeleteConfirmation.tsx`

**Inline delete confirmation pattern** (entire `DeleteConfirmation.tsx`):
```tsx
export function DeleteConfirmation({ sessionId, onConfirm, onCancel }) {
  const deleteButtonRef = useRef<HTMLButtonElement>(null);

  // Auto-focus Delete button on mount for keyboard accessibility
  useEffect(() => {
    deleteButtonRef.current?.focus();
  }, []);

  const handleDelete = useCallback(async () => {
    try {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.deleteSession(sessionId);
      if (result.status === "ok") {
        useSessionStore.getState().removeSession(sessionId);
        onConfirm(sessionId);
      } else {
        onCancel();
      }
    } catch {
      onCancel();
    }
  }, [sessionId, onConfirm, onCancel]);
```

**MemoryRow uses the same pattern** for inline delete:
- Row default: text + hidden `Trash2` icon
- Row hover: `Trash2` icon appears (opacity 0→1, 120ms)
- Click Trash2: replace row content with "Delete this memory?" + Delete (red) + Cancel
- Delete click: `commands.memoryDelete(id)` → `useMemoryStore.getState().removeEntry(id)`
- Cancel: restore row to default

**Inline edit pattern** — clicking row text converts to `Textarea`:
```tsx
const [editing, setEditing] = useState(false);
const [draft, setDraft] = useState(entry.content);

// Save on blur or Enter; cancel on Escape
const handleKeyDown = (e: KeyboardEvent) => {
  if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    void handleSave();
  }
  if (e.key === "Escape") {
    setDraft(entry.content);
    setEditing(false);
  }
};
```

---

### `studio/src-ui/src/components/memory/BiTemporalTooltip.tsx` (component, request-response)

**No direct role-analog.** Substrate: `studio/src-ui/src/components/ui/tooltip.tsx`

**Radix Tooltip substrate** (`tooltip.tsx` lines 1-57):
```tsx
import { Tooltip as TooltipPrimitive } from "radix-ui";

function TooltipContent({ className, sideOffset = 0, children, ...props }) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Content
        sideOffset={sideOffset}
        className={cn("z-50 ...", className)}
        {...props}
      >
        {children}
        <TooltipPrimitive.Arrow ... />
      </TooltipPrimitive.Content>
    </TooltipPrimitive.Portal>
  );
}
```

**BiTemporalTooltip wraps the shadcn primitive** with Phase 9-specific 3-row content:
```tsx
import { Tooltip, TooltipTrigger, TooltipContent } from "../ui/tooltip";

interface BiTemporalTooltipProps {
  validTime: string;
  transactionTime: string;
  supersededAt: string | null;
  children: React.ReactNode;  // the trigger element (metadata date span)
}

export function BiTemporalTooltip({ validTime, transactionTime, supersededAt, children }) {
  return (
    <Tooltip delayDuration={150}>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent
        style={{
          background: "var(--color-bg-raised)",
          border: "1px solid var(--color-border-subtle)",
          borderRadius: "8px",
          padding: "12px",
          minWidth: "224px",
          maxWidth: "320px",
        }}
      >
        {/* 3-row layout: When it happened / When recorded / Superseded */}
        ...
      </TooltipContent>
    </Tooltip>
  );
}
```

---

### `studio/src-ui/src/components/chat/CitationChip.tsx` (component, request-response)

**No direct role-analog.** New composition.

**Closest structural reference:** `studio/src-ui/src/components/chat/AutoBadge.tsx` and `studio/src-ui/src/components/chat/CircuitBreakerPill.tsx` — both are small inline status chips that live below or within the assistant bubble.

**Key spec from UI-SPEC §2:**
- Container: `inline-flex`, 28px height, `--bg-raised` bg, 1px `--border-subtle`, 8px radius, `--accent-weak` on hover
- Fade-in 200ms with 4px upward translate via `cubic-bezier(0.22, 1, 0.36, 1)`
- Click opens `CitationExpansionPanel` (Radix Popover anchored below)

```tsx
export function CitationChip({ hits, messageId }: CitationChipProps) {
  const [open, setOpen] = useState(false);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          className="inline-flex items-center gap-[4px] animate-in"
          style={{
            height: "28px",
            background: open ? "var(--color-accent-weak)" : "var(--color-bg-raised)",
            border: "1px solid var(--color-border-subtle)",
            borderRadius: "8px",
            padding: "0 8px",
            cursor: "pointer",
          }}
        >
          <RotateCcw className="w-[12px] h-[12px]" style={{ color: "var(--color-fg-secondary)" }} />
          <span className="text-[12px] font-[450]" style={{ color: "var(--color-fg-secondary)" }}>
            Referencing {hits.length} item{hits.length !== 1 ? "s" : ""}
            {hits[0] && ` · ${hits[0].source_title}`}
            {hits[1] && ` · ${hits[1].source_title}`}
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent ...>
        <CitationExpansionPanel hits={hits} onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  );
}
```

---

### `studio/src-ui/src/components/chat/CitationExpansionPanel.tsx` (component, request-response)

**No direct role-analog.** Substrate: `studio/src-ui/src/components/ui/popover.tsx` (already used by MentionMenu).

**Pattern from MentionMenu PopoverContent** (lines 257-265):
```tsx
<PopoverContent
  side="top"
  align="start"
  sideOffset={8}
  onOpenAutoFocus={(e) => e.preventDefault()}
  onInteractOutside={handleClose}
  className="w-[420px] max-h-[280px] p-0 shadow-[0_8px_32px_rgba(0,0,0,0.4)]"
  style={{
    background: "var(--color-bg-raised)",
    border: "1px solid var(--color-border-subtle)",
    borderRadius: "var(--radius-md)",
  }}
>
```

**CitationExpansionPanel spec** (UI-SPEC §3): 480px max-width, `--bg-panel`, 12px radius, 16px padding, items rows with source quote + "View source →" link.

---

### `studio/src-ui/src/components/settings/GlobalMemoryToggle.tsx` (component, request-response)

**Analog:** `studio/src-ui/src/components/settings/ProviderRow.tsx` (toggle + label pattern)

Pattern: shadcn `Switch` + label text. On toggle change: `commands.memoryUpdateSettings({ globalEnabled: !current })`. Warning text below when enabled (as per UI-SPEC §8).

---

## Shared Patterns

### Lock guard drop before await (Rust IPC)

**Source:** `studio/src-tauri/src/ipc/artifact.rs` lines 449-458
**Apply to:** All `ipc/memory.rs` IPC commands
```rust
pub async fn artifact_get(
    artifact_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<ArtifactResponse, String> {
    let port = {
        let mgr = state.artifacts.read().await;
        mgr.arc_port()  // clone Arc, guard dropped here at end of block
    };
    artifact_get_inner(port, artifact_id).await
}
```

### AppState field registration (Rust)

**Source:** `studio/src-tauri/src/app_state.rs` lines 249-281
**Apply to:** `app_state.rs` (add `memory` field)
```rust
pub struct AppState {
    pub sessions: Arc<RwLock<SessionManager>>,
    pub artifacts: Arc<RwLock<ArtifactManager>>,
    // ... existing fields ...
    /// Memory service (mock-first; Lunaris-backed in a future milestone).
    pub memory: Arc<RwLock<MemoryService>>,
}
```

### IPC module registration (Rust)

**Source:** `studio/src-tauri/src/ipc/mod.rs`
**Apply to:** `ipc/mod.rs` (add `pub mod memory;`)

### Command registration (Rust lib.rs)

**Source:** `studio/src-tauri/src/lib.rs` — command handler array
**Apply to:** `lib.rs` — add all 7 memory_* commands to the `invoke_handler!` macro and Specta export list.

### Zustand store immutability (Frontend)

**Source:** `studio/src-ui/src/stores/session-store.ts` lines 120-170
**Apply to:** `memory-store.ts`
All mutations produce new object references:
```typescript
set((state) => ({
  entries: state.entries.filter((e) => e.id !== id),
}));
```
Never mutate in-place: `state.entries.push(...)` is WRONG.

### IPC result discriminated union check (Frontend)

**Source:** `studio/src-ui/src/components/sidebar/DeleteConfirmation.tsx` lines 46-60
**Apply to:** All hooks and component IPC calls
```typescript
const result = await commands.deleteSession(sessionId);
if (result.status === "ok") {
  // success path
} else {
  // error: result.error contains message
  onCancel();
}
```

### Design token usage (Frontend)

**Source:** `studio/src-ui/src/components/chat/MessageBubble.tsx` (all inline styles)
**Apply to:** All Phase 9 components
Always use CSS variable tokens: `var(--color-fg-secondary)`, `var(--color-bg-raised)`, `var(--color-border-subtle)`, etc. Never hardcode hex values. Spacing via `var(--spacing-xs/sm/md/lg)`.

### Lazy IPC import (Frontend)

**Source:** `studio/src-ui/src/hooks/use-event-stream.ts` lines 203-204
**Apply to:** All hooks that call IPC commands
```typescript
const { commands } = await import("../ipc/bindings");
```
Dynamic import avoids circular dependency and tree-shaking concerns.

### Cancellable async effect (Frontend)

**Source:** `studio/src-ui/src/components/chat/MentionMenu.tsx` lines 153-183
**Apply to:** `use-memory-search.ts`, `use-memory-list.ts`, memory IPC effects
```typescript
useEffect(() => {
  let cancelled = false;
  void (async () => {
    try {
      const result = await commands.someIpcCall(...);
      if (cancelled) return;
      // apply result
    } catch {
      // handle error
    }
  })();
  return () => { cancelled = true; };
}, [dep]);
```

---

## No Analog Found

Files with no close match in the codebase (planner should use RESEARCH.md + UI-SPEC patterns):

| File | Role | Data Flow | Reason |
|------|------|-----------|--------|
| `components/chat/CitationChip.tsx` | component | request-response | No existing inline chip with Popover-trigger pattern and motion entry |
| `components/chat/CitationExpansionPanel.tsx` | component | request-response | No existing floating panel with multiple sourced content rows |
| `components/memory/BiTemporalTooltip.tsx` | component | request-response | No existing 3-row metadata tooltip; shadcn Tooltip primitive is substrate |

**Substrate references** for no-analog files:
- `CitationChip`: UI primitives from `components/ui/popover.tsx` + `components/ui/button.tsx`; motion from UI-SPEC §Motion Contract `cubic-bezier(0.22, 1, 0.36, 1)` 200ms enter
- `CitationExpansionPanel`: `components/ui/popover.tsx` PopoverContent + `components/ui/separator.tsx`
- `BiTemporalTooltip`: `components/ui/tooltip.tsx` (TooltipProvider + Tooltip + TooltipTrigger + TooltipContent)

---

## Wire Format Change Warning

`StudioEvent::Recalled` is a **breaking schema change**. The existing wire format:
```json
{"type":"recalled","hits":3,"budget_used":500}
```
Must become:
```json
{"type":"recalled","hits":[{"source_title":"...","snippet":"...","hlc_timestamp":"...","relevance_score":0.9}],"budget_used":500}
```

This affects:
1. `studio/src-tauri/src/events/mod.rs` — struct definition + serde
2. `studio/src-tauri/src/events/bridge.rs` — `AgentEvent::Recalled` arm
3. `studio/src-ui/src/ipc/bindings.ts` — auto-generated; regenerate after Rust change
4. `studio/src-ui/src/hooks/use-event-stream.ts` — now has a real `case "recalled"` handler
5. `studio/src-tauri/src/events/mod.rs` test at line 282 — update variant count and add `CitationHit` to the round-trip test

The `helios_core::event::AgentEvent::Recalled` in `crates/` may also need updating if it currently carries `hits: u32`. Check `crates/helios-core/src/event.rs` before assuming.

---

## Metadata

**Analog search scope:** `studio/src-tauri/src/` and `studio/src-ui/src/`
**Files scanned:** 28
**Pattern extraction date:** 2026-04-26
