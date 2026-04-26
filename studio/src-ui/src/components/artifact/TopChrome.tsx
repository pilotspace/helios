/**
 * TopChrome -- 40px bar between tab strip and artifact content area.
 *
 * Left:   Preview/Code toggle (only for HTML, React, SVG, Mermaid kinds)
 * Center: "v1" version pill (placeholder for Phase 8 version timeline)
 * Right:  Action cluster -- Copy, Download, Detach (Detach wired in Plan 07-07)
 *
 * @module
 */
import { useCallback } from "react";
import { Copy, Download, ExternalLink, Crosshair } from "lucide-react";
import { useArtifactStore, type ArtifactTab } from "../../stores/artifact-store";
import { detachArtifact } from "./DetachWindow";
import { EditingStateBadge } from "./EditingStateBadge";
import { AutosaveIndicator } from "./AutosaveIndicator";
import type { PickerState } from "../../hooks/use-element-picker";

/** Kinds that support Preview/Code toggle (ART-05). */
const PREVIEW_KINDS = new Set(["html", "react", "jsx", "svg", "mermaid"]);

/** Kinds that support element picker — HTML/React preview only (ART-07). */
const PICKER_KINDS = new Set(["html", "react", "jsx"]);

/** Check if a kind supports the Preview/Code toggle. */
function supportsPreviewToggle(kind: string): boolean {
  return PREVIEW_KINDS.has(kind.toLowerCase());
}

interface TopChromeProps {
  /** The currently active artifact tab. */
  activeTab: ArtifactTab;
  /** Element picker state (from useElementPicker). */
  pickerState?: PickerState;
  /** Callback to activate element picker. */
  onPickerActivate?: () => void;
  /** Callback to deactivate element picker. */
  onPickerDeactivate?: () => void;
}

/**
 * Top chrome bar with Preview/Code toggle, version pill, and action cluster.
 */
export function TopChrome({ activeTab, pickerState = "OFF", onPickerActivate, onPickerDeactivate }: TopChromeProps) {
  const setPreviewMode = useArtifactStore((s) => s.setPreviewMode);
  const showToggle = supportsPreviewToggle(activeTab.kind);
  const showPicker = PICKER_KINDS.has(activeTab.kind.toLowerCase()) && activeTab.previewMode === "preview";
  const isPickerActive = pickerState !== "OFF";

  const handleToggle = useCallback(
    (mode: "preview" | "code") => {
      setPreviewMode(activeTab.artifactId, mode);
    },
    [setPreviewMode, activeTab.artifactId],
  );

  const handleCopy = useCallback(() => {
    if (activeTab.content) {
      void navigator.clipboard.writeText(activeTab.content);
    }
  }, [activeTab.content]);

  const handleDownload = useCallback(() => {
    if (!activeTab.content) return;
    const blob = new Blob([activeTab.content], { type: "text/plain" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = activeTab.title || "artifact";
    a.click();
    URL.revokeObjectURL(url);
  }, [activeTab.content, activeTab.title]);

  const handleDetach = useCallback(() => {
    void detachArtifact(activeTab.artifactId, activeTab.title);
  }, [activeTab.artifactId, activeTab.title]);

  return (
    <div
      data-testid="top-chrome"
      className="flex items-center justify-between px-[var(--spacing-sm)] border-b border-[var(--color-border-subtle)]"
      style={{ height: "40px" }}
    >
      {/* Left: Preview/Code toggle + editing state indicators */}
      <div className="flex items-center gap-[var(--spacing-sm)]">
        {showToggle ? (
          <div
            className="flex items-center bg-[var(--color-bg-deep)] rounded-[var(--radius-sm)] border border-[var(--color-border-subtle)] overflow-hidden"
            style={{ height: "28px" }}
          >
            <button
              type="button"
              onClick={() => handleToggle("preview")}
              className={[
                "px-[var(--spacing-sm)] text-ui-small cursor-pointer select-none",
                "transition-colors",
                activeTab.previewMode === "preview"
                  ? "bg-[var(--color-bg-raised)] text-[var(--color-fg-primary)] border border-[var(--color-border-strong)]"
                  : "text-[var(--color-fg-secondary)] border border-transparent",
              ].join(" ")}
              style={{
                height: "28px",
                transitionDuration: "var(--duration-fast)",
              }}
            >
              Preview
            </button>
            <button
              type="button"
              onClick={() => handleToggle("code")}
              className={[
                "px-[var(--spacing-sm)] text-ui-small cursor-pointer select-none",
                "transition-colors",
                activeTab.previewMode === "code"
                  ? "bg-[var(--color-bg-raised)] text-[var(--color-fg-primary)] border border-[var(--color-border-strong)]"
                  : "text-[var(--color-fg-secondary)] border border-transparent",
              ].join(" ")}
              style={{
                height: "28px",
                transitionDuration: "var(--duration-fast)",
              }}
            >
              Code
            </button>
          </div>
        ) : (
          <div /> /* Spacer when toggle hidden */
        )}
        {/* Editing badge + autosave indicator (Phase 8 ART-06) */}
        <EditingStateBadge artifactId={activeTab.artifactId} />
        <AutosaveIndicator artifactId={activeTab.artifactId} />
        {/* Element picker toggle — only for HTML/React in preview mode (ART-07) */}
        {showPicker && (
          <button
            type="button"
            aria-label="Element picker"
            aria-pressed={isPickerActive}
            onClick={() => {
              if (isPickerActive) {
                onPickerDeactivate?.();
              } else {
                onPickerActivate?.();
              }
            }}
            title={isPickerActive ? "Deactivate element picker" : "Pick an element"}
            className={[
              "p-[var(--spacing-xs)] cursor-pointer rounded-[var(--radius-sm)] transition-colors",
              isPickerActive
                ? "text-[var(--color-accent)] bg-[var(--color-accent-weak)]"
                : "text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)]",
            ].join(" ")}
            style={{ transitionDuration: "var(--duration-fast)" }}
          >
            <Crosshair size={16} />
          </button>
        )}
      </div>

      {/* Center: Version pill (Phase 8 placeholder) */}
      <div className="flex items-center">
        <span className="text-ui-micro text-[var(--color-fg-tertiary)] px-[var(--spacing-xs)] py-[2px] bg-[var(--color-bg-deep)] rounded-[var(--radius-full)] border border-[var(--color-border-subtle)]">
          v1
        </span>
      </div>

      {/* Right: Action cluster */}
      <div className="flex items-center gap-[var(--spacing-sm)]">
        <button
          type="button"
          onClick={handleCopy}
          title="Copy content"
          className="p-[var(--spacing-xs)] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer rounded-[var(--radius-sm)] hover:bg-[var(--color-bg-raised)] transition-colors"
          style={{ transitionDuration: "var(--duration-fast)" }}
        >
          <Copy size={16} />
        </button>
        <button
          type="button"
          onClick={handleDownload}
          title="Download artifact"
          className="p-[var(--spacing-xs)] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer rounded-[var(--radius-sm)] hover:bg-[var(--color-bg-raised)] transition-colors"
          style={{ transitionDuration: "var(--duration-fast)" }}
        >
          <Download size={16} />
        </button>
        <button
          type="button"
          onClick={handleDetach}
          title="Open in separate window"
          className="flex items-center gap-[var(--spacing-xs)] px-[var(--spacing-sm)] py-[var(--spacing-xs)] text-ui-small text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer rounded-[var(--radius-sm)] hover:bg-[var(--color-bg-raised)] transition-colors"
          style={{ transitionDuration: "var(--duration-fast)" }}
        >
          <ExternalLink size={16} />
          <span>Detach</span>
        </button>
      </div>
    </div>
  );
}
