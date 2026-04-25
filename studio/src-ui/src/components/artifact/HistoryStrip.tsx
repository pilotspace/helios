/**
 * HistoryStrip -- right-edge collapsible panel showing older versions.
 *
 * 240px wide panel that slides in from the right edge with 250ms
 * easeOutExpo animation. Named versions float to top, autosaves
 * grouped chronologically descending.
 *
 * Each row: "{name or vN} . {relative time}" format.
 * Close on Escape key. Reduced-motion: no slide animation.
 *
 * @module
 */
import { useEffect, useCallback, useRef, type KeyboardEvent } from "react";
import type { VersionInfo } from "../../stores/artifact-store";
import { formatVersionLabel } from "../../hooks/use-version-history";

interface HistoryStripProps {
  /** Older versions to display (those beyond the 5 most recent). */
  versions: VersionInfo[];
  /** Whether the strip is currently open/visible. */
  isOpen: boolean;
  /** Toggle the strip open/closed. */
  onToggle: () => void;
  /** Select a version from the history strip. */
  onSelect: (versionId: string) => void;
}

/**
 * Format a timestamp into relative time (e.g., "2 days ago", "1 hour ago").
 */
function formatRelativeTime(isoTimestamp: string): string {
  const date = new Date(isoTimestamp);
  const now = new Date();
  const diffMs = now.getTime() - date.getTime();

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

/**
 * Sort versions: named versions float to top, then chronologically descending.
 */
function sortHistoryVersions(versions: VersionInfo[]): VersionInfo[] {
  const named = versions.filter((v) => v.name !== null && v.name !== "");
  const unnamed = versions.filter((v) => v.name === null || v.name === "");

  // Both groups sorted descending by version_number
  named.sort((a, b) => b.version_number - a.version_number);
  unnamed.sort((a, b) => b.version_number - a.version_number);

  return [...named, ...unnamed];
}

/**
 * Right-edge collapsible panel for older versions beyond the 5 most recent.
 * Slides in from right with easeOutExpo animation.
 */
export function HistoryStrip({
  versions,
  isOpen,
  onToggle,
  onSelect,
}: HistoryStripProps) {
  const panelRef = useRef<HTMLDivElement>(null);

  // Close on Escape key
  const handleKeyDown = useCallback(
    (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape" && isOpen) {
        onToggle();
      }
    },
    [isOpen, onToggle],
  );

  useEffect(() => {
    if (isOpen) {
      document.addEventListener("keydown", handleKeyDown);
      return () => document.removeEventListener("keydown", handleKeyDown);
    }
  }, [isOpen, handleKeyDown]);

  const sorted = sortHistoryVersions(versions);

  // Reduced-motion: check CSS and skip animation
  const motionQuery =
    typeof window !== "undefined"
      ? window.matchMedia("(prefers-reduced-motion: reduce)")
      : null;
  const reducedMotion = motionQuery?.matches ?? false;

  return (
    <div
      ref={panelRef}
      data-testid="history-strip"
      className="absolute top-0 right-0 bottom-0 z-10 flex flex-col border-l border-[var(--color-border-subtle)] overflow-hidden"
      style={{
        width: isOpen ? "240px" : "0px",
        background: "var(--color-bg-panel)",
        transition: reducedMotion
          ? "none"
          : "width 250ms cubic-bezier(0.16, 1, 0.3, 1)",
        // easeOutExpo: cubic-bezier(0.16, 1, 0.3, 1)
      }}
      role="complementary"
      aria-label="Version history"
    >
      {/* Header */}
      <div
        className="flex items-center justify-between px-[var(--spacing-sm)] border-b border-[var(--color-border-subtle)]"
        style={{ height: "28px", minHeight: "28px" }}
      >
        <span
          className="select-none whitespace-nowrap"
          style={{
            fontSize: "12px",
            fontWeight: 450,
            color: "var(--color-fg-secondary)",
          }}
        >
          History
        </span>
        <button
          type="button"
          onClick={onToggle}
          className="cursor-pointer hover:underline select-none"
          style={{
            fontSize: "12px",
            color: "var(--color-fg-tertiary)",
            background: "transparent",
            border: "none",
          }}
          aria-label="Close history panel"
        >
          Close
        </button>
      </div>

      {/* Version list */}
      <div className="flex-1 overflow-y-auto">
        {sorted.map((version) => (
          <button
            key={version.version_id}
            type="button"
            onClick={() => onSelect(version.version_id)}
            className="w-full flex items-center justify-between px-[var(--spacing-sm)] cursor-pointer hover:bg-[var(--color-bg-raised)] transition-colors"
            style={{
              height: "32px",
              minHeight: "32px",
              border: "none",
              background: "transparent",
              transitionDuration: "var(--duration-fast, 100ms)",
            }}
            data-testid={`history-item-${version.version_number}`}
          >
            <span
              className="truncate"
              style={{
                fontSize: "12px",
                fontWeight: 450,
                color: "var(--color-fg-primary)",
                maxWidth: "140px",
              }}
            >
              {formatVersionLabel(version)}
            </span>
            <span
              className="whitespace-nowrap"
              style={{
                fontSize: "11px",
                color: "var(--color-fg-tertiary)",
              }}
            >
              {formatRelativeTime(version.created_at)}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
