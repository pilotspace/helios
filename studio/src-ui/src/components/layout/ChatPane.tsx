/**
 * Chat center pane -- flex-1, content max-width 760px centered.
 * Phase 3: real Composer and MessageList wired from @/components/chat.
 * Plan 03-02: Composer replaces the Phase 2 placeholder.
 * Plan 03-03: MessageList wired.
 * Plan 04-07: Empty state upgraded from placeholder heading to time-aware
 * greeting with suggestion chips (UI-SPEC Section J, CHAT-17).
 */
import { Composer } from "../chat/Composer";
import { MessageList } from "../chat/MessageList";
import { useMessageStore } from "../../stores";

// ---------------------------------------------------------------------------
// Suggestion chips -- hardcoded constants (T-04-21: no user input involved)
// ---------------------------------------------------------------------------
const SUGGESTION_CHIPS = [
  "Build an interactive dashboard for...",
  "Design a landing page for...",
  "Analyze this CSV",
  "Write an explainer with charts",
] as const;

/**
 * Time-aware greeting based on current hour.
 * Returns "Good morning" / "Good afternoon" / "Good evening".
 */
function getGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 12) return "Good morning";
  if (hour < 17) return "Good afternoon";
  return "Good evening";
}

export function ChatPane() {
  const hasMessages = useMessageStore((s) => s.messages.length > 0);

  return (
    <div
      data-testid="chat-pane"
      className="flex-1 flex flex-col min-w-0 bg-[var(--color-bg-deep)]"
    >
      {/* Messages area -- flex-1 fills remaining height above composer */}
      {hasMessages ? (
        <MessageList />
      ) : (
        /* Empty state -- time-aware greeting + suggestion chips (UI-SPEC Section J) */
        <div className="flex-1 flex items-center justify-center overflow-y-auto">
          <div
            className="w-full px-[var(--spacing-md)] text-center"
            style={{ maxWidth: "480px" }}
            aria-live="polite"
          >
            {/* Time-aware greeting */}
            <h1
              className="text-center text-[var(--color-fg-primary)]"
              style={{
                fontFamily: "var(--font-editorial)",
                fontSize: "28px",
                fontWeight: 600,
                lineHeight: 1.2,
                letterSpacing: "-0.02em",
              }}
            >
              {getGreeting()}
            </h1>
            <p className="mt-[var(--spacing-sm)] text-body text-[var(--color-fg-secondary)]">
              What would you like to build today?
            </p>

            {/* Suggestion chips -- 2x2 grid */}
            <div className="grid grid-cols-2 gap-[8px] mt-[var(--spacing-lg)]">
              {SUGGESTION_CHIPS.map((chip) => (
                <button
                  key={chip}
                  type="button"
                  role="button"
                  aria-label={chip}
                  className="rounded-[10px] border border-[var(--color-border-subtle)] bg-[var(--color-bg-panel)] px-[16px] py-[12px] text-left text-[13px] text-[var(--color-fg-primary)] hover:border-[var(--color-border-strong)] hover:bg-[var(--color-bg-raised)] active:scale-[0.98] cursor-pointer select-none"
                  style={{
                    transition:
                      "border-color 120ms cubic-bezier(0.22, 1, 0.36, 1), background-color 120ms cubic-bezier(0.22, 1, 0.36, 1)",
                  }}
                  onClick={() => {
                    import("../../stores/composer-store").then(
                      ({ useComposerStore }) => {
                        useComposerStore.getState().setText(chip);
                      },
                    );
                  }}
                >
                  {chip}
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* Composer -- fixed at bottom of pane */}
      <Composer />
    </div>
  );
}
