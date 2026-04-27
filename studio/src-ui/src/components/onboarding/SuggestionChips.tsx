/**
 * SuggestionChips — four artifact-calibrated prompt starters.
 *
 * Each chip pre-fills the Composer when clicked (does NOT auto-submit).
 * Entrance animation uses CSS stagger (60ms per chip):
 * - Default: 200ms fade + 8px translateY (ease-out)
 * - Reduced motion: 80ms opacity only
 *
 * Per UI-SPEC Section J:
 * - 4 chips with BarChart2, Layout, Table, FileText icons
 * - Padding: 10px vertical / 16px horizontal, border-radius 8px
 * - bg-panel, hover: --accent-weak, border: 1px --border-subtle
 * - Focus ring: 2px #E8833A (keyboard nav)
 * - role="button", aria-label="Suggestion: {text}", tabIndex=0
 */
import { BarChart2, Layout, Table, FileText, Brain } from "lucide-react";

/** Chip definitions: text and Lucide icon per UI-SPEC Section J. */
const STATIC_CHIPS = [
  { text: "Build an interactive dashboard for…", icon: BarChart2 },
  { text: "Design a landing page for…", icon: Layout },
  { text: "Analyze this CSV with Python", icon: Table },
  { text: "Write an explainer with charts", icon: FileText },
] as const;

interface SuggestionChipsProps {
  /** Called with chip text when a chip is clicked. Caller sets Composer text. */
  onChipClick: (text: string) => void;
  /** Optional memory-based dynamic suggestions (replaces statics when provided). */
  suggestions?: Array<{ text: string; source: "memory" | "static" }>;
}

/**
 * SuggestionChips renders four prompt-starter buttons for the empty state.
 */
export function SuggestionChips({ onChipClick, suggestions }: SuggestionChipsProps) {
  const prefersReduced =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  const chips = suggestions
    ? suggestions.map((s, i) => ({
        text: s.text,
        icon: s.source === "memory" ? Brain : STATIC_CHIPS[i]?.icon ?? FileText,
      }))
    : STATIC_CHIPS.map((c) => ({ text: c.text, icon: c.icon }));

  return (
    <div
      className="flex flex-wrap justify-center gap-[8px] mt-[24px]"
      role="list"
    >
      {chips.map(({ text, icon: Icon }, index) => {
        const delayMs = index * 60;
        const animation = prefersReduced
          ? `opacity ${80}ms ease-out ${delayMs}ms both`
          : `chip-entrance 200ms ease-out ${delayMs}ms both`;

        return (
          <button
            key={text}
            type="button"
            role="button"
            aria-label={`Suggestion: ${text}`}
            tabIndex={0}
            onClick={() => onChipClick(text)}
            className="flex items-center gap-[8px] rounded-[8px] border border-[var(--color-border-subtle)] bg-[var(--color-bg-panel)] px-[16px] py-[10px] text-left text-[13px] text-[var(--color-fg-primary)] hover:bg-[var(--color-accent-weak)] hover:border-[var(--color-border-strong)] active:scale-[0.98] cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#E8833A]"
            style={{ animation }}
          >
            <Icon
              aria-hidden="true"
              size={15}
              className="shrink-0 text-[var(--color-fg-secondary)]"
            />
            <span>{text}</span>
          </button>
        );
      })}
    </div>
  );
}
