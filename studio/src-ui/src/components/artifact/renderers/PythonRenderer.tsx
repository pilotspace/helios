/**
 * Stub Python renderer — placeholder for Plan 07-06.
 * Replaced with Pyodide Worker implementation in that plan.
 */
export default function PythonRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`python-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      Python renderer (Plan 06) — {content.length} chars
    </div>
  );
}
