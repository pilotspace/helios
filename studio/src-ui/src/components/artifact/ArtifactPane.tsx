/**
 * ArtifactPane -- the real artifact pane replacing the Phase 2 placeholder.
 *
 * Slides in from the right at 40% width (or stored width) when the store's
 * `paneVisible` is true. Houses TabStrip, TopChrome, content slot (renderer
 * injection point), and conditional SizeLimitBanner.
 *
 * Soft-open toast: when the pane auto-opens (tab count goes from 0 to 1),
 * a non-blocking toast appears bottom-right of the chat column with
 * "New artifact" heading, "Pin open" CTA, and "Dismiss" link.
 * Auto-dismisses after 4s. Animation: 200ms in / 4000ms hold / 200ms out.
 *
 * Animation: 420ms easeOutExpo via `--motion-artifact-slide`.
 * Respects `prefers-reduced-motion` via motion.css (all durations -> 0ms).
 *
 * @module
 */
import { useState, useEffect, useCallback, useRef, type ReactNode } from "react";
import { useArtifactStore } from "../../stores/artifact-store";
import { TabStrip } from "./TabStrip";
import { TopChrome } from "./TopChrome";
import { VersionTimeline } from "./VersionTimeline";
import { EmptyState } from "./EmptyState";
import { SizeLimitBanner } from "./SizeLimitBanner";
import { DiffView } from "./diff";
import { useContextualTip } from "@/hooks/use-contextual-tip";
import { ContextualTip } from "@/components/onboarding/ContextualTip";

/** Content size limits per artifact kind (bytes). ART-19. */
const SIZE_LIMITS: Record<string, number> = {
  markdown: 200 * 1024,
  code: 500 * 1024,
  html: 1024 * 1024,
  react: 500 * 1024,
  svg: 500 * 1024,
  mermaid: 500 * 1024,
  python: 500 * 1024,
  json: 500 * 1024,
  yaml: 500 * 1024,
  toml: 500 * 1024,
  csv: 500 * 1024,
};

/** Get size limit for a given artifact kind. Defaults to 500KB. */
function getSizeLimit(kind: string): number {
  return SIZE_LIMITS[kind.toLowerCase()] ?? 500 * 1024;
}

/** Format bytes to human-readable string. */
function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  return `${mb.toFixed(1)} MB`;
}

/** Toast auto-dismiss duration in ms. */
const TOAST_DURATION_MS = 4000;

/** Toast animation durations (in/out) in ms. */
const TOAST_ANIMATE_MS = 200;

interface ArtifactPaneProps {
  /** Content slot for renderers (Plans 04-06 inject here). */
  children?: ReactNode;
}

/**
 * Artifact pane container with tab strip, top chrome, content area,
 * size limit banner, and soft-open toast. Replaces the Phase 2 placeholder.
 */
export function ArtifactPane({ children }: ArtifactPaneProps) {
  const tabs = useArtifactStore((s) => s.tabs);
  const paneWidth = useArtifactStore((s) => s.paneWidth);
  const activeTab = useArtifactStore((s) => s.activeTab);

  const currentTab = activeTab();
  const hasTabs = tabs.length > 0;

  // ---------------------------------------------------------------------------
  // Version timeline: determine if viewing a historical (non-latest) version.
  // When viewing a non-latest version, content is read-only regardless of
  // editing mode. The tab's versionId tracks the canonical latest version;
  // activeVersionId from the store tracks what the user is currently viewing.
  // ---------------------------------------------------------------------------
  const activeVersionId = useArtifactStore((s) =>
    currentTab ? s.getActiveVersionId(currentTab.artifactId) : null,
  );
  const isViewingLatest =
    currentTab === null ||
    activeVersionId === null ||
    activeVersionId === currentTab.versionId;

  // ---------------------------------------------------------------------------
  // Diff mode: when active, DiffView replaces the renderer content area.
  // ---------------------------------------------------------------------------
  const diffState = useArtifactStore((s) =>
    currentTab ? s.getDiffState(currentTab.artifactId) : null,
  );
  const isDiffActive = diffState?.active === true;

  // Size limit check for active tab (ART-19)
  const sizeLimit = currentTab ? getSizeLimit(currentTab.kind) : 0;
  const isOverLimit =
    currentTab !== null &&
    currentTab.content !== null &&
    currentTab.contentSize > sizeLimit;

  // ---------------------------------------------------------------------------
  // SESS-05: tip-artifact-pane — show once when first artifact is created
  // ---------------------------------------------------------------------------
  const { canShowTip, showTip, activeTips, onDismiss: dismissTip } = useContextualTip();
  const artifactTipShownRef = useRef(false);

  // ---------------------------------------------------------------------------
  // Soft-open toast state
  // ---------------------------------------------------------------------------
  const [toastVisible, setToastVisible] = useState(false);
  const [toastExiting, setToastExiting] = useState(false);
  const prevTabCountRef = useRef(tabs.length);
  const toastTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  /** Dismiss the toast (with exit animation). */
  const dismissToast = useCallback(() => {
    setToastExiting(true);
    setTimeout(() => {
      setToastVisible(false);
      setToastExiting(false);
    }, TOAST_ANIMATE_MS);
  }, []);

  /** "Pin open" action: set pane to full viewport width. */
  const handlePinOpen = useCallback(() => {
    const viewportWidth = typeof window !== "undefined" ? window.innerWidth : 1440;
    // Set width directly (bypass clampWidth which would restrict to viewport - 300)
    useArtifactStore.setState({ paneWidth: viewportWidth });
    dismissToast();
  }, [dismissToast]);

  // Detect soft-open: tab count goes from 0 -> 1+ (new artifact arrived)
  useEffect(() => {
    const prevCount = prevTabCountRef.current;
    prevTabCountRef.current = tabs.length;

    if (prevCount === 0 && tabs.length > 0) {
      // New artifact auto-opened the pane -- show toast
      setToastVisible(true);
      setToastExiting(false);

      // Clear any existing timer
      if (toastTimerRef.current) {
        clearTimeout(toastTimerRef.current);
      }

      // Auto-dismiss after TOAST_DURATION_MS
      toastTimerRef.current = setTimeout(() => {
        dismissToast();
        toastTimerRef.current = null;
      }, TOAST_DURATION_MS);

      // SESS-05: show tip-artifact-pane on first artifact created
      if (!artifactTipShownRef.current && canShowTip("tip-artifact-pane")) {
        artifactTipShownRef.current = true;
        showTip("tip-artifact-pane");
      }
    }
  }, [tabs.length, dismissToast, canShowTip, showTip]);

  // Cleanup toast timer on unmount
  useEffect(() => {
    return () => {
      if (toastTimerRef.current) {
        clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  return (
    <div
      data-testid="artifact-pane"
      className="flex flex-col bg-[var(--color-bg-panel)] border-l border-[var(--color-border-subtle)] overflow-hidden relative"
      style={{
        width: `${paneWidth}px`,
        minWidth: "300px",
        // Keyframe animation plays on mount (CSS transition cannot animate
        // from an initial value on first paint). The parent conditionally
        // renders this component, so mount === pane open.
        animation: `slide-in-from-right var(--duration-panel) var(--ease-artifact-open) forwards`,
      }}
    >
      {/* Tab strip (40px) */}
      <TabStrip />

      {/* Top chrome (40px) -- only when there are tabs */}
      {hasTabs && currentTab && <TopChrome activeTab={currentTab} />}

      {/* Version timeline (28px) -- always rendered when artifact has tabs */}
      {hasTabs && currentTab && (
        <VersionTimeline artifactId={currentTab.artifactId} />
      )}

      {/* Content area (flex-1) */}
      <div
        className="flex-1 min-h-0 overflow-auto relative"
        id={currentTab ? `artifact-panel-${currentTab.artifactId}` : undefined}
        role="tabpanel"
        aria-labelledby={currentTab ? `artifact-tab-${currentTab.artifactId}` : undefined}
      >
        {!hasTabs ? (
          <EmptyState />
        ) : isDiffActive && currentTab ? (
          /* Diff mode: DiffView replaces renderer content */
          <DiffView artifactId={currentTab.artifactId} />
        ) : (
          <>
            {/* When viewing non-latest version, show read-only indicator */}
            {!isViewingLatest && (
              <div
                data-testid="read-only-banner"
                className="flex items-center px-[var(--spacing-sm)] border-b border-[var(--color-border-subtle)]"
                style={{
                  height: "24px",
                  fontSize: "11px",
                  fontWeight: 400,
                  color: "var(--color-fg-tertiary)",
                  background: "var(--color-bg-deep)",
                }}
              >
                Viewing historical version (read-only)
              </div>
            )}
            {children}
            {/* Size limit banner (conditional, ART-19) */}
            {isOverLimit && currentTab && (
              <SizeLimitBanner
                actualSize={formatBytes(currentTab.contentSize)}
                limitSize={formatBytes(sizeLimit)}
              />
            )}
          </>
        )}
      </div>

      {/* SESS-05: tip-artifact-pane -- anchored top-left of pane on first artifact */}
      {activeTips.has("tip-artifact-pane") && (
        <div style={{ position: "absolute", top: "56px", left: "var(--spacing-md, 16px)", zIndex: 20 }}>
          <ContextualTip
            id="tip-artifact-pane"
            body="Your artifact lives here. Click to edit, or drag the gutter to resize."
            onDismiss={() => dismissTip("tip-artifact-pane")}
          />
        </div>
      )}

      {/* Soft-open toast -- anchored bottom-right, outside content flow */}
      {toastVisible && (
        <div
          data-testid="soft-open-toast"
          className="absolute bottom-[var(--spacing-md)] right-[var(--spacing-md)] flex items-center gap-[var(--spacing-sm)] rounded-[var(--radius-md)] border border-[var(--color-border-subtle)] px-[var(--spacing-md)] py-[var(--spacing-sm)] shadow-[0_4px_16px_rgba(0,0,0,0.3)]"
          style={{
            background: "var(--color-bg-raised)",
            animation: toastExiting
              ? `fadeOut ${TOAST_ANIMATE_MS}ms var(--ease-workhorse) forwards`
              : `fadeIn ${TOAST_ANIMATE_MS}ms var(--ease-workhorse) forwards`,
            zIndex: 50,
          }}
          role="status"
          aria-live="polite"
        >
          <span
            className="text-[13px] font-[500]"
            style={{ color: "var(--color-fg-primary)" }}
          >
            New artifact
          </span>
          <button
            type="button"
            onClick={handlePinOpen}
            className="text-[13px] font-[500] cursor-pointer hover:underline"
            style={{ color: "var(--color-accent, oklch(75% 0.18 250))" }}
          >
            Pin open
          </button>
          <button
            type="button"
            onClick={dismissToast}
            className="text-[12px] cursor-pointer hover:underline"
            style={{ color: "var(--color-fg-tertiary)" }}
          >
            Dismiss
          </button>
        </div>
      )}
    </div>
  );
}
