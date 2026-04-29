import { useState, useCallback, useRef, useEffect } from "react";
import { useTheme } from "next-themes";
import { TitleBar } from "./TitleBar";
import { Sidebar } from "./Sidebar";
import { SkipToContent } from "./SkipToContent";
import { ChatPane } from "./ChatPane";
import { Gutter } from "./Gutter";
import { ArtifactPane } from "../artifact/ArtifactPane";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useKeyboardShortcuts } from "../../hooks/use-keyboard-shortcuts";
import { useArtifactStore } from "../../stores/artifact-store";
import { SettingsPanel } from "../settings/SettingsPanel";
// SettingsOverlay (Phase 5 temporary) retained in settings/index.ts but no longer
// rendered in Shell — replaced by SettingsPanel per Plan 12-05 (SET-03).
import { FirstLaunchScreen } from "../onboarding/FirstLaunchScreen";
import { useModelStore } from "../../stores/model-store";
import { isFirstLaunchDismissed } from "@/lib/onboarding";
import { CommandPalette, ShortcutOverlay } from "../palette";
import { detachArtifact } from "../artifact/DetachWindow";
import { ContextWindowMeter } from "../agent/ContextWindowMeter";
import { TodoPanel } from "../agent/TodoPanel";
import { useAgentStore } from "../../stores/agent-store";
import { useSettingsStore } from "../../stores/settings-store";
import { useSessionStore } from "../../stores/session-store";
import { useWorkspaceStore } from "../../stores/workspace-store";
import { ProjectPicker } from "../project/ProjectPicker";
import { SideChat } from "../chat/SideChat";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { UpdaterToast } from "../updater/UpdaterToast";
import { useScheduleExecutor } from "../../hooks/use-schedule-executor";
import { useActiveSessionSync } from "../../hooks/use-active-session-sync";
import { ErrorBoundary } from "./ErrorBoundary";
import { SidebarResizeHandle } from "./SidebarResizeHandle";
import { MemoryInspector } from "../inspector/MemoryInspector";

/**
 * Bridges the persisted Zustand settings store theme preference to next-themes.
 *
 * next-themes initializes from localStorage on mount; this component ensures
 * that the helios-settings store value (which may differ from next-themes'
 * own key) is applied after hydration. Renders nothing — pure side-effect.
 */
function ThemeSynchronizer() {
  const theme = useSettingsStore((s) => s.theme);
  const { setTheme } = useTheme();
  useEffect(() => {
    setTheme(theme);
  }, [theme, setTheme]);
  return null;
}

/**
 * Three-column shell layout.
 *
 * ```
 * +------+-------------------+--------+--+-------------------+
 * | TitleBar (40px, data-tauri-drag-region)                   |
 * +------+-------------------+--------+--+-------------------+
 * | Side | Chat Pane         | Todo   |G | Artifact Pane     |
 * | bar  | flex-1            | Panel  |u | store-driven width|
 * | 280px| max 760px         | 280px  |t |  (hidden          |
 * | (56px| centered          | (32px  |  |   by default)     |
 * |  rail|                   | icon-  |  |                   |
 * |      |                   | rail)  |  |                   |
 * +------+-------------------+--------+--+-------------------+
 * ```
 *
 * Phase 7: artifact pane state driven by useArtifactStore (not local useState).
 * Phase 10-09: TodoPanel integrated between ChatPane and ArtifactPane.
 *   - Shows when agent is running OR phase groups exist.
 *   - Collapses to 32px icon-rail when artifact pane is open.
 * Debug toggle removed. Gutter drag resizes via setPaneWidth.
 */
/** Result shape returned by the Tauri check_for_updates command. */
type UpdateCheckResult =
  | { kind: "UpdateAvailable"; version: string; body: string | null }
  | { kind: "UpToDate" };

export function Shell() {
  // Schedule executor — polls every 30s for due tasks (GAP-B1)
  useScheduleExecutor();
  // Centralized session switch: save/clear/load on activeSessionId change
  useActiveSessionSync();

  // ---------------------------------------------------------------------------
  // Phase 14a: ProjectPicker — shown when no project is open
  // ---------------------------------------------------------------------------
  const currentProject = useWorkspaceStore((s) => s.currentProject);
  const showProjectPicker = currentProject === null;

  // Settings overlay -- temporary for Phase 5, replaced by Phase 12 (SET-03)
  const [settingsOpen, setSettingsOpen] = useState(false);

  // ---------------------------------------------------------------------------
  // SESS-05: First-launch screen — shown when no providers configured
  // Dismissed on first provider added or when user clicks "Skip for now".
  // ---------------------------------------------------------------------------
  const providers = useModelStore((s) => s.providers);
  const [firstLaunchDismissed, setFirstLaunchDismissed] = useState(
    () => isFirstLaunchDismissed(),
  );
  const showFirstLaunch = !firstLaunchDismissed && providers.length === 0;

  // ---------------------------------------------------------------------------
  // SHL-07: Silent launch-time update check (non-blocking, 2s delay)
  // Per UI-SPEC §Auto-Updater UI Contract: check runs ≥ 2s after launch so the
  // startup experience is not blocked. Errors are swallowed silently on launch.
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const timer = setTimeout(() => {
      invoke<UpdateCheckResult>("check_for_updates")
        .then((result) => {
          if (result.kind === "UpdateAvailable") {
            let toastId: string | number;
            toastId = toast.custom(
              () => (
                <UpdaterToast
                  version={result.version}
                  onInstall={() => {
                    toast.dismiss(toastId);
                    void invoke("install_update");
                  }}
                  onDismiss={() => toast.dismiss(toastId)}
                />
              ),
              {
                duration: Infinity, // user must choose; never auto-dismiss
                position: "bottom-right",
              },
            );
          }
        })
        .catch(() => {
          // Silent on launch — T-13-05: unreachable server is accepted risk
        });
    }, 2000);

    return () => clearTimeout(timer);
  }, []);

  // Command palette (⌘K, SET-01) and keyboard shortcut overlay (?, SET-02)
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);

  // ---------------------------------------------------------------------------
  // Artifact pane state from store (replaces Phase 2 local useState)
  // ---------------------------------------------------------------------------
  const paneVisible = useArtifactStore((s) => s.paneVisible);
  const paneWidth = useArtifactStore((s) => s.paneWidth);

  // ---------------------------------------------------------------------------
  // Agent state — determines TodoPanel visibility (Phase 10-09)
  // ---------------------------------------------------------------------------
  const agentRunning = useAgentStore((s) => s.agentRunning);
  const hasPhaseGroups = useAgentStore((s) => s.phaseGroups.length > 0);
  const showTodoPanel = agentRunning || hasPhaseGroups;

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

  const sidebarWidth = useSettingsStore((s) => s.sidebarWidth);
  const handleSidebarResize = useCallback((x: number) => {
    useSettingsStore.getState().setSidebarWidth(x);
  }, []);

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
  // Global keyboard shortcuts (Phase 4 + Phase 7 + Phase 12)
  // ---------------------------------------------------------------------------
  useKeyboardShortcuts({
    onToggleSidebar: handleToggleSidebar,
    onFocusSearch: handleFocusSearch,
    onToggleArtifactPane: handleToggleArtifactPane,
    onCloseArtifactTab: handleCloseArtifactTab,
    onJumpToTab: handleJumpToTab,
    onTogglePreviewCode: handleTogglePreviewCode,
    onDetachArtifact: handleDetachArtifact,
    onOpenSettings: useCallback(() => setSettingsOpen(true), []),
    onOpenPalette: useCallback(() => setPaletteOpen(true), []),
    onOpenShortcuts: useCallback(() => setShortcutsOpen(true), []),
    onToggleSideChat: useCallback(() => useSessionStore.getState().toggleSideChat(), []),
    onToggleFocusView: useCallback(() => useSettingsStore.getState().toggleFocusView(), []),
    onToggleSidebarMode: useCallback(() => useWorkspaceStore.getState().toggleSidebarMode(), []),
  });

  if (showProjectPicker) {
    return <ProjectPicker />;
  }

  return (
    <TooltipProvider>
      {/* Sync persisted theme preference from settings store → next-themes */}
      <ThemeSynchronizer />
      {/*
       * SkipToContent must be the first focusable element in the DOM.
       * It is rendered outside the flex container so it precedes TitleBar
       * in tab order. Visually hidden until :focus-visible (SET-08).
       */}
      <SkipToContent />
      <div className="flex flex-col h-screen overflow-hidden bg-[var(--color-bg-deep)]">
        <TitleBar />

        {/*
         * Phase 10 (AGT-12): Context window meter — 4px bar spanning full width.
         * Hidden at <60% usage; shows amber at 60%+; pulsing at 80%+; red at 95%+.
         * Positioned between TitleBar and content area so it spans the full viewport width.
         */}
        <ContextWindowMeter />

        <div className="flex flex-1 min-h-0">
          {/*
           * Sidebar landmark: role="navigation" aria-label="Conversation history"
           * UI-SPEC Screen Reader Contract: sidebar navigation landmark (SET-08).
           * Sidebar.tsx root is already <aside>; this nav wrapper in Shell gives the
           * correct semantic role for screen readers per the ARIA role assignment table.
           */}
          <nav aria-label="Conversation history">
            <Sidebar
              collapsed={sidebarCollapsed}
              onToggleCollapse={handleToggleSidebar}
              searchRef={searchRef}
              onOpenSettings={() => setSettingsOpen(true)}
              width={sidebarWidth}
            />
          </nav>
          {!sidebarCollapsed && (
            <SidebarResizeHandle
              onDrag={handleSidebarResize}
            />
          )}

          {/*
           * Main content landmark: role="main" id="main-content"
           * id="main-content" is the target for SkipToContent href="#main-content".
           * ChatPane and TodoPanel are both part of the main content area (SET-08).
           */}
          <div id="main-content" role="main" className="flex flex-1 min-h-0">
            <ErrorBoundary label="Chat">
              <ChatPane />
            </ErrorBoundary>
            {/*
             * Phase 10-09: TodoPanel renders here when agent is running or phase groups exist.
             * collapsed={paneVisible} switches from 280px panel to 32px icon-rail when
             * artifact pane is open, so both panels can coexist without overflow.
             */}
            {showTodoPanel && <TodoPanel collapsed={paneVisible} />}
          </div>

          {/*
           * Artifact pane region: role="region" aria-label="Artifact viewer"
           * UI-SPEC Screen Reader Contract: complementary/region landmark for artifact pane.
           * Wraps Gutter + ArtifactPane so the landmark persists even when pane is hidden.
           */}
          <div
            role="region"
            aria-label="Artifact viewer"
            className={paneVisible ? "flex" : "hidden"}
          >
            {paneVisible && (
              <ErrorBoundary label="Artifact viewer">
                <Gutter onDrag={handleGutterDrag} onDragEnd={handleGutterDragEnd} />
                <ArtifactPane />
              </ErrorBoundary>
            )}
          </div>
        </div>

        {/* SESS-05: First-launch screen -- shown when no providers configured */}
        {showFirstLaunch && (
          <FirstLaunchScreen
            onAddKeys={() => {
              setFirstLaunchDismissed(true);
              setSettingsOpen(true);
            }}
            onSkip={() => {
              setFirstLaunchDismissed(true);
            }}
          />
        )}

        {/* Settings panel -- Phase 12 (SET-03) replaces Phase 5 SettingsOverlay */}
        <ErrorBoundary label="Settings">
          <SettingsPanel open={settingsOpen} onOpenChange={setSettingsOpen} />
        </ErrorBoundary>

        {/* Command palette -- Phase 12 (SET-01) */}
        <CommandPalette
          open={paletteOpen}
          onOpenChange={setPaletteOpen}
          onOpenSettings={(section) => {
            setSettingsOpen(true);
            // TODO: pass initialSection to SettingsPanel when it supports it (Plan 12-07)
            void section;
          }}
          onOpenShortcuts={() => setShortcutsOpen(true)}
        />

        {/* Keyboard shortcut overlay -- Phase 12 (SET-02) */}
        <ShortcutOverlay open={shortcutsOpen} onOpenChange={setShortcutsOpen} />

        {/* Side chat panel -- GAP-A1 (⌘+;) */}
        <ErrorBoundary label="Side chat">
          <SideChat />
        </ErrorBoundary>

        {/* MemoryInspector -- Phase 17b T7: opens on inline citation chip click */}
        <MemoryInspector />
      </div>
    </TooltipProvider>
  );
}
