/**
 * citation-parser.ts — pure parser for inline citation tokens.
 *
 * Splits a message text string into alternating text segments and citation
 * tokens for the three canonical citation formats:
 *
 *   [scratchpad:42]              — conversation scratchpad line 42
 *   [ep:01J9...]                 — episode by HLC/ULID
 *   [artifact:src/foo.rs#10-20] — artifact hunk at path with line range
 *
 * Pure function; no side-effects; fully testable without DOM.
 *
 * @module
 */

/** Citation kind discriminator. */
export type CitationKind = "scratchpad" | "ep" | "artifact";

/** A plain text segment between citations. */
export interface TextSegment {
  type: "text";
  text: string;
}

/** A parsed citation token extracted from message text. */
export interface CitationToken {
  type: "citation";
  /** Citation kind. */
  kind: CitationKind;
  /**
   * Raw ID string after the colon.
   * - scratchpad: "42" (line number as string)
   * - ep: ULID or HLC string
   * - artifact: "src/foo.rs#10-20"
   */
  id: string;
  /** The full original token, e.g. "[scratchpad:42]". Used as React key. */
  raw: string;
}

export type ParsedSegment = TextSegment | CitationToken;

/**
 * Regex matching the three canonical citation formats.
 * Group 1: kind (scratchpad | ep | artifact)
 * Group 2: id (everything between the colon and closing bracket)
 */
const CITATION_PATTERN = /\[(scratchpad|ep|artifact):([^\]]+)\]/g;

/**
 * Parse a message text string into text segments and citation tokens.
 *
 * @param text - Raw message text, may contain zero or more citation tokens.
 * @returns Array of TextSegment and CitationToken, preserving order.
 *          Empty string input returns an empty array.
 *          Text with no citations returns a single TextSegment.
 */
export function parseCitations(text: string): ParsedSegment[] {
  if (text.length === 0) return [];

  const result: ParsedSegment[] = [];
  let lastIndex = 0;

  // Reset regex state before use (global flag persists lastIndex across calls)
  CITATION_PATTERN.lastIndex = 0;

  let match: RegExpExecArray | null;
  while ((match = CITATION_PATTERN.exec(text)) !== null) {
    const raw = match[0] as string;
    const kind = match[1] as CitationKind;
    const id = match[2] as string;
    const matchStart = match.index;

    // Capture any text before this citation
    if (matchStart > lastIndex) {
      result.push({ type: "text", text: text.slice(lastIndex, matchStart) });
    }

    result.push({ type: "citation", kind, id, raw });

    lastIndex = matchStart + raw.length;
  }

  // Capture any trailing text after the last citation
  if (lastIndex < text.length) {
    result.push({ type: "text", text: text.slice(lastIndex) });
  }

  return result;
}
