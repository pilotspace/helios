/**
 * MemoryInspector — right-side inspector panel for citation details.
 *
 * Renders as a Radix Sheet (Dialog primitive) anchored to the right edge.
 * Opens when a user clicks an InlineCitationChip; closes on:
 *   - clicking the X button
 *   - pressing Escape (Radix built-in)
 *   - clicking the overlay
 *
 * Content is scoped by citation kind:
 *   scratchpad — shows the scratchpad turn text
 *   ep          — shows the full Episode JSON
 *   artifact    — shows the artifact hunk as a diff-style view
 *
 * Mounted once at app root (Shell.tsx). State lives in useMemoryInspectorStore.
 *
 * @module
 */
import { useMemoryInspectorStore } from "@/stores/memory-inspector-store";
import {
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
  SheetDescription,
} from "@/components/ui/sheet";

/**
 * MemoryInspector panel — mount once inside Shell.
 * Reads open state and content from useMemoryInspectorStore.
 */
export function MemoryInspector() {
  const open = useMemoryInspectorStore((s) => s.open);
  const target = useMemoryInspectorStore((s) => s.target);
  const content = useMemoryInspectorStore((s) => s.content);
  const loading = useMemoryInspectorStore((s) => s.loading);
  const hide = useMemoryInspectorStore((s) => s.hide);

  return (
    <Sheet open={open} onOpenChange={(o) => { if (!o) hide(); }}>
      <SheetContent
        side="right"
        className="w-[400px] sm:max-w-[400px] flex flex-col gap-0 p-0"
        aria-label="Memory inspector"
        data-testid="memory-inspector"
      >
        <SheetHeader className="border-b border-[var(--color-border-subtle)] px-4 py-3">
          <SheetTitle
            className="font-mono text-sm text-[var(--color-fg-primary)] truncate"
            data-testid="memory-inspector-title"
          >
            {content?.title ?? (target ? `${target.kind}:${target.id}` : "Memory Inspector")}
          </SheetTitle>
          <SheetDescription className="text-[11px] text-[var(--color-fg-secondary)] mt-0.5">
            {target
              ? `Citation: ${target.raw}`
              : "Click a citation chip to inspect its memory entry."}
          </SheetDescription>
        </SheetHeader>

        <div
          className="flex-1 overflow-auto px-4 py-3"
          data-testid="memory-inspector-body"
        >
          {loading && (
            <div
              className="flex items-center justify-center h-24 text-[var(--color-fg-secondary)] text-sm"
              aria-live="polite"
              aria-busy="true"
              data-testid="memory-inspector-loading"
            >
              Loading…
            </div>
          )}

          {!loading && content && (
            <InspectorBody kind={target?.kind ?? "ep"} body={content.body} />
          )}

          {!loading && !content && !target && (
            <p className="text-sm text-[var(--color-fg-secondary)]">
              Select a citation chip in the conversation to inspect its memory
              entry.
            </p>
          )}
        </div>
      </SheetContent>
    </Sheet>
  );
}

// ---------------------------------------------------------------------------
// Internal: kind-scoped body renderers
// ---------------------------------------------------------------------------

interface InspectorBodyProps {
  kind: string;
  body: string;
}

/**
 * Route body rendering by citation kind.
 * - scratchpad: plain pre-formatted text
 * - ep: JSON code block
 * - artifact: diff-style pre block
 */
function InspectorBody({ kind, body }: InspectorBodyProps) {
  if (kind === "ep") {
    return (
      <pre
        className={[
          "rounded-[var(--radius-sm)]",
          "bg-[var(--color-bg-raised)]",
          "border border-[var(--color-border-subtle)]",
          "p-3 text-[11px] leading-[1.6] font-mono",
          "text-[var(--color-fg-primary)]",
          "overflow-auto whitespace-pre-wrap break-all",
        ].join(" ")}
        data-testid="memory-inspector-episode"
        aria-label="Episode JSON"
      >
        {body}
      </pre>
    );
  }

  if (kind === "artifact") {
    return (
      <pre
        className={[
          "rounded-[var(--radius-sm)]",
          "bg-[var(--color-bg-raised)]",
          "border border-[var(--color-border-subtle)]",
          "p-3 text-[11px] leading-[1.6] font-mono",
          "text-[var(--color-fg-primary)]",
          "overflow-auto whitespace-pre",
        ].join(" ")}
        data-testid="memory-inspector-artifact"
        aria-label="Artifact hunk"
      >
        {body}
      </pre>
    );
  }

  // scratchpad — plain readable text
  return (
    <div
      className="text-sm leading-relaxed text-[var(--color-fg-primary)] whitespace-pre-wrap"
      data-testid="memory-inspector-scratchpad"
      aria-label="Scratchpad entry"
    >
      {body}
    </div>
  );
}
