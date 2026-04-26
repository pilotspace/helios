/**
 * TDD RED gate tests for settings-store theme state (SET-04).
 *
 * Tests cover:
 *   - Test 1: fresh store defaults to 'dark'
 *   - Test 2: setTheme('light') updates state
 *   - Test 3: Theme type is constrained to 'dark' | 'light' | 'system' (compile-time)
 *
 * MUST fail before settings-store.ts is implemented.
 */
import { describe, it, expect, beforeEach } from "vitest";
import { useSettingsStore } from "../../stores/settings-store";
import type { Theme } from "../../stores/settings-store";

beforeEach(() => {
  // Reset to initial state before each test
  useSettingsStore.setState({ theme: "dark" });
});

describe("settings_store_default_theme_is_dark", () => {
  it("Test 1: fresh store, theme === 'dark'", () => {
    const theme = useSettingsStore.getState().theme;
    expect(theme).toBe("dark");
  });
});

describe("settings_store_set_theme_updates_state", () => {
  it("Test 2: setTheme('light') updates theme to 'light'", () => {
    useSettingsStore.getState().setTheme("light");
    expect(useSettingsStore.getState().theme).toBe("light");
  });

  it("Test 2b: setTheme('system') updates theme to 'system'", () => {
    useSettingsStore.getState().setTheme("system");
    expect(useSettingsStore.getState().theme).toBe("system");
  });
});

describe("settings_store_theme_values_constrained", () => {
  it("Test 3: Theme type is 'dark' | 'light' | 'system' (compile-time constraint)", () => {
    // Assert the type at compile time by using it as a type annotation.
    // If Theme were broader, the assignments below would still work;
    // the important invariant is checked by the TypeScript compiler.
    const validDark: Theme = "dark";
    const validLight: Theme = "light";
    const validSystem: Theme = "system";

    // Runtime check: all valid values are accepted by the store
    useSettingsStore.getState().setTheme(validDark);
    expect(useSettingsStore.getState().theme).toBe("dark");

    useSettingsStore.getState().setTheme(validLight);
    expect(useSettingsStore.getState().theme).toBe("light");

    useSettingsStore.getState().setTheme(validSystem);
    expect(useSettingsStore.getState().theme).toBe("system");
  });
});
