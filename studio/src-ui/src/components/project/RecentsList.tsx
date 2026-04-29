/**
 * RecentsList — list of recently opened projects for ProjectPicker.
 *
 * Each row: folder icon + name + truncated path + relative time.
 * Hover reveals pin/unpin + remove actions.
 *
 * Design tokens: warm-dark (--bg-raised, --fg-primary, --accent, etc.)
 */
import { useState } from "react";
import { Folder, Pin, PinOff, X } from "lucide-react";
import type { RecentProjectResponse } from "@/ipc/bindings";

/** Format a unix timestamp as relative time (e.g. "2 hours ago"). */
function formatRelativeTime(timestamp: number): string {
  const now = Date.now();
  const diffMs = now - timestamp;
  const seconds = Math.floor(diffMs / 1000);
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);

  if (days > 0) return days === 1 ? "1 day ago" : `${days} days ago`;
  if (hours > 0) return hours === 1 ? "1 hour ago" : `${hours} hours ago`;
  if (minutes > 0) return minutes === 1 ? "1 min ago" : `${minutes} min ago`;
  return "Just now";
}

/** Truncate a path for display, keeping the last 2 segments. */
function truncatePath(path: string, maxLen = 50): string {
  if (path.length <= maxLen) return path;
  const parts = path.split("/");
  if (parts.length <= 3) return path;
  return ".../" + parts.slice(-2).join("/");
}

interface RecentsListProps {
  recents: RecentProjectResponse[];
  onOpen: (path: string) => void;
  onPin: (path: string) => void;
  onUnpin: (path: string) => void;
  onRemove: (path: string) => void;
}

export function RecentsList({ recents, onOpen, onPin, onUnpin, onRemove }: RecentsListProps) {
  const [hoveredPath, setHoveredPath] = useState<string | null>(null);

  if (recents.length === 0) {
    return (
      <p
        className="text-[13px] py-[12px] text-center"
        style={{ color: "var(--fg-tertiary, #6E6963)" }}
      >
        No recent projects
      </p>
    );
  }

  return (
    <div className="flex flex-col" role="list" aria-label="Recent projects">
      {recents.map((recent) => (
        <div
          key={recent.path}
          role="listitem"
          className="flex items-center gap-[12px] px-[12px] py-[10px] rounded-[8px] cursor-pointer group"
          style={{
            backgroundColor:
              hoveredPath === recent.path
                ? "var(--bg-raised, #24211E)"
                : "transparent",
            transition: "background-color 150ms ease",
          }}
          onMouseEnter={() => setHoveredPath(recent.path)}
          onMouseLeave={() => setHoveredPath(null)}
          onClick={() => onOpen(recent.path)}
          onKeyDown={(e) => {
            if (e.key === "Enter") onOpen(recent.path);
          }}
          tabIndex={0}
        >
          {/* Folder icon */}
          <Folder
            size={18}
            style={{
              color: recent.pinned
                ? "var(--accent, #E8833A)"
                : "var(--fg-tertiary, #6E6963)",
              flexShrink: 0,
            }}
          />

          {/* Name + path */}
          <div className="flex flex-col flex-1 min-w-0">
            <span
              className="text-[14px] font-medium truncate"
              style={{ color: "var(--fg-primary, #F5F1EB)" }}
            >
              {recent.name}
            </span>
            <span
              className="text-[11px] truncate"
              style={{ color: "var(--fg-tertiary, #6E6963)" }}
            >
              {truncatePath(recent.path)}
            </span>
          </div>

          {/* Relative time (hidden on hover, replaced by actions) */}
          {hoveredPath !== recent.path && (
            <span
              className="text-[11px] flex-shrink-0"
              style={{ color: "var(--fg-tertiary, #6E6963)" }}
            >
              {formatRelativeTime(recent.last_opened)}
            </span>
          )}

          {/* Actions: pin/unpin + remove (shown on hover) */}
          {hoveredPath === recent.path && (
            <div className="flex items-center gap-[4px] flex-shrink-0">
              <button
                type="button"
                aria-label={recent.pinned ? "Unpin" : "Pin"}
                className="p-[4px] rounded-[4px] hover:bg-[var(--border-subtle,#2A2724)]"
                style={{ color: "var(--fg-secondary, #A8A29A)" }}
                onClick={(e) => {
                  e.stopPropagation();
                  if (recent.pinned) {
                    onUnpin(recent.path);
                  } else {
                    onPin(recent.path);
                  }
                }}
              >
                {recent.pinned ? <PinOff size={14} /> : <Pin size={14} />}
              </button>
              <button
                type="button"
                aria-label="Remove from recents"
                className="p-[4px] rounded-[4px] hover:bg-[var(--border-subtle,#2A2724)]"
                style={{ color: "var(--fg-secondary, #A8A29A)" }}
                onClick={(e) => {
                  e.stopPropagation();
                  onRemove(recent.path);
                }}
              >
                <X size={14} />
              </button>
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
