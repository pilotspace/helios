/**
 * Stub SVG renderer — placeholder for Plan 07-05.
 * Replaced with direct SVG embed implementation in that plan.
 */
export default function SvgRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`svg-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      SVG renderer (Plan 05) — {content.length} chars
    </div>
  );
}
