/**
 * MarkdownRenderer — progressive markdown rendering with GFM support and syntax highlighting.
 *
 * Uses react-markdown v10 (Markdown named export), remark-gfm for GFM tables /
 * strikethrough / task lists, and rehype-highlight for syntax highlighting via
 * highlight.js.
 *
 * Security (T-03-06): rehype-raw is NOT used — all HTML in markdown is escaped,
 * not rendered. `skipHtml` is explicitly set to true so inline HTML tags are
 * dropped silently rather than passed through.
 *
 * Streaming safety:
 * - Wrapped in React.memo with content + isStreaming comparison to avoid
 *   unnecessary re-renders.
 * - Tables: during streaming, incomplete table blocks (content ends with "|"
 *   on last non-whitespace line and no separator row has arrived yet) are
 *   deferred — rendered as raw code text until the full `|---|` row arrives.
 *
 * Font: code blocks use `var(--font-mono)` (Geist Mono Variable).
 */

import React, { memo, useState, useCallback } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeHighlight from "rehype-highlight";
import { Copy, Check } from "lucide-react";
// Import highlight.js dark theme — required for hljs class-based highlighting
import "highlight.js/styles/github-dark.css";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Detect whether the content ends mid-table with no separator row yet.
 * A GFM table requires a `| --- |` separator row after the header row.
 * During streaming the separator row may not have arrived yet, causing
 * react-markdown to render a broken or empty table.
 *
 * Pattern: last non-empty line ends with `|` AND we have not yet seen a
 * line that looks like a separator row (`|---|`).
 */
function hasIncompleteTable(content: string): boolean {
  const lines = content.split("\n");
  // Scan from the end to find the last pipe-containing block
  let blockStartIdx = -1;
  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i]?.trim() ?? "";
    if (line.startsWith("|")) {
      blockStartIdx = i;
    } else if (blockStartIdx !== -1) {
      // We've exited the pipe block going backwards; stop scanning
      break;
    }
  }

  if (blockStartIdx === -1) return false;

  // Extract the pipe block
  const pipeBlock = lines.slice(blockStartIdx);
  const hasSeparator = pipeBlock.some((line) =>
    /^\|[\s:|-]+\|/.test(line.trim()),
  );
  const lastPipeLine = pipeBlock[pipeBlock.length - 1]?.trim() ?? "";

  // Incomplete if the last line ends with `|` and no separator row found yet
  return lastPipeLine.endsWith("|") && !hasSeparator;
}

/**
 * Strip any trailing incomplete table from content so only complete markdown
 * is rendered. The stripped trailing text is returned as raw string.
 */
function splitAtIncompleteTable(
  content: string,
): { safe: string; raw: string } {
  const lines = content.split("\n");
  // Find start of trailing pipe block
  let blockStartIdx = lines.length;
  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i]?.trim() ?? "";
    if (line.startsWith("|")) {
      blockStartIdx = i;
    } else if (blockStartIdx !== lines.length) {
      break;
    }
  }

  if (blockStartIdx === lines.length) return { safe: content, raw: "" };

  const safe = lines.slice(0, blockStartIdx).join("\n");
  const raw = lines.slice(blockStartIdx).join("\n");
  return { safe, raw };
}

// ---------------------------------------------------------------------------
// Custom component renderers
// ---------------------------------------------------------------------------

/** Inline code — `code` without a language class. */
const InlineCode = ({
  children,
}: React.HTMLAttributes<HTMLElement>): React.ReactElement => (
  <code
    style={{ fontFamily: "var(--font-mono)" }}
    className="bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)] px-[4px] py-[1px] text-[13px]"
  >
    {children}
  </code>
);

/** Block code — rendered inside a <pre> with syntax highlighting. */
const BlockCode = ({
  children,
  className,
  ...props
}: React.HTMLAttributes<HTMLElement>): React.ReactElement => (
  <code
    {...props}
    className={className}
    style={{ fontFamily: "var(--font-mono)" }}
  >
    {children}
  </code>
);

function Pre({
  children,
}: React.HTMLAttributes<HTMLPreElement>): React.ReactElement {
  const [copied, setCopied] = useState(false);

  const handleCopy = useCallback(() => {
    const text = extractText(children);
    void navigator.clipboard.writeText(text).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    });
  }, [children]);

  return (
    <pre
      className="relative group bg-[var(--color-bg-panel)] rounded-[var(--radius-md)] overflow-x-auto text-[13px] my-[12px]"
      style={{ fontFamily: "var(--font-mono)", padding: "var(--spacing-md)" }}
    >
      <button
        onClick={handleCopy}
        className="absolute top-2 right-2 p-1 rounded opacity-0 group-hover:opacity-100 transition-opacity hover:bg-[var(--color-bg-raised)]"
        aria-label={copied ? "Copied" : "Copy code"}
      >
        {copied ? (
          <Check size={14} style={{ color: "var(--success, #5FB580)" }} />
        ) : (
          <Copy size={14} style={{ color: "var(--color-fg-tertiary, #6E6963)" }} />
        )}
      </button>
      {children}
    </pre>
  );
}

function extractText(node: React.ReactNode): string {
  if (typeof node === "string") return node;
  if (typeof node === "number") return String(node);
  if (!node) return "";
  if (Array.isArray(node)) return node.map(extractText).join("");
  if (typeof node === "object" && "props" in node) {
    const el = node as React.ReactElement<{ children?: React.ReactNode }>;
    return extractText(el.props.children);
  }
  return "";
}

const Anchor = ({
  children,
  href,
  ...props
}: React.AnchorHTMLAttributes<HTMLAnchorElement>): React.ReactElement => (
  <a
    {...props}
    href={href}
    className="text-[var(--color-accent)] underline underline-offset-2 hover:opacity-80"
    target="_blank"
    rel="noopener noreferrer"
  >
    {children}
  </a>
);

const Table = ({
  children,
  ...props
}: React.TableHTMLAttributes<HTMLTableElement>): React.ReactElement => (
  <div className="overflow-x-auto my-[12px]">
    <table
      {...props}
      className="border-collapse border border-[var(--color-border-subtle)] text-[14px] w-full"
    >
      {children}
    </table>
  </div>
);

const Th = ({
  children,
  ...props
}: React.ThHTMLAttributes<HTMLTableCellElement>): React.ReactElement => (
  <th
    {...props}
    className="border border-[var(--color-border-subtle)] px-[12px] py-[6px] text-left font-medium text-[var(--color-fg-secondary)] bg-[var(--color-bg-panel)]"
  >
    {children}
  </th>
);

const Td = ({
  children,
  ...props
}: React.TdHTMLAttributes<HTMLTableCellElement>): React.ReactElement => (
  <td
    {...props}
    className="border border-[var(--color-border-subtle)] px-[12px] py-[6px] text-[var(--color-fg-primary)]"
  >
    {children}
  </td>
);

const Paragraph = ({
  children,
  ...props
}: React.HTMLAttributes<HTMLParagraphElement>): React.ReactElement => (
  <p {...props} className="text-[var(--color-fg-primary)] mb-[0.75em] last:mb-0 leading-[1.65]">
    {children}
  </p>
);

const UnorderedList = ({
  children,
  ...props
}: React.HTMLAttributes<HTMLUListElement>): React.ReactElement => (
  <ul {...props} className="list-disc list-outside pl-[1.5em] mb-[0.75em] space-y-[0.25em]">
    {children}
  </ul>
);

const OrderedList = ({
  children,
  ...props
}: React.OlHTMLAttributes<HTMLOListElement>): React.ReactElement => (
  <ol {...props} className="list-decimal list-outside pl-[1.5em] mb-[0.75em] space-y-[0.25em]">
    {children}
  </ol>
);

const Blockquote = ({
  children,
  ...props
}: React.BlockquoteHTMLAttributes<HTMLQuoteElement>): React.ReactElement => (
  <blockquote
    {...props}
    className="border-l-[3px] border-[var(--color-border-strong)] pl-[var(--spacing-md)] italic text-[var(--color-fg-secondary)] my-[0.75em]"
  >
    {children}
  </blockquote>
);

// ---------------------------------------------------------------------------
// Shared plugins list — stable reference to avoid re-creating on each render
// ---------------------------------------------------------------------------
const REMARK_PLUGINS = [remarkGfm] as const;
const REHYPE_PLUGINS = [rehypeHighlight] as const;

// Component map — stable reference
const COMPONENTS = {
  // Distinguish inline vs block code via className
  code: ({
    className,
    children,
    ...props
  }: React.HTMLAttributes<HTMLElement>) => {
    const isBlock = /^language-/.test(className ?? "");
    if (isBlock) {
      return (
        <BlockCode className={className} {...props}>
          {children}
        </BlockCode>
      );
    }
    return <InlineCode {...props}>{children}</InlineCode>;
  },
  pre: Pre,
  a: Anchor,
  table: Table,
  th: Th,
  td: Td,
  p: Paragraph,
  ul: UnorderedList,
  ol: OrderedList,
  blockquote: Blockquote,
} as const;

// ---------------------------------------------------------------------------
// MarkdownRenderer
// ---------------------------------------------------------------------------

interface MarkdownRendererProps {
  /** Markdown content to render. May be partial during streaming. */
  content: string;
  /** When true, applies streaming safety guards (incomplete table deferral). */
  isStreaming?: boolean;
}

/**
 * Renders markdown with GFM support and syntax highlighting.
 *
 * Memoized with shallow props comparison — only re-renders when `content`
 * or `isStreaming` changes, which is correct for the 24ms batching pattern.
 */
export const MarkdownRenderer = memo(function MarkdownRenderer({
  content,
  isStreaming = false,
}: MarkdownRendererProps) {
  // During streaming, defer incomplete table blocks to prevent broken renders
  let safeContent = content;
  let rawSuffix = "";

  if (isStreaming && hasIncompleteTable(content)) {
    const split = splitAtIncompleteTable(content);
    safeContent = split.safe;
    rawSuffix = split.raw;
  }

  return (
    <div className="markdown-body text-[var(--color-fg-primary)] text-[15px] leading-[1.65]">
      <Markdown
        remarkPlugins={REMARK_PLUGINS as unknown as Parameters<typeof Markdown>[0]["remarkPlugins"]}
        rehypePlugins={REHYPE_PLUGINS as unknown as Parameters<typeof Markdown>[0]["rehypePlugins"]}
        components={COMPONENTS as Parameters<typeof Markdown>[0]["components"]}
        skipHtml={true}
      >
        {safeContent}
      </Markdown>
      {rawSuffix && (
        <span className="text-[var(--color-fg-secondary)] whitespace-pre-wrap">
          {rawSuffix}
        </span>
      )}
    </div>
  );
});
