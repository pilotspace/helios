/**
 * EmptyState -- shown when the artifact pane is open but has no tabs.
 *
 * Displays a centered message encouraging the user to create artifacts.
 * Typography: Geist Sans 40px weight 500 heading per UI-SPEC.
 *
 * @module
 */

/**
 * Empty state for the artifact pane when no artifacts are open.
 */
export function EmptyState() {
  return (
    <div
      data-testid="artifact-empty-state"
      className="flex flex-col items-center justify-center h-full px-[var(--spacing-xl)]"
      style={{ paddingTop: "var(--spacing-2xl)" }}
    >
      <h2
        className="text-[var(--color-fg-primary)]"
        style={{
          fontFamily: "var(--font-sans)",
          fontSize: "40px",
          fontWeight: 500,
          lineHeight: 1.1,
          letterSpacing: "-0.025em",
        }}
      >
        No artifacts yet
      </h2>
      <p
        className="mt-[var(--spacing-md)] text-body text-[var(--color-fg-secondary)] text-center"
        style={{ maxWidth: "360px" }}
      >
        Ask Helios to build something and it will appear here.
      </p>
    </div>
  );
}
