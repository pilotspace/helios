/**
 * SlashMenu — cmdk-based slash command popover anchored above the composer.
 *
 * Triggered when the user types "/" at the start of an empty composer.
 * Shows 8 grouped slash commands with fuzzy search via the shadcn Command
 * (cmdk) primitive inside a Radix Popover.
 *
 * Keyboard behaviour:
 * - Arrow up/down: navigate (cmdk handles natively)
 * - Enter / Tab: select highlighted command
 * - Esc or Backspace on empty search: close menu, leave "/" in composer
 *
 * Phase 3 stub: selecting a command clears the "/" prefix and closes the
 * menu. Real command execution is wired in later phases.
 */
import { useCallback, useEffect, useState, type KeyboardEvent, type RefObject } from "react";
import {
  Command,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandGroup,
  CommandItem,
} from "../ui/command";
import { Popover, PopoverContent, PopoverAnchor } from "../ui/popover";
import { SLASH_COMMANDS } from "../../types/chat";
import type { SlashCommand } from "../../types/chat";
import type { UserSlashCommandResponse } from "../../ipc/bindings";

interface SlashMenuProps {
  /** Whether the popover is currently open. */
  open: boolean;
  /** Called when the menu should close (Esc, Backspace on empty search). Leaves "/" in composer. */
  onClose: () => void;
  /** Called when a command is selected. Phase 3: clears "/" and closes menu. */
  onSelect: (command: SlashCommand) => void;
  /** Ref to the composer wrapper element used to anchor the popover. */
  anchorRef: RefObject<HTMLElement | null>;
}

/** Groups shown in order in the command menu. */
const COMMAND_GROUPS = ["commands", "prompts", "agents", "recent"] as const;

export function SlashMenu({ open, onClose, onSelect, anchorRef }: SlashMenuProps) {
  // Load user-defined slash commands from IPC on mount/open.
  const [customCommands, setCustomCommands] = useState<UserSlashCommandResponse[]>([]);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void (async () => {
      try {
        const { commands } = await import("../../ipc/bindings");
        const result = await commands.commandList();
        if (!cancelled && result.status === "ok") {
          setCustomCommands(result.data);
        }
      } catch {
        // IPC unavailable (e.g. browser dev mode) — silently use empty list
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open]);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLDivElement>) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
        return;
      }
      // Backspace on empty search input → close menu
      if (e.key === "Backspace") {
        const input = e.currentTarget.querySelector<HTMLInputElement>(
          "[cmdk-input]"
        );
        if (input && input.value === "") {
          e.preventDefault();
          onClose();
        }
      }
    },
    [onClose]
  );

  return (
    <Popover open={open}>
      {/* Anchor to the composer wrapper so the popover opens above it */}
      <PopoverAnchor ref={anchorRef as RefObject<HTMLDivElement>} />
      <PopoverContent
        side="top"
        align="start"
        sideOffset={8}
        onOpenAutoFocus={(e) => e.preventDefault()}
        onInteractOutside={onClose}
        className="w-[420px] max-h-[320px] p-0 shadow-[0_8px_32px_rgba(0,0,0,0.4)]"
        style={{
          background: "var(--color-bg-raised)",
          border: "1px solid var(--color-border-subtle)",
          borderRadius: "var(--radius-md)",
        }}
      >
        <Command
          className="bg-transparent"
          loop
          aria-label="Commands"
          onKeyDown={handleKeyDown}
        >
          <CommandInput
            placeholder="Search commands..."
            autoFocus
            className="h-[36px] text-[13px]"
            style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
          />
          <CommandList className="max-h-[280px] overflow-y-auto">
            <CommandEmpty
              className="py-[var(--spacing-md)] text-center text-[13px]"
              style={{ color: "var(--color-fg-tertiary)" }}
            >
              No commands found.
            </CommandEmpty>
            {COMMAND_GROUPS.map((group) => {
              const groupCommands = SLASH_COMMANDS.filter(
                (c) => c.group === group
              );
              if (groupCommands.length === 0) return null;
              return (
                <CommandGroup
                  key={group}
                  heading={group.charAt(0).toUpperCase() + group.slice(1)}
                  className="[&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:h-[24px] [&_[cmdk-group-heading]]:mt-[var(--spacing-sm)] [&_[cmdk-group-heading]]:px-[var(--spacing-sm)]"
                  style={
                    {
                      "--tw-text-opacity": "1",
                    } as React.CSSProperties
                  }
                >
                  {groupCommands.map((cmd) => (
                    <CommandItem
                      key={cmd.id}
                      value={`${cmd.name} ${cmd.keywords.join(" ")}`}
                      onSelect={() => onSelect(cmd)}
                      className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450] data-[selected=true]:border-l-2"
                      style={
                        {
                          color: "var(--color-fg-primary)",
                        } as React.CSSProperties
                      }
                    >
                      {/* Slash prefix icon */}
                      <span
                        className="w-[16px] h-[16px] flex items-center justify-center text-[11px] font-bold select-none"
                        style={{ color: "var(--color-fg-secondary)" }}
                        aria-hidden
                      >
                        /
                      </span>
                      <span className="font-[450]">{cmd.name}</span>
                      <span
                        className="ml-auto text-[11px] truncate max-w-[200px]"
                        style={{ color: "var(--color-fg-secondary)" }}
                      >
                        {cmd.description}
                      </span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              );
            })}

            {/* Custom Commands — loaded from IPC (Phase 16: helios-extensibility) */}
            {customCommands.length > 0 && (
              <CommandGroup
                heading="Custom Commands"
                data-testid="slash-menu-custom-commands"
                className="[&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:h-[24px] [&_[cmdk-group-heading]]:mt-[var(--spacing-sm)] [&_[cmdk-group-heading]]:px-[var(--spacing-sm)]"
              >
                {customCommands.map((cmd) => (
                  <CommandItem
                    key={`custom-${cmd.name}`}
                    value={`${cmd.name} ${cmd.description}`}
                    onSelect={() =>
                      onSelect({
                        id: `custom-${cmd.name}`,
                        name: cmd.name,
                        description: cmd.description,
                        keywords: cmd.args,
                        group: "commands",
                        icon: "terminal",
                      })
                    }
                    className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450] data-[selected=true]:border-l-2"
                    style={{ color: "var(--color-fg-primary)" } as React.CSSProperties}
                  >
                    <span
                      className="w-[16px] h-[16px] flex items-center justify-center text-[11px] font-bold select-none"
                      style={{ color: "var(--color-accent, var(--color-fg-secondary))" }}
                      aria-hidden
                    >
                      /
                    </span>
                    <span className="font-[450]">{cmd.name}</span>
                    <span
                      className="ml-auto text-[11px] truncate max-w-[200px]"
                      style={{ color: "var(--color-fg-secondary)" }}
                    >
                      {cmd.description}
                    </span>
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
