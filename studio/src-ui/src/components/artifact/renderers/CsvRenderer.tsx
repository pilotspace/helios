/**
 * Stub CSV renderer — placeholder for Plan 07-06.
 * Replaced with TanStack Table + Recharts implementation in that plan.
 */
export default function CsvRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`csv-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      CSV renderer (Plan 06) — {content.length} chars
    </div>
  );
}
