/**
 * ElementPickerOverlay — transparent overlay rendering highlight ring
 * at iframe-reported element bounds.
 *
 * Positioned absolutely over the iframe using the reported boundingRect
 * (adjusted for iframe position in parent). pointer-events: none so
 * clicks pass through to the iframe for selection.
 *
 * Visual: 2px --accent outline ring + --accent-weak (20% alpha) fill
 * with 80ms easeOutQuint transition on position change.
 *
 * @module
 */

import type { HighlightedElement } from "../../hooks/use-element-picker";

interface ElementPickerOverlayProps {
  /** Currently highlighted element data from the picker hook. Null when nothing highlighted. */
  highlightedElement: HighlightedElement | null;
  /** Ref to the iframe element — used to compute offset position in parent. */
  iframeRef: React.RefObject<HTMLIFrameElement | null>;
}

/**
 * Overlay that renders a highlight ring over the hovered element in the iframe.
 *
 * The overlay is positioned absolutely within the iframe's parent container.
 * It reads the iframe's offset position to correctly translate the boundingRect
 * reported by the iframe (which is relative to the iframe viewport) into
 * coordinates relative to the parent container.
 */
export function ElementPickerOverlay({
  highlightedElement,
  iframeRef,
}: ElementPickerOverlayProps) {
  if (!highlightedElement) return null;

  const { boundingRect } = highlightedElement;

  // Compute iframe offset within its parent to translate iframe-relative coords
  const iframeEl = iframeRef.current;
  let offsetTop = 0;
  let offsetLeft = 0;
  if (iframeEl) {
    offsetTop = iframeEl.offsetTop;
    offsetLeft = iframeEl.offsetLeft;
  }

  return (
    <div
      data-testid="element-picker-overlay"
      aria-hidden="true"
      style={{
        position: "absolute",
        top: boundingRect.top + offsetTop,
        left: boundingRect.left + offsetLeft,
        width: boundingRect.width,
        height: boundingRect.height,
        border: "2px solid var(--color-accent, #E8833A)",
        backgroundColor: "var(--color-accent-weak, rgba(232, 131, 58, 0.2))",
        borderRadius: "var(--radius-sm, 4px)",
        pointerEvents: "none",
        zIndex: 50,
        transition: "top 80ms cubic-bezier(0.22, 1, 0.36, 1), left 80ms cubic-bezier(0.22, 1, 0.36, 1), width 80ms cubic-bezier(0.22, 1, 0.36, 1), height 80ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    />
  );
}
