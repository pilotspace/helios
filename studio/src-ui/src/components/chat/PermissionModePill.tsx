/**
 * PermissionModePill — cycling status pill for agent permission modes (AGT-01).
 *
 * Displays the current permission mode with exact copy and styles per UI-SPEC §1:
 * - Normal: border-subtle, fg-secondary, no fill
 * - Plan: accent-weak background, fg-primary, 2px accent left-border
 * - Accept-edits: accent-weak background, fg-primary, 2px accent left-border
 *
 * Interactions:
 * - Click, Enter, or Space cycles to the next mode
 * - Shift+Tab global shortcut is handled separately in Composer via inline useEffect
 *
 * Accessibility:
 * - role="button", tabIndex=0
 * - aria-label includes current mode name
 *
 * IPC note: set_permission_mode IPC binding is not yet generated (deferred to a future
 * wiring plan). The store mutation fires synchronously; IPC sync is wrapped in a
 * best-effort fire-and-forget with a console.warn on failure.
 */
import { useCallback } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { useSessionStore } from "@/stores/session-store";
import type { PermissionMode } from "@/types/agent";

// ---------------------------------------------------------------------------
// Mode display config
// ---------------------------------------------------------------------------

interface ModeConfig {
  label: string;
  style: React.CSSProperties;
}

/** Exact copy and style per UI-SPEC §1 Copywriting Contract. */
const MODE_CONFIG: Record<PermissionMode, ModeConfig> = {
  normal: {
    label: "Normal",
    style: {
      border: "1px solid var(--color-border-subtle)",
      color: "var(--color-fg-secondary)",
      background: "transparent",
    },
  },
  plan: {
    label: "⏸ Plan mode on",
    style: {
      background: "var(--color-accent-weak, rgba(232, 131, 58, 0.2))",
      color: "var(--color-fg-primary)",
      border: "1px solid transparent",
      borderLeft: "2px solid var(--color-accent, #E8833A)",
    },
  },
  "accept-edits": {
    label: "⏵⏵ Accept edits on",
    style: {
      background: "var(--color-accent-weak, rgba(232, 131, 58, 0.2))",
      color: "var(--color-fg-primary)",
      border: "1px solid transparent",
      borderLeft: "2px solid var(--color-accent, #E8833A)",
    },
  },
};

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

/** Async IPC best-effort sync — non-blocking. Not critical for UI correctness. */
async function syncPermissionModeToBackend(mode: PermissionMode): Promise<void> {
  try {
    // Dynamically import Tauri invoke only if available (avoids SSR/test errors)
    const tauri = await import("@tauri-apps/api/core").catch(() => null);
    if (!tauri) return;
    await tauri.invoke("set_permission_mode", { mode });
  } catch (err) {
    // IPC binding not yet generated — best-effort only
    console.warn("[PermissionModePill] set_permission_mode IPC not available:", err);
  }
}

export function PermissionModePill() {
  const permissionMode = useSessionStore((s) => s.permissionMode);
  const cyclePermissionMode = useSessionStore((s) => s.cyclePermissionMode);

  const config = MODE_CONFIG[permissionMode];

  const handleCycle = useCallback(() => {
    cyclePermissionMode();
    void syncPermissionModeToBackend(useSessionStore.getState().permissionMode);
  }, [cyclePermissionMode]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLSpanElement>) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        handleCycle();
      }
    },
    [handleCycle],
  );

  const modeLabel =
    permissionMode === "normal"
      ? "Normal"
      : permissionMode === "plan"
      ? "Plan"
      : "Accept-edits";

  return (
    <TooltipProvider>
      <Tooltip>
        <TooltipTrigger asChild>
          <span
            role="button"
            tabIndex={0}
            aria-label={`Permission mode: ${modeLabel}. Press Enter to cycle.`}
            onClick={handleCycle}
            onKeyDown={handleKeyDown}
            style={{
              display: "inline-flex",
              alignItems: "center",
              // UI-SPEC §1 sizing: 11px font, 1.3 lh, 4px v-pad, 8px h-pad, 4px radius, 14px min-height
              fontSize: "11px",
              lineHeight: 1.3,
              paddingTop: "4px",
              paddingBottom: "4px",
              paddingLeft: "8px",
              paddingRight: "8px",
              borderRadius: "4px",
              minHeight: "14px",
              cursor: "pointer",
              userSelect: "none",
              whiteSpace: "nowrap",
              fontFamily: "var(--font-sans)",
              transition: "background 150ms ease, border-color 150ms ease, color 150ms ease",
              ...config.style,
            }}
          >
            {config.label}
          </span>
        </TooltipTrigger>
        <TooltipContent side="top" sideOffset={6}>
          Shift+Tab to cycle permission mode
        </TooltipContent>
      </Tooltip>
    </TooltipProvider>
  );
}
