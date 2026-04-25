/**
 * KeyValidationChip -- inline status chip for API key validation.
 *
 * Renders below the API key input to show validation progress and results.
 * Three states: pending (spinner), success (checkmark + model list),
 * failure (X + actionable error message).
 *
 * Per UI-SPEC Section 6:
 * - Chip height: 28px, radius 8px, bg at 8% alpha of semantic color
 * - Text: 13px/400
 * - Transition: fade-in 150ms opacity 0->1
 * - Accessibility: role="status" aria-live="polite"
 */
import { Loader2, CheckCircle, XCircle } from "lucide-react";
import type { ValidationState } from "../../hooks/use-provider-settings";

interface KeyValidationChipProps {
  /** Current validation state from useProviderSettings. */
  state: ValidationState;
}

export function KeyValidationChip({ state }: KeyValidationChipProps) {
  if (state.status === "idle") return null;

  return (
    <div
      role="status"
      aria-live="polite"
      className="flex items-center gap-[6px]"
      style={{
        height: "28px",
        borderRadius: "8px",
        padding: "0 10px",
        fontSize: "13px",
        fontWeight: 400,
        lineHeight: 1.45,
        animation: "fadeIn 150ms ease-out",
        backgroundColor:
          state.status === "pending"
            ? "transparent"
            : state.status === "success"
              ? "rgba(95, 181, 128, 0.08)"
              : "rgba(217, 101, 101, 0.08)",
      }}
    >
      {state.status === "pending" && (
        <>
          <Loader2
            size={14}
            className="animate-spin"
            style={{ color: "var(--color-fg-secondary)" }}
          />
          <span style={{ color: "var(--color-fg-secondary)" }}>
            Testing...
          </span>
        </>
      )}

      {state.status === "success" && (
        <>
          <CheckCircle size={14} style={{ color: "var(--color-success)" }} />
          <span style={{ color: "var(--color-success)" }}>
            Connected
            {state.models.length > 0 && (
              <>
                {" "}
                <span style={{ color: "var(--color-fg-secondary)" }}>
                  {"  "}
                  {state.models.slice(0, 3).join(", ")}
                  {state.models.length > 3 &&
                    ` +${String(state.models.length - 3)} more`}
                </span>
              </>
            )}
          </span>
        </>
      )}

      {state.status === "failure" && (
        <>
          <XCircle size={14} style={{ color: "var(--color-error)" }} />
          <span style={{ color: "var(--color-error)" }}>{state.error}</span>
        </>
      )}
    </div>
  );
}
