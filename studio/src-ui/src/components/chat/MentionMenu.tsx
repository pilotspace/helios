/**
 * MentionMenu — two-level category → item picker for @mentions.
 *
 * Triggered when the user types "@" anywhere in the composer.
 * Level 1: category list (Files, URLs, Past chats, Artifacts, Memory, MCP tools).
 * Level 2: mock item list for the selected category (real data in later phases).
 *
 * Selecting an item calls `onSelect` with a `MentionChip`; the chip is rendered
 * above the textarea by `MentionChipDisplay`.
 *
 * Keyboard behaviour:
 * - Arrow up/down: cmdk native navigation
 * - Enter: select category or item
 * - Esc: if in item list → go back to categories; if in category list → close menu
 * - Backspace on empty search in item list → go back to categories
 *
 * Phase 3 uses hardcoded mock data. Real data sources wired in respective phases.
 */
import { useState, useCallback, type KeyboardEvent, type RefObject } from "react";
import {
  Command,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandGroup,
  CommandItem,
} from "../ui/command";
import { Popover, PopoverContent, PopoverAnchor } from "../ui/popover";
import {
  File,
  Globe,
  MessageCircle,
  Box,
  Brain,
  Wrench,
  ChevronRight,
  ArrowLeft,
} from "lucide-react";
import type { MentionChip } from "../../types/chat";

interface MentionMenuProps {
  /** Whether the popover is open. */
  open: boolean;
  /** Close the menu (removes "@" from composer per UI-SPEC). */
  onClose: () => void;
  /** Called when the user selects a mention item. */
  onSelect: (chip: MentionChip) => void;
  /** Ref to the composer wrapper for popover anchoring. */
  anchorRef: RefObject<HTMLElement | null>;
}

/** Category definitions — icons are lucide-react components. */
const MENTION_CATEGORIES = [
  { id: "files" as const, label: "Files", Icon: File },
  { id: "urls" as const, label: "URLs", Icon: Globe },
  { id: "past-chats" as const, label: "Past chats", Icon: MessageCircle },
  { id: "artifacts" as const, label: "Artifacts", Icon: Box },
  { id: "memory" as const, label: "Memory", Icon: Brain },
  { id: "mcp-tools" as const, label: "MCP tools", Icon: Wrench },
] as const;

type CategoryId = (typeof MENTION_CATEGORIES)[number]["id"];

/** Phase 3 mock items per category. Real data fetched in respective phases. */
const MOCK_ITEMS: Record<CategoryId, Array<{ id: string; label: string; value: string; path?: string }>> = {
  files: [
    { id: "f1", label: "main.rs", value: "src/main.rs", path: "src/main.rs" },
    { id: "f2", label: "Cargo.toml", value: "Cargo.toml", path: "Cargo.toml" },
    { id: "f3", label: "README.md", value: "README.md", path: "README.md" },
  ],
  urls: [
    { id: "u1", label: "docs.rs", value: "https://docs.rs", path: "https://docs.rs" },
  ],
  "past-chats": [
    { id: "c1", label: "Debug session #42", value: "session-42" },
  ],
  artifacts: [
    { id: "a1", label: "Component diagram", value: "artifact-001" },
  ],
  memory: [
    { id: "m1", label: "Project preferences", value: "mem-001" },
  ],
  "mcp-tools": [
    { id: "t1", label: "serena.find_symbol", value: "mcp__serena__find_symbol" },
  ],
};

export function MentionMenu({ open, onClose, onSelect, anchorRef }: MentionMenuProps) {
  const [selectedCategory, setSelectedCategory] = useState<CategoryId | null>(null);

  // Reset category when menu closes
  const handleClose = useCallback(() => {
    setSelectedCategory(null);
    onClose();
  }, [onClose]);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLDivElement>) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (selectedCategory !== null) {
          // Go back to category list
          setSelectedCategory(null);
        } else {
          handleClose();
        }
        return;
      }
      // Backspace on empty search in item list → go back to categories
      if (e.key === "Backspace" && selectedCategory !== null) {
        const input = e.currentTarget.querySelector<HTMLInputElement>("[cmdk-input]");
        if (input && input.value === "") {
          e.preventDefault();
          setSelectedCategory(null);
        }
      }
    },
    [selectedCategory, handleClose]
  );

  const handleItemSelect = useCallback(
    (item: { id: string; label: string; value: string; path?: string }) => {
      if (!selectedCategory) return;
      const chip: MentionChip = {
        id: crypto.randomUUID(),
        category: selectedCategory,
        label: item.label,
        value: item.value,
        path: item.path,
      };
      onSelect(chip);
      setSelectedCategory(null);
    },
    [selectedCategory, onSelect]
  );

  const categoryMeta = selectedCategory
    ? MENTION_CATEGORIES.find((c) => c.id === selectedCategory)
    : null;

  return (
    <Popover open={open}>
      <PopoverAnchor ref={anchorRef as RefObject<HTMLDivElement>} />
      <PopoverContent
        side="top"
        align="start"
        sideOffset={8}
        onOpenAutoFocus={(e) => e.preventDefault()}
        onInteractOutside={handleClose}
        className="w-[360px] max-h-[280px] p-0 shadow-[0_8px_32px_rgba(0,0,0,0.4)]"
        style={{
          background: "var(--color-bg-raised)",
          border: "1px solid var(--color-border-subtle)",
          borderRadius: "var(--radius-md)",
        }}
      >
        <Command
          className="bg-transparent"
          loop
          aria-label="Mention"
          onKeyDown={handleKeyDown}
        >
          {selectedCategory !== null && categoryMeta ? (
            // ----------------------------------------------------------------
            // Level 2: item list for the selected category
            // ----------------------------------------------------------------
            <>
              {/* Back header */}
              <button
                type="button"
                onClick={() => setSelectedCategory(null)}
                className="flex items-center gap-[var(--spacing-xs)] w-full px-[var(--spacing-sm)] h-[36px] text-[13px] font-[450] hover:bg-[var(--color-bg-panel)] transition-colors"
                style={{
                  color: "var(--color-fg-primary)",
                  borderBottom: "1px solid var(--color-border-subtle)",
                  transitionDuration: "var(--duration-instant)",
                }}
              >
                <ArrowLeft className="w-[14px] h-[14px]" style={{ color: "var(--color-fg-secondary)" }} />
                <categoryMeta.Icon className="w-[14px] h-[14px]" style={{ color: "var(--color-fg-secondary)" }} />
                <span>{categoryMeta.label}</span>
              </button>
              <CommandInput
                placeholder={`Search ${categoryMeta.label.toLowerCase()}...`}
                autoFocus
                className="h-[36px] text-[13px]"
                style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
              />
              <CommandList className="max-h-[200px] overflow-y-auto">
                <CommandEmpty
                  className="py-[var(--spacing-md)] text-center text-[13px]"
                  style={{ color: "var(--color-fg-tertiary)" }}
                >
                  No items found.
                </CommandEmpty>
                <CommandGroup>
                  {MOCK_ITEMS[selectedCategory].map((item) => (
                    <CommandItem
                      key={item.id}
                      value={`${item.label} ${item.path ?? ""}`}
                      onSelect={() => handleItemSelect(item)}
                      className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                      style={{ color: "var(--color-fg-primary)" }}
                    >
                      <categoryMeta.Icon
                        className="w-[14px] h-[14px] flex-shrink-0"
                        style={{ color: "var(--color-fg-secondary)" }}
                      />
                      <span className="font-[450]">{item.label}</span>
                      {item.path && (
                        <span
                          className="ml-auto text-[11px] truncate max-w-[160px]"
                          style={{ color: "var(--color-fg-secondary)" }}
                        >
                          {item.path}
                        </span>
                      )}
                    </CommandItem>
                  ))}
                </CommandGroup>
              </CommandList>
            </>
          ) : (
            // ----------------------------------------------------------------
            // Level 1: category list
            // ----------------------------------------------------------------
            <>
              <CommandInput
                placeholder="Search categories..."
                autoFocus
                className="h-[36px] text-[13px]"
                style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
              />
              <CommandList className="max-h-[240px] overflow-y-auto">
                <CommandEmpty
                  className="py-[var(--spacing-md)] text-center text-[13px]"
                  style={{ color: "var(--color-fg-tertiary)" }}
                >
                  No categories found.
                </CommandEmpty>
                <CommandGroup>
                  {MENTION_CATEGORIES.map(({ id, label, Icon }) => (
                    <CommandItem
                      key={id}
                      value={label}
                      onSelect={() => setSelectedCategory(id)}
                      className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                      style={{ color: "var(--color-fg-primary)" }}
                    >
                      <Icon
                        className="w-[16px] h-[16px] flex-shrink-0"
                        style={{ color: "var(--color-fg-secondary)" }}
                      />
                      <span className="font-[450]">{label}</span>
                      <ChevronRight
                        className="w-[14px] h-[14px] ml-auto"
                        style={{ color: "var(--color-fg-tertiary)" }}
                      />
                    </CommandItem>
                  ))}
                </CommandGroup>
              </CommandList>
            </>
          )}
        </Command>
      </PopoverContent>
    </Popover>
  );
}
