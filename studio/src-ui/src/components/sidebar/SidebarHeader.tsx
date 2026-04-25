/**
 * SidebarHeader -- top row of the session sidebar.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Height: 40px
 * - Collapsed: centered logo icon (24px)
 * - Expanded: [logo/text] [New chat button] [Collapse button]
 * - New chat button: Lucide SquarePen 18px, tooltip "New chat Cmd+Shift+O" (150ms delay)
 * - Collapse button: PanelLeftClose/PanelLeftOpen 18px, tooltip per collapsed state
 * - aria-label on both buttons
 */

import { SquarePen, PanelLeftClose, PanelLeftOpen, Settings } from "lucide-react";
import {
  Tooltip,
  TooltipTrigger,
  TooltipContent,
  TooltipProvider,
} from "@/components/ui/tooltip";

interface SidebarHeaderProps {
  /** Whether the sidebar is in collapsed (icon rail) state. */
  collapsed: boolean;
  /** Toggle sidebar collapsed/expanded. */
  onToggleCollapse: () => void;
  /** Create a new chat session. */
  onNewChat: () => void;
  /** Open the settings overlay. */
  onOpenSettings?: () => void;
}

export function SidebarHeader({
  collapsed,
  onToggleCollapse,
  onNewChat,
  onOpenSettings,
}: SidebarHeaderProps) {
  return (
    <TooltipProvider delayDuration={150}>
      <div
        data-testid="sidebar-header"
        className="flex items-center shrink-0"
        style={{
          height: "40px",
          padding: collapsed ? "0" : "0 8px",
          justifyContent: collapsed ? "center" : "space-between",
        }}
      >
        {collapsed ? (
          /* Collapsed: single logo icon centered */
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                aria-label="Expand sidebar"
                onClick={onToggleCollapse}
                className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)]"
                style={{
                  width: "32px",
                  height: "32px",
                  transition: "color 150ms cubic-bezier(0.22, 1, 0.36, 1), background-color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
                }}
              >
                <PanelLeftOpen size={18} strokeWidth={1.5} />
              </button>
            </TooltipTrigger>
            <TooltipContent side="right">Expand sidebar</TooltipContent>
          </Tooltip>
        ) : (
          <>
            {/* Logo / branding text */}
            <span
              className="text-[var(--color-fg-primary)] select-none"
              style={{
                fontSize: "14px",
                fontWeight: 600,
                letterSpacing: "-0.01em",
              }}
            >
              Helios
            </span>

            {/* Action buttons */}
            <div className="flex items-center gap-[4px]">
              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    aria-label="New chat"
                    onClick={onNewChat}
                    className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)]"
                    style={{
                      width: "32px",
                      height: "32px",
                      transition: "color 150ms cubic-bezier(0.22, 1, 0.36, 1), background-color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
                    }}
                  >
                    <SquarePen size={18} strokeWidth={1.5} />
                  </button>
                </TooltipTrigger>
                <TooltipContent side="bottom">
                  New chat
                  <span className="ml-2 text-[10px] opacity-60">
                    {"⌘"}Shift+O
                  </span>
                </TooltipContent>
              </Tooltip>

              {onOpenSettings && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <button
                      type="button"
                      aria-label="Settings"
                      onClick={onOpenSettings}
                      className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)]"
                      style={{
                        width: "32px",
                        height: "32px",
                        transition: "color 150ms cubic-bezier(0.22, 1, 0.36, 1), background-color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
                      }}
                    >
                      <Settings size={18} strokeWidth={1.5} />
                    </button>
                  </TooltipTrigger>
                  <TooltipContent side="bottom">Settings</TooltipContent>
                </Tooltip>
              )}

              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    aria-label="Collapse sidebar"
                    onClick={onToggleCollapse}
                    className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)]"
                    style={{
                      width: "32px",
                      height: "32px",
                      transition: "color 150ms cubic-bezier(0.22, 1, 0.36, 1), background-color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
                    }}
                  >
                    <PanelLeftClose size={18} strokeWidth={1.5} />
                  </button>
                </TooltipTrigger>
                <TooltipContent side="bottom">Collapse sidebar</TooltipContent>
              </Tooltip>
            </div>
          </>
        )}
      </div>
    </TooltipProvider>
  );
}
