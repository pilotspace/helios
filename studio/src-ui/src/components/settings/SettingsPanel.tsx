/**
 * SettingsPanel -- full settings modal with left-nav (Linear pattern).
 *
 * Replaces the temporary tabbed SettingsOverlay from Phase 5.
 * Consolidates all prior-phase settings panels (Phase 5/9/10/11) under
 * a unified searchable navigation shell.
 *
 * Design spec (12-UI-SPEC.md SET-03):
 * - Dialog: 900px max-width, 560px min-height, bg: var(--bg-panel, #1A1816)
 * - SettingsSidebar: 200px left panel
 * - SettingsContent: flex-1, 24px padding
 * - Section switch animation: 200ms easeOutQuint slide-in from right
 * - Panel open animation: 300ms easeOutQuint fade + scale
 *
 * Keyboard: ⌘, opens (wired in Shell.tsx); Escape closes (Radix Dialog default).
 *
 * MCP nav item is disabled with placeholder per plan (Phase 11 configures it).
 * Projects/Account placeholder items are filled by Plans 07 and 08.
 *
 * Threat T-12-13 (MCP disabled): pointer-events:none + aria-disabled="true".
 */
import { useState, useEffect, useRef, useCallback, type ReactNode } from "react";
import {
  Dialog,
  DialogContent,
  DialogTitle,
} from "@/components/ui/dialog";
import { SettingsSidebar } from "./SettingsSidebar";
import { AppearanceSection } from "./AppearanceSection";
import { ModelProviders } from "./ModelProviders";
import { SpendCapPanel } from "./SpendCapPanel";
import { MemorySettingsPanel } from "./MemorySettingsPanel";
import { GlobalMemoryToggle } from "./GlobalMemoryToggle";
import { AboutSection } from "./AboutSection";
import { SchedulePanel } from "./SchedulePanel";
import { useContextualTip } from "@/hooks/use-contextual-tip";
import { ContextualTip } from "@/components/onboarding/ContextualTip";
import { useSessionStore } from "@/stores/session-store";
import { useSettingsStore } from "@/stores/settings-store";
import { commands } from "@/ipc/bindings";

/**
 * Connected wrapper that loads global memory state from the backend on mount
 * and persists toggle changes via memoryUpdateSettings IPC.
 *
 * Requires an active session with a non-null projectId to call IPC.
 * When projectId is unavailable the toggle is shown but disabled.
 */
function GlobalMemorySection() {
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const sessions = useSessionStore((s) => s.sessions);
  const projectId = sessions.find((s) => s.id === activeSessionId)?.projectId ?? null;

  const [enabled, setEnabled] = useState(false);
  const [loading, setLoading] = useState(false);

  // Load initial state from backend on mount (and when projectId changes).
  useEffect(() => {
    if (!projectId) return;

    let cancelled = false;
    setLoading(true);

    commands.memoryGetSettings(projectId).then((result) => {
      if (cancelled) return;
      setLoading(false);
      if (result.status === "ok") {
        setEnabled(result.data.global_memory_enabled);
      }
    }).catch(() => {
      if (!cancelled) setLoading(false);
    });

    return () => { cancelled = true; };
  }, [projectId]);

  // Persist toggle changes via IPC (optimistic update with revert on failure).
  const handleToggle = useCallback(async (next: boolean) => {
    if (!projectId) return;

    setEnabled(next);

    const result = await commands.memoryUpdateSettings(projectId, next, null, null);
    if (result.status === "error") {
      // Revert on backend failure.
      setEnabled(!next);
    }
  }, [projectId]);

  return (
    <GlobalMemoryToggle
      enabled={enabled}
      onToggle={(next) => { void handleToggle(next); }}
      disabled={loading || projectId === null}
    />
  );
}

// ---------------------------------------------------------------------------
// Nav item type (also exported for SettingsSidebar)
// ---------------------------------------------------------------------------
export interface NavItem {
  /** Unique section identifier. */
  id: string;
  /** Display label shown in sidebar and used for search. */
  label: string;
  /** The React content to render in the content area. */
  component: ReactNode;
  /** If true, item is non-interactive (grayed out, pointer-events none). */
  disabled?: boolean;
}

// ---------------------------------------------------------------------------
// Placeholder components for future plans
// ---------------------------------------------------------------------------

const SHORTCUTS = [
  { section: "Chat", items: [
    { keys: "⌘ Enter", action: "Send message" },
    { keys: "⌘ ⇧ .", action: "Stop generation" },
    { keys: "⌘ F", action: "Search in conversation" },
    { keys: "⌘ P", action: "Model picker" },
    { keys: "↑ / ↓", action: "Prompt history" },
    { keys: "⌃ S", action: "Stash / restore draft" },
    { keys: "⌥ T", action: "Toggle extended thinking" },
  ]},
  { section: "Sessions", items: [
    { keys: "⌘ ⇧ O", action: "New session" },
    { keys: "⌘ [", action: "Previous session" },
    { keys: "⌘ ]", action: "Next session" },
    { keys: "⌘ ;", action: "Side chat" },
    { keys: "⌃ O", action: "Focus view" },
  ]},
  { section: "Layout", items: [
    { keys: "⌘ \\", action: "Toggle sidebar" },
    { keys: "⌘ .", action: "Toggle artifact pane" },
    { keys: "⌘ W", action: "Close artifact tab" },
    { keys: "⌘ 1-6", action: "Jump to artifact tab" },
    { keys: "⌘ ⇧ P", action: "Toggle preview / code" },
  ]},
  { section: "General", items: [
    { keys: "⌘ ,", action: "Settings" },
    { keys: "⌘ K", action: "Command palette" },
    { keys: "?", action: "Shortcut overlay" },
    { keys: "⌘ ⇧ Z", action: "Rewind to checkpoint" },
  ]},
] as const;

function ShortcutsSection() {
  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Keyboard Shortcuts
      </h2>
      {SHORTCUTS.map((group) => (
        <div key={group.section} className="flex flex-col gap-[8px]">
          <span
            className="text-[12px] font-[450] uppercase tracking-[0.05em]"
            style={{ color: "var(--fg-secondary,#A8A29A)" }}
          >
            {group.section}
          </span>
          <div
            className="rounded-[8px] overflow-hidden border border-[var(--border-subtle,#2A2724)]"
            style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
          >
            {group.items.map((item, i) => (
              <div
                key={item.action}
                className="flex items-center justify-between px-[12px] py-[8px]"
                style={{
                  borderTop: i > 0 ? "1px solid var(--border-subtle,#2A2724)" : undefined,
                }}
              >
                <span className="text-[13px]" style={{ color: "var(--fg-primary,#F5F1EB)" }}>
                  {item.action}
                </span>
                <kbd
                  className="text-[11px] font-mono px-[6px] py-[2px] rounded-[4px]"
                  style={{
                    backgroundColor: "var(--bg-deep,#0D0C0B)",
                    color: "var(--fg-tertiary,#6E6963)",
                    border: "1px solid var(--border-subtle,#2A2724)",
                  }}
                >
                  {item.keys}
                </kbd>
              </div>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

function DefaultModelPlaceholder() {
  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Default Model
      </h2>
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px] text-[14px]"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          color: "var(--fg-secondary,#A8A29A)",
        }}
      >
        Default model configuration will be available in a future update.
      </div>
    </div>
  );
}

function ProjectsPlaceholder() {
  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Manage Projects
      </h2>
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px] text-[14px]"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          color: "var(--fg-secondary,#A8A29A)",
        }}
      >
        Project management will be available in Plan 07.
      </div>
    </div>
  );
}

function McpPlaceholder() {
  return (
    <div
      className="text-[14px] p-[16px]"
      style={{ color: "var(--fg-secondary,#A8A29A)" }}
    >
      MCP server configuration will be available in Phase 11.
    </div>
  );
}

function ProfilePlaceholder() {
  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Profile
      </h2>
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px] text-[14px]"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          color: "var(--fg-secondary,#A8A29A)",
        }}
      >
        Profile settings will be available in Plan 08.
      </div>
    </div>
  );
}

function ExportSection() {
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleExport(format: "Markdown" | "Json") {
    if (!activeSessionId) return;
    setExporting(true);
    setError(null);
    try {
      const { commands } = await import("@/ipc/bindings");
      const result = await commands.sessionExport(activeSessionId, format);
      if (result.status === "ok") {
        await navigator.clipboard.writeText(result.data.content);
        setError(null);
      } else {
        setError(String(result.error));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Export failed");
    } finally {
      setExporting(false);
    }
  }

  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Export Data
      </h2>
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px] text-[14px] flex flex-col gap-[12px]"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          color: "var(--fg-secondary,#A8A29A)",
        }}
      >
        {!activeSessionId ? (
          <p>Select a session to export.</p>
        ) : (
          <>
            <p>Export the current session to clipboard.</p>
            <div className="flex gap-[8px]">
              <button
                type="button"
                disabled={exporting}
                onClick={() => handleExport("Markdown")}
                className="rounded-[8px] border border-[var(--border-subtle,#2A2724)] px-[12px] py-[6px] text-[13px] hover:bg-[var(--accent-weak)] disabled:opacity-50"
                style={{ color: "var(--fg-primary,#F5F1EB)" }}
              >
                Copy as Markdown
              </button>
              <button
                type="button"
                disabled={exporting}
                onClick={() => handleExport("Json")}
                className="rounded-[8px] border border-[var(--border-subtle,#2A2724)] px-[12px] py-[6px] text-[13px] hover:bg-[var(--accent-weak)] disabled:opacity-50"
                style={{ color: "var(--fg-primary,#F5F1EB)" }}
              >
                Copy as JSON
              </button>
            </div>
            {error && (
              <p className="text-[12px]" style={{ color: "var(--fg-error, #ef4444)" }}>
                {error}
              </p>
            )}
          </>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Nav configuration
// ---------------------------------------------------------------------------

function CustomInstructionsSection() {
  const instructions = useSettingsStore((s) => s.customInstructions);
  const setInstructions = useSettingsStore((s) => s.setCustomInstructions);

  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        Custom Instructions
      </h2>
      <p
        className="text-[13px] leading-[1.5]"
        style={{ color: "var(--fg-secondary,#A8A29A)" }}
      >
        These instructions are prepended to every conversation as a system message.
        Use them to set your preferred coding style, response format, or context.
      </p>
      <textarea
        value={instructions}
        onChange={(e) => setInstructions(e.target.value)}
        placeholder="e.g. Always use TypeScript strict mode. Prefer functional components. Keep responses concise."
        rows={8}
        className="w-full rounded-[8px] px-[12px] py-[10px] text-[13px] leading-[1.6] resize-y outline-none placeholder:opacity-40"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          border: "1px solid var(--border-subtle,#2A2724)",
          color: "var(--fg-primary,#F5F1EB)",
          fontFamily: "var(--font-mono)",
          minHeight: "120px",
          maxHeight: "400px",
        }}
        aria-label="Custom instructions"
      />
      <p
        className="text-[11px]"
        style={{ color: "var(--fg-tertiary,#6E6963)" }}
      >
        {instructions.length > 0
          ? `${instructions.length} characters · saved automatically`
          : "No custom instructions set"}
      </p>
    </div>
  );
}

const NAV_CONFIG = [
  {
    section: "General",
    items: [
      { id: "appearance", label: "Appearance", component: <AppearanceSection /> },
      { id: "custom-instructions", label: "Custom Instructions", component: <CustomInstructionsSection /> },
      {
        id: "shortcuts",
        label: "Keyboard Shortcuts",
        component: <ShortcutsSection />,
      },
      { id: "about", label: "About", component: <AboutSection /> },
    ],
  },
  {
    section: "Models",
    items: [
      { id: "api-keys", label: "API Keys", component: <ModelProviders /> },
      {
        id: "default-model",
        label: "Default Model",
        component: <DefaultModelPlaceholder />,
      },
      { id: "spend-cap", label: "Spend Cap", component: <SpendCapPanel /> },
    ],
  },
  {
    section: "Memory",
    items: [
      {
        id: "project-memory",
        label: "Project Memory",
        component: <MemorySettingsPanel />,
      },
      {
        id: "global-memory",
        label: "Global Memory",
        component: <GlobalMemorySection />,
      },
    ],
  },
  {
    section: "Projects",
    items: [
      {
        id: "projects",
        label: "Manage Projects",
        component: <ProjectsPlaceholder />,
      },
    ],
  },
  {
    section: "MCP",
    items: [
      {
        id: "mcp-servers",
        label: "MCP Servers",
        component: <McpPlaceholder />,
        disabled: true,
      },
    ],
  },
  {
    section: "Automation",
    items: [
      { id: "schedules", label: "Schedules", component: <SchedulePanel /> },
    ],
  },
  {
    section: "Account",
    items: [
      { id: "profile", label: "Profile", component: <ProfilePlaceholder /> },
      {
        id: "export-data",
        label: "Export Data",
        component: <ExportSection />,
      },
    ],
  },
] satisfies Array<{ section: string; items: NavItem[] }>;

// ---------------------------------------------------------------------------
// SettingsPanel props
// ---------------------------------------------------------------------------

interface SettingsPanelProps {
  /** Whether the dialog is open. */
  open: boolean;
  /** Callback to open/close the dialog. */
  onOpenChange: (open: boolean) => void;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

/**
 * Full settings modal with left-nav navigation and search filtering.
 *
 * Opens via ⌘, shortcut (wired in Shell.tsx).
 * Replaces the temporary SettingsOverlay from Phase 5.
 */
export function SettingsPanel({ open, onOpenChange }: SettingsPanelProps) {
  const [activeSection, setActiveSection] = useState<string>("appearance");
  const [searchQuery, setSearchQuery] = useState<string>("");

  // SESS-05: tip-byok-settings — show when api-keys section is first visited
  const { canShowTip, showTip, activeTips, onDismiss: dismissTip } = useContextualTip();
  const byokTipShownRef = useRef(false);

  useEffect(() => {
    if (
      activeSection === "api-keys" &&
      !byokTipShownRef.current &&
      canShowTip("tip-byok-settings")
    ) {
      byokTipShownRef.current = true;
      showTip("tip-byok-settings");
    }
  }, [activeSection, canShowTip, showTip]);

  // Find the active section component
  const activeItem = NAV_CONFIG.flatMap((g) => g.items).find(
    (item) => item.id === activeSection,
  );

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        aria-label="Settings"
        className="flex overflow-hidden p-0"
        style={{
          maxWidth: "900px",
          width: "900px",
          minHeight: "560px",
          maxHeight: "80vh",
          backgroundColor: "var(--bg-panel,#1A1816)",
          border: "1px solid var(--border-subtle,#2A2724)",
          borderRadius: "12px",
          gap: 0,
        }}
      >
        {/* Screen-reader accessible title */}
        <DialogTitle className="sr-only">Settings</DialogTitle>

        {/* Left sidebar */}
        <SettingsSidebar
          searchQuery={searchQuery}
          onSearchChange={setSearchQuery}
          activeSection={activeSection}
          onSectionSelect={setActiveSection}
          navConfig={NAV_CONFIG}
        />

        {/* Right content area */}
        <div
          key={activeSection}
          className="flex-1 overflow-y-auto relative"
          style={{
            padding: "24px",
            animation: "settingsSectionSlideIn 200ms cubic-bezier(0.22, 1, 0.36, 1) both",
          }}
        >
          {activeItem?.component}
          {/* SESS-05: tip-byok-settings — shown on first visit to API Keys section */}
          {activeTips.has("tip-byok-settings") && (
            <div style={{ position: "absolute", top: "24px", right: "24px", zIndex: 20 }}>
              <ContextualTip
                id="tip-byok-settings"
                body="Add your own API keys here. Keys are stored in your OS keychain, never sent to Helios servers."
                onDismiss={() => dismissTip("tip-byok-settings")}
              />
            </div>
          )}
        </div>

        {/* CSS animation keyframes */}
        <style>{`
          @keyframes settingsSectionSlideIn {
            from { opacity: 0; transform: translateX(8px); }
            to   { opacity: 1; transform: translateX(0); }
          }
          @media (prefers-reduced-motion: reduce) {
            @keyframes settingsSectionSlideIn {
              from { opacity: 0; }
              to   { opacity: 1; }
            }
          }
        `}</style>
      </DialogContent>
    </Dialog>
  );
}
