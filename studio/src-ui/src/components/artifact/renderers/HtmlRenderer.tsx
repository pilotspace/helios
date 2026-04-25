/**
 * Stub HTML renderer — placeholder for Plan 07-05.
 * Replaced with sandboxed iframe implementation in that plan.
 */
export default function HtmlRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`html-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      HTML renderer (Plan 05) — {content.length} chars
    </div>
  );
}
