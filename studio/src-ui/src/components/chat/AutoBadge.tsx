/**
 * AutoBadge -- subtle inline text showing which model was used in Auto mode.
 *
 * UI-SPEC Section 4 (MDL-05):
 * - Position: below assistant message, 12px top margin
 * - Size: 11px micro / 400 / fg-tertiary
 * - Format: "Auto . {model name}" (middle dot separator)
 * - No background, no border -- inline text only
 * - Shown only when session is in Auto mode; hidden on explicit model pick
 */

interface AutoBadgeProps {
  /** Display name of the model used (e.g., "Claude Sonnet 4"). */
  modelName: string;
  /** Whether the badge should be visible (Auto mode active). */
  visible: boolean;
}

export function AutoBadge({ modelName, visible }: AutoBadgeProps) {
  if (!visible || !modelName) return null;

  return (
    <p
      className="text-[11px] font-normal text-[var(--color-fg-tertiary)] mt-[12px] leading-[1.3]"
      data-testid="auto-badge"
    >
      Auto
      <span className="mx-[4px]" aria-hidden="true">&middot;</span>
      {modelName}
    </p>
  );
}
