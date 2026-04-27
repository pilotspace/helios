/**
 * SideChat — lightweight branched conversation panel (⌘+;).
 *
 * Opens as a right-side sheet overlaying the artifact pane. Forks
 * the active session on open so the side conversation inherits
 * context but doesn't pollute the main thread.
 *
 * Matches Claude Code Desktop's ⌘+; side chat pattern.
 * GAP-A1 competitive gap closure.
 */

import { X, MessageSquarePlus } from "lucide-react";
import { useSessionStore } from "../../stores/session-store";

export function SideChat() {
  const sideChatSessionId = useSessionStore((s) => s.sideChatSessionId);
  const closeSideChat = useSessionStore((s) => s.closeSideChat);

  if (!sideChatSessionId) return null;

  return (
    <div
      className="fixed top-[var(--layout-title-bar)] right-0 bottom-0 flex flex-col z-50"
      style={{
        width: "380px",
        background: "var(--color-bg-panel)",
        borderLeft: "1px solid var(--color-border-subtle)",
        boxShadow: "-4px 0 16px rgba(0, 0, 0, 0.2)",
      }}
      role="complementary"
      aria-label="Side chat"
    >
      {/* Header */}
      <div
        className="flex items-center gap-2 px-3 shrink-0"
        style={{
          height: "40px",
          borderBottom: "1px solid var(--color-border-subtle)",
        }}
      >
        <MessageSquarePlus
          size={14}
          style={{ color: "var(--color-fg-secondary)" }}
        />
        <span
          className="flex-1 font-sans"
          style={{
            fontSize: "13px",
            fontWeight: 500,
            color: "var(--color-fg-primary)",
          }}
        >
          Side Chat
        </span>
        <span
          className="font-mono"
          style={{
            fontSize: "10px",
            color: "var(--color-fg-tertiary)",
          }}
        >
          ⌘;
        </span>
        <button
          onClick={closeSideChat}
          className="flex items-center justify-center w-6 h-6 rounded hover:bg-[var(--color-bg-raised)]"
          aria-label="Close side chat"
        >
          <X size={14} style={{ color: "var(--color-fg-secondary)" }} />
        </button>
      </div>

      {/* Body — placeholder for mini message list + composer */}
      <div className="flex-1 flex flex-col items-center justify-center gap-3 p-4">
        <MessageSquarePlus
          size={32}
          style={{ color: "var(--color-fg-tertiary)" }}
        />
        <p
          className="text-center font-sans"
          style={{
            fontSize: "13px",
            color: "var(--color-fg-secondary)",
            maxWidth: "260px",
            lineHeight: 1.5,
          }}
        >
          Side conversation branched from your current chat. Ask follow-up
          questions without affecting the main thread.
        </p>
        <span
          className="font-mono"
          style={{
            fontSize: "11px",
            color: "var(--color-fg-tertiary)",
          }}
        >
          Session: {sideChatSessionId.slice(0, 8)}...
        </span>
      </div>

      {/* Mini composer placeholder */}
      <div
        className="shrink-0 px-3 pb-3"
        style={{
          borderTop: "1px solid var(--color-border-subtle)",
          paddingTop: "12px",
        }}
      >
        <div
          className="flex items-center rounded-lg px-3"
          style={{
            height: "40px",
            background: "var(--color-bg-deep)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <span
            className="font-sans"
            style={{
              fontSize: "13px",
              color: "var(--color-fg-tertiary)",
            }}
          >
            Ask a side question...
          </span>
        </div>
      </div>
    </div>
  );
}
