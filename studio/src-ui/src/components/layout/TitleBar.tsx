/**
 * Title bar — 40px frameless with drag region.
 * Traffic lights are inset via Tauri's `titleBarStyle: "Overlay"`.
 * Tab strip placeholder for Phase 4 (session tabs).
 */
export function TitleBar() {
  return (
    <div
      data-testid="title-bar"
      data-tauri-drag-region
      className="flex items-center h-[var(--layout-title-bar)] bg-[var(--color-bg-panel)] border-b border-[var(--color-border-subtle)] select-none"
      style={{ height: "var(--layout-title-bar)" }}
    >
      {/* macOS traffic light offset — 78px left padding for traffic lights */}
      <div className="w-[78px] shrink-0" data-tauri-drag-region />

      {/* Center: app title (placeholder for session tabs in Phase 4) */}
      <div
        className="flex-1 text-center text-ui-small text-[var(--color-fg-secondary)]"
        data-tauri-drag-region
      >
        Helios Studio
      </div>

      {/* Right: placeholder for window controls / status indicators */}
      <div className="w-[78px] shrink-0" data-tauri-drag-region />
    </div>
  );
}
