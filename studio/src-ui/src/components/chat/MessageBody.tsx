/**
 * MessageBody — renders assistant message text with inline citation chips.
 *
 * Parses the raw text string for citation tokens ([scratchpad:N], [ep:HLC],
 * [artifact:path#range]) and renders them as InlineCitationChip components.
 * Plain text segments are rendered verbatim, preserving whitespace/newlines
 * with `whitespace-pre-wrap`.
 *
 * On chip click, calls useMemoryInspectorStore().show(token) to open the
 * MemoryInspector side panel.
 *
 * @module
 */
import { useCallback } from "react";
import { parseCitations, type CitationToken } from "@/lib/citation-parser";
import { InlineCitationChip } from "./InlineCitationChip";
import { useMemoryInspectorStore } from "@/stores/memory-inspector-store";

export interface MessageBodyProps {
  /** Raw assistant message text (may contain citation tokens). */
  text: string;
}

/**
 * Renders assistant message text with inline InlineCitationChip components
 * at every citation token position.
 */
export function MessageBody({ text }: MessageBodyProps) {
  const show = useMemoryInspectorStore((s) => s.show);
  const segments = parseCitations(text);

  return (
    <span
      className="whitespace-pre-wrap break-words"
      data-testid="message-body"
    >
      {segments.map((segment, i) => {
        if (segment.type === "text") {
          return <span key={i}>{segment.text}</span>;
        }

        return (
          <ChipWrapper key={segment.raw + i} token={segment} onShow={show} />
        );
      })}
    </span>
  );
}

// ---------------------------------------------------------------------------
// Internal: stable chip wrapper avoids recreating callbacks on every render
// ---------------------------------------------------------------------------

interface ChipWrapperProps {
  token: CitationToken;
  onShow: (token: CitationToken) => void;
}

function ChipWrapper({ token, onShow }: ChipWrapperProps) {
  const handleClick = useCallback(() => {
    onShow(token);
  }, [token, onShow]);

  // Label: the raw id portion (without kind prefix) truncated to 20 chars
  const label =
    token.id.length > 20 ? `${token.id.slice(0, 17)}…` : token.id;

  return (
    <InlineCitationChip
      kind={token.kind}
      id={token.id}
      label={label}
      onClick={handleClick}
    />
  );
}
