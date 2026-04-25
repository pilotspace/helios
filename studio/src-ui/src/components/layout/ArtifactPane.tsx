/**
 * Artifact pane — hidden default, 40% soft-open when agent creates artifact.
 * Phase 2: placeholder with chrome structure.
 * Phase 7: real artifact tabs, renderers, version timeline.
 */
export function ArtifactPane({ visible }: { visible: boolean }) {
  if (!visible) return null;

  return (
    <div
      data-testid="artifact-pane"
      className="flex flex-col bg-[var(--color-bg-panel)] border-l border-[var(--color-border-subtle)]"
      style={{
        width: "40%",
        minWidth: "300px",
      }}
    >
      {/* Artifact chrome header */}
      <div
        className="flex items-center px-[var(--spacing-sm)] border-b border-[var(--color-border-subtle)]"
        style={{ height: "var(--layout-artifact-chrome)" }}
      >
        <span className="text-ui-default text-[var(--color-fg-secondary)]">
          Artifacts
        </span>
      </div>

      {/* Artifact content area (placeholder) */}
      <div className="flex-1 flex items-center justify-center">
        <p className="text-ui-default text-[var(--color-fg-tertiary)]">
          Artifacts will appear here
        </p>
      </div>
    </div>
  );
}
