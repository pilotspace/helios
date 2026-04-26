# Phase 4: Session Management & Conversation - Pattern Map

**Mapped:** 2026-04-25
**Files analyzed:** 31 new/modified files
**Analogs found:** 26 / 31

---

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|-------------------|------|-----------|----------------|---------------|
| `studio/src-ui/src/components/sidebar/SessionList.tsx` | component | CRUD (list rendering) | `components/chat/MessageList.tsx` | role-match |
| `studio/src-ui/src/components/sidebar/SessionRow.tsx` | component | request-response | `components/chat/MessageBubble.tsx` | role-match |
| `studio/src-ui/src/components/sidebar/SessionSearch.tsx` | component | request-response | `components/chat/Composer.tsx` (input pattern) | partial |
| `studio/src-ui/src/components/sidebar/ProjectFolder.tsx` | component | CRUD | `components/chat/MessageBubble.tsx` | partial |
| `studio/src-ui/src/components/sidebar/SectionHeader.tsx` | component | presentational | `components/chat/StreamingCaret.tsx` | partial |
| `studio/src-ui/src/components/sidebar/SidebarHeader.tsx` | component | request-response | `components/layout/TitleBar.tsx` | role-match |
| `studio/src-ui/src/components/sidebar/SessionContextMenu.tsx` | component | event-driven | `components/ui/dropdown-menu.tsx` | role-match |
| `studio/src-ui/src/components/sidebar/SessionRename.tsx` | component | request-response | `components/chat/Composer.tsx` (inline input) | partial |
| `studio/src-ui/src/components/sidebar/DeleteConfirmation.tsx` | component | event-driven | `components/chat/JumpToBottom.tsx` (transient UI) | partial |
| `studio/src-ui/src/components/sidebar/index.ts` | config | barrel | `components/chat/index.ts` | exact |
| `studio/src-ui/src/components/chat/EmptyState.tsx` | component | presentational | `components/layout/ChatPane.tsx` (hero section) | role-match |
| `studio/src-ui/src/components/chat/SuggestionChip.tsx` | component | event-driven | `components/chat/MentionChipDisplay.tsx` | partial |
| `studio/src-ui/src/components/chat/BranchNavigator.tsx` | component | request-response | `components/chat/JumpToBottom.tsx` | partial |
| `studio/src-ui/src/components/chat/MessageActions.tsx` | component | event-driven | `components/chat/JumpToBottom.tsx` (hover reveal) | partial |
| `studio/src-ui/src/stores/session-store.ts` | store | CRUD | `stores/message-store.ts` | exact |
| `studio/src-ui/src/types/session.ts` | model | N/A | `types/chat.ts` | exact |
| `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts` | hook | event-driven | `components/chat/Composer.tsx` (keydown handler) | role-match |
| `studio/src-ui/src/hooks/use-session-list.ts` | hook | request-response | `hooks/use-event-stream.ts` | role-match |
| `studio/src-ui/src/stores/__tests__/session-store.test.ts` | test | N/A | `stores/__tests__/message-store.test.ts` | exact |
| `studio/src-ui/src/hooks/__tests__/use-session-list.test.ts` | test | N/A | `hooks/__tests__/use-event-stream.test.ts` | exact |
| `studio/src-ui/src/components/layout/Sidebar.tsx` | component (modify) | CRUD | self (Phase 2 placeholder) | exact |
| `studio/src-ui/src/components/chat/MessageBubble.tsx` | component (modify) | request-response | self (Phase 3 version) | exact |
| `studio/src-ui/src/components/layout/ChatPane.tsx` | component (modify) | presentational | self (Phase 3 version) | exact |
| `studio/src-ui/src/stores/message-store.ts` | store (modify) | CRUD | self (Phase 3 version) | exact |
| `studio/src-ui/src/types/chat.ts` | model (modify) | N/A | self (Phase 3 version) | exact |
| `studio/src-ui/src/stores/index.ts` | config (modify) | barrel | self | exact |
| `studio/src-ui/src/components/chat/index.ts` | config (modify) | barrel | self | exact |
| `studio/src-tauri/src/ipc/session.rs` | controller (modify) | request-response + streaming | self (Phase 3 `send_message`) | exact |
| `studio/src-tauri/src/app_state.rs` | service (modify) | CRUD | self (Phase 2 stub) | exact |
| `studio/src-tauri/src/events/mod.rs` | model (modify) | event-driven | self (Phase 2 `StudioEvent` enum) | exact |
| `studio/src-tauri/src/lib.rs` | config (modify) | N/A | self (`specta_builder()`) | exact |

---

## Pattern Assignments

### `studio/src-ui/src/stores/session-store.ts` (store, CRUD)

**Analog:** `studio/src-ui/src/stores/message-store.ts`

**Imports pattern** (lines 1-2):
```typescript
import { create } from "zustand";
import type { Session, TimeGroup } from "../types/session";
```

**Core Zustand store pattern** (lines 78-92):
```typescript
// message-store.ts — canonical Zustand create() with typed state interface
export const useMessageStore = create<MessageState>()((set) => ({
  messages: [],

  addUserMessage(content, attachments = [], chips = []) {
    const id = crypto.randomUUID();
    const msg: UserMessage = {
      id,
      role: "user",
      content,
      attachments,
      mentionChips: chips,
      createdAt: Date.now(),
    };
    set((state) => ({ messages: [...state.messages, msg] }));
    return id;
  },
```

**Cross-store dispatch pattern** (stream-store.ts lines 80-83):
```typescript
// stream-store.ts — vanilla JS cross-store access via getState()
flush() {
    const { activeMessageId, buffer } = get();
    if (!activeMessageId || buffer === "") return;
    useMessageStore.getState().appendChunk(activeMessageId, buffer);
    set({ buffer: "" });
},
```

**Immutable update pattern** (message-store.ts lines 108-126):
```typescript
// All mutations produce new object references — no in-place mutation
appendChunk(messageId, text) {
    set((state) => {
      const idx = state.messages.findIndex((m) => m.id === messageId);
      if (idx === -1) return state;
      const existing = state.messages[idx];
      if (existing === undefined || existing.role !== "assistant") return state;
      const updated: AssistantMessage = {
        ...existing,
        content: existing.content + text,
      };
      const messages = [
        ...state.messages.slice(0, idx),
        updated,
        ...state.messages.slice(idx + 1),
      ];
      return { messages };
    });
},
```

---

### `studio/src-ui/src/types/session.ts` (model, types)

**Analog:** `studio/src-ui/src/types/chat.ts`

**Type definition pattern** (chat.ts lines 59-104):
```typescript
// Discriminated union pattern with JSDoc on every field
/** A message sent by the user. */
export interface UserMessage {
  /** Unique message identifier (UUID). */
  id: string;
  /** Discriminant field — always "user". */
  role: "user";
  /** Text content of the message. */
  content: string;
  // ...
}

/** Discriminated union of all message types. */
export type Message = UserMessage | AssistantMessage | SystemMessage;
```

**Constants pattern** (chat.ts lines 222-234):
```typescript
/** Maximum number of image attachments per message (CHAT-04). */
export const MAX_IMAGE_ATTACHMENTS = 10;
```

---

### `studio/src-ui/src/components/sidebar/SessionList.tsx` (component, CRUD list)

**Analog:** `studio/src-ui/src/components/chat/MessageList.tsx`

**Scroll container pattern** (lines 102-136):
```typescript
export function MessageList() {
  const messages = useMessageStore((s) => s.messages);
  // ...
  return (
    <div className="relative flex-1 flex flex-col min-h-0">
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto"
        style={{ scrollBehavior: "auto" }}
        data-testid="message-list"
      >
        <div
          className="mx-auto w-full py-[var(--spacing-md)]"
          style={{ maxWidth: "var(--layout-chat-max-width)" }}
        >
          {messages.map((message, index) => (
            <MessageBubble
              key={message.id}
              message={message}
              isLastAssistant={
                message.role === "assistant" && index === lastAssistantIndex
              }
            />
          ))}
        </div>
      </div>
```

**NOTE:** MessageList explicitly says "no virtualization in v1" (line 16). SessionList will use `@tanstack/react-virtual` — this is new territory. The virtualizer pattern has no existing analog in this codebase. See "No Analog Found" section for reference pattern.

---

### `studio/src-ui/src/components/sidebar/SessionRow.tsx` (component, presentational)

**Analog:** `studio/src-ui/src/components/chat/MessageBubble.tsx`

**Component structure pattern** (lines 1-39):
```typescript
import type { Message, Attachment } from "../../types/chat";
import { MarkdownRenderer } from "./MarkdownRenderer";
import { StreamingCaret } from "./StreamingCaret";

interface MessageBubbleProps {
  message: Message;
  isLastAssistant?: boolean;
}

export function MessageBubble({ message, isLastAssistant = false }: MessageBubbleProps) {
  if (message.role === "user") {
    return <UserBubble message={message} />;
  }
  // ...
}
```

**CSS variable usage pattern** (lines 47-62):
```typescript
function UserBubble({ message }: { message: Extract<Message, { role: "user" }> }) {
  return (
    <div className="flex justify-end px-[var(--spacing-md)] py-[12px]">
      <div
        className="max-w-[75%] rounded-[var(--radius-lg)] bg-[var(--color-bg-raised)] px-[var(--spacing-md)] py-[10px]"
        data-testid="message-bubble-user"
      >
```

**data-testid convention:** every interactive/container element has `data-testid`.

---

### `studio/src-ui/src/components/sidebar/SessionSearch.tsx` (component, input)

**Analog:** `studio/src-ui/src/components/chat/Composer.tsx` (input handling pattern)

**Controlled input pattern** (Composer.tsx lines 317-339):
```typescript
<textarea
  ref={textareaRef}
  value={text}
  onChange={handleChange}
  onKeyDown={handleKeyDown}
  onFocus={() => setIsFocused(true)}
  onBlur={() => setIsFocused(false)}
  placeholder={placeholder}
  aria-label="Message Helios"
  className="w-full resize-none border-none outline-none text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)]"
  style={{
    background: "transparent",
    fontFamily: "var(--font-sans)",
    fontSize: "inherit",
    lineHeight: "inherit",
    padding: `12px var(--spacing-md)`,
  }}
/>
```

---

### `studio/src-ui/src/components/chat/BranchNavigator.tsx` (component, request-response)

**Analog:** `studio/src-ui/src/components/chat/JumpToBottom.tsx`

**Small presentational button pattern** (lines 14-52):
```typescript
import { ArrowDown } from "lucide-react";

interface JumpToBottomProps {
  visible: boolean;
  onClick: () => void;
}

export function JumpToBottom({ visible, onClick }: JumpToBottomProps) {
  return (
    <div aria-live="polite" className="pointer-events-none absolute bottom-[16px] left-0 right-0 flex justify-center z-10">
      <button
        type="button"
        onClick={onClick}
        aria-label="Jump to bottom of conversation"
        className="pointer-events-auto flex items-center gap-[6px] bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-full px-[12px] py-[6px] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:border-[var(--color-border-strong)] cursor-pointer select-none"
        style={{
          opacity: visible ? 1 : 0,
          transition: visible
            ? "opacity 200ms var(--ease-workhorse)"
            : "opacity 150ms var(--ease-resize)",
          pointerEvents: visible ? "auto" : "none",
        }}
        tabIndex={visible ? 0 : -1}
      >
        <ArrowDown size={14} strokeWidth={2} />
        <span style={{ fontSize: "12px", fontWeight: 450, lineHeight: 1.4 }}>
          Jump to bottom
        </span>
      </button>
    </div>
  );
}
```

**Key patterns to copy:** Lucide icon imports, aria-label convention, CSS variable transitions, conditional tabIndex.

---

### `studio/src-ui/src/components/chat/MessageActions.tsx` (component, hover reveal)

**Analog:** `studio/src-ui/src/components/chat/JumpToBottom.tsx` (transient visibility)

Same conditional `opacity` + `pointerEvents` pattern as JumpToBottom. The MessageActions component renders on hover over a message bubble, showing copy/regenerate/edit buttons.

---

### `studio/src-ui/src/components/chat/EmptyState.tsx` (component, presentational)

**Analog:** `studio/src-ui/src/components/layout/ChatPane.tsx` (lines 23-34)

**Current hero placeholder to replace** (ChatPane.tsx lines 23-34):
```typescript
{/* Empty state hero — centers vertically when no messages */}
<div className="flex-1 flex items-center justify-center overflow-y-auto">
  <div
    className="w-full px-[var(--spacing-md)]"
    style={{ maxWidth: "var(--layout-chat-max-width)" }}
  >
    <h1 className="text-display text-center text-[var(--color-fg-primary)]">
      What do you want to create?
    </h1>
  </div>
</div>
```

This gets extracted into `EmptyState.tsx` with time-aware greeting + suggestion chips per UI-SPEC.

---

### `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts` (hook, event-driven)

**Analog:** `studio/src-ui/src/components/chat/Composer.tsx` (lines 102-112)

**Global keyboard shortcut pattern:**
```typescript
// Composer.tsx — global Cmd+Shift+. listener
useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.metaKey && e.shiftKey && e.key === ".") {
        e.preventDefault();
        void stopGeneration();
      }
    };
    window.addEventListener("keydown", handler as unknown as EventListener);
    return () =>
      window.removeEventListener("keydown", handler as unknown as EventListener);
}, [stopGeneration]);
```

Phase 4 adds: Cmd+Shift+O (new chat), Cmd+F (search sessions), Cmd+\ (toggle sidebar).

---

### `studio/src-ui/src/hooks/use-session-list.ts` (hook, request-response)

**Analog:** `studio/src-ui/src/hooks/use-event-stream.ts`

**IPC invocation pattern** (use-event-stream.ts lines 161-194):
```typescript
const sendMessage = useCallback(
    async (content: string) => {
      const { commands } = await import("../ipc/bindings");
      // ...
      try {
        const result = await commands.sendMessage(content, channel);
        if (result.status === "error") {
          // Handle error
        }
      } catch {
        // IPC invocation threw
      }
    },
    [startBatchTimer, stopBatchTimer],
);
```

**Key pattern:** Dynamic `import("../ipc/bindings")` for lazy-loading commands. Result type is `{ status: "ok"; data: T } | { status: "error"; error: E }`.

---

### `studio/src-ui/src/components/sidebar/SessionContextMenu.tsx` (component, context menu)

**Analog:** `studio/src-ui/src/components/ui/dropdown-menu.tsx`

**shadcn dropdown-menu pattern** (already installed). The `context-menu` shadcn primitive is NOT yet installed but follows identical Radix pattern.

---

### `studio/src-ui/src/components/sidebar/index.ts` (barrel)

**Analog:** `studio/src-ui/src/components/chat/index.ts`

**Barrel export pattern** (chat/index.ts):
```typescript
/**
 * Barrel export for chat UI components.
 */
export { Composer } from "./Composer";
export { AttachmentPreview } from "./AttachmentPreview";
export { MessageList } from "./MessageList";
export { MessageBubble } from "./MessageBubble";
// ...
```

---

### `studio/src-tauri/src/ipc/session.rs` — new commands (controller, request-response)

**Analog for simple state-only commands:** `studio/src-tauri/src/ipc/health.rs`

**Simple IPC command pattern** (health.rs lines 18-24):
```rust
#[tauri::command]
#[specta::specta]
pub async fn health_check(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let _sessions = state.sessions.read().await;
    Ok("Helios Studio backend is healthy".to_string())
}
```

Use this pattern for: `list_sessions`, `rename_session`, `delete_session`, `pin_session`.

**Analog for streaming commands:** `studio/src-tauri/src/ipc/session.rs` (existing `send_message`)

**Streaming IPC command pattern** (session.rs lines 100-270):
```rust
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    content: String,
    channel: Channel<StudioEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    // 1. Create CancellationToken, store ActiveSession
    // 2. Emit PhaseStart
    // 3. Stream events via tokio::select! + channel.send()
    // 4. Post-loop cleanup: clear_session()
```

Use this pattern for: `resume_session` (streams restored messages through channel).

**Error pattern** (session.rs lines 116-120):
```rust
{
    let mut active = state.active_session.write().await;
    if active.is_some() {
        return Err("A session is already active".to_string());
    }
    // ...
}
```

---

### `studio/src-tauri/src/app_state.rs` — extend SessionManager (service, CRUD)

**Analog:** self (lines 17-26)

**Current stub to extend:**
```rust
#[derive(Debug, Default)]
pub struct SessionManager;

impl SessionManager {
    pub fn new() -> Self {
        Self
    }
}
```

**AppState Arc<RwLock<_>> access pattern** (lines 101-116):
```rust
pub struct AppState {
    pub sessions: Arc<RwLock<SessionManager>>,
    pub artifacts: Arc<RwLock<ArtifactManager>>,
    // ...
    pub active_session: Arc<RwLock<Option<ActiveSession>>>,
}
```

SessionManager needs to hold a `Vec<SessionMetadata>` or `HashMap<String, SessionMetadata>` for in-memory session list (Lunaris integration in later phases).

---

### `studio/src-tauri/src/events/mod.rs` — add SessionTitled variant (model, event-driven)

**Analog:** self (lines 37-162)

**StudioEvent variant pattern** (lines 148-153):
```rust
/// A session was resumed from Lunaris memory.
SessionResumed {
    /// Session identifier that was resumed.
    session_id: String,
    /// Number of messages restored from memory.
    message_count: u32,
},
```

Add `SessionTitled` variant following this exact style:
```rust
/// A session title was auto-generated.
SessionTitled {
    /// Session identifier.
    session_id: String,
    /// The auto-generated title.
    title: String,
},
```

---

### `studio/src-tauri/src/lib.rs` — register new commands (config)

**Analog:** self (lines 38-47)

**Command registration pattern:**
```rust
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            ipc::health::health_check,
            ipc::session::test_stream,
            ipc::session::send_message,
            ipc::session::stop_session,
            // Phase 4: add list_sessions, resume_session, fork_session,
            // rename_session, delete_session, pin_session
        ])
        .events(collect_events![])
}
```

**CRITICAL:** After adding commands, run `cargo test -p helios-studio export_bindings` to regenerate `bindings.ts`. Never edit `bindings.ts` manually (auto-generated header at line 1-2).

---

### Test files

**Frontend store test pattern:** `studio/src-ui/src/stores/__tests__/message-store.test.ts`

```typescript
import { describe, it, expect, beforeEach } from "vitest";
import { useMessageStore } from "../message-store";

describe("useMessageStore", () => {
  beforeEach(() => {
    useMessageStore.getState().clearMessages();
  });

  it("addUserMessage returns a non-empty string id and appends a UserMessage", () => {
    const store = useMessageStore.getState();
    const id = store.addUserMessage("hello world");
    expect(typeof id).toBe("string");
    expect(id.length).toBeGreaterThan(0);
    // ...
  });
```

**Frontend hook test pattern (with IPC mock):** `studio/src-ui/src/hooks/__tests__/use-event-stream.test.ts`

```typescript
// Mock @tauri-apps/api/core — jsdom has no Tauri runtime
vi.mock("@tauri-apps/api/core", () => {
  class FakeChannel<T> {
    onmessage: ((event: T) => void) | null = null;
    __emit(event: T) { this.onmessage?.(event); }
  }
  return { Channel: FakeChannel, invoke: vi.fn() };
});

// Mock IPC bindings
const mockListSessions = vi.fn().mockResolvedValue({ status: "ok", data: [] });
vi.mock("../../ipc/bindings", () => ({
  commands: {
    listSessions: mockListSessions,
  },
}));
```

**Backend test pattern:** `studio/src-tauri/src/ipc/session.rs` (lines 296-332)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_module_compiles() {
        // Compile-time check
    }

    #[test]
    fn test_active_session_cancel_token_is_propagated() {
        let parent = CancellationToken::new();
        let child = parent.child_token();
        let session = ActiveSession {
            session_id: "test-01".to_string(),
            cancel: child,
        };
        assert!(!session.cancel.is_cancelled());
        parent.cancel();
        assert!(session.cancel.is_cancelled());
    }
}
```

---

## Shared Patterns

### CSS Variable Convention

**Source:** All components in `studio/src-ui/src/components/`
**Apply to:** All new sidebar and chat components

```typescript
// Use CSS custom properties from the design system, never raw hex values
className="bg-[var(--color-bg-panel)] text-[var(--color-fg-primary)]"
style={{ transitionDuration: "var(--duration-fast)" }}
// Spacing uses var tokens
className="px-[var(--spacing-md)] py-[var(--spacing-sm)]"
```

### Lucide Icon Imports

**Source:** `components/chat/JumpToBottom.tsx` line 14, `components/chat/Composer.tsx` line 27
**Apply to:** All new components with icons

```typescript
import { ArrowDown } from "lucide-react";
// Used as: <ArrowDown size={14} strokeWidth={2} />
```

### Barrel Export Convention

**Source:** `components/chat/index.ts`, `stores/index.ts`, `ipc/index.ts`
**Apply to:** New `components/sidebar/index.ts`, updated `stores/index.ts`

Named exports, one per line, JSDoc comment header.

### Tauri IPC Command Signature

**Source:** `studio/src-tauri/src/ipc/health.rs`, `session.rs`
**Apply to:** All new backend IPC commands

```rust
#[tauri::command]
#[specta::specta]
pub async fn command_name(
    state: State<'_, AppState>,
) -> Result<ReturnType, String> {
```

Always `#[specta::specta]` for TypeScript binding generation. Always `Result<T, String>` return.

### Zustand Store with Typed Interface

**Source:** `stores/message-store.ts`, `stores/composer-store.ts`, `stores/stream-store.ts`
**Apply to:** `stores/session-store.ts`

```typescript
interface SessionState {
  sessions: Session[];
  activeSessionId: string | null;
  // actions
  loadSessions(): Promise<void>;
  setActiveSession(id: string): void;
  // ...
}

export const useSessionStore = create<SessionState>()((set, get) => ({
  sessions: [],
  activeSessionId: null,
  // ...
}));
```

### data-testid Convention

**Source:** All components (MessageBubble, MessageList, ChatPane, Sidebar)
**Apply to:** All new components

```typescript
data-testid="sidebar"           // layout containers
data-testid="session-row"       // list items
data-testid="branch-navigator"  // interactive controls
```

### ARIA Accessibility Pattern

**Source:** `JumpToBottom.tsx` lines 25-42, `Composer.tsx` lines 328-330
**Apply to:** All new interactive elements

```typescript
aria-label="Jump to bottom of conversation"
aria-live="polite"
role="button"
tabIndex={visible ? 0 : -1}
```

### Message Type Extension Pattern (BREAKING SCHEMA)

**Source:** `types/chat.ts` — `Message` discriminated union
**Apply to:** `types/chat.ts` (modify), `stores/message-store.ts` (modify), `MessageBubble.tsx` (modify)

Adding `parentId?` and `siblingIds?` to the `Message` union types is a schema-level change that ripples to:
1. `types/chat.ts` — add optional fields to `UserMessage` and `AssistantMessage`
2. `message-store.ts` — add `switchBranch(messageId, siblingId)` action
3. `MessageBubble.tsx` — render `BranchNavigator` when `siblingIds.length > 1`
4. All existing tests referencing `Message` types

---

## shadcn Primitives Required

Phase 4 needs these shadcn/ui components not yet installed. The `components.json` exists (Phase 2 initialized shadcn). Install before component development.

| Primitive | Used By | Install Command |
|-----------|---------|-----------------|
| `context-menu` | `SessionContextMenu.tsx` (right-click on session rows) | `npx shadcn@latest add context-menu` |
| `input` | `SessionSearch.tsx`, `SessionRename.tsx` | `npx shadcn@latest add input` |

Already installed and available: `dropdown-menu`, `popover`, `scroll-area`, `separator`, `tooltip`, `dialog`, `command`, `button`, `tabs`, `sheet`, `sonner`.

## npm Dependencies Required

| Package | Used By | Install Command |
|---------|---------|-----------------|
| `@tanstack/react-virtual` | `SessionList.tsx` (sidebar virtualization) | `pnpm add @tanstack/react-virtual` |

---

## No Analog Found

Files with no close match in the codebase (planner should use UI-SPEC patterns or external references):

| File | Role | Data Flow | Reason |
|------|------|-----------|--------|
| `SessionList.tsx` (virtualization aspect) | component | CRUD | `@tanstack/react-virtual` not used anywhere in this codebase yet. Reference: `@tanstack/react-virtual` docs for `useVirtualizer` with fixed row height (32px) and `overscan: 5`. |
| `SessionManager` (Lunaris integration) | service | CRUD | `SessionManager` is currently an empty stub. Lunaris `LunarisPort::recall()` integration is fresh ground. Reference: `.planning/architect/REFERENCES.md` for Lunaris API surface. Phase 4 can use an in-memory `Vec<SessionMetadata>` with Lunaris wiring deferred. |
| `ProjectFolder.tsx` (tree collapsible) | component | CRUD | No collapsible tree component exists. Use Radix `Collapsible` or manual chevron-rotation pattern from UI-SPEC. |
| Auto-title generation (backend) | service | event-driven | No title-generation logic exists. Phase 4 uses mock title generation (first meaningful words); real model-based titling wires in Phase 5 (BYOK). |

---

## Metadata

**Analog search scope:** `studio/src-ui/src/`, `studio/src-tauri/src/`
**Files scanned:** 49 (all TS/TSX + RS files in studio)
**Pattern extraction date:** 2026-04-25
