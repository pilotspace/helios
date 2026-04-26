/**
 * MentionChipDisplay — chip row rendered above the textarea inside the composer chrome.
 *
 * Renders nothing when `chips` is empty.
 * Each chip shows a category icon + label + hover-reveal close X.
 * Path (if present) shown via Tooltip on hover.
 * Delete/Backspace when chip is focused removes it.
 * Container uses aria-live="polite" for screen reader announcements.
 * Chip fade-in: 120ms var(--ease-workhorse) per motion contract.
 */
import { useCallback, type KeyboardEvent } from "react";
import { X, File, Globe, MessageCircle, Box, Brain, Wrench, Crosshair } from "lucide-react";
import {
  Tooltip,
  TooltipTrigger,
  TooltipContent,
  TooltipProvider,
} from "../ui/tooltip";
import type { MentionChip } from "../../types/chat";

interface MentionChipDisplayProps {
  /** Chips to render. */
  chips: MentionChip[];
  /** Called when the user removes a chip. */
  onRemove: (id: string) => void;
}

/** Map category id to its lucide icon component. */
const CATEGORY_ICONS: Record<MentionChip["category"], typeof File> = {
  files: File,
  urls: Globe,
  "past-chats": MessageCircle,
  artifacts: Box,
  memory: Brain,
  "mcp-tools": Wrench,
  element: Crosshair,
};

export function MentionChipDisplay({ chips, onRemove }: MentionChipDisplayProps) {
  if (chips.length === 0) return null;

  return (
    <TooltipProvider>
      <div
        className="flex flex-wrap gap-[var(--spacing-xs)] px-[var(--spacing-md)] pt-[var(--spacing-sm)]"
        aria-live="polite"
        aria-label="Mentioned items"
        role="list"
      >
        {chips.map((chip) => (
          <MentionChip key={chip.id} chip={chip} onRemove={onRemove} />
        ))}
      </div>
    </TooltipProvider>
  );
}

/** Individual chip — extracted to avoid stale-closure issues with onRemove. */
function MentionChip({
  chip,
  onRemove,
}: {
  chip: MentionChip;
  onRemove: (id: string) => void;
}) {
  const CategoryIcon = CATEGORY_ICONS[chip.category];

  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLSpanElement>) => {
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        onRemove(chip.id);
      }
    },
    [chip.id, onRemove]
  );

  const chipContent = (
    <span
      role="listitem"
      tabIndex={0}
      aria-label={`${chip.category}: ${chip.label}`}
      onKeyDown={handleKeyDown}
      className="group inline-flex items-center gap-[4px] rounded-[var(--radius-sm)] px-[6px] py-[2px] text-[12px] font-[450] cursor-default outline-none focus-visible:ring-1"
      style={{
        backgroundColor: "var(--color-bg-panel)",
        color: "var(--color-fg-primary)",
        animation: "fadeIn 120ms var(--ease-workhorse) both",
      }}
    >
      <CategoryIcon
        className="w-3 h-3 flex-shrink-0"
        style={{ color: "var(--color-fg-secondary)" }}
        aria-hidden
      />
      <span>{chip.label}</span>
      <button
        type="button"
        aria-label={`Remove ${chip.label}`}
        onClick={() => onRemove(chip.id)}
        className="opacity-0 group-hover:opacity-100 ml-[2px] flex items-center transition-opacity"
        style={{ transitionDuration: "var(--duration-instant)" }}
        tabIndex={-1}
      >
        <X
          className="w-3 h-3"
          style={{ color: "var(--color-fg-secondary)" }}
          aria-hidden
        />
      </button>
    </span>
  );

  // Only show tooltip when there is a path to display
  if (!chip.path) return chipContent;

  return (
    <Tooltip>
      <TooltipTrigger asChild>{chipContent}</TooltipTrigger>
      <TooltipContent
        side="top"
        className="text-[13px] max-w-[300px] truncate"
        style={{ background: "var(--color-bg-raised)" }}
      >
        {chip.path}
      </TooltipContent>
    </Tooltip>
  );
}
