import { useCallback, useRef, useState } from "react";

/**
 * Draggable gutter (6px) between chat and artifact pane.
 *
 * Phase 7: real drag-resize with accent visual feedback and rAF throttle
 * (T-07-06 mitigation). Hover state transitions to --accent-weak (80ms).
 * Active drag state uses --accent at 60% alpha with col-resize cursor.
 *
 * @module
 */
export function Gutter({
  onDrag,
  onDragEnd,
}: {
  onDrag?: (deltaX: number) => void;
  onDragEnd?: () => void;
}) {
  const [isDragging, setIsDragging] = useState(false);
  const startX = useRef(0);
  const rafId = useRef<number>(0);

  const handleMouseDown = useCallback(
    (e: React.MouseEvent) => {
      setIsDragging(true);
      startX.current = e.clientX;

      const handleMouseMove = (ev: MouseEvent) => {
        // rAF throttle: batch drag updates to animation frames (T-07-06)
        if (rafId.current) {
          cancelAnimationFrame(rafId.current);
        }
        rafId.current = requestAnimationFrame(() => {
          const delta = ev.clientX - startX.current;
          startX.current = ev.clientX;
          onDrag?.(delta);
        });
      };

      const handleMouseUp = () => {
        setIsDragging(false);
        if (rafId.current) {
          cancelAnimationFrame(rafId.current);
          rafId.current = 0;
        }
        document.removeEventListener("mousemove", handleMouseMove);
        document.removeEventListener("mouseup", handleMouseUp);
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
        onDragEnd?.();
      };

      document.addEventListener("mousemove", handleMouseMove);
      document.addEventListener("mouseup", handleMouseUp);
      document.body.style.cursor = "col-resize";
      document.body.style.userSelect = "none";
    },
    [onDrag, onDragEnd],
  );

  return (
    <div
      data-testid="gutter"
      onMouseDown={handleMouseDown}
      className="shrink-0 cursor-col-resize transition-colors"
      style={{
        width: "var(--spacing-gutter)",
        transitionDuration: "var(--duration-instant)",
        transitionTimingFunction: "var(--ease-workhorse)",
        // Hover: --accent-weak (#E8833A33). Active drag: --accent at 60% alpha.
        backgroundColor: isDragging
          ? "color-mix(in oklch, var(--color-accent) 60%, transparent)"
          : undefined,
      }}
      // Hover style applied via inline hover workaround (CSS handles via group)
      onMouseEnter={(e) => {
        if (!isDragging) {
          (e.currentTarget as HTMLDivElement).style.backgroundColor =
            "var(--color-accent-weak)";
        }
      }}
      onMouseLeave={(e) => {
        if (!isDragging) {
          (e.currentTarget as HTMLDivElement).style.backgroundColor = "";
        }
      }}
    />
  );
}
