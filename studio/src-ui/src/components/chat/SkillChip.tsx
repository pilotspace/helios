/**
 * SkillChip — inline badge shown in a message turn when a skill was active.
 *
 * Appears below the assistant message content when the session activated a
 * skill (e.g. via a trigger keyword or explicit `/skill` invocation).
 * Alpha: click does nothing beyond showing a tooltip. Real activation wiring
 * lands in Phase 16 wave 3 (helios-skill → engine dispatch).
 *
 * Design: accent border, 12px text, fg-secondary colour, Lucide Puzzle icon.
 * Tooltip: "Skill active for this turn" (shown on hover).
 *
 * @module
 */
import { useState, useCallback } from "react";
import { Puzzle } from "lucide-react";

export interface SkillChipProps {
  /** Skill name to display (from SkillManifest.name). */
  skillName: string;
}

/**
 * SkillChip renders a compact badge with a puzzle-piece icon and the skill
 * name. It shows a tooltip on hover explaining the alpha state.
 */
export function SkillChip({ skillName }: SkillChipProps) {
  const [showTooltip, setShowTooltip] = useState(false);

  const handleMouseEnter = useCallback(() => setShowTooltip(true), []);
  const handleMouseLeave = useCallback(() => setShowTooltip(false), []);
  const handleFocus = useCallback(() => setShowTooltip(true), []);
  const handleBlur = useCallback(() => setShowTooltip(false), []);

  return (
    <span className="relative inline-flex items-center">
      <span
        role="status"
        aria-label={`Skill active: ${skillName}`}
        data-testid="skill-chip"
        className="inline-flex items-center gap-[4px] px-[6px] py-[2px] rounded-[var(--radius-sm)] cursor-default select-none"
        style={{
          fontSize: "12px",
          color: "var(--color-fg-secondary)",
          border: "1px solid var(--color-accent, hsl(var(--primary) / 0.4))",
          background: "var(--color-accent-subtle, hsl(var(--primary) / 0.08))",
          lineHeight: "1.4",
        }}
        tabIndex={0}
        onMouseEnter={handleMouseEnter}
        onMouseLeave={handleMouseLeave}
        onFocus={handleFocus}
        onBlur={handleBlur}
      >
        <Puzzle
          aria-hidden
          data-testid="skill-chip-icon"
          style={{
            width: "11px",
            height: "11px",
            color: "var(--color-fg-secondary)",
            flexShrink: 0,
          }}
        />
        <span data-testid="skill-chip-name">{skillName}</span>
      </span>

      {/* Tooltip — CSS-only positioning, no portal needed at 12px badge scale */}
      {showTooltip && (
        <span
          role="tooltip"
          data-testid="skill-chip-tooltip"
          className="absolute bottom-full left-0 mb-[6px] whitespace-nowrap rounded-[var(--radius-sm)] px-[8px] py-[4px] text-[11px] pointer-events-none z-50"
          style={{
            background: "var(--color-bg-overlay, hsl(var(--popover)))",
            color: "var(--color-fg-primary)",
            border: "1px solid var(--color-border-subtle)",
            boxShadow: "0 4px 12px rgba(0,0,0,0.3)",
          }}
        >
          Skill active for this turn
        </span>
      )}
    </span>
  );
}
