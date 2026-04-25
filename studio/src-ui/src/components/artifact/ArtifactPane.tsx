/**
 * ArtifactPane -- the real artifact pane replacing the Phase 2 placeholder.
 *
 * Slides in from the right at 40% width (or stored width) when the store's
 * `paneVisible` is true. Houses TabStrip, TopChrome, content slot (renderer
 * injection point), and conditional SizeLimitBanner.
 *
 * Animation: 420ms easeOutExpo via `--motion-artifact-slide`.
 * Respects `prefers-reduced-motion` via motion.css (all durations -> 0ms).
 *
 * @module
 */
import { type ReactNode } from "react";
import { useArtifactStore } from "../../stores/artifact-store";
import { TabStrip } from "./TabStrip";
import { TopChrome } from "./TopChrome";
import { EmptyState } from "./EmptyState";
import { SizeLimitBanner } from "./SizeLimitBanner";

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

interface ArtifactPaneProps {
  /** Content slot for renderers (Plans 04-06 inject here). */
  children?: ReactNode;
}

/**
 * Artifact pane container with tab strip, top chrome, content area, and
 * size limit banner. Replaces the Phase 2 placeholder.
 */
export function ArtifactPane({ children }: ArtifactPaneProps) {
  const tabs = useArtifactStore((s) => s.tabs);
  const paneVisible = useArtifactStore((s) => s.paneVisible);
  const paneWidth = useArtifactStore((s) => s.paneWidth);
  const activeTab = useArtifactStore((s) => s.activeTab);

  const currentTab = activeTab();
  const hasTabs = tabs.length > 0;

  // Size limit check for active tab (ART-19)
  const sizeLimit = currentTab ? getSizeLimit(currentTab.kind) : 0;
  const isOverLimit =
    currentTab !== null &&
    currentTab.content !== null &&
    currentTab.contentSize > sizeLimit;

  return (
    <div
      data-testid="artifact-pane"
      className="flex flex-col bg-[var(--color-bg-panel)] border-l border-[var(--color-border-subtle)] overflow-hidden"
      style={{
        width: `${paneWidth}px`,
        minWidth: "300px",
        // Slide-in animation via transform. The parent conditionally renders
        // this component, and CSS transition handles the entrance.
        transform: paneVisible ? "translateX(0)" : "translateX(100%)",
        opacity: paneVisible ? 1 : 0,
        transition: `transform var(--motion-artifact-slide), opacity var(--motion-artifact-slide)`,
      }}
    >
      {/* Tab strip (40px) */}
      <TabStrip />

      {/* Top chrome (40px) -- only when there are tabs */}
      {hasTabs && currentTab && <TopChrome activeTab={currentTab} />}

      {/* Content area (flex-1) */}
      <div className="flex-1 min-h-0 overflow-auto relative">
        {!hasTabs ? (
          <EmptyState />
        ) : (
          <>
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
    </div>
  );
}
