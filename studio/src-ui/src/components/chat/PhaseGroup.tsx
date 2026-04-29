/**
 * PhaseGroup — collapsed phase row with individual tool call expansion.
 *
 * Shows a single phase (Research, Implementation, Verification, etc.) as a
 * 32px collapsed header row with icon, name, tool count, and expand chevron.
 * Clicking expands to show ToolCallCards for each tool call in the group.
 *
 * Error state: group.state === "error" → left-border changes to error red.
 * AGT-16: Tool call errors auto-expand (stored as entry.expanded = true).
 *
 * UI-SPEC Section 8 (AGT-14, AGT-16).
 */

import { useState } from "react";
import {
  ChevronDown,
  Microscope,
  Code,
  FlaskConical,
  BookOpen,
  Workflow,
  Zap,
  type LucideIcon,
} from "lucide-react";
import type { PhaseGroup as PhaseGroupType } from "../../types/agent";
import { ToolCallCard } from "./ToolCallCard";
import { useSettingsStore } from "../../stores/settings-store";

// ---------------------------------------------------------------------------
// Phase icon map — static mapping from PHASE_DISPLAY_MAP icon names
// ---------------------------------------------------------------------------

const PHASE_ICON_MAP: Record<string, LucideIcon> = {
  Microscope,
  Code,
  FlaskConical,
  BookOpen,
  Workflow,
  Zap,
};

function getPhaseIcon(iconName: string): LucideIcon {
  return PHASE_ICON_MAP[iconName] ?? Zap;
}

// ---------------------------------------------------------------------------
// Noun pluralization helper
// ---------------------------------------------------------------------------

function nounForm(count: number, singular: string, plural: string): string {
  return count === 1 ? singular : plural;
}

// ---------------------------------------------------------------------------
// PhaseGroup
// ---------------------------------------------------------------------------

export interface PhaseGroupProps {
  group: PhaseGroupType;
}

export function PhaseGroup({ group }: PhaseGroupProps) {
  const verbosity = useSettingsStore((s) => s.verbosityMode);
  const [manualExpanded, setManualExpanded] = useState(false);
  const [allExpanded, setAllExpanded] = useState(false);

  const toolCount = group.toolCalls.length;

  // Hide empty phase groups (0 calls)
  if (toolCount === 0) {
    return null;
  }

  const expanded = verbosity === "verbose" || manualExpanded;
  const canExpand = verbosity !== "summary";

  const isError = group.state === "error";
  const noun = nounForm(toolCount, group.nounSingular, group.nounPlural);

  // Determine the phase icon from the display map stored icon name
  // We look it up in types/agent PHASE_DISPLAY_MAP but we can also
  // infer it by checking for matching display names
  const IconComponent = getPhaseIconForGroup(group);

  const borderColor = isError ? "#D96565" : "var(--color-border-subtle)";

  return (
    <div
      className="flex flex-col"
      style={{
        borderLeft: `2px solid ${borderColor}`,
        marginLeft: "0",
      }}
    >
      {/* Collapsed header row — 32px height per UI-SPEC §Spacing */}
      <div
        className={`group/phase flex items-center gap-[8px] px-[8px] select-none ${canExpand ? "cursor-pointer" : "cursor-default"}`}
        style={{
          height: "32px",
          background: "var(--color-bg-raised)",
          borderRadius: expanded ? "4px 4px 0 0" : "4px",
          border: "1px solid var(--color-border-subtle)",
          borderLeft: `2px solid ${borderColor}`,
        }}
        onClick={() => canExpand && setManualExpanded((v) => !v)}
        role="button"
        tabIndex={0}
        aria-expanded={expanded}
        aria-label={`${group.displayName}: ${toolCount} ${noun}. ${canExpand ? `Click to ${expanded ? "collapse" : "expand"}.` : "Summary mode."}`}
        onKeyDown={(e) => {
          if (canExpand && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            setManualExpanded((v) => !v);
          }
        }}
      >
        {/* Phase icon (14px) */}
        <IconComponent
          size={14}
          className="shrink-0"
          style={{ color: "var(--color-fg-secondary)" }}
        />

        {/* Phase name — 14px/450 --fg-primary */}
        <span
          className="font-sans shrink-0"
          style={{
            fontSize: "14px",
            fontWeight: 450,
            color: "var(--color-fg-primary)",
          }}
        >
          {group.displayName}
        </span>

        {/* Separator dot */}
        <span style={{ color: "var(--color-fg-tertiary)", fontSize: "11px" }}>
          ·
        </span>

        {/* Count badge — 11px Geist Mono --fg-secondary */}
        <span
          className="font-mono shrink-0"
          style={{
            fontSize: "11px",
            color: "var(--color-fg-secondary)",
          }}
        >
          {toolCount} {noun}
        </span>

        {/* Spacer */}
        <span className="flex-1" />

        {/* "Expand all" link-button — visible on hover (11px --fg-tertiary) */}
        {expanded && toolCount > 0 && (
          <button
            className="opacity-0 group-hover/phase:opacity-100 transition-opacity font-sans shrink-0 hover:text-[var(--color-fg-secondary)]"
            style={{
              fontSize: "11px",
              color: "var(--color-fg-tertiary)",
              background: "none",
              border: "none",
              cursor: "pointer",
              padding: "0 4px",
            }}
            onClick={(e) => {
              e.stopPropagation();
              setAllExpanded(true);
            }}
            tabIndex={-1}
          >
            Expand all
          </button>
        )}

        {/* Expand chevron — hidden in summary mode */}
        {canExpand && (
          <ChevronDown
            size={14}
            className="shrink-0 transition-transform duration-200"
            style={{
              color: "var(--color-fg-tertiary)",
              transform: expanded ? "rotate(180deg)" : "rotate(0deg)",
            }}
          />
        )}
      </div>

      {/* Expanded tool cards */}
      {expanded && toolCount > 0 && (
        <div
          className="flex flex-col gap-[4px] pt-[4px]"
          style={{
            borderLeft: `2px solid ${borderColor}`,
            paddingLeft: "8px",
          }}
        >
          {group.toolCalls.map((entry) => (
            <ToolCallCard
              key={entry.callId}
              entry={entry}
              forceExpanded={allExpanded}
            />
          ))}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Helper: infer phase icon by looking up display map
// ---------------------------------------------------------------------------

function getPhaseIconForGroup(group: PhaseGroupType): LucideIcon {
  // Map from phase display name to icon name
  const DISPLAY_TO_ICON: Record<string, string> = {
    Research: "Microscope",
    Implementation: "Code",
    Verification: "FlaskConical",
    Reading: "BookOpen",
    Planning: "Workflow",
    Execution: "Zap",
    Reflection: "Workflow",
  };

  const iconName = DISPLAY_TO_ICON[group.displayName] ?? "Zap";
  return getPhaseIcon(iconName);
}
