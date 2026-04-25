/**
 * EditingStateBadge -- displays "Editing" badge in TopChrome when artifact is being edited.
 *
 * Renders accent-colored badge when editing state is "editing" or "saving".
 * Hidden (returns null) when viewing.
 *
 * Per UI-SPEC: 13px Geist Sans, 450 weight, --accent background.
 *
 * @module
 */
import { useArtifactStore } from "../../stores/artifact-store";

interface EditingStateBadgeProps {
  /** Artifact ID to read editing state for. */
  artifactId: string;
}

/**
 * Badge showing "Editing" when the user is actively editing an artifact.
 * Hidden when not editing.
 */
export function EditingStateBadge({ artifactId }: EditingStateBadgeProps) {
  const editingState = useArtifactStore((s) => s.getEditingState(artifactId));

  if (editingState === "viewing") {
    return null;
  }

  return (
    <span
      data-testid="editing-state-badge"
      className="inline-flex items-center rounded-[var(--radius-sm)] px-[6px] py-[2px] select-none"
      style={{
        backgroundColor: "var(--color-accent, #E8833A)",
        color: "var(--color-bg-deep, #0F0E0D)",
        fontFamily:
          "'Geist Sans Variable', 'Geist Sans', system-ui, -apple-system, sans-serif",
        fontSize: "13px",
        fontWeight: 450,
        lineHeight: "1.45",
      }}
    >
      Editing
    </span>
  );
}
