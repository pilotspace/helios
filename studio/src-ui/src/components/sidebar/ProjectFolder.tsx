/**
 * ProjectFolder -- collapsible folder row for project-grouped sessions.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Row height: 32px; left padding 8px; right padding 12px
 * - Leading icon: FolderClosed (collapsed) / FolderOpen (expanded) at 16px
 * - Label: 13px / 400 / --fg-secondary inactive, --fg-primary active
 * - Chevron: ChevronRight at 12px, right-aligned, rotates 90deg when expanded
 * - Chevron rotation: 150ms easeOutQuint transition
 * - Active project: --accent-weak background
 * - Hover: reveal + and ... icons at 16px
 * - Empty: "No conversations yet" in --fg-tertiary 12px/400
 *
 * Virtualizer integration:
 * - Renders as a 32px row matching the "folder-header" item type
 * - When expanded, child sessions follow as "folder-session" items in the flat list
 * - Expand/collapse is managed by parent (SessionList) via onSelect callback
 */

import { useState } from "react";
import {
  FolderClosed,
  FolderOpen,
  ChevronRight,
  Plus,
  MoreHorizontal,
} from "lucide-react";

interface ProjectFolderProps {
  /** Project identifier. */
  projectId: string;
  /** Display name for the project folder. */
  name: string;
  /** Whether this project is the active project. */
  isActive: boolean;
  /** Whether the folder is expanded (controlled by parent). */
  expanded?: boolean;
  /** Child content (rendered below the folder row when expanded). */
  children: React.ReactNode;
  /** Called when user clicks the folder row to toggle expand/collapse. */
  onSelect: (id: string) => void;
}

export function ProjectFolder({
  projectId,
  name,
  isActive,
  expanded = false,
  children,
  onSelect,
}: ProjectFolderProps) {
  const [hovered, setHovered] = useState(false);

  const FolderIcon = expanded ? FolderOpen : FolderClosed;

  return (
    <div data-testid="project-folder">
      {/* Folder header row */}
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => onSelect(projectId)}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        className="group relative flex items-center w-full text-left outline-none"
        style={{
          height: "32px",
          paddingLeft: "8px",
          paddingRight: "12px",
          backgroundColor: isActive
            ? "var(--color-accent-weak)"
            : "transparent",
          cursor: "pointer",
        }}
      >
        {/* Folder icon */}
        <FolderIcon
          size={16}
          strokeWidth={1.5}
          style={{ color: "var(--color-fg-secondary)", flexShrink: 0 }}
        />

        {/* Folder name */}
        <span
          className="truncate flex-1 ml-[6px]"
          style={{
            fontSize: "13px",
            fontWeight: 400,
            color: isActive
              ? "var(--color-fg-primary)"
              : "var(--color-fg-secondary)",
          }}
        >
          {name}
        </span>

        {/* Hover action icons: + and ... */}
        {hovered && (
          <div className="flex items-center gap-[4px] mr-[4px]">
            <span
              role="button"
              tabIndex={-1}
              aria-label="New conversation in project"
              onClick={(e) => {
                e.stopPropagation();
                // Stub: new conversation in project -- wired in future plan
              }}
              className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
              style={{ width: "16px", height: "16px" }}
            >
              <Plus size={14} strokeWidth={1.5} />
            </span>
            <span
              role="button"
              tabIndex={-1}
              aria-label="Project options"
              onClick={(e) => {
                e.stopPropagation();
                // Stub: project options menu -- wired in future plan
              }}
              className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
              style={{ width: "16px", height: "16px" }}
            >
              <MoreHorizontal size={14} strokeWidth={1.5} />
            </span>
          </div>
        )}

        {/* Chevron indicator with rotation animation */}
        <ChevronRight
          size={12}
          strokeWidth={1.5}
          style={{
            color: "var(--color-fg-secondary)",
            flexShrink: 0,
            transform: `rotate(${expanded ? 90 : 0}deg)`,
            transition: "transform 150ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        />
      </button>

      {/* Expanded children (rendered by parent virtualizer, not here) */}
      {expanded && children}
    </div>
  );
}
