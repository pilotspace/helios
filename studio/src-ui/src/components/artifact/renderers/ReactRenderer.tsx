/**
 * Stub React/JSX renderer — placeholder for Plan 07-05.
 * Replaced with esbuild-wasm + iframe implementation in that plan.
 */
export default function ReactRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div
      data-testid={`react-renderer-${artifactId}`}
      className="flex items-center justify-center h-full text-[var(--fg-secondary)]"
    >
      React renderer (Plan 05) — {content.length} chars
    </div>
  );
}
