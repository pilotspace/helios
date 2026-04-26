/**
 * CommandPalette -- ⌘K command palette component.
 *
 * Uses cmdk CommandDialog primitive for fuzzy search across 5 groups:
 * Navigate · Actions · Recent Chats · Settings · Help
 *
 * Design spec: 12-UI-SPEC.md §SET-01
 * - 640px wide, backdrop-blur, 200ms fade+scale animation
 * - Selected item: accent-weak background (#E8833A33)
 * - Kbd badges: 11px, border-subtle background, right-aligned
 * - ARIA: role="dialog" aria-label="Command palette"
 *
 * Threat T-12-14: Documentation external link opened via plugin-shell,
 * not window.location — prevents navigation away from Tauri app.
 *
 * @module
 */
import { useCallback } from "react";
import {
  CommandDialog,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandGroup,
  CommandItem,
} from "cmdk";
import {
  MessageSquarePlus,
  PanelLeftClose,
  Search,
  Plus,
  GitFork,
  Download,
  Archive,
  Palette,
  Cpu,
  Brain,
  FolderOpen,
  Keyboard,
  ExternalLink,
  Clock,
} from "lucide-react";
import { useSessionStore } from "../../stores/session-store";
import type { SessionMetadata } from "../../types/session";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface CommandPaletteProps {
  /** Whether the palette dialog is open. */
  open: boolean;
  /** Called when the open state changes (e.g., Escape closes). */
  onOpenChange: (open: boolean) => void;
  /** Opens the settings panel, optionally to a specific section. */
  onOpenSettings: (section?: string) => void;
  /** Opens the keyboard shortcut overlay. */
  onOpenShortcuts: () => void;
}

// ---------------------------------------------------------------------------
// Helper: relative time label
// ---------------------------------------------------------------------------
function relativeTime(dateStr: string | number): string {
  const now = Date.now();
  const then = typeof dateStr === "number" ? dateStr : new Date(dateStr).getTime();
  const diffMs = now - then;
  const diffMins = Math.floor(diffMs / 60_000);
  if (diffMins < 1) return "just now";
  if (diffMins < 60) return `${diffMins}m ago`;
  const diffHours = Math.floor(diffMins / 60);
  if (diffHours < 24) return `${diffHours}h ago`;
  const diffDays = Math.floor(diffHours / 24);
  return `${diffDays}d ago`;
}

// ---------------------------------------------------------------------------
// KbdBadge — small keyboard shortcut badge shown right-aligned in items
// ---------------------------------------------------------------------------
function KbdBadge({ children }: { children: string }) {
  return (
    <kbd className="ml-auto text-[11px] text-[var(--fg-tertiary)] bg-[var(--border-subtle)] px-1 py-0.5 rounded font-mono leading-none tracking-[0.005em]">
      {children}
    </kbd>
  );
}

// ---------------------------------------------------------------------------
// CommandPalette component
// ---------------------------------------------------------------------------

/**
 * ⌘K command palette with 5 groups and cmdk fuzzy search.
 */
export function CommandPalette({
  open,
  onOpenChange,
  onOpenSettings,
  onOpenShortcuts,
}: CommandPaletteProps) {
  const sessions = useSessionStore((s) => s.sessions);
  const recentSessions = sessions.slice(0, 5);

  // Track palette close for secondary actions (e.g., open settings then close)
  const close = useCallback(() => onOpenChange(false), [onOpenChange]);

  // ---------------------------------------------------------------------------
  // Action: create new chat session via IPC
  // ---------------------------------------------------------------------------
  const handleNewChat = useCallback(async () => {
    close();
    const { commands } = await import("../../ipc/bindings");
    const result = await commands.createSession(null);
    if (result.status === "ok") {
      const meta: SessionMetadata = {
        id: result.data.id,
        title: result.data.title,
        pinned: result.data.pinned,
        createdAt: result.data.created_at,
        updatedAt: result.data.updated_at,
        projectId: result.data.project_id,
        parentSessionId: result.data.parent_session_id,
      };
      useSessionStore.getState().addSession(meta);
    }
  }, [close]);

  // ---------------------------------------------------------------------------
  // Action: open documentation in external browser via plugin-shell (T-12-14)
  // ---------------------------------------------------------------------------
  const handleOpenDocs = useCallback(async () => {
    close();
    const { open: shellOpen } = await import("@tauri-apps/plugin-shell");
    await shellOpen("https://helios.dev/docs");
  }, [close]);

  return (
    <>
      {/*
       * Reduced-motion: collapse animation to 0ms.
       * The [&_[cmdk-dialog]]:... selectors patch cmdk's internal dialog element.
       */}
      <style>{`
        [cmdk-dialog] { max-width: 640px !important; }
        @media (prefers-reduced-motion: reduce) {
          [data-state="open"] { animation-duration: 0ms !important; }
          [data-state="closed"] { animation-duration: 0ms !important; }
        }
      `}</style>

      <CommandDialog
        open={open}
        onOpenChange={onOpenChange}
        aria-label="Command palette"
      >
        <CommandInput
          placeholder="Search commands, settings, and chats..."
          aria-label="Search commands"
        />
        <CommandList>
          <CommandEmpty>
            <span className="text-[14px] text-[var(--fg-tertiary)]">
              No results found
            </span>
          </CommandEmpty>

          {/* ----------------------------------------------------------------
           * Group 1: Navigate
           * ---------------------------------------------------------------- */}
          <CommandGroup heading="Navigate">
            <CommandItem
              onSelect={() => { void handleNewChat(); }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
              aria-role="option"
            >
              <MessageSquarePlus size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">New Chat</span>
              <KbdBadge>⌘⇧O</KbdBadge>
            </CommandItem>

            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <PanelLeftClose size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Toggle Sidebar</span>
              <KbdBadge>⌘\</KbdBadge>
            </CommandItem>

            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Search size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Search Sessions</span>
              <KbdBadge>⌘F</KbdBadge>
            </CommandItem>
          </CommandGroup>

          {/* ----------------------------------------------------------------
           * Group 2: Actions
           * ---------------------------------------------------------------- */}
          <CommandGroup heading="Actions">
            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Plus size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Create Project</span>
            </CommandItem>

            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <GitFork size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Fork Session</span>
            </CommandItem>

            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Download size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Export Session</span>
            </CommandItem>

            <CommandItem
              onSelect={close}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Archive size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Archive Session</span>
            </CommandItem>
          </CommandGroup>

          {/* ----------------------------------------------------------------
           * Group 3: Recent Chats (last 5 sessions from session store)
           * ---------------------------------------------------------------- */}
          {recentSessions.length > 0 && (
            <CommandGroup heading="Recent Chats">
              {recentSessions.map((session) => (
                <CommandItem
                  key={session.id}
                  onSelect={close}
                  className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
                >
                  <Clock size={16} className="text-[var(--fg-secondary)] shrink-0" />
                  <span className="text-[14px] flex-1 truncate">{session.title}</span>
                  <span className="text-[11px] text-[var(--fg-tertiary)] ml-2 shrink-0">
                    {relativeTime(session.updatedAt)}
                  </span>
                </CommandItem>
              ))}
            </CommandGroup>
          )}

          {/* ----------------------------------------------------------------
           * Group 4: Settings (jumps to specific settings sections)
           * ---------------------------------------------------------------- */}
          <CommandGroup heading="Settings">
            <CommandItem
              onSelect={() => {
                close();
                onOpenSettings("appearance");
              }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Palette size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Appearance</span>
            </CommandItem>

            <CommandItem
              onSelect={() => {
                close();
                onOpenSettings("model-providers");
              }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Cpu size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Model Providers</span>
            </CommandItem>

            <CommandItem
              onSelect={() => {
                close();
                onOpenSettings("memory");
              }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Brain size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Memory</span>
            </CommandItem>

            <CommandItem
              onSelect={() => {
                close();
                onOpenSettings("projects");
              }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <FolderOpen size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Projects</span>
            </CommandItem>
          </CommandGroup>

          {/* ----------------------------------------------------------------
           * Group 5: Help
           * ---------------------------------------------------------------- */}
          <CommandGroup heading="Help">
            <CommandItem
              onSelect={() => {
                close();
                onOpenShortcuts();
              }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <Keyboard size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Keyboard Shortcuts</span>
              <KbdBadge>?</KbdBadge>
            </CommandItem>

            <CommandItem
              onSelect={() => { void handleOpenDocs(); }}
              className="flex items-center gap-2 h-9 px-4 cursor-pointer data-[selected=true]:bg-[var(--accent-weak)] data-[selected=true]:text-[var(--fg-primary)]"
            >
              <ExternalLink size={16} className="text-[var(--fg-secondary)] shrink-0" />
              <span className="text-[14px] flex-1">Documentation</span>
            </CommandItem>
          </CommandGroup>
        </CommandList>
      </CommandDialog>
    </>
  );
}
