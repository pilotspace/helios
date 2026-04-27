/**
 * ModelPickerPill -- interactive model picker pill for the chat composer.
 *
 * Replaces the Phase 3 static stub. Shows the current model name + cost tier
 * glyph in a pill button. Click opens the ModelPickerDropdown via Radix Popover.
 *
 * Layout per UI-SPEC Section 1:
 * - Height: 28px, radius 14px (full pill)
 * - Background: var(--color-bg-raised)
 * - Border: 1px var(--color-border-subtle), upgrades to strong on hover
 * - Content: provider icon 14px + model short name 13px/600 + "." + cost tier glyph
 * - Padding: 4px vertical, 10px horizontal
 *
 * Selection display:
 * - Auto mode: "Auto" label with empty circle glyph, Sparkles icon
 * - Explicit mode: model name + provider icon + cost tier glyph
 *
 * Accessibility:
 * - role="button", aria-expanded, aria-haspopup="listbox"
 * - aria-label includes current model name for screen readers
 * - Focus: 2px focus ring var(--color-border-strong), 2px offset
 */
import { Sparkles } from "lucide-react";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { useModelStore } from "@/stores/model-store";
import { costTierGlyph } from "@/types/model";
import { ModelPickerDropdown } from "./ModelPickerDropdown";
import { providerIconSmall } from "./ModelPickerDropdown";
import { useModelPicker } from "@/hooks/use-model-picker";

export function ModelPickerPill() {
  const open = useModelStore((s) => s.pickerOpen);
  const setOpen = useModelStore((s) => s.setPickerOpen);

  // Ensure providers are loaded via IPC
  useModelPicker();

  const selection = useModelStore((s) => s.selection);
  const availableModels = useModelStore((s) => s.availableModels);
  const displayLabel = useModelStore((s) => s.getDisplayLabel);

  // Determine what to show in the pill based on selection mode
  const isAuto = selection.mode === "auto";
  const label = displayLabel();

  // For explicit mode, find the selected model to get its cost tier + provider
  const selectedModel =
    selection.mode === "explicit"
      ? availableModels.find((m) => m.id === selection.modelId) ?? null
      : null;

  const ariaLabel = isAuto
    ? "Model picker: Auto"
    : `Model picker: ${selectedModel?.name ?? "Unknown"}`;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          role="button"
          aria-label={ariaLabel}
          aria-expanded={open}
          aria-haspopup="listbox"
          className="select-none cursor-pointer flex items-center outline-none"
          style={{
            height: "28px",
            borderRadius: "14px",
            padding: "4px 10px",
            gap: "4px",
            backgroundColor: "var(--color-bg-raised)",
            border: `1px solid ${open ? "var(--color-border-strong)" : "var(--color-border-subtle)"}`,
            transition: "border-color 80ms cubic-bezier(0.22, 1, 0.36, 1), background 80ms cubic-bezier(0.22, 1, 0.36, 1), filter 80ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
          onMouseEnter={(e) => {
            e.currentTarget.style.borderColor = "var(--color-border-strong)";
            e.currentTarget.style.filter = "brightness(1.04)";
          }}
          onMouseLeave={(e) => {
            if (!open) {
              e.currentTarget.style.borderColor = "var(--color-border-subtle)";
            }
            e.currentTarget.style.filter = "none";
          }}
          onFocus={(e) => {
            e.currentTarget.style.outline = "2px solid var(--color-border-strong)";
            e.currentTarget.style.outlineOffset = "2px";
          }}
          onBlur={(e) => {
            e.currentTarget.style.outline = "none";
          }}
        >
          {/* Provider icon or Sparkles for Auto */}
          {isAuto ? (
            <Sparkles
              size={14}
              strokeWidth={1.5}
              className="shrink-0 text-[var(--color-fg-tertiary)]"
            />
          ) : selectedModel ? (
            providerIconSmall(selectedModel.providerId)
          ) : (
            <Sparkles
              size={14}
              strokeWidth={1.5}
              className="shrink-0 text-[var(--color-fg-tertiary)]"
            />
          )}

          {/* Model name */}
          <span
            className="text-[13px] font-semibold text-[var(--color-fg-primary)] leading-none whitespace-nowrap"
          >
            {label}
          </span>

          {/* Separator + Cost tier glyph */}
          <span
            className="text-[13px] font-normal text-[var(--color-fg-tertiary)] leading-none"
            aria-hidden="true"
          >
            {"·"}
          </span>
          <span
            className="text-[13px] font-normal text-[var(--color-fg-tertiary)] leading-none"
            aria-label={`Cost: ${isAuto ? "light" : (selectedModel?.costTier ?? "light")}`}
          >
            {isAuto
              ? costTierGlyph("light")
              : selectedModel
                ? costTierGlyph(selectedModel.costTier)
                : costTierGlyph("light")}
          </span>
        </button>
      </PopoverTrigger>

      <PopoverContent
        side="top"
        align="start"
        sideOffset={4}
        className="w-auto p-0 border-none bg-transparent shadow-none"
      >
        <ModelPickerDropdown onSelect={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  );
}
