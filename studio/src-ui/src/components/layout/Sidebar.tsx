import { useState } from "react";

/**
 * Session sidebar — 280px default, 56px icon rail collapsed.
 * Phase 2: placeholder structure with empty state copy from UI-SPEC copywriting contract.
 * Phase 4: real session list, search, project folders.
 */
export function Sidebar() {
  const [collapsed, setCollapsed] = useState(false);

  return (
    <aside
      data-testid="sidebar"
      className="flex flex-col shrink-0 bg-[var(--color-bg-panel)] border-r border-[var(--color-border-subtle)] overflow-hidden"
      style={{
        width: collapsed ? "var(--layout-sidebar-collapsed)" : "var(--layout-sidebar)",
        transition: `width var(--motion-sidebar-collapse)`,
      }}
    >
      {/* Sidebar header */}
      <div className="flex items-center justify-between px-[var(--spacing-sm)] pr-[var(--spacing-sidebar-right)] h-[var(--spacing-xl)]">
        {!collapsed && (
          <span className="text-ui-default text-[var(--color-fg-primary)]">
            Sessions
          </span>
        )}
        <button
          onClick={() => setCollapsed(!collapsed)}
          className="p-[var(--spacing-xs)] rounded-[var(--radius-sm)] text-[var(--color-fg-secondary)] hover:bg-[var(--color-bg-raised)] transition-colors"
          style={{ transitionDuration: "var(--duration-fast)" }}
          aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        >
          {collapsed ? ">" : "<"}
        </button>
      </div>

      {/* Empty state — copy from UI-SPEC copywriting contract */}
      {!collapsed && (
        <div className="flex-1 flex flex-col items-center justify-center px-[var(--spacing-md)] text-center">
          <p className="text-ui-default text-[var(--color-fg-secondary)]">
            No conversations yet
          </p>
          <p className="text-ui-micro text-[var(--color-fg-tertiary)] mt-[var(--spacing-xs)]">
            Press {"⌘"}Shift+O to start one.
          </p>
        </div>
      )}
    </aside>
  );
}
