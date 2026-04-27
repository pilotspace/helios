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
import { useSettingsStore, type VerbosityMode } from "../../stores/settings-store";
import { useAgentStore } from "../../stores/agent-store";
import { useSessionStore } from "../../stores/session-store";

const MODE_CYCLE: VerbosityMode[] = ["normal", "verbose", "summary"];
const MODE_LABEL: Record<VerbosityMode, string> = {
  verbose: "Verbose",
  normal: "Normal",
  summary: "Summary",
};

function FocusPill() {
  const focusView = useSettingsStore((s) => s.focusView);
  const toggle = useSettingsStore((s) => s.toggleFocusView);

  if (!focusView) return null;

  return (
    <button
      onClick={toggle}
      className="font-mono text-[10px] px-[6px] py-[2px] rounded-[4px] border transition-colors"
      style={{
        color: "#5FB580",
        borderColor: "#5FB58040",
        background: "#5FB58010",
      }}
      title="Focus View active (Ctrl+O to toggle)"
      aria-label="Focus View active"
    >
      Focus
    </button>
  );
}

function VerbosityPill() {
  const mode = useSettingsStore((s) => s.verbosityMode);
  const setMode = useSettingsStore((s) => s.setVerbosityMode);

  const next = () => {
    const idx = MODE_CYCLE.indexOf(mode);
    setMode(MODE_CYCLE[(idx + 1) % MODE_CYCLE.length]!);
  };

  return (
    <button
      onClick={next}
      className="font-mono text-[10px] px-[6px] py-[2px] rounded-[4px] border transition-colors"
      style={{
        color: "var(--color-fg-secondary)",
        borderColor: "var(--color-border-subtle)",
        background: "var(--color-bg-deep)",
      }}
      title={`View mode: ${MODE_LABEL[mode]}. Click to cycle.`}
      aria-label={`View mode: ${MODE_LABEL[mode]}`}
    >
      {MODE_LABEL[mode]}
    </button>
  );
}

function ThinkingPill() {
  const thinking = useSettingsStore((s) => s.extendedThinking);
  const toggle = useSettingsStore((s) => s.toggleExtendedThinking);

  return (
    <button
      onClick={toggle}
      className="font-mono text-[10px] px-[6px] py-[2px] rounded-[4px] border transition-colors"
      style={{
        color: thinking ? "#B48EF0" : "var(--color-fg-tertiary)",
        borderColor: thinking ? "#B48EF040" : "var(--color-border-subtle)",
        background: thinking ? "#B48EF010" : "transparent",
      }}
      title={`Extended thinking: ${thinking ? "ON" : "OFF"} (Alt+T)`}
      aria-label={`Extended thinking ${thinking ? "enabled" : "disabled"}`}
    >
      {thinking ? "Thinking" : "Think"}
    </button>
  );
}

function UsagePill() {
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const cost = useAgentStore((s) => s.cost);
  const pct = cost.contextWindowPercent;

  if (!activeSessionId) return null;
  if (pct === 0 && cost.costUsd === 0) return null;

  const color = pct >= 95 ? "#D96565" : pct >= 60 ? "#E0B050" : "var(--color-fg-tertiary)";

  return (
    <span
      className="font-mono text-[10px] px-[6px] py-[2px] rounded-[4px] border"
      style={{
        color,
        borderColor: `${color}40`,
        background: `${color}10`,
      }}
      title={`Context: ${pct}% · $${cost.costUsd.toFixed(2)} · ${cost.inputTokens + cost.outputTokens} tokens`}
      aria-label={`Context usage ${pct}%`}
    >
      {pct > 0 ? `${pct}%` : `$${cost.costUsd.toFixed(2)}`}
    </span>
  );
}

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
        <ThinkingPill />
        <UsagePill />
        <FocusPill />
        <VerbosityPill />
        <CostTicker />
        <KillSwitch />
      </div>
    </div>
  );
}
