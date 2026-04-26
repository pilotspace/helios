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

interface SettingsState {
  /** Current theme preference. Defaults to 'dark' (warm-dark brand default). */
  theme: Theme;

  // -- Actions --

  /** Set the theme preference. Applied immediately via ThemeSynchronizer. */
  setTheme: (theme: Theme) => void;
}

export type SettingsStore = SettingsState;

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      theme: "dark",
      setTheme: (theme) => set({ theme }),
    }),
    { name: "helios-settings" },
  ),
);
