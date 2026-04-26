/**
 * CheckpointIndicator -- Subtle 4px dot in assistant message left margin.
 *
 * Each assistant turn has a checkpoint dot (4px, --border-strong color)
 * in the left margin. Hover shows "Checkpoint · [relative time]" tooltip
 * (UI-SPEC §9 — using U+00B7 middle dot per copywriting contract).
 * Click or right-click opens the RewindMenu anchored to this checkpoint.
 *
 * @module
 */
import React, { useState } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "../ui/tooltip";
import { RewindMenu } from "./RewindMenu";
import type { Checkpoint } from "../../types/agent";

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
// Props
// ---------------------------------------------------------------------------

interface CheckpointIndicatorProps {
  /** The checkpoint this dot represents. */
  checkpoint: Checkpoint;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

/**
 * Renders a 4px checkpoint dot in the message left margin.
 *
 * - Hover shows "Checkpoint · [relative time]" tooltip
 * - Left-click opens RewindMenu for this checkpoint
 * - Right-click (context menu) also opens RewindMenu
 */
export function CheckpointIndicator({ checkpoint }: CheckpointIndicatorProps) {
  const [menuOpen, setMenuOpen] = useState(false);

  const relativeTime = formatRelativeTimeMs(checkpoint.createdAt);
  // Copywriting contract: U+00B7 middle dot (not period)
  const tooltipText = `Checkpoint · ${relativeTime}`;

  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    setMenuOpen(true);
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenuOpen(true);
  };

  return (
    <RewindMenu
      checkpointId={checkpoint.id}
      anchor="click"
      onClose={() => setMenuOpen(false)}
      open={menuOpen}
      onOpenChange={setMenuOpen}
    >
      <TooltipProvider>
        <Tooltip>
          <TooltipTrigger asChild>
            {/* 4px dot in --border-strong color in the message left margin */}
            <button
              onClick={handleClick}
              onContextMenu={handleContextMenu}
              aria-label={tooltipText}
              style={{
                width: "4px",
                height: "4px",
                borderRadius: "50%",
                backgroundColor: "var(--border-strong, #3A3633)",
                border: "none",
                padding: 0,
                cursor: "pointer",
                display: "block",
                flexShrink: 0,
              }}
              className="hover:opacity-80 focus:outline-none focus:ring-1 focus:ring-[var(--border-strong,#3A3633)]"
            />
          </TooltipTrigger>
          <TooltipContent side="right">
            <span style={{ fontSize: "11px" }}>{tooltipText}</span>
          </TooltipContent>
        </Tooltip>
      </TooltipProvider>
    </RewindMenu>
  );
}
