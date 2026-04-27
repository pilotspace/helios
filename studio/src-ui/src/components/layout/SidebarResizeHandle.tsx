import { useCallback, useRef } from "react";

interface SidebarResizeHandleProps {
  onDrag: (width: number) => void;
}

export function SidebarResizeHandle({ onDrag }: SidebarResizeHandleProps) {
  const dragging = useRef(false);

  const onMouseDown = useCallback(
    (e: React.MouseEvent) => {
      e.preventDefault();
      dragging.current = true;
      document.body.style.cursor = "col-resize";
      document.body.style.userSelect = "none";

      const onMouseMove = (ev: MouseEvent) => {
        if (!dragging.current) return;
        requestAnimationFrame(() => onDrag(ev.clientX));
      };

      const onMouseUp = () => {
        dragging.current = false;
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
        window.removeEventListener("mousemove", onMouseMove);
        window.removeEventListener("mouseup", onMouseUp);
      };

      window.addEventListener("mousemove", onMouseMove);
      window.addEventListener("mouseup", onMouseUp);
    },
    [onDrag],
  );

  return (
    <div
      onMouseDown={onMouseDown}
      className="shrink-0 cursor-col-resize hover:bg-[var(--accent,var(--color-accent,#E8833A))] transition-colors duration-75"
      style={{
        width: "4px",
        backgroundColor: "transparent",
      }}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize sidebar"
    />
  );
}
