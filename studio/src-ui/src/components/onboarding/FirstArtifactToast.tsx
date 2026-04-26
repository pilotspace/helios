/**
 * FirstArtifactToast — one-time celebration toast for the first artifact.
 *
 * Fires exactly once per device via localStorage gate
 * (key: helios_first_artifact_celebrated).
 *
 * Per UI-SPEC Section J:
 * - 320px, bg-panel, 2px left accent border (#E8833A)
 * - CheckCircle icon in #E8833A (aria-hidden)
 * - Heading: "Your first artifact!" 14px/600
 * - Body: "Export it or keep chatting to refine it." 13px/400 --fg-secondary
 * - Share CTA: disabled, tooltip "Sharing coming in v1.1"
 * - Auto-dismiss: 6 seconds (managed by toast.custom caller)
 * - role="status" aria-live="polite"
 */
import { CheckCircle } from "lucide-react";
import { toast } from "sonner";
import { hasBeenCelebrated, markCelebrated } from "@/lib/onboarding";

interface FirstArtifactToastProps {
  /** Called when the user manually dismisses the toast. */
  onDismiss: () => void;
}

/**
 * FirstArtifactToast renders the celebration card as a custom sonner toast.
 * Intended to be used inside toast.custom(); see triggerFirstArtifactToast().
 */
export function FirstArtifactToast({ onDismiss }: FirstArtifactToastProps) {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-label="Your first artifact is ready. Export it or keep chatting to refine it."
      className="relative flex flex-col gap-[8px] rounded-lg bg-[var(--color-bg-panel)] p-[16px] shadow-lg"
      style={{
        width: "320px",
        borderLeft: "2px solid #E8833A",
      }}
    >
      {/* Dismiss button */}
      <button
        type="button"
        aria-label="Dismiss"
        onClick={onDismiss}
        className="absolute top-[10px] right-[10px] text-[var(--color-fg-tertiary)] hover:text-[var(--color-fg-primary)] transition-colors cursor-pointer"
        style={{ fontSize: "16px", lineHeight: 1 }}
      >
        ×
      </button>

      {/* Icon + Heading row */}
      <div className="flex items-center gap-[8px]">
        <CheckCircle
          aria-hidden="true"
          size={18}
          style={{ color: "#E8833A", flexShrink: 0 }}
        />
        <p
          className="text-[var(--color-fg-primary)]"
          style={{ fontSize: "14px", fontWeight: 600, lineHeight: 1.4 }}
        >
          Your first artifact!
        </p>
      </div>

      {/* Body text */}
      <p
        className="text-[var(--color-fg-secondary)]"
        style={{ fontSize: "13px", fontWeight: 400, lineHeight: 1.5 }}
      >
        Export it or keep chatting to refine it.
      </p>

      {/* Share CTA — disabled with tooltip */}
      <button
        type="button"
        disabled
        title="Sharing coming in v1.1"
        aria-label="Share (coming in v1.1)"
        className="mt-[4px] self-start rounded-md px-[12px] py-[6px] text-[12px] font-[500] cursor-not-allowed opacity-40 border border-[var(--color-border-subtle)] text-[var(--color-fg-secondary)]"
      >
        Share
      </button>
    </div>
  );
}

/**
 * Triggers the first-artifact celebration toast exactly once.
 *
 * Guards against double-firing via localStorage gate.
 * Marks as celebrated immediately (before showing) so navigation or
 * fast re-render can't race to show it again.
 */
export function triggerFirstArtifactToast(): void {
  if (hasBeenCelebrated()) return;
  markCelebrated();
  toast.custom(
    (id) => (
      <FirstArtifactToast onDismiss={() => toast.dismiss(id)} />
    ),
    {
      duration: 6000,
      position: "bottom-right",
    },
  );
}
