/**
 * RewindMenu -- 4-option rewind popover for checkpoint-based time travel.
 *
 * Presents 4 restore options for a given checkpoint (AGT-08).
 * Includes a confirmation step for options 1-3 (T-10-23 mitigation).
 * Option 4 "Summarize from here" executes directly without confirmation.
 *
 * Keyboard behaviour (UI-SPEC §9):
 * - Default focus: Option 3 "Restore both"
 * - Tab navigates between options
 * - Enter confirms selected option
 * - Escape dismisses without action
 *
 * @module
 */
import React, { useState, useRef, useEffect } from "react";
import {
  MessageSquare,
  FileText,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "../ui/popover";
import { useRewind, type RewindMode } from "../../hooks/use-rewind";
import { useAgentStore } from "../../stores/agent-store";

// ---------------------------------------------------------------------------
// Relative time formatter (Unix ms -> "2m ago" string)
// ---------------------------------------------------------------------------

function formatRelativeTimeMs(timestampMs: number): string {
  const diffMs = Date.now() - timestampMs;
  if (diffMs < 0) return "just now";

  const seconds = Math.floor(diffMs / 1000);
  if (seconds < 60) return "just now";

  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;

  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;

  const days = Math.floor(hours / 24);
  if (days < 30) return `${days}d ago`;

  const months = Math.floor(days / 30);
  if (months < 12) return `${months}mo ago`;

  const years = Math.floor(months / 12);
  return `${years}y ago`;
}

// ---------------------------------------------------------------------------
// Option definitions
// ---------------------------------------------------------------------------

interface RewindOption {
  mode: RewindMode;
  label: string;
  description: string;
  Icon: React.ComponentType<{ size?: number; className?: string }>;
  needsConfirm: boolean;
}

const REWIND_OPTIONS: RewindOption[] = [
  {
    mode: "conversation",
    label: "Restore conversation",
    description: "Chat messages only, artifacts unchanged",
    Icon: MessageSquare,
    needsConfirm: true,
  },
  {
    mode: "artifacts",
    label: "Restore artifacts",
    description: "Artifact versions only, conversation unchanged",
    Icon: FileText,
    needsConfirm: true,
  },
  {
    mode: "both",
    label: "Restore both",
    description: "Conversation and artifacts to this checkpoint",
    Icon: RotateCcw,
    needsConfirm: true,
  },
  {
    mode: "summarize",
    label: "Summarize from here",
    description: "Inserts AI summary of work done since checkpoint",
    Icon: Sparkles,
    needsConfirm: false,
  },
];

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface RewindMenuProps {
  /** The checkpoint ID to rewind to. */
  checkpointId: string;
  /** How the menu was opened: via keyboard shortcut or click on indicator. */
  anchor: "keyboard" | "click";
  /** Called when the menu should close (after action or Escape). */
  onClose: () => void;
  /** Optional trigger element. If absent, renders a non-visual trigger. */
  children?: React.ReactNode;
  /** Whether the popover is currently open. */
  open?: boolean;
  /** Called when open state changes. */
  onOpenChange?: (open: boolean) => void;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

/**
 * 4-option rewind popover with confirmation step for destructive options.
 *
 * Renders inside a Radix Popover. The trigger element (checkpoint dot or
 * invisible keyboard-triggered anchor) is passed as `children`.
 */
export function RewindMenu({
  checkpointId,
  onClose,
  children,
  open,
  onOpenChange,
}: RewindMenuProps) {
  const { rewindTo } = useRewind();
  const checkpoint = useAgentStore((s) =>
    s.checkpoints.find((c) => c.id === checkpointId),
  );

  /** Which option is pending confirmation (index 0-2 for options 1-3). */
  const [pendingIdx, setPendingIdx] = useState<number | null>(null);
  /** Index of the currently focused option for keyboard nav. Defaults to 2 (Restore both). */
  const [focusIdx, setFocusIdx] = useState<number>(2);

  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);

  // Focus the default option (index 2 = Restore both) when the popover opens
  useEffect(() => {
    if (open) {
      setFocusIdx(2);
      setPendingIdx(null);
      // Defer to next tick so the popover DOM is mounted
      setTimeout(() => {
        optionRefs.current[2]?.focus();
      }, 0);
    }
  }, [open]);

  // Keyboard handler: Tab navigates options, Enter confirms, Escape dismisses
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key === "Tab") {
      e.preventDefault();
      const next = e.shiftKey
        ? (focusIdx - 1 + REWIND_OPTIONS.length) % REWIND_OPTIONS.length
        : (focusIdx + 1) % REWIND_OPTIONS.length;
      setFocusIdx(next);
      optionRefs.current[next]?.focus();
      return;
    }
  };

  const handleOptionClick = (idx: number) => {
    const option = REWIND_OPTIONS[idx]!;
    setFocusIdx(idx);
    if (option.needsConfirm) {
      setPendingIdx(idx);
    } else {
      // Option 4 (Summarize) executes immediately without confirmation
      void rewindTo(checkpointId, option.mode);
      onClose();
    }
  };

  const handleConfirm = () => {
    if (pendingIdx === null) return;
    const option = REWIND_OPTIONS[pendingIdx]!;
    void rewindTo(checkpointId, option.mode);
    onClose();
  };

  const handleCancel = () => {
    setPendingIdx(null);
  };

  /** Human-readable description of what will be removed. */
  const removalDescription = (idx: number): string => {
    const msgCount = checkpoint?.messageIds.length ?? 0;
    const artCount = checkpoint?.artifactVersionIds.length ?? 0;
    if (idx === 0) return `${msgCount} message${msgCount !== 1 ? "s" : ""}`;
    if (idx === 1) return `${artCount} artifact version${artCount !== 1 ? "s" : ""}`;
    return "both";
  };

  const relativeTime = checkpoint
    ? formatRelativeTimeMs(checkpoint.createdAt)
    : "";

  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>{children ?? <span />}</PopoverTrigger>
      <PopoverContent
        style={{ width: "320px", padding: "8px", borderRadius: "12px" }}
        className="bg-[var(--bg-raised,#24211E)] border border-[var(--border-subtle,#2A2724)]"
        onKeyDown={handleKeyDown}
      >
        {/* Header */}
        <div className="mb-2 px-1">
          <p
            style={{ fontSize: "11px", fontWeight: 400, lineHeight: 1.3 }}
            className="text-[var(--fg-secondary,#A8A29A)]"
          >
            Rewind to checkpoint
          </p>
          <p
            style={{ fontSize: "11px", fontWeight: 400, lineHeight: 1.3 }}
            className="text-[var(--fg-secondary,#A8A29A)]"
          >
            {relativeTime}
          </p>
        </div>

        {/* Option list */}
        <div className="flex flex-col gap-0.5">
          {REWIND_OPTIONS.map((option, idx) => {
            const Icon = option.Icon;
            const isPending = pendingIdx === idx;
            return (
              <div key={option.mode}>
                <button
                  ref={(el) => { optionRefs.current[idx] = el; }}
                  onClick={() => handleOptionClick(idx)}
                  style={{ fontSize: "14px", fontWeight: 450 }}
                  className={`w-full flex items-center gap-2 px-2 py-1.5 rounded text-left text-[var(--fg-primary,#F5F1EB)] hover:bg-[var(--bg-secondary,#1A1816)] focus:outline-none focus:bg-[var(--bg-secondary,#1A1816)] transition-colors ${isPending ? "bg-[var(--bg-secondary,#1A1816)]" : ""}`}
                  aria-pressed={isPending}
                >
                  <Icon size={14} className="shrink-0 text-[var(--fg-secondary,#A8A29A)]" />
                  <span>{option.label}</span>
                </button>

                {/* Confirmation row: appears inline below the selected option */}
                {isPending && (
                  <div className="mt-0.5 mb-1 pl-6 flex items-center gap-2">
                    <span
                      style={{ fontSize: "11px", fontWeight: 400 }}
                      className="text-[var(--fg-secondary,#A8A29A)]"
                    >
                      This will remove {removalDescription(idx)}.
                    </span>
                    <button
                      onClick={handleConfirm}
                      style={{ fontSize: "11px", fontWeight: 400 }}
                      className="text-[var(--accent,#E8833A)] hover:underline focus:underline focus:outline-none"
                    >
                      Confirm →
                    </button>
                    <button
                      onClick={handleCancel}
                      style={{ fontSize: "11px", fontWeight: 400 }}
                      className="text-[var(--fg-tertiary,#6E6963)] hover:underline focus:underline focus:outline-none"
                    >
                      Cancel
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </PopoverContent>
    </Popover>
  );
}
