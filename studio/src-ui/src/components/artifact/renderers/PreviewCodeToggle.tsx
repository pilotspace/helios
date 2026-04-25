/**
 * PreviewCodeToggle -- segmented control for switching between Preview and Code views.
 *
 * Applies to: HTML, React/JSX, SVG, Mermaid artifact kinds only.
 * Rendered by TopChrome (Plan 07-03) for applicable kinds.
 * Keyboard shortcut Cmd+Shift+P toggles (wired in TopChrome).
 *
 * UI-SPEC: 28px height, 120ms cubic-bezier(0.22, 1, 0.3, 1) transition,
 * selected segment --bg-raised fill + --fg-primary text + 1px --border-strong ring,
 * inactive segment transparent fill + --fg-secondary text.
 */

interface PreviewCodeToggleProps {
  /** Current display mode. */
  mode: "preview" | "code";
  /** Callback when user toggles the mode. */
  onToggle: (mode: "preview" | "code") => void;
}

/**
 * Segmented control with two segments: "Preview" and "Code".
 * Matches the UI-SPEC visual contract for the Preview/Code toggle.
 */
export function PreviewCodeToggle({ mode, onToggle }: PreviewCodeToggleProps) {
  return (
    <div
      role="radiogroup"
      aria-label="View mode"
      className="inline-flex rounded-md"
      style={{
        height: "28px",
        gap: 0,
      }}
    >
      <ToggleSegment
        label="Preview"
        value="preview"
        selected={mode === "preview"}
        onSelect={() => onToggle("preview")}
        position="left"
      />
      <ToggleSegment
        label="Code"
        value="code"
        selected={mode === "code"}
        onSelect={() => onToggle("code")}
        position="right"
      />
    </div>
  );
}

/** Individual toggle segment button. */
function ToggleSegment({
  label,
  value,
  selected,
  onSelect,
  position,
}: {
  label: string;
  value: string;
  selected: boolean;
  onSelect: () => void;
  position: "left" | "right";
}) {
  const borderRadius =
    position === "left" ? "6px 0 0 6px" : "0 6px 6px 0";

  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      aria-label={label}
      data-value={value}
      onClick={onSelect}
      className="cursor-pointer select-none px-3 text-[13px] font-[450] leading-none"
      style={{
        height: "28px",
        borderRadius,
        backgroundColor: selected
          ? "var(--color-bg-raised)"
          : "transparent",
        color: selected
          ? "var(--color-fg-primary)"
          : "var(--color-fg-secondary)",
        boxShadow: selected
          ? "inset 0 0 0 1px var(--color-border-strong)"
          : "none",
        transition:
          "background-color 120ms cubic-bezier(0.22, 1, 0.3, 1), color 120ms cubic-bezier(0.22, 1, 0.3, 1), box-shadow 120ms cubic-bezier(0.22, 1, 0.3, 1)",
        border: "none",
        outline: "none",
      }}
    >
      {label}
    </button>
  );
}

export default PreviewCodeToggle;
