/**
 * ShortcutOverlay -- ? keyboard shortcut reference modal.
 *
 * Linear shortcut overlay pattern — read-only, 15 shortcuts in 5 groups.
 * Uses Radix Dialog (not cmdk — no search needed for a reference sheet).
 *
 * Design spec: 12-UI-SPEC.md §SET-02
 * - 560px wide, bg: var(--bg-panel, #1A1816)
 * - 150ms fade-in only (no scale — this is an information surface)
 * - 5 groups: General · Chat · Artifacts · Agent · Navigation
 * - 15 shortcuts total
 * - Escape closes; X button top-right
 *
 * @module
 */
import { X } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogTitle,
} from "@/components/ui/dialog";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface ShortcutOverlayProps {
  /** Whether the overlay is open. */
  open: boolean;
  /** Called when the open state changes. */
  onOpenChange: (open: boolean) => void;
}

// ---------------------------------------------------------------------------
// Shortcut data
// ---------------------------------------------------------------------------

interface ShortcutRow {
  label: string;
  /** Array of key strings to render as separate <kbd> elements. */
  keys: string[];
}

interface ShortcutGroup {
  name: string;
  shortcuts: ShortcutRow[];
}

const SHORTCUT_GROUPS: ShortcutGroup[] = [
  {
    name: "General",
    shortcuts: [
      { label: "New chat", keys: ["⌘", "⇧", "O"] },
      { label: "Command palette", keys: ["⌘", "K"] },
      { label: "Show shortcuts", keys: ["?"] },
      { label: "Settings", keys: ["⌘", ","] },
    ],
  },
  {
    name: "Chat",
    shortcuts: [
      { label: "Send message", keys: ["⌘", "↵"] },
      { label: "Stop generation", keys: ["⌘", "⇧", "."] },
      { label: "Edit last message", keys: ["↑"] },
      { label: "Insert newline", keys: ["⇧", "↵"] },
    ],
  },
  {
    name: "Artifacts",
    shortcuts: [
      { label: "Toggle artifact pane", keys: ["⌘", "."] },
      { label: "Detach artifact", keys: ["⌘", "⇧", "D"] },
    ],
  },
  {
    name: "Agent",
    shortcuts: [
      { label: "Agent rewind", keys: ["⌘", "⇧", "Z"] },
      { label: "Cycle permission mode", keys: ["⇧", "⇥"] },
      { label: "Agent log", keys: ["⌘", "⇧", "A"] },
    ],
  },
  {
    name: "Navigation",
    shortcuts: [
      { label: "Toggle sidebar", keys: ["⌘", "\\"] },
      { label: "Search sessions", keys: ["⌘", "F"] },
    ],
  },
];

// ---------------------------------------------------------------------------
// ShortcutRow component
// ---------------------------------------------------------------------------
function ShortcutRowItem({ label, keys }: ShortcutRow) {
  return (
    <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)] last:border-0">
      <span className="text-[14px] text-[var(--fg-primary)]">{label}</span>
      <div className="flex items-center gap-0.5">
        {keys.map((key, i) => (
          <kbd
            key={i}
            className="inline-flex items-center justify-center text-[11px] bg-[var(--border-subtle)] text-[var(--fg-tertiary)] px-1.5 py-0.5 rounded font-mono leading-none tracking-[0.005em] min-w-[20px]"
          >
            {key}
          </kbd>
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// ShortcutGroup component
// ---------------------------------------------------------------------------
function ShortcutGroupSection({ group }: { group: ShortcutGroup }) {
  return (
    <div className="mb-4 last:mb-0">
      <h3 className="text-[12px] uppercase text-[var(--fg-secondary)] tracking-[0.005em] font-medium mb-2">
        {group.name}
      </h3>
      <div>
        {group.shortcuts.map((shortcut) => (
          <ShortcutRowItem
            key={shortcut.label}
            label={shortcut.label}
            keys={shortcut.keys}
          />
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// ShortcutOverlay component
// ---------------------------------------------------------------------------

/**
 * Read-only modal overlay listing all 15 keyboard shortcuts in 5 groups.
 * Triggered by the ? key (not in a text input). Closes with Escape.
 */
export function ShortcutOverlay({ open, onOpenChange }: ShortcutOverlayProps) {
  return (
    <>
      <style>{`
        @media (prefers-reduced-motion: reduce) {
          [data-state="open"] { animation-duration: 0ms !important; }
          [data-state="closed"] { animation-duration: 0ms !important; }
        }
      `}</style>

      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent
          className="max-w-[560px] bg-[var(--bg-panel)] border-[var(--border-subtle)] p-0 overflow-hidden"
          aria-label="Keyboard Shortcuts"
          style={{ animationDuration: "150ms" }}
        >
          {/* Header */}
          <div className="flex items-center justify-between px-6 py-4 border-b border-[var(--border-subtle)]">
            <DialogTitle className="text-[20px] font-semibold text-[var(--fg-primary)] tracking-[-0.01em] font-sans">
              Keyboard Shortcuts
            </DialogTitle>
            <button
              onClick={() => onOpenChange(false)}
              className="text-[var(--fg-tertiary)] hover:text-[var(--fg-primary)] transition-colors p-1 rounded"
              aria-label="Close keyboard shortcuts"
            >
              <X size={16} />
            </button>
          </div>

          {/* Shortcut groups */}
          <div className="px-6 py-4 overflow-y-auto max-h-[calc(100vh-200px)]">
            {SHORTCUT_GROUPS.map((group) => (
              <ShortcutGroupSection key={group.name} group={group} />
            ))}
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}
