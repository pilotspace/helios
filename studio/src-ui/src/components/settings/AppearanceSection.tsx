/**
 * AppearanceSection -- theme settings within the Settings panel.
 *
 * Provides:
 * - Three-option segmented control: Dark | Light | System
 * - Live theme preview: clicking applies immediately via useSettingsStore
 *
 * Design spec (12-UI-SPEC.md SET-04):
 * - Active option: `--accent` border, `--fg-primary` text
 * - Inactive: `--border-subtle` border, `--fg-secondary` text
 * - role="radiogroup" aria-label="Color theme"
 * - Each option role="radio"
 *
 * ThemeSynchronizer in Shell.tsx reads the store and bridges to next-themes,
 * so the CSS class on <html> updates automatically.
 */
import { useSettingsStore } from "../../stores/settings-store";
import type { Theme } from "../../stores/settings-store";

/** Theme options shown in the segmented control. */
const THEME_OPTIONS: { value: Theme; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

/**
 * Appearance settings section — segmented theme control with live preview.
 *
 * Rendered inside SettingsPanel under General → Appearance.
 */
export function AppearanceSection() {
  const theme = useSettingsStore((s) => s.theme);
  const setTheme = useSettingsStore((s) => s.setTheme);

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Section heading */}
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em] text-[var(--fg-primary,#F5F1EB)]"
        style={{ fontFamily: "var(--font-geist-sans, sans-serif)" }}
      >
        Appearance
      </h2>

      {/* Settings group card */}
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px]"
        style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
      >
        {/* Setting row: color theme */}
        <div className="flex items-center justify-between gap-[16px] min-h-[48px]">
          <div className="flex flex-col gap-[2px]">
            <span
              className="text-[14px] font-[450] leading-[1.45] text-[var(--fg-primary,#F5F1EB)]"
            >
              Color theme
            </span>
            <span
              className="text-[12px] leading-[1.4] text-[var(--fg-secondary,#A8A29A)]"
            >
              Choose your preferred color scheme
            </span>
          </div>

          {/* Segmented control */}
          <div
            role="radiogroup"
            aria-label="Color theme"
            className="flex items-center gap-[4px] rounded-[8px] p-[2px]"
            style={{ backgroundColor: "var(--bg-panel,#1A1816)" }}
          >
            {THEME_OPTIONS.map(({ value, label }) => {
              const isActive = theme === value;
              return (
                <button
                  key={value}
                  role="radio"
                  aria-checked={isActive}
                  aria-label={label}
                  onClick={() => setTheme(value)}
                  className="rounded-[6px] px-[12px] py-[4px] text-[14px] font-[450] leading-[1.45] transition-colors duration-[80ms]"
                  style={{
                    border: isActive
                      ? "1px solid var(--accent,#E8833A)"
                      : "1px solid transparent",
                    color: isActive
                      ? "var(--fg-primary,#F5F1EB)"
                      : "var(--fg-secondary,#A8A29A)",
                    backgroundColor: isActive
                      ? "var(--bg-raised,#24211E)"
                      : "transparent",
                    cursor: "pointer",
                  }}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
