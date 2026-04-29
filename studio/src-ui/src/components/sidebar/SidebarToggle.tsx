/**
 * SidebarToggle — tab bar at the top of the sidebar to switch between
 * Agent (session list) and Files (file tree) panels.
 *
 * Phase 14a Task 7: Two icon buttons with active/inactive styling.
 * Keyboard shortcut Cmd+Shift+E toggles between modes (handled in Shell).
 *
 * Visual spec:
 * - Height: 32px row below SidebarHeader
 * - Active: accent left border + bg-raised background
 * - Inactive: transparent, hover shows bg-raised
 * - Icons: Bot (Agent), FolderTree (Files) from lucide-react, 16px
 */

import { Bot, FolderTree } from "lucide-react";
import {
  Tooltip,
  TooltipTrigger,
  TooltipContent,
  TooltipProvider,
} from "@/components/ui/tooltip";
import type { SidebarMode } from "../../stores/workspace-store";

interface SidebarToggleProps {
  /** Current active mode. */
  mode: SidebarMode;
  /** Callback when mode changes. */
  onModeChange: (mode: SidebarMode) => void;
}

const toggleItems: Array<{
  mode: SidebarMode;
  label: string;
  shortcut: string;
  Icon: typeof Bot;
}> = [
  { mode: "agent", label: "Agent", shortcut: "", Icon: Bot },
  { mode: "files", label: "Files", shortcut: "⌘⇧E", Icon: FolderTree },
];

export function SidebarToggle({ mode, onModeChange }: SidebarToggleProps) {
  return (
    <TooltipProvider delayDuration={150}>
      <div
        data-testid="sidebar-toggle"
        role="tablist"
        aria-label="Sidebar panels"
        className="flex items-center shrink-0 border-b border-[var(--color-border-subtle)]"
        style={{ height: "32px", padding: "0 8px", gap: "2px" }}
      >
        {toggleItems.map(({ mode: itemMode, label, shortcut, Icon }) => {
          const isActive = mode === itemMode;
          return (
            <Tooltip key={itemMode}>
              <TooltipTrigger asChild>
                <button
                  type="button"
                  role="tab"
                  aria-selected={isActive}
                  aria-label={label}
                  data-testid={`sidebar-toggle-${itemMode}`}
                  onClick={() => onModeChange(itemMode)}
                  className="flex items-center justify-center rounded-[var(--radius-sm)]"
                  style={{
                    width: "28px",
                    height: "24px",
                    color: isActive
                      ? "var(--color-accent)"
                      : "var(--color-fg-tertiary)",
                    backgroundColor: isActive
                      ? "var(--color-bg-raised)"
                      : "transparent",
                    borderLeft: isActive
                      ? "2px solid var(--color-accent)"
                      : "2px solid transparent",
                    transition:
                      "color 150ms cubic-bezier(0.22, 1, 0.36, 1), background-color 150ms cubic-bezier(0.22, 1, 0.36, 1), border-color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
                  }}
                >
                  <Icon size={16} strokeWidth={1.5} />
                </button>
              </TooltipTrigger>
              <TooltipContent side="bottom">
                {label}
                {shortcut && (
                  <span className="ml-2 text-[10px] opacity-60">
                    {shortcut}
                  </span>
                )}
              </TooltipContent>
            </Tooltip>
          );
        })}
      </div>
    </TooltipProvider>
  );
}
