/**
 * Chat center pane -- flex-1, content max-width 760px centered.
 * Phase 3: real Composer and MessageList wired from @/components/chat.
 * Plan 03-02: Composer replaces the Phase 2 placeholder.
 * Plan 03-03: MessageList wired.
 * Plan 13-03: Empty state upgraded to time-aware Greeting + SuggestionChips
 * from @/components/onboarding (UI-SPEC Section J, SESS-05).
 *
 * Refactor note (Rule 3 deviation): The inline getGreeting() and SUGGESTION_CHIPS
 * constant that previously lived here had incorrect time boundaries (hour < 12
 * was returning "Good morning" for midnight/pre-dawn, and hour < 17 produced
 * wrong afternoon range). They are replaced by the spec-correct implementations
 * from lib/onboarding.ts.
 */
import { useComposerStore } from "../../stores/composer-store";
import { Composer } from "../chat/Composer";
import { MessageList } from "../chat/MessageList";
import { useMessageStore } from "../../stores";
import { Greeting, SuggestionChips } from "../onboarding";

export function ChatPane() {
  const hasMessages = useMessageStore((s) => s.messages.length > 0);
  const composerText = useComposerStore((s) => s.text);
  const setText = useComposerStore((s) => s.setText);

  /**
   * Hide the onboarding empty state when:
   * - there are existing messages (conversation in progress), OR
   * - the user has started typing (text.length > 0)
   */
  const showOnboarding = !hasMessages && composerText.length === 0;

  /** Pre-fill the Composer textarea with chip text, do NOT auto-submit. */
  function handleChipClick(text: string) {
    setText(text);
  }

  return (
    <div
      data-testid="chat-pane"
      className="flex-1 flex flex-col min-w-0 bg-[var(--color-bg-deep)]"
    >
      {/* Messages area -- flex-1 fills remaining height above composer */}
      {hasMessages ? (
        <MessageList />
      ) : showOnboarding ? (
        /* Empty state -- time-aware greeting + suggestion chips (UI-SPEC Section J) */
        <div className="flex-1 flex items-center justify-center overflow-y-auto">
          <div
            className="w-full px-[var(--spacing-md)] text-center"
            style={{ maxWidth: "560px" }}
            aria-live="polite"
          >
            {/* Time-aware greeting heading */}
            <Greeting />

            {/* Suggestion chips row */}
            <SuggestionChips onChipClick={handleChipClick} />
          </div>
        </div>
      ) : (
        /* User started typing but no messages yet — show empty spacer */
        <div className="flex-1" />
      )}

      {/* Composer -- fixed at bottom of pane */}
      <Composer />
    </div>
  );
}
