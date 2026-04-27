/**
 * MessageList — scrollable container for conversation messages.
 *
 * Features:
 * - Auto-scroll to bottom on new messages and streaming chunks, unless
 *   the user has manually scrolled up.
 * - Scroll tracking: `isUserScrolledUp` ref is set when scrollTop is more
 *   than 10px above the bottom; cleared when user scrolls back to bottom.
 * - JumpToBottom pill: appears when user is >100px above bottom AND streaming
 *   is active. Click smooth-scrolls back to bottom.
 * - Max-width: `--layout-chat-max-width` (760px) centered within the container.
 * - Empty state: renders nothing — ChatPane handles the hero text.
 *
 * Perf note (T-03-07): no virtualization in v1. For >500 messages,
 * @tanstack/virtual can replace the flat map in a future phase.
 */

import { useRef, useState, useEffect, useCallback, useMemo } from "react";
import { useMessageStore } from "../../stores/message-store";
import { useStreamStore } from "../../stores/stream-store";
import { useSettingsStore } from "../../stores/settings-store";
import { MessageBubble } from "./MessageBubble";
import { JumpToBottom } from "./JumpToBottom";
import type { Message } from "../../types/chat";

export function MessageList() {
  const messages = useMessageStore((s) => s.messages);
  const activeBranches = useMessageStore((s) => s.activeBranches);
  const streamState = useStreamStore((s) => s.state);
  const focusView = useSettingsStore((s) => s.focusView);

  const visibleMessages = useMemo(() => {
    const branched = filterByActiveBranches(messages, activeBranches);
    if (!focusView) return branched;
    return branched.filter(
      (m) => m.role === "user" || m.role === "assistant",
    );
  }, [messages, activeBranches, focusView]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const [showJumpToBottom, setShowJumpToBottom] = useState(false);
  /** True when user has intentionally scrolled away from the bottom. */
  const isUserScrolledUp = useRef(false);

  // ---------------------------------------------------------------------------
  // Scroll utilities
  // ---------------------------------------------------------------------------

  const scrollToBottom = useCallback((behavior: ScrollBehavior = "smooth") => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTo({ top: el.scrollHeight, behavior });
  }, []);

  const handleScroll = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;

    const distanceFromBottom =
      el.scrollHeight - el.scrollTop - el.clientHeight;

    if (distanceFromBottom <= 10) {
      // User is at (or very near) the bottom
      isUserScrolledUp.current = false;
      setShowJumpToBottom(false);
    } else {
      // User has scrolled up
      isUserScrolledUp.current = true;
      // Show pill only when streaming and user is >100px above bottom
      const isStreaming = streamState === "streaming";
      setShowJumpToBottom(isStreaming && distanceFromBottom > 100);
    }
  }, [streamState]);

  // ---------------------------------------------------------------------------
  // Auto-scroll: trigger when messages array changes (new message or chunk).
  // messages array gets a new reference on every appendChunk() call, so this
  // effect fires on each 24ms batch flush — correct behaviour.
  // ---------------------------------------------------------------------------
  useEffect(() => {
    if (!isUserScrolledUp.current) {
      const behavior: ScrollBehavior =
        visibleMessages.length <= 1 ? "instant" : "smooth";
      scrollToBottom(behavior);
    }
  }, [visibleMessages, scrollToBottom]);

  // ---------------------------------------------------------------------------
  // Hide jump-to-bottom pill once streaming ends
  // ---------------------------------------------------------------------------
  useEffect(() => {
    if (streamState === "idle") {
      setShowJumpToBottom(false);
    }
  }, [streamState]);

  // ---------------------------------------------------------------------------
  // Identify the last assistant message for the streaming caret
  // ---------------------------------------------------------------------------
  const lastAssistantIndex = getLastAssistantIndex(visibleMessages);

  const handleJumpToBottom = useCallback(() => {
    isUserScrolledUp.current = false;
    setShowJumpToBottom(false);
    scrollToBottom("smooth");
  }, [scrollToBottom]);

  if (visibleMessages.length === 0) {
    return null;
  }

  return (
    <div className="relative flex-1 flex flex-col min-h-0">
      {/* Scroll container */}
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto"
        style={{ scrollBehavior: "auto" }}
        data-testid="message-list"
      >
        {/* Centered content column */}
        <div
          className="mx-auto w-full py-[var(--spacing-md)]"
          style={{ maxWidth: "var(--layout-chat-max-width)" }}
        >
          {visibleMessages.map((message, index) => (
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

      {/* Jump-to-bottom pill — positioned above composer */}
      <JumpToBottom
        visible={showJumpToBottom}
        onClick={handleJumpToBottom}
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Returns the index of the last assistant message in the array, or -1. */
function getLastAssistantIndex(messages: Message[]): number {
  for (let i = messages.length - 1; i >= 0; i--) {
    if (messages[i]?.role === "assistant") return i;
  }
  return -1;
}

/**
 * Filter messages to show only the active sibling at each branch point.
 * Messages without siblings pass through unchanged.
 */
function filterByActiveBranches(
  messages: Message[],
  activeBranches: Record<string, string>,
): Message[] {
  if (Object.keys(activeBranches).length === 0) return messages;

  return messages.filter((msg) => {
    if (msg.role === "system") return true;
    const siblings = "siblingIds" in msg ? msg.siblingIds : undefined;
    if (!siblings || siblings.length <= 1) return true;
    const branchKey = siblings[0]!;
    const activeId = activeBranches[branchKey] ?? branchKey;
    return msg.id === activeId;
  });
}
