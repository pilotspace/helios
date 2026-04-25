/**
 * SessionSearch -- search input for filtering sessions in the sidebar.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Height: 36px; border-radius 8px
 * - Border: 1px --border-subtle idle, --border-strong focused
 * - Left icon: Lucide Search 16px --fg-tertiary
 * - Placeholder: "Search conversations..." -- 13px / --fg-tertiary
 * - Uses shadcn Input component
 * - role="searchbox" + aria-label="Search conversations"
 * - Filter fires on onChange with no internal debounce (parent handles 150ms debounce)
 */

import { Search } from "lucide-react";
import { Input } from "@/components/ui/input";

interface SessionSearchProps {
  /** Current search query value. */
  value: string;
  /** Called on every keystroke -- parent is responsible for debouncing. */
  onChange: (query: string) => void;
}

export function SessionSearch({ value, onChange }: SessionSearchProps) {
  return (
    <div
      data-testid="session-search"
      className="relative shrink-0"
      style={{ padding: "4px 8px 4px 8px" }}
    >
      {/* Search icon */}
      <Search
        size={16}
        strokeWidth={1.5}
        className="absolute text-[var(--color-fg-tertiary)] pointer-events-none"
        style={{
          left: "18px",
          top: "50%",
          transform: "translateY(-50%)",
        }}
      />

      <Input
        role="searchbox"
        aria-label="Search conversations"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder="Search conversations..."
        className="pl-[32px] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)]"
        style={{
          height: "36px",
          borderRadius: "8px",
          fontSize: "13px",
          borderColor: "var(--color-border-subtle)",
          backgroundColor: "transparent",
        }}
      />
    </div>
  );
}
