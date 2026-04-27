/**
 * Helios settings store — global user preferences.
 *
 * Phase 12 (SET-04): Theme preference (dark / light / system).
 * Future plans (05–08) will extend this store with additional settings.
 *
 * Persistence: localStorage via Zustand `persist` middleware,
 * key: `helios-settings`. Survives page reloads.
 *
 * ThemeSynchronizer in Shell.tsx reads `theme` and bridges it to
 * next-themes' `setTheme()` so the CSS class on <html> is always
 * in sync with this store.
 */
import { create } from "zustand";
import { persist } from "zustand/middleware";

/** Valid theme choices for Helios. */
export type Theme = "dark" | "light" | "system";

/** Tool call detail level — matches Claude Code Desktop's view modes. */
export type VerbosityMode = "verbose" | "normal" | "summary";

interface SettingsState {
  /** Current theme preference. Defaults to 'dark' (warm-dark brand default). */
  theme: Theme;

  /** Tool call verbosity level. Controls PhaseGroup/ToolCallCard detail. */
  verbosityMode: VerbosityMode;

  /** Focus View hides tool calls, showing only user prompts + final assistant replies (Ctrl+O). */
  focusView: boolean;

  /** Extended thinking mode — requests the model to show reasoning steps (Alt+T). */
  extendedThinking: boolean;

  // -- Actions --

  /** Set the theme preference. Applied immediately via ThemeSynchronizer. */
  setTheme: (theme: Theme) => void;

  /** Set the verbosity mode for tool call display. */
  setVerbosityMode: (mode: VerbosityMode) => void;

  /** Toggle Focus View on/off. */
  toggleFocusView: () => void;

  /** Toggle extended thinking on/off. */
  toggleExtendedThinking: () => void;

  /** Sidebar width in pixels. Persisted. */
  sidebarWidth: number;

  /** Set sidebar width (clamped 180–400). */
  setSidebarWidth: (width: number) => void;

  /** Custom system instructions prepended to every conversation. */
  customInstructions: string;

  /** Set the custom instructions text. */
  setCustomInstructions: (text: string) => void;
}

export type SettingsStore = SettingsState;

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      theme: "dark",
      verbosityMode: "normal",
      focusView: false,
      extendedThinking: false,
      sidebarWidth: 260,
      customInstructions: "",
      setTheme: (theme) => set({ theme }),
      setVerbosityMode: (verbosityMode) => set({ verbosityMode }),
      toggleFocusView: () => set((s) => ({ focusView: !s.focusView })),
      toggleExtendedThinking: () => set((s) => ({ extendedThinking: !s.extendedThinking })),
      setSidebarWidth: (width) => set({ sidebarWidth: Math.max(180, Math.min(400, width)) }),
      setCustomInstructions: (text) => set({ customInstructions: text }),
    }),
    { name: "helios-settings" },
  ),
);
