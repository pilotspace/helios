/**
 * StreamingCaret — pulsing accent block caret rendered at the tip of a streaming message.
 *
 * Visual specification (UI-SPEC §Chat):
 * - 2px wide × 16px tall block cursor
 * - `--color-accent` fill (warm amber)
 * - 1s ease-in-out pulse animation (opacity 1 → 0 → 1)
 * - `prefers-reduced-motion: reduce` → no animation, static block (opacity: 1)
 * - Hidden from screen readers via `aria-hidden="true"`
 */

export function StreamingCaret() {
  return (
    <>
      <style>{CARET_KEYFRAMES}</style>
      <span
        className="streaming-caret inline-block w-[2px] h-[16px] bg-[var(--color-accent)] align-text-bottom ml-[1px]"
        aria-hidden="true"
      />
    </>
  );
}

/**
 * Keyframes injected once via a style tag co-located with the component.
 * Using a module-level constant keeps the string stable across renders.
 *
 * The `@media (prefers-reduced-motion: reduce)` rule disables the animation
 * and keeps the caret visible as a static block cursor, consistent with
 * motion.css zeroing out all named durations.
 */
const CARET_KEYFRAMES = `
@keyframes pulse-caret {
  0%, 100% { opacity: 1; }
  50% { opacity: 0; }
}
.streaming-caret {
  animation: pulse-caret 1s ease-in-out infinite;
}
@media (prefers-reduced-motion: reduce) {
  .streaming-caret {
    animation: none;
    opacity: 1;
  }
}
`;
