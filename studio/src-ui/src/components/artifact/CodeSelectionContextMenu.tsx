/**
 * CodeSelectionContextMenu — right-click context menu for code selections.
 *
 * Wraps the Monaco editor container and shows a custom context menu when
 * text is selected. Menu items:
 * - "Ask Helios to rewrite this selection" (primary) — calls handleRewrite
 * - "Explain this code" (secondary) — calls handleExplain
 * - Separator
 * - Cut / Copy / Paste — delegates to standard clipboard operations
 *
 * When no text is selected, only standard Cut/Copy/Paste items appear.
 *
 * Uses @radix-ui/react-context-menu via the radix-ui unified package.
 * Intercepts the browser right-click via onContextMenu to prevent Monaco's
 * own context menu from firing.
 *
 * @module
 */
import { type ReactNode, useCallback } from "react";
import * as ContextMenu from "@radix-ui/react-context-menu";

interface CodeSelectionContextMenuProps {
  /** Children (the Monaco editor container). */
  children: ReactNode;
  /** Whether text is currently selected in the editor. */
  hasSelection: boolean;
  /** Callback to prefill composer with rewrite prompt. */
  onRewrite: () => void;
  /** Callback to prefill composer with explain prompt. */
  onExplain: () => void;
}

/**
 * Context menu wrapper for the code editor.
 *
 * The Radix ContextMenu.Trigger wraps the editor container and intercepts
 * right-click events. This prevents Monaco's built-in context menu from
 * appearing (we set contextmenu: false on Monaco when this wrapper is active).
 */
export function CodeSelectionContextMenu({
  children,
  hasSelection,
  onRewrite,
  onExplain,
}: CodeSelectionContextMenuProps) {
  const handleCut = useCallback(() => {
    document.execCommand("cut");
  }, []);

  const handleCopy = useCallback(() => {
    document.execCommand("copy");
  }, []);

  const handlePaste = useCallback(() => {
    void navigator.clipboard.readText().then((text) => {
      document.execCommand("insertText", false, text);
    });
  }, []);

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <div className="h-full w-full">{children}</div>
      </ContextMenu.Trigger>

      <ContextMenu.Portal>
        <ContextMenu.Content
          className="z-50 min-w-[200px] rounded-[var(--radius-md,6px)] border py-[4px]"
          style={{
            backgroundColor: "var(--color-bg-raised, #1A1816)",
            borderColor: "var(--color-border-subtle, #2A2724)",
            boxShadow: "0 8px 24px rgba(0,0,0,0.4)",
            fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
            fontSize: "13px",
          }}
        >
          {/* Helios-specific items — only when text is selected */}
          {hasSelection && (
            <>
              <ContextMenu.Item
                onSelect={onRewrite}
                className="flex items-center gap-[8px] px-[12px] py-[6px] cursor-pointer outline-none select-none"
                style={{
                  color: "var(--color-fg-primary, #F5F1EB)",
                }}
                data-testid="context-menu-rewrite"
              >
                <span
                  style={{ color: "var(--color-accent, #E8833A)" }}
                  aria-hidden
                >
                  {"✎"}
                </span>
                Ask Helios to rewrite this selection
              </ContextMenu.Item>

              <ContextMenu.Item
                onSelect={onExplain}
                className="flex items-center gap-[8px] px-[12px] py-[6px] cursor-pointer outline-none select-none"
                style={{
                  color: "var(--color-fg-secondary, #A8A29A)",
                }}
                data-testid="context-menu-explain"
              >
                <span aria-hidden>{"❓"}</span>
                Explain this code
              </ContextMenu.Item>

              <ContextMenu.Separator
                className="my-[4px] mx-[8px] h-[1px]"
                style={{ backgroundColor: "var(--color-border-subtle, #2A2724)" }}
              />
            </>
          )}

          {/* Standard clipboard items */}
          <ContextMenu.Item
            onSelect={handleCut}
            className="flex items-center justify-between px-[12px] py-[6px] cursor-pointer outline-none select-none"
            style={{ color: "var(--color-fg-secondary, #A8A29A)" }}
          >
            <span>Cut</span>
            <span
              className="text-[11px]"
              style={{ color: "var(--color-fg-tertiary, #6E6963)" }}
            >
              {"⌘"}X
            </span>
          </ContextMenu.Item>

          <ContextMenu.Item
            onSelect={handleCopy}
            className="flex items-center justify-between px-[12px] py-[6px] cursor-pointer outline-none select-none"
            style={{ color: "var(--color-fg-secondary, #A8A29A)" }}
          >
            <span>Copy</span>
            <span
              className="text-[11px]"
              style={{ color: "var(--color-fg-tertiary, #6E6963)" }}
            >
              {"⌘"}C
            </span>
          </ContextMenu.Item>

          <ContextMenu.Item
            onSelect={handlePaste}
            className="flex items-center justify-between px-[12px] py-[6px] cursor-pointer outline-none select-none"
            style={{ color: "var(--color-fg-secondary, #A8A29A)" }}
          >
            <span>Paste</span>
            <span
              className="text-[11px]"
              style={{ color: "var(--color-fg-tertiary, #6E6963)" }}
            >
              {"⌘"}V
            </span>
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
