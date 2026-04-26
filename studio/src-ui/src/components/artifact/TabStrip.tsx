/**
 * TabStrip -- horizontal tab bar for artifact pane.
 *
 * Shows up to 6 visible tabs with an overflow "+N more" dropdown.
 * Each tab displays a Lucide icon by artifact kind, truncated title,
 * and a close button on hover. Active tab has a 2px bottom accent border.
 *
 * @module
 */
import { useCallback } from "react";
import {
  Code2,
  FileText,
  Globe,
  Atom,
  Diamond,
  GitBranch,
  FlaskConical,
  Table2,
  X,
} from "lucide-react";
import {
  Popover,
  PopoverTrigger,
  PopoverContent,
} from "@/components/ui/popover";
import { useArtifactStore, type ArtifactTab } from "../../stores/artifact-store";

/** Map artifact kind to a Lucide icon component. */
function KindIcon({ kind, className }: { kind: string; className?: string }) {
  const iconProps = { size: 16, className };
  const k = kind.toLowerCase();

  if (k === "code" || k === "json" || k === "yaml" || k === "toml")
    return <Code2 {...iconProps} />;
  if (k === "markdown") return <FileText {...iconProps} />;
  if (k === "html") return <Globe {...iconProps} />;
  if (k === "react" || k === "jsx") return <Atom {...iconProps} />;
  if (k === "svg") return <Diamond {...iconProps} />;
  if (k === "mermaid") return <GitBranch {...iconProps} />;
  if (k === "python") return <FlaskConical {...iconProps} />;
  if (k === "csv") return <Table2 {...iconProps} />;

  return <Code2 {...iconProps} />;
}

/** Single tab in the strip. */
function Tab({
  tab,
  isActive,
}: {
  tab: ArtifactTab;
  isActive: boolean;
}) {
  const switchTab = useArtifactStore((s) => s.switchTab);
  const closeTab = useArtifactStore((s) => s.closeTab);

  const handleClick = useCallback(() => {
    switchTab(tab.artifactId);
  }, [switchTab, tab.artifactId]);

  const handleMiddleClick = useCallback(
    (e: React.MouseEvent) => {
      // Middle click (button 1) closes the tab
      if (e.button === 1) {
        e.preventDefault();
        closeTab(tab.artifactId);
      }
    },
    [closeTab, tab.artifactId],
  );

  const handleCloseClick = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      closeTab(tab.artifactId);
    },
    [closeTab, tab.artifactId],
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLButtonElement>) => {
      // Tab key navigation handled by tablist container; Enter/Space activate
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        switchTab(tab.artifactId);
      }
    },
    [switchTab, tab.artifactId],
  );

  return (
    <button
      type="button"
      role="tab"
      id={`artifact-tab-${tab.artifactId}`}
      aria-selected={isActive}
      aria-controls={`artifact-panel-${tab.artifactId}`}
      aria-label={`${tab.title}, ${tab.kind}`}
      data-testid={`artifact-tab-${tab.artifactId}`}
      onClick={handleClick}
      onMouseDown={handleMiddleClick}
      onKeyDown={handleKeyDown}
      title={tab.title}
      className={[
        "group flex items-center gap-[var(--spacing-xs)] px-[var(--spacing-sm)] shrink-0",
        "text-ui-small transition-colors cursor-pointer select-none",
        "hover:bg-[var(--color-bg-raised)] hover:text-[var(--color-fg-primary)]",
        isActive
          ? "text-[var(--color-fg-primary)] border-b-2 border-[var(--color-accent)]"
          : "text-[var(--color-fg-secondary)] border-b-2 border-transparent",
      ].join(" ")}
      style={{ minWidth: "80px", height: "40px" }}
    >
      <KindIcon
        kind={tab.kind}
        className={
          isActive
            ? "text-[var(--color-fg-primary)]"
            : "text-[var(--color-fg-secondary)]"
        }
      />
      <span
        className="truncate"
        style={{ maxWidth: "140px" }}
      >
        {tab.title}
      </span>
      {/*
       * Close button rendered as a separate <button> sibling to avoid nesting
       * interactive elements inside the tab button (axe interactive-element-inside-interactive).
       * It is visually positioned via the group-hover pattern.
       */}
      <button
        type="button"
        aria-label={`Close ${tab.title} tab`}
        onClick={handleCloseClick}
        tabIndex={-1}
        className="ml-auto opacity-0 group-hover:opacity-100 transition-opacity p-[2px] rounded-[var(--radius-sm)] hover:bg-[var(--color-border-subtle)]"
        style={{ transitionDuration: "var(--duration-fast)" }}
      >
        <X size={14} aria-hidden="true" />
      </button>
    </button>
  );
}

/**
 * Tab strip with 6-tab visible limit and overflow dropdown.
 *
 * ARIA: role="tablist" on the container, role="tab" on each tab button.
 * Keyboard: ArrowLeft/ArrowRight navigate between visible tabs; Home/End jump
 * to first/last tab. This follows the ARIA Authoring Practices tablist pattern.
 */
export function TabStrip() {
  const visibleTabs = useArtifactStore((s) => s.visibleTabs);
  const overflowTabs = useArtifactStore((s) => s.overflowTabs);
  const activeTabId = useArtifactStore((s) => s.activeTabId);
  const switchTab = useArtifactStore((s) => s.switchTab);
  const closeTab = useArtifactStore((s) => s.closeTab);
  const tabs = useArtifactStore((s) => s.tabs);

  const visible = visibleTabs();
  const overflow = overflowTabs();

  /** Handle arrow-key navigation within the tablist (ARIA tablist keyboard pattern). */
  const handleTablistKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
      e.preventDefault();

      const currentIndex = visible.findIndex((t) => t.artifactId === activeTabId);
      if (currentIndex === -1) return;

      let nextIndex: number;
      if (e.key === "ArrowLeft") {
        nextIndex = currentIndex > 0 ? currentIndex - 1 : visible.length - 1;
      } else if (e.key === "ArrowRight") {
        nextIndex = currentIndex < visible.length - 1 ? currentIndex + 1 : 0;
      } else if (e.key === "Home") {
        nextIndex = 0;
      } else {
        // End
        nextIndex = visible.length - 1;
      }

      const nextTab = visible[nextIndex];
      if (nextTab) {
        switchTab(nextTab.artifactId);
        // Move focus to the activated tab element
        const tabEl = document.getElementById(`artifact-tab-${nextTab.artifactId}`);
        tabEl?.focus();
      }
    },
    [visible, activeTabId, switchTab],
  );

  if (tabs.length === 0) {
    return (
      <div
        role="tablist"
        aria-label="Artifact tabs"
        data-testid="tab-strip"
        className="flex items-center bg-[var(--color-bg-panel)] border-b border-[var(--color-border-subtle)]"
        style={{ height: "40px" }}
      />
    );
  }

  return (
    <div
      role="tablist"
      aria-label="Artifact tabs"
      data-testid="tab-strip"
      className="flex items-center bg-[var(--color-bg-panel)] border-b border-[var(--color-border-subtle)] overflow-hidden"
      style={{ height: "40px" }}
      onKeyDown={handleTablistKeyDown}
    >
      {visible.map((tab) => (
        <Tab
          key={tab.artifactId}
          tab={tab}
          isActive={tab.artifactId === activeTabId}
        />
      ))}

      {/* Overflow pill */}
      {overflow.length > 0 && (
        <Popover>
          <PopoverTrigger asChild>
            <button
              type="button"
              data-testid="tab-overflow-trigger"
              className="shrink-0 flex items-center px-[var(--spacing-sm)] text-ui-micro text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer select-none"
              style={{ height: "40px" }}
            >
              +{overflow.length} more
            </button>
          </PopoverTrigger>
          <PopoverContent
            align="end"
            sideOffset={4}
            className="w-64 p-1 bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-[var(--radius-md)]"
          >
            {overflow.map((tab) => (
              <button
                key={tab.artifactId}
                type="button"
                onClick={() => switchTab(tab.artifactId)}
                className="flex items-center gap-[var(--spacing-sm)] w-full px-[var(--spacing-sm)] py-[var(--spacing-xs)] text-ui-small text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-panel)] rounded-[var(--radius-sm)] cursor-pointer"
              >
                <KindIcon kind={tab.kind} />
                <span className="truncate flex-1" style={{ maxWidth: "140px" }}>
                  {tab.title}
                </span>
                <span
                  onClick={(e) => {
                    e.stopPropagation();
                    closeTab(tab.artifactId);
                  }}
                  role="button"
                  tabIndex={-1}
                  className="p-[2px] rounded-[var(--radius-sm)] hover:bg-[var(--color-border-subtle)] opacity-0 group-hover:opacity-100"
                >
                  <X size={14} />
                </span>
              </button>
            ))}
          </PopoverContent>
        </Popover>
      )}
    </div>
  );
}
