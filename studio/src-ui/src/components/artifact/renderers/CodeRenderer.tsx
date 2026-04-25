/**
 * CodeRenderer — placeholder for GREEN phase.
 * Full Monaco integration implemented in Task 2.
 */
export default function CodeRenderer({
  content,
  language,
  artifactId,
}: {
  content: string;
  language?: string;
  artifactId: string;
}) {
  return (
    <div data-testid={`code-renderer-${artifactId}`}>
      <pre>{content}</pre>
      {language && <span data-language={language} />}
    </div>
  );
}
