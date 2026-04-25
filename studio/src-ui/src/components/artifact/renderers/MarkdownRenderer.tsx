/**
 * MarkdownRenderer — placeholder for GREEN phase.
 * Full TipTap integration implemented in Task 2.
 */
export default function MarkdownRenderer({
  content,
  artifactId,
}: {
  content: string;
  artifactId: string;
}) {
  return (
    <div data-testid={`markdown-renderer-${artifactId}`}>
      <div>{content}</div>
    </div>
  );
}
