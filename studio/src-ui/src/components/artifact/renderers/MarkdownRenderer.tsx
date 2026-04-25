/**
 * MarkdownRenderer — TipTap-based rich-text display for markdown artifacts.
 *
 * Configuration per 07-UI-SPEC:
 * - editable: false (Phase 7 — Phase 8 enables editing)
 * - StarterKit extensions (heading, bold, italic, code, codeBlock, blockquote, list, link)
 * - Markdown content converted to HTML via `marked`, sanitized with DOMPurify
 * - Typography:
 *   - Body: Geist Sans 15px, --fg-primary, line-height 1.55
 *   - H1: Fraunces 28px weight 600, line-height 1.2, letter-spacing -0.02em
 *   - H2: Geist Sans 20px weight 600, line-height 1.3, letter-spacing -0.01em
 *   - Code blocks: Geist Mono 13px, --bg-raised, 8px radius, 12px padding
 *   - Inline code: Geist Mono 13px, --bg-raised, 4px horizontal padding, 2px radius
 *   - Blockquote: left border 2px --border-strong, 16px left padding, --fg-secondary
 *   - Links: --accent color, underline on hover
 *
 * Threat mitigation (T-07-09): DOMPurify sanitizes all markdown-to-HTML output
 * before passing to TipTap. TipTap StarterKit does not enable raw HTML by default.
 *
 * Default export for React.lazy compatibility.
 */
import { useEffect, useRef, useMemo } from "react";
import { useEditor, EditorContent } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import DOMPurify from "dompurify";
import { marked } from "marked";

/** Props passed from RendererRouter. */
interface MarkdownRendererProps {
  /** Raw markdown content string. */
  content: string;
  /** Artifact ID for keying. */
  artifactId: string;
}

/**
 * Convert markdown string to sanitized HTML.
 *
 * Uses `marked` for markdown-to-HTML conversion, then `DOMPurify.sanitize`
 * to strip any malicious content before passing to TipTap (T-07-09).
 */
function markdownToSafeHtml(markdown: string): string {
  const rawHtml = marked.parse(markdown, { async: false }) as string;
  return DOMPurify.sanitize(rawHtml);
}

/** TipTap extensions — StarterKit covers headings, bold, italic, code, lists, etc. */
const extensions = [
  StarterKit.configure({
    // Use default StarterKit features; codeBlock is included
  }),
];

export default function MarkdownRenderer({
  content,
  artifactId,
}: MarkdownRendererProps) {
  const prevContentRef = useRef(content);

  const safeHtml = useMemo(() => markdownToSafeHtml(content), [content]);

  const editor = useEditor({
    extensions,
    content: safeHtml,
    editable: false,
    editorProps: {
      attributes: {
        class: "tiptap-helios outline-none",
      },
    },
  });

  // Update content when prop changes
  useEffect(() => {
    if (editor && content !== prevContentRef.current) {
      prevContentRef.current = content;
      const newHtml = markdownToSafeHtml(content);
      editor.commands.setContent(newHtml);
    }
  }, [content, editor]);

  return (
    <div
      data-testid={`markdown-renderer-${artifactId}`}
      className="h-full w-full overflow-auto px-4 py-6"
    >
      {/* Scoped TipTap styles via CSS-in-JS style tag */}
      <style>{`
        .tiptap-helios {
          font-family: 'Geist Sans Variable', 'Geist Sans', system-ui, -apple-system, sans-serif;
          font-size: 15px;
          font-weight: 400;
          line-height: 1.55;
          color: var(--fg-primary, #F5F1EB);
        }

        .tiptap-helios h1 {
          font-family: 'Fraunces Variable', 'Fraunces', Georgia, serif;
          font-size: 28px;
          font-weight: 600;
          line-height: 1.2;
          letter-spacing: -0.02em;
          margin-top: 24px;
          margin-bottom: 16px;
          color: var(--fg-primary, #F5F1EB);
        }

        .tiptap-helios h1:first-child {
          margin-top: 0;
        }

        .tiptap-helios h2 {
          font-family: 'Geist Sans Variable', 'Geist Sans', system-ui, -apple-system, sans-serif;
          font-size: 20px;
          font-weight: 600;
          line-height: 1.3;
          letter-spacing: -0.01em;
          margin-top: 24px;
          margin-bottom: 12px;
          color: var(--fg-primary, #F5F1EB);
        }

        .tiptap-helios h3 {
          font-family: 'Geist Sans Variable', 'Geist Sans', system-ui, -apple-system, sans-serif;
          font-size: 17px;
          font-weight: 600;
          line-height: 1.35;
          margin-top: 20px;
          margin-bottom: 8px;
          color: var(--fg-primary, #F5F1EB);
        }

        .tiptap-helios p {
          margin-top: 0;
          margin-bottom: 12px;
        }

        .tiptap-helios pre {
          font-family: 'Geist Mono Variable', 'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace;
          font-size: 13px;
          line-height: 1.6;
          background: var(--bg-raised, #24211E);
          border-radius: 8px;
          padding: 12px;
          margin-top: 8px;
          margin-bottom: 12px;
          overflow-x: auto;
        }

        .tiptap-helios pre code {
          font-family: inherit;
          font-size: inherit;
          background: none;
          padding: 0;
          border-radius: 0;
        }

        .tiptap-helios code {
          font-family: 'Geist Mono Variable', 'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace;
          font-size: 13px;
          background: var(--bg-raised, #24211E);
          padding: 1px 4px;
          border-radius: 2px;
        }

        .tiptap-helios blockquote {
          border-left: 2px solid var(--border-strong, #3A3633);
          padding-left: 16px;
          color: var(--fg-secondary, #A8A29A);
          margin-top: 8px;
          margin-bottom: 12px;
        }

        .tiptap-helios a {
          color: var(--accent, #E8833A);
          text-decoration: none;
        }

        .tiptap-helios a:hover {
          text-decoration: underline;
        }

        .tiptap-helios ul,
        .tiptap-helios ol {
          padding-left: 24px;
          margin-top: 4px;
          margin-bottom: 12px;
        }

        .tiptap-helios li {
          margin-bottom: 4px;
        }

        .tiptap-helios hr {
          border: none;
          border-top: 1px solid var(--border-subtle, #2A2724);
          margin: 24px 0;
        }

        .tiptap-helios strong {
          font-weight: 600;
        }

        .tiptap-helios em {
          font-style: italic;
        }
      `}</style>
      <EditorContent editor={editor} />
    </div>
  );
}
