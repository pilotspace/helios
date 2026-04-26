/**
 * Title bar — 40px frameless with drag region.
 * Traffic lights are inset via Tauri's `titleBarStyle: "Overlay"`.
 * Tab strip placeholder for Phase 4 (session tabs).
 *
 * Phase 10 additions (AGT-10, AGT-12):
 * - CostTicker: visible when agent running or accumulated cost > 0.
 * - KillSwitch: visible only when agent is running (never behind a menu).
 */
import { KillSwitch } from "../agent/KillSwitch";
import { CostTicker } from "../agent/CostTicker";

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

      {/*
       * Right side: cost ticker (left of kill switch) + kill switch.
       * CostTicker renders when agentRunning OR cost has accumulated.
       * KillSwitch renders only when agentRunning (never behind a menu — AGT-10).
       * 8px right padding, 8px gap between items.
       */}
      <div className="flex items-center gap-2 pr-2 shrink-0">
        <CostTicker />
        <KillSwitch />
      </div>
    </div>
  );
}
