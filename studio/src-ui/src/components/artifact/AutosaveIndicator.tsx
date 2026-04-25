/**
 * AutosaveIndicator -- displays autosave state in TopChrome.
 *
 * Three visual states:
 * 1. Unsaved (editing + has unsaved content): amber dot (--warning, 6px circle)
 * 2. Saving: 12px spinner with 500ms rotation
 * 3. Saved: green check (--success, Lucide Check icon, 12px) -- visible 2s then fades
 *
 * Respects prefers-reduced-motion: no spinner animation, instant transitions.
 *
 * @module
 */
import { useState, useEffect, useRef } from "react";
import { Check } from "lucide-react";
import { useArtifactStore } from "../../stores/artifact-store";

interface AutosaveIndicatorProps {
  /** Artifact ID to read editing/unsaved state for. */
  artifactId: string;
}

/** Duration the "saved" checkmark is visible before fading out. */
const SAVED_DISPLAY_MS = 2000;

/**
 * Autosave state indicator for TopChrome.
 * Shows amber dot when unsaved, spinner when saving, green check when saved.
 */
export function AutosaveIndicator({ artifactId }: AutosaveIndicatorProps) {
  const editingState = useArtifactStore((s) => s.getEditingState(artifactId));
  const unsavedContent = useArtifactStore((s) =>
    s.getUnsavedContent(artifactId),
  );

  // Track "just saved" state for the green check display
  const [showSaved, setShowSaved] = useState(false);
  const prevEditingStateRef = useRef(editingState);
  const savedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Detect transition from "saving" -> "viewing" (successful save)
  useEffect(() => {
    if (
      prevEditingStateRef.current === "saving" &&
      editingState === "viewing"
    ) {
      setShowSaved(true);

      // Clear any existing timer
      if (savedTimerRef.current) {
        clearTimeout(savedTimerRef.current);
      }

      savedTimerRef.current = setTimeout(() => {
        setShowSaved(false);
        savedTimerRef.current = null;
      }, SAVED_DISPLAY_MS);
    }
    prevEditingStateRef.current = editingState;
  }, [editingState]);

  // Cleanup timer on unmount
  useEffect(() => {
    return () => {
      if (savedTimerRef.current) {
        clearTimeout(savedTimerRef.current);
      }
    };
  }, []);

  // State 3: Just saved -- green check (fades after 2s)
  if (showSaved) {
    return (
      <span
        data-testid="autosave-saved"
        className="inline-flex items-center"
        style={{
          color: "var(--color-success, #5FB580)",
          opacity: 1,
          transition: "opacity 200ms ease-out",
        }}
      >
        <Check size={12} strokeWidth={2.5} />
      </span>
    );
  }

  // State 2: Saving -- spinner
  if (editingState === "saving") {
    return (
      <span
        data-testid="autosave-saving"
        className="inline-flex items-center"
      >
        <svg
          width="12"
          height="12"
          viewBox="0 0 12 12"
          style={{
            animation: "spin 500ms linear infinite",
          }}
        >
          <circle
            cx="6"
            cy="6"
            r="4.5"
            fill="none"
            stroke="var(--color-fg-tertiary, #6E6963)"
            strokeWidth="1.5"
            strokeDasharray="20"
            strokeDashoffset="6"
            strokeLinecap="round"
          />
        </svg>
        {/* Inline keyframes for the spinner */}
        <style>{`
          @keyframes spin {
            to { transform: rotate(360deg); }
          }
          @media (prefers-reduced-motion: reduce) {
            [data-testid="autosave-saving"] svg {
              animation: none !important;
            }
          }
        `}</style>
      </span>
    );
  }

  // State 1: Unsaved -- amber dot
  if (editingState === "editing" && unsavedContent !== null) {
    return (
      <span
        data-testid="autosave-unsaved"
        className="inline-flex items-center"
      >
        <span
          style={{
            width: "6px",
            height: "6px",
            borderRadius: "50%",
            backgroundColor: "var(--color-warning, #E0B050)",
          }}
        />
      </span>
    );
  }

  // No indicator when viewing or editing without changes
  return null;
}
