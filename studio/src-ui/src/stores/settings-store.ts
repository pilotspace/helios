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

  // -- Actions --

  /** Set the theme preference. Applied immediately via ThemeSynchronizer. */
  setTheme: (theme: Theme) => void;

  /** Set the verbosity mode for tool call display. */
  setVerbosityMode: (mode: VerbosityMode) => void;
}

export type SettingsStore = SettingsState;

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      theme: "dark",
      verbosityMode: "normal",
      setTheme: (theme) => set({ theme }),
      setVerbosityMode: (verbosityMode) => set({ verbosityMode }),
    }),
    { name: "helios-settings" },
  ),
);
