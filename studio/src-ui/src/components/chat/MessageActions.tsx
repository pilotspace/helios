/**
 * MessageActions -- hover-revealed action buttons for conversation messages.
 *
 * For assistant messages: [Copy as Markdown] [Regenerate]
 * For user messages: [Edit] (pencil icon)
 *
 * Visibility follows the JumpToBottom pattern: opacity 0/1 with pointerEvents
 * matching, 150ms transition.
 *
 * Visual spec (UI-SPEC Chat / 04-CONTEXT):
 * - Copy: Clipboard 16px -> copies markdown to clipboard -> swaps to Check
 *   for 1500ms -> reverts. 80ms opacity cross-fade.
 * - Regenerate: text button "Regenerate", 12px / --fg-secondary / hover --fg-primary
 * - Edit: Pencil 16px, calls onEdit which sets BOTH setText AND setEditingMessageId
 * - All buttons: 2px --border-strong outline on focus-visible
 * - Tooltip on Copy: "Copy as Markdown" (via title attribute)
 *
 * Threat note T-04-15: clipboard write is user-initiated on their own content.
 */

import { useState, useEffect, useRef } from "react";
import { Clipboard, Check, Pencil, RefreshCw } from "lucide-react";

interface MessageActionsProps {
  /** Whether the action toolbar is visible (parent controls hover state). */
  visible: boolean;
  /** Message role determines which buttons appear. */
  role: "user" | "assistant";
  /** ID of the message these actions apply to. */
  messageId: string;
  /** Raw content of the message (used for clipboard copy and edit prefill). */
  content: string;
  /** Called when user clicks Edit on a user message. Receives messageId and content. */
  onEdit?: (messageId: string, content: string) => void;
  /** Called when user clicks Regenerate on an assistant message. */
  onRegenerate?: (messageId: string) => void;
}

/** Shared button style for all action buttons. */
const ACTION_BTN_CLASS =
  "flex items-center justify-center rounded-[var(--radius-sm)] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--color-border-strong)]";

export function MessageActions({
  visible,
  role,
  messageId,
  content,
  onEdit,
  onRegenerate,
}: MessageActionsProps) {
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Cleanup timer on unmount
  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        clearTimeout(timerRef.current);
      }
    };
  }, []);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(content);
      setCopied(true);
      timerRef.current = setTimeout(() => {
        setCopied(false);
        timerRef.current = null;
      }, 1500);
    } catch {
      // Clipboard API may fail in non-secure contexts; silently degrade
    }
  };

  return (
    <div
      className="flex items-center gap-[4px]"
      style={{
        opacity: visible ? 1 : 0,
        pointerEvents: visible ? "auto" : "none",
        transition: "opacity 150ms var(--ease-workhorse)",
      }}
      data-testid="message-actions"
    >
      {role === "assistant" && (
        <>
          {/* Copy as Markdown button */}
          <button
            type="button"
            onClick={handleCopy}
            aria-label="Copy response as Markdown"
            title="Copy as Markdown"
            className={`${ACTION_BTN_CLASS} w-[28px] h-[28px] relative`}
            style={{ transitionDuration: "var(--duration-instant)" }}
          >
            {/* Cross-fade between Clipboard and Check icons */}
            <span
              style={{
                opacity: copied ? 0 : 1,
                transition: "opacity 80ms ease",
                position: "absolute",
              }}
            >
              <Clipboard size={16} strokeWidth={2} />
            </span>
            <span
              style={{
                opacity: copied ? 1 : 0,
                transition: "opacity 80ms ease",
                position: "absolute",
                color: "var(--color-accent)",
              }}
            >
              <Check size={16} strokeWidth={2} />
            </span>
          </button>

          {/* Regenerate button */}
          <button
            type="button"
            onClick={() => onRegenerate?.(messageId)}
            aria-label="Regenerate response"
            className={`${ACTION_BTN_CLASS} h-[28px] px-[8px] gap-[4px]`}
            style={{ transitionDuration: "var(--duration-instant)" }}
          >
            <RefreshCw size={14} strokeWidth={2} />
            <span
              style={{
                fontSize: "12px",
                fontWeight: 400,
                lineHeight: 1,
              }}
            >
              Regenerate
            </span>
          </button>
        </>
      )}

      {role === "user" && (
        /* Edit button */
        <button
          type="button"
          onClick={() => onEdit?.(messageId, content)}
          aria-label="Edit message"
          className={`${ACTION_BTN_CLASS} w-[28px] h-[28px]`}
          style={{ transitionDuration: "var(--duration-instant)" }}
        >
          <Pencil size={16} strokeWidth={2} />
        </button>
      )}
    </div>
  );
}
