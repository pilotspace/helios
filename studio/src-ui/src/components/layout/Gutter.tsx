import { useCallback, useRef } from "react";

/**
 * Draggable gutter (6px) between chat and artifact pane.
 * Phase 2: DOM node with drag handler skeleton.
 * Phase 7: real drag-resize with width persistence.
 */
export function Gutter({ onDrag }: { onDrag?: (deltaX: number) => void }) {
  const isDragging = useRef(false);
  const startX = useRef(0);

  const handleMouseDown = useCallback(
    (e: React.MouseEvent) => {
      isDragging.current = true;
      startX.current = e.clientX;

      const handleMouseMove = (ev: MouseEvent) => {
        if (!isDragging.current) return;
        const delta = ev.clientX - startX.current;
        startX.current = ev.clientX;
        onDrag?.(delta);
      };

      const handleMouseUp = () => {
        isDragging.current = false;
        document.removeEventListener("mousemove", handleMouseMove);
        document.removeEventListener("mouseup", handleMouseUp);
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
      };

      document.addEventListener("mousemove", handleMouseMove);
      document.addEventListener("mouseup", handleMouseUp);
      document.body.style.cursor = "col-resize";
      document.body.style.userSelect = "none";
    },
    [onDrag]
  );

  return (
    <div
      data-testid="gutter"
      onMouseDown={handleMouseDown}
      className="shrink-0 cursor-col-resize bg-[var(--color-border-subtle)] hover:bg-[var(--color-border-strong)] transition-colors"
      style={{
        width: "var(--spacing-gutter)",
        transitionDuration: "var(--duration-fast)",
      }}
    />
  );
}
