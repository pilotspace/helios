/**
 * Chat center pane — flex-1, content max-width 760px centered.
 * Phase 3: real Composer wired from @/components/chat, streaming messages.
 * Plan 03-02: Composer replaces the Phase 2 placeholder.
 * Plan 03-03: MessageList will be wired here.
 */
import { Composer } from "../chat/Composer";
import { useMessageStore } from "../../stores";

export function ChatPane() {
  const messages = useMessageStore((s) => s.messages);

  return (
    <div
      data-testid="chat-pane"
      className="flex-1 flex flex-col min-w-0 bg-[var(--color-bg-deep)]"
    >
      {/* Messages area — MessageList wired in Plan 03-03 */}
      <div className="flex-1 flex items-center justify-center overflow-y-auto">
        {messages.length === 0 ? (
          <div
            className="w-full px-[var(--spacing-md)]"
            style={{ maxWidth: "var(--layout-chat-max-width)" }}
          >
            <h1 className="text-display text-center text-[var(--color-fg-primary)]">
              What do you want to create?
            </h1>
          </div>
        ) : (
          // MessageList placeholder — real component in Plan 03-03
          <div
            className="w-full"
            style={{ maxWidth: "var(--layout-chat-max-width)" }}
          >
            {/* Messages rendered here in Plan 03-03 */}
          </div>
        )}
      </div>

      {/* Composer — replaces Phase 2 placeholder */}
      <Composer />
    </div>
  );
}
