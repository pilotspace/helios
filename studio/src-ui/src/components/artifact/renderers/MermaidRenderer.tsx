/**
 * Stub Mermaid renderer — placeholder for Plan 07-06.
 * Replaced with mermaid library integration in that plan.
 */
export default function MermaidRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`mermaid-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      Mermaid renderer (Plan 06) — {content.length} chars
    </div>
  );
}
