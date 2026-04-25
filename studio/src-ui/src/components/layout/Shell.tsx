import { useState, useCallback, useRef } from "react";
import { TitleBar } from "./TitleBar";
import { Sidebar } from "./Sidebar";
import { ChatPane } from "./ChatPane";
import { Gutter } from "./Gutter";
import { ArtifactPane } from "./ArtifactPane";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useKeyboardShortcuts } from "../../hooks/use-keyboard-shortcuts";
import { SettingsOverlay } from "../settings/SettingsOverlay";

/**
 * Three-column shell layout.
 *
 * ```
 * +---------------------------------------------------+
 * |  Title Bar (40px, data-tauri-drag-region)          |
 * +----------+-----------------+--+-------------------+
 * | Sidebar  |   Chat Pane     |G | Artifact Pane     |
 * | 280px    |   flex-1        |u | 40% (hidden       |
 * | (56px    |   max 760px     |t |  by default)      |
 * |  rail)   |   centered      |  |                   |
 * +----------+-----------------+--+-------------------+
 * ```
 *
 * Phase 4 Plan 07: sidebar collapsed state lifted here so Cmd+\ and Cmd+F
 * shortcuts (registered via useKeyboardShortcuts) can control sidebar from
 * the Shell level. searchRef threaded to Sidebar -> SessionList -> SessionSearch.
 */
export function Shell() {
  // Artifact pane starts hidden -- will be toggled by agent events in Phase 7
  const [artifactVisible, setArtifactVisible] = useState(false);

  // Settings overlay -- temporary for Phase 5, replaced by Phase 12 (SET-03)
  const [settingsOpen, setSettingsOpen] = useState(false);

  // ---------------------------------------------------------------------------
  // Sidebar state -- lifted from Sidebar for keyboard shortcut control
  // ---------------------------------------------------------------------------
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  const handleToggleSidebar = useCallback(() => {
    setSidebarCollapsed((prev) => !prev);
  }, []);

  const handleFocusSearch = useCallback(() => {
    if (sidebarCollapsed) setSidebarCollapsed(false);
    // Focus search input after sidebar expands (React mounts SessionList
    // synchronously on next tick; 100ms gives the ref time to attach).
    setTimeout(() => searchRef.current?.focus(), 100);
  }, [sidebarCollapsed]);

  // ---------------------------------------------------------------------------
  // Global keyboard shortcuts (Cmd+Shift+O, Cmd+F, Cmd+\)
  // ---------------------------------------------------------------------------
  useKeyboardShortcuts({
    onToggleSidebar: handleToggleSidebar,
    onFocusSearch: handleFocusSearch,
  });

  return (
    <TooltipProvider>
      <div className="flex flex-col h-screen overflow-hidden bg-[var(--color-bg-deep)]">
        <TitleBar />

        <div className="flex flex-1 min-h-0">
          <Sidebar
            collapsed={sidebarCollapsed}
            onToggleCollapse={handleToggleSidebar}
            searchRef={searchRef}
            onOpenSettings={() => setSettingsOpen(true)}
          />
          <ChatPane />
          {artifactVisible && (
            <>
              <Gutter />
              <ArtifactPane visible={artifactVisible} />
            </>
          )}
        </div>

        {/* Settings overlay -- Phase 5 temporary, replaced by Phase 12 */}
        <SettingsOverlay open={settingsOpen} onOpenChange={setSettingsOpen} />

        {/* Debug toggle for artifact pane visibility (remove in Phase 7) */}
        <button
          onClick={() => setArtifactVisible(!artifactVisible)}
          className="fixed bottom-4 right-4 px-3 py-1 text-ui-micro bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-[var(--radius-md)] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] z-50"
          style={{ transitionDuration: "var(--duration-fast)" }}
        >
          {artifactVisible ? "Hide" : "Show"} Artifact Pane
        </button>
      </div>
    </TooltipProvider>
  );
}
