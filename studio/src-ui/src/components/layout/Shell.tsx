import { useState, useCallback, useRef } from "react";
import { TitleBar } from "./TitleBar";
import { Sidebar } from "./Sidebar";
import { ChatPane } from "./ChatPane";
import { Gutter } from "./Gutter";
import { ArtifactPane } from "../artifact/ArtifactPane";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useKeyboardShortcuts } from "../../hooks/use-keyboard-shortcuts";
import { useArtifactStore } from "../../stores/artifact-store";
import { SettingsOverlay } from "../settings/SettingsOverlay";
import { detachArtifact } from "../artifact/DetachWindow";

/**
 * Three-column shell layout.
 *
 * ```
 * +---------------------------------------------------+
 * |  Title Bar (40px, data-tauri-drag-region)          |
 * +----------+-----------------+--+-------------------+
 * | Sidebar  |   Chat Pane     |G | Artifact Pane     |
 * | 280px    |   flex-1        |u | store-driven width|
 * | (56px    |   max 760px     |t |  (hidden          |
 * |  rail)   |   centered      |  |   by default)     |
 * +----------+-----------------+--+-------------------+
 * ```
 *
 * Phase 7: artifact pane state driven by useArtifactStore (not local useState).
 * Debug toggle removed. Gutter drag resizes via setPaneWidth.
 */
export function Shell() {
  // Settings overlay -- temporary for Phase 5, replaced by Phase 12 (SET-03)
  const [settingsOpen, setSettingsOpen] = useState(false);

  // ---------------------------------------------------------------------------
  // Artifact pane state from store (replaces Phase 2 local useState)
  // ---------------------------------------------------------------------------
  const paneVisible = useArtifactStore((s) => s.paneVisible);
  const paneWidth = useArtifactStore((s) => s.paneWidth);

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
  // Gutter drag handler -- updates artifact pane width via store
  // ---------------------------------------------------------------------------
  const handleGutterDrag = useCallback(
    (deltaX: number) => {
      // Negative delta = dragging left = widening artifact pane (pane is on right)
      const newWidth = paneWidth - deltaX;
      useArtifactStore.getState().setPaneWidth(newWidth);
    },
    [paneWidth],
  );

  const handleGutterDragEnd = useCallback(() => {
    // Persist width to localStorage for per-project persistence
    // Key: helios.artifactPaneWidth (project-scoped in Phase 8)
    try {
      const currentWidth = useArtifactStore.getState().paneWidth;
      localStorage.setItem("helios.artifactPaneWidth", String(currentWidth));
    } catch {
      // localStorage may not be available in all environments; fail silently
    }
  }, []);

  // ---------------------------------------------------------------------------
  // Phase 7 artifact pane shortcuts
  // ---------------------------------------------------------------------------
  const handleToggleArtifactPane = useCallback(() => {
    const store = useArtifactStore.getState();
    store.setPaneVisible(!store.paneVisible);
  }, []);

  const handleCloseArtifactTab = useCallback(() => {
    const store = useArtifactStore.getState();
    if (store.paneVisible && store.activeTabId) {
      store.closeTab(store.activeTabId);
    }
  }, []);

  const handleJumpToTab = useCallback((index: number) => {
    const store = useArtifactStore.getState();
    const visible = store.visibleTabs();
    const tab = visible[index];
    if (tab) {
      store.switchTab(tab.artifactId);
    }
  }, []);

  const handleTogglePreviewCode = useCallback(() => {
    const store = useArtifactStore.getState();
    const active = store.activeTab();
    if (active) {
      store.setPreviewMode(
        active.artifactId,
        active.previewMode === "preview" ? "code" : "preview",
      );
    }
  }, []);

  const handleDetachArtifact = useCallback(() => {
    const store = useArtifactStore.getState();
    if (store.paneVisible) {
      const active = store.activeTab();
      if (active) {
        void detachArtifact(active.artifactId, active.title);
      }
    }
  }, []);

  // ---------------------------------------------------------------------------
  // Global keyboard shortcuts (Phase 4 + Phase 7)
  // ---------------------------------------------------------------------------
  useKeyboardShortcuts({
    onToggleSidebar: handleToggleSidebar,
    onFocusSearch: handleFocusSearch,
    onToggleArtifactPane: handleToggleArtifactPane,
    onCloseArtifactTab: handleCloseArtifactTab,
    onJumpToTab: handleJumpToTab,
    onTogglePreviewCode: handleTogglePreviewCode,
    onDetachArtifact: handleDetachArtifact,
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
          {paneVisible && (
            <>
              <Gutter onDrag={handleGutterDrag} onDragEnd={handleGutterDragEnd} />
              <ArtifactPane />
            </>
          )}
        </div>

        {/* Settings overlay -- Phase 5 temporary, replaced by Phase 12 */}
        <SettingsOverlay open={settingsOpen} onOpenChange={setSettingsOpen} />
      </div>
    </TooltipProvider>
  );
}
