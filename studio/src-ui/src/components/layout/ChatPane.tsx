/**
 * Chat center pane — flex-1, content max-width 760px centered.
 * Phase 3: real Composer and MessageList wired from @/components/chat.
 * Plan 03-02: Composer replaces the Phase 2 placeholder.
 * Plan 03-03: MessageList wired (this update).
 */
import { Composer } from "../chat/Composer";
import { MessageList } from "../chat/MessageList";
import { useMessageStore } from "../../stores";

export function ChatPane() {
  const hasMessages = useMessageStore((s) => s.messages.length > 0);

  return (
    <div
      data-testid="chat-pane"
      className="flex-1 flex flex-col min-w-0 bg-[var(--color-bg-deep)]"
    >
      {/* Messages area — flex-1 fills remaining height above composer */}
      {hasMessages ? (
        <MessageList />
      ) : (
        /* Empty state hero — centers vertically when no messages */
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
      )}

      {/* Composer — fixed at bottom of pane */}
      <Composer />
    </div>
  );
}
