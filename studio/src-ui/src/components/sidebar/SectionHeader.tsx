/**
 * SectionHeader -- time group header for the session sidebar.
 *
 * Renders a 24px-height label for time buckets (Today, Yesterday, etc.).
 * Purely presentational -- receives label text as a prop.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Height: 24px
 * - Text: 12px / weight 400 / uppercase / --fg-tertiary / letter-spacing +0.005em
 * - Top margin: 8px (handled by parent via first-header logic)
 */

interface SectionHeaderProps {
  /** Display label for the time group (e.g. "Today", "Yesterday"). */
  label: string;
}

export function SectionHeader({ label }: SectionHeaderProps) {
  return (
    <h3
      data-testid="section-header"
      aria-label={label}
      className="flex items-center text-[var(--color-fg-tertiary)] select-none"
      style={{
        height: "24px",
        fontSize: "12px",
        fontWeight: 400,
        textTransform: "uppercase",
        letterSpacing: "0.005em",
        paddingLeft: "8px",
      }}
    >
      {label}
    </h3>
  );
}
