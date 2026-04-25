/**
 * ModelPickerPill — static stub for Phase 5 model picker.
 *
 * Displays a pill labelled "Auto" with a cost-tier indicator.
 * Click shows a tooltip explaining real switching arrives in a future update.
 * Phase 5 will wire real model selection into this pill.
 */
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

export function ModelPickerPill() {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <button
          type="button"
          aria-label="Model picker (Auto)"
          className="rounded-full border border-[var(--color-border-subtle)] px-[8px] py-[2px] text-[11px] font-[450] text-[var(--color-fg-secondary)] select-none cursor-pointer flex items-center gap-[4px] hover:border-[var(--color-border-strong)] transition-colors"
          style={{
            backgroundColor: "var(--color-bg-raised)",
            transitionDuration: "var(--duration-fast)",
          }}
        >
          {/* Cost-tier indicator circle */}
          <span
            aria-hidden="true"
            className="inline-block w-[7px] h-[7px] rounded-full border border-[var(--color-fg-tertiary)]"
          />
          Auto
        </button>
      </TooltipTrigger>
      <TooltipContent side="top" sideOffset={8}>
        Model switching available in a future update
      </TooltipContent>
    </Tooltip>
  );
}
