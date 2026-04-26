/**
 * SettingsSidebar -- 200px left navigation panel for the Settings modal.
 *
 * Features:
 * - Search input with Lucide Search icon filters both section headers and
 *   nav items simultaneously. Sections with 0 visible items are hidden.
 * - NavSection groups with uppercase 12px labels.
 * - NavItem buttons with active accent left-border (2px, --accent).
 * - ARIA: role="navigation" aria-label="Settings sections"; items role="menuitem".
 *
 * Design spec (12-UI-SPEC.md SET-03):
 * - Width: 200px, bg: var(--bg-panel, #1A1816)
 * - Active item: border-l-2 border-[var(--accent)] font-medium text-[var(--fg-primary)]
 * - Inactive: text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]
 * - Section label: 12px uppercase var(--fg-secondary)
 */
import { Search } from "lucide-react";
import type { NavItem as NavItemType } from "./SettingsPanel";

interface SettingsSidebarProps {
  /** Current search query string. */
  searchQuery: string;
  /** Called when the search input value changes. */
  onSearchChange: (query: string) => void;
  /** The currently active section id. */
  activeSection: string;
  /** Called when a nav item is selected. */
  onSectionSelect: (id: string) => void;
  /** Full nav configuration to render. */
  navConfig: Array<{
    section: string;
    items: NavItemType[];
  }>;
}

/**
 * Left navigation sidebar with search filtering.
 */
export function SettingsSidebar({
  searchQuery,
  onSearchChange,
  activeSection,
  onSectionSelect,
  navConfig,
}: SettingsSidebarProps) {
  const query = searchQuery.toLowerCase();

  return (
    <nav
      role="navigation"
      aria-label="Settings sections"
      className="flex flex-col gap-[8px] py-[16px]"
      style={{
        width: "200px",
        minWidth: "200px",
        backgroundColor: "var(--bg-panel,#1A1816)",
        borderRight: "1px solid var(--border-subtle,#2A2724)",
      }}
    >
      {/* Search input */}
      <div className="relative px-[12px] mb-[8px]">
        <Search
          className="absolute left-[20px] top-1/2 -translate-y-1/2 pointer-events-none"
          style={{ width: "14px", height: "14px", color: "var(--fg-tertiary,#6E6963)" }}
        />
        <input
          type="search"
          placeholder="Search settings..."
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          className="w-full rounded-[6px] py-[6px] pl-[32px] pr-[8px] text-[14px] outline-none"
          style={{
            backgroundColor: "var(--bg-raised,#24211E)",
            border: "1px solid var(--border-subtle,#2A2724)",
            color: "var(--fg-primary,#F5F1EB)",
            caretColor: "var(--accent,#E8833A)",
          }}
          aria-label="Search settings"
        />
      </div>

      {/* Nav sections */}
      <div className="flex flex-col gap-[4px] overflow-y-auto px-[8px]">
        {navConfig.map(({ section, items }) => {
          // Filter items by search query
          const visibleItems = query
            ? items.filter(
                (item) =>
                  item.label.toLowerCase().includes(query) ||
                  section.toLowerCase().includes(query),
              )
            : items;

          // Hide entire section if no items match
          if (visibleItems.length === 0) return null;

          return (
            <div key={section} className="flex flex-col gap-[2px]">
              {/* Section heading */}
              <span
                className="px-[8px] pb-[2px] pt-[8px] text-[12px] font-[450] uppercase leading-[1.4] tracking-[+0.005em]"
                style={{ color: "var(--fg-secondary,#A8A29A)" }}
              >
                {section}
              </span>

              {/* Nav items */}
              {visibleItems.map((item) => {
                const isActive = activeSection === item.id;
                return (
                  <button
                    key={item.id}
                    role="menuitem"
                    aria-current={isActive ? "page" : undefined}
                    aria-disabled={item.disabled ? "true" : undefined}
                    disabled={item.disabled}
                    onClick={() => {
                      if (!item.disabled) onSectionSelect(item.id);
                    }}
                    className="flex items-center rounded-[6px] px-[8px] text-[14px] leading-[1.45] transition-colors duration-[80ms]"
                    style={{
                      height: "32px",
                      borderLeft: isActive
                        ? "2px solid var(--accent,#E8833A)"
                        : "2px solid transparent",
                      fontWeight: isActive ? 500 : 400,
                      color: isActive
                        ? "var(--fg-primary,#F5F1EB)"
                        : item.disabled
                          ? "var(--fg-tertiary,#6E6963)"
                          : "var(--fg-secondary,#A8A29A)",
                      cursor: item.disabled ? "default" : "pointer",
                      pointerEvents: item.disabled ? "none" : undefined,
                      backgroundColor: "transparent",
                      border: "none",
                      outline: "none",
                      width: "100%",
                      textAlign: "left",
                    }}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          );
        })}
      </div>
    </nav>
  );
}
