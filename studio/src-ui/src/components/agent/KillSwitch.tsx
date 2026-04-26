/**
 * KillSwitch — persistent kill switch button rendered in the header bar.
 *
 * AGT-10: Always visible when agent is running. Never behind a menu.
 * Single-click triggers CancellationToken cancel with no hold-to-confirm.
 * T-10-14 (DoS mitigation): button becomes non-interactive immediately
 * after first click to prevent duplicate cancel calls.
 *
 * Accessibility: min-height 44px touch target (UI-SPEC §5), ARIA label
 * "Stop running agent", included in header Tab order when visible.
 */
import { useState, useEffect, useCallback } from "react";
import { StopCircle, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { useAgentStore } from "../../stores/agent-store";
import { useEventStream } from "../../hooks/use-event-stream";

/**
 * Persistent kill switch button. Renders only when agent is running.
 * After cancellation completes (agentRunning → false), button disappears
 * and fires a toast notification.
 */
export function KillSwitch() {
  const agentRunning = useAgentStore((s) => s.agentRunning);
  const { stopGeneration } = useEventStream();

  // T-10-14: track stopping state locally to disable button after first click.
  const [isStopping, setIsStopping] = useState(false);

  // When agentRunning transitions from true → false after stopping was requested,
  // show the post-cancellation toast.
  useEffect(() => {
    if (isStopping && !agentRunning) {
      setIsStopping(false);
      toast("Agent stopped. In-flight tools were interrupted.", {
        duration: 3000,
      });
    }
  }, [agentRunning, isStopping]);

  // Reset stopping state if agent restarts (edge case).
  useEffect(() => {
    if (agentRunning) {
      setIsStopping(false);
    }
  }, [agentRunning]);

  const handleStop = useCallback(() => {
    if (isStopping) return; // T-10-14: prevent duplicate cancel calls
    setIsStopping(true);
    void stopGeneration();
  }, [isStopping, stopGeneration]);

  // Only render when agent is running.
  if (!agentRunning) return null;

  return (
    <button
      type="button"
      aria-label="Stop running agent"
      onClick={handleStop}
      disabled={isStopping}
      className={[
        // Sizing — 44px min-height touch target (UI-SPEC §5 exception)
        "flex items-center gap-1.5 px-3",
        "min-h-[44px] min-w-[100px]",
        // Destructive secondary: border + text in #D96565, no fill
        "rounded-md border",
        "border-[#D96565] text-[#D96565]",
        "bg-transparent",
        // Typography
        "text-ui-small font-sans",
        // Interaction
        isStopping
          ? "opacity-60 cursor-not-allowed"
          : "cursor-pointer hover:bg-[#D9656514] transition-colors",
        // Motion: 80ms easeOutQuint for text swap (UI-SPEC motion contract)
        "transition-all duration-[80ms]",
      ]
        .filter(Boolean)
        .join(" ")}
      tabIndex={0}
    >
      {isStopping ? (
        <>
          <Loader2
            size={16}
            className="animate-spin text-[#D96565]"
            aria-hidden="true"
          />
          <span>Stopping&#x2026;</span>
        </>
      ) : (
        <>
          <StopCircle size={16} aria-hidden="true" />
          <span>Stop agent</span>
        </>
      )}
    </button>
  );
}
