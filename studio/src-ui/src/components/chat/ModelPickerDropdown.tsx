/**
 * ModelPickerDropdown -- dropdown list of available models grouped by provider.
 *
 * Rendered inside a Popover (triggered by ModelPickerPill). Uses cmdk
 * (Command) for built-in keyboard navigation (ArrowUp/Down, Enter) and
 * optional fuzzy search.
 *
 * Layout per UI-SPEC Section 2:
 * - Width: 320px fixed
 * - "Auto" entry at top before provider groups
 * - Provider groups with uppercase section headers
 * - Each row: provider icon + name/descriptor + cost tier glyph
 * - Selected state: left 2px accent border + accent-weak bg
 *
 * Accessibility:
 * - role="listbox" on the list container
 * - role="option" + aria-selected on each row
 * - Cost tier glyph has aria-label="Cost: {tier}"
 */
import { useCallback } from "react";
import { Sparkles, Bot, Brain, Cloud, Server, Cpu } from "lucide-react";
import {
  Command,
  CommandList,
  CommandGroup,
  CommandItem,
  CommandSeparator,
} from "@/components/ui/command";
import { useModelStore } from "@/stores/model-store";
import type { ModelInfo, ModelSelection, CostTier } from "@/types/model";
import { costTierGlyph } from "@/types/model";

// ---------------------------------------------------------------------------
// Provider icon mapping
// ---------------------------------------------------------------------------

/** Map a provider ID to a Lucide icon component. */
function providerIcon(providerId: string): React.ReactNode {
  const size = 16;
  const strokeWidth = 1.5;
  const className = "shrink-0 text-[var(--color-fg-tertiary)]";
  const props = { size, strokeWidth, className };

  switch (providerId.toLowerCase()) {
    case "anthropic":
      return <Bot {...props} />;
    case "openai":
      return <Brain {...props} />;
    case "gemini":
      return <Cloud {...props} />;
    case "azure_openai":
      return <Cloud {...props} />;
    case "bedrock":
      return <Server {...props} />;
    case "ollama":
    case "vllm":
    case "lmstudio":
      return <Cpu {...props} />;
    default:
      return <Bot {...props} />;
  }
}

/** Smaller icon (14px) for the pill display. */
export function providerIconSmall(providerId: string): React.ReactNode {
  const size = 14;
  const strokeWidth = 1.5;
  const className = "shrink-0 text-[var(--color-fg-tertiary)]";
  const props = { size, strokeWidth, className };

  switch (providerId.toLowerCase()) {
    case "anthropic":
      return <Bot {...props} />;
    case "openai":
      return <Brain {...props} />;
    case "gemini":
      return <Cloud {...props} />;
    case "azure_openai":
      return <Cloud {...props} />;
    case "bedrock":
      return <Server {...props} />;
    case "ollama":
    case "vllm":
    case "lmstudio":
      return <Cpu {...props} />;
    default:
      return <Bot {...props} />;
  }
}

// ---------------------------------------------------------------------------
// Cost tier glyph with accessibility
// ---------------------------------------------------------------------------

function CostTierBadge({ tier }: { tier: CostTier }) {
  return (
    <span
      className="text-[13px] font-normal text-[var(--color-fg-tertiary)] leading-none"
      aria-label={`Cost: ${tier}`}
    >
      {costTierGlyph(tier)}
    </span>
  );
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface ModelPickerDropdownProps {
  /** Called after a model is selected (to close the popover). */
  onSelect?: () => void;
}

export function ModelPickerDropdown({ onSelect }: ModelPickerDropdownProps) {
  const selection = useModelStore((s) => s.selection);
  const setSelection = useModelStore((s) => s.setSelection);
  const availableModels = useModelStore((s) => s.availableModels);
  const getGroupedModels = useModelStore((s) => s.getGroupedModels);

  const grouped = getGroupedModels();

  const handleSelect = useCallback(
    (sel: ModelSelection) => {
      setSelection(sel);
      onSelect?.();
    },
    [setSelection, onSelect],
  );

  const isSelected = useCallback(
    (model: ModelInfo | "auto"): boolean => {
      if (model === "auto") return selection.mode === "auto";
      return (
        selection.mode === "explicit" && selection.modelId === model.id
      );
    },
    [selection],
  );

  // Build an ordered list of provider groups from the grouped models.
  // Maintain insertion order from the availableModels array.
  const providerGroups: Array<{ providerId: string; providerName: string; models: ModelInfo[] }> = [];
  const seenProviders = new Set<string>();
  for (const model of availableModels) {
    if (!seenProviders.has(model.providerId)) {
      seenProviders.add(model.providerId);
      const models = grouped[model.providerId];
      if (models && models.length > 0) {
        providerGroups.push({
          providerId: model.providerId,
          providerName: model.providerName,
          models,
        });
      }
    }
  }

  return (
    <Command
      role="listbox"
      aria-label="Select a model"
      className="w-[320px] rounded-[10px] border border-[var(--color-border-subtle)] p-0"
      style={{
        backgroundColor: "var(--color-bg-raised)",
        boxShadow: "0 8px 24px rgba(0,0,0,0.32)",
      }}
    >
      <CommandList
        className="max-h-[400px] overflow-y-auto overflow-x-hidden p-[4px]"
      >
        {/* Auto entry -- always first */}
        <CommandGroup>
          <CommandItem
            role="option"
            aria-selected={isSelected("auto")}
            value="auto"
            onSelect={() => handleSelect({ mode: "auto" })}
            className="flex items-center gap-[8px] rounded-[6px] px-[8px] cursor-pointer"
            style={{
              height: "48px",
              backgroundColor: isSelected("auto")
                ? "var(--color-accent-weak)"
                : "transparent",
              borderLeft: isSelected("auto")
                ? "2px solid var(--color-accent)"
                : "2px solid transparent",
            }}
          >
            <Sparkles
              size={16}
              strokeWidth={1.5}
              className="shrink-0 text-[var(--color-fg-tertiary)]"
            />
            <div className="flex flex-col min-w-0 flex-1">
              <span
                className="text-[13px] font-semibold text-[var(--color-fg-primary)] leading-tight truncate"
              >
                Auto
              </span>
              <span
                className="text-[12px] font-normal text-[var(--color-fg-secondary)] leading-tight truncate"
              >
                Picks Sonnet, Haiku, or Opus based on task
              </span>
            </div>
          </CommandItem>
        </CommandGroup>

        {/* Provider groups */}
        {providerGroups.map((group) => (
          <div key={group.providerId}>
            <CommandSeparator className="my-[2px]" />
            <CommandGroup
              heading={
                <span
                  className="text-[11px] font-semibold uppercase tracking-wider text-[var(--color-fg-tertiary)]"
                  style={{ lineHeight: "24px" }}
                >
                  {group.providerName}
                </span>
              }
            >
              {group.models.map((model) => (
                <CommandItem
                  key={model.id}
                  role="option"
                  aria-selected={isSelected(model)}
                  value={`${model.name} ${model.descriptor}`}
                  onSelect={() =>
                    handleSelect({ mode: "explicit", modelId: model.id })
                  }
                  className="flex items-center gap-[8px] rounded-[6px] px-[8px] cursor-pointer"
                  style={{
                    height: "48px",
                    backgroundColor: isSelected(model)
                      ? "var(--color-accent-weak)"
                      : "transparent",
                    borderLeft: isSelected(model)
                      ? "2px solid var(--color-accent)"
                      : "2px solid transparent",
                  }}
                >
                  {providerIcon(model.providerId)}
                  <div className="flex flex-col min-w-0 flex-1">
                    <span
                      className="text-[13px] font-semibold text-[var(--color-fg-primary)] leading-tight truncate"
                    >
                      {model.name}
                    </span>
                    <span
                      className="text-[12px] font-normal text-[var(--color-fg-secondary)] leading-tight truncate"
                    >
                      {model.descriptor}
                    </span>
                  </div>
                  <CostTierBadge tier={model.costTier} />
                </CommandItem>
              ))}
            </CommandGroup>
          </div>
        ))}

        {/* Empty state when no providers are active */}
        {providerGroups.length === 0 && (
          <div className="px-[12px] py-[16px] text-center">
            <span className="text-[13px] text-[var(--color-fg-secondary)]">
              No models available. Add an API key in Settings.
            </span>
          </div>
        )}
      </CommandList>
    </Command>
  );
}
