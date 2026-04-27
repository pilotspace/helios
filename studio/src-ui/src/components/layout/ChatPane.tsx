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
import { useState, useEffect } from "react";
import { useComposerStore } from "../../stores/composer-store";
import { Composer } from "../chat/Composer";
import { MessageList } from "../chat/MessageList";
import { useMessageStore } from "../../stores";
import { Greeting, SuggestionChips } from "../onboarding";
import { TerminalPanel } from "../chat/TerminalPanel";
import { useMemorySuggestions } from "../../hooks/use-memory-suggestions";
import { useChatSearch } from "../../hooks/use-chat-search";
import { ChatSearch } from "../chat/ChatSearch";

export function ChatPane() {
  const hasMessages = useMessageStore((s) => s.messages.length > 0);
  const composerText = useComposerStore((s) => s.text);
  const setText = useComposerStore((s) => s.setText);
  const [terminalOpen, setTerminalOpen] = useState(false);
  const [terminalExpanded, setTerminalExpanded] = useState(false);
  const memorySuggestions = useMemorySuggestions();
  const chatSearch = useChatSearch();

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if (e.metaKey && !e.shiftKey && e.key === "f" && hasMessages) {
        e.preventDefault();
        e.stopPropagation();
        chatSearch.isOpen ? chatSearch.close() : chatSearch.open();
      }
    }
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [hasMessages, chatSearch]);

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
      {chatSearch.isOpen && (
        <ChatSearch
          query={chatSearch.query}
          matchCount={chatSearch.matches.length}
          currentIndex={chatSearch.currentIndex}
          onQueryChange={chatSearch.setQuery}
          onNext={chatSearch.nextMatch}
          onPrev={chatSearch.prevMatch}
          onClose={chatSearch.close}
        />
      )}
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
            <SuggestionChips onChipClick={handleChipClick} suggestions={memorySuggestions} />
          </div>
        </div>
      ) : (
        /* User started typing but no messages yet — show empty spacer */
        <div className="flex-1" />
      )}

      {/* Terminal panel — tool execution output log (GAP-A3) */}
      <TerminalPanel
        open={terminalOpen}
        onClose={() => { setTerminalOpen(false); setTerminalExpanded(false); }}
        expanded={terminalExpanded}
        onToggleExpand={() => setTerminalExpanded((v) => !v)}
      />

      {/* Composer -- fixed at bottom of pane */}
      <div className="relative">
        {/* Terminal toggle button — bottom-right of composer area */}
        {!terminalOpen && (
          <button
            onClick={() => setTerminalOpen(true)}
            className="absolute -top-7 right-4 flex items-center gap-1 px-2 py-0.5 rounded-t text-[10px] font-mono hover:bg-[var(--color-bg-raised)] transition-colors"
            style={{
              color: "var(--color-fg-tertiary)",
              background: "var(--color-bg-panel)",
              border: "1px solid var(--color-border-subtle)",
              borderBottom: "none",
            }}
            aria-label="Open terminal"
          >
            Terminal
          </button>
        )}
        <Composer />
      </div>
    </div>
  );
}
