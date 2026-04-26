/**
 * TDD RED gate tests for SettingsPanel, SettingsSidebar, and AppearanceSection.
 *
 * Plan 12-05, Task 1 tests:
 * - Test 1: settings_panel_renders_all_nav_sections
 * - Test 2: settings_panel_search_hides_non_matching_nav_items
 * - Test 3: settings_panel_active_nav_item_has_accent_border
 * - Test 4: appearance_section_theme_toggle_calls_set_theme
 *
 * MUST fail before implementation exists (RED gate).
 * Run GREEN after SettingsPanel/SettingsSidebar/AppearanceSection are implemented.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { useSettingsStore } from "../../stores/settings-store";

// ---------------------------------------------------------------------------
// Mocks
// ---------------------------------------------------------------------------

// Radix Dialog needs a portal target; jsdom provides document.body
// Prevent next-themes from erroring in jsdom
vi.mock("next-themes", () => ({
  useTheme: () => ({ setTheme: vi.fn(), theme: "dark" }),
}));

// Mock heavy panels that have their own IPC/store deps
vi.mock("../settings/ModelProviders", () => ({
  ModelProviders: () => <div data-testid="model-providers">ModelProviders</div>,
}));
vi.mock("../settings/SpendCapPanel", () => ({
  SpendCapPanel: () => <div data-testid="spend-cap-panel">SpendCapPanel</div>,
}));
vi.mock("../settings/MemorySettingsPanel", () => ({
  MemorySettingsPanel: () => (
    <div data-testid="memory-settings-panel">MemorySettingsPanel</div>
  ),
}));
vi.mock("../settings/GlobalMemoryToggle", () => ({
  GlobalMemoryToggle: () => (
    <div data-testid="global-memory-toggle">GlobalMemoryToggle</div>
  ),
}));
vi.mock("../settings/McpSettingsPanel", () => ({
  McpSettingsPanel: () => (
    <div data-testid="mcp-settings-panel">McpSettingsPanel</div>
  ),
}));

// Mock @tauri-apps/* to avoid Tauri window context errors
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn() }));

// ---------------------------------------------------------------------------
// Lazy import after mocks are registered
// ---------------------------------------------------------------------------
const { SettingsPanel } = await import(
  "../../components/settings/SettingsPanel"
);
const { AppearanceSection } = await import(
  "../../components/settings/AppearanceSection"
);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
beforeEach(() => {
  useSettingsStore.setState({ theme: "dark" });
});

// ---------------------------------------------------------------------------
// Test 1: SettingsPanel renders all 6 nav sections
// ---------------------------------------------------------------------------
describe("settings_panel_renders_all_nav_sections", () => {
  it("renders all 6 nav section headings when open", () => {
    render(<SettingsPanel open={true} onOpenChange={vi.fn()} />);
    expect(screen.getByText("General")).toBeInTheDocument();
    expect(screen.getByText("Models")).toBeInTheDocument();
    expect(screen.getByText("Memory")).toBeInTheDocument();
    expect(screen.getByText("Projects")).toBeInTheDocument();
    expect(screen.getByText("MCP")).toBeInTheDocument();
    expect(screen.getByText("Account")).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// Test 2: Search hides non-matching nav items
// ---------------------------------------------------------------------------
describe("settings_panel_search_hides_non_matching_nav_items", () => {
  it("typing 'appear' shows Appearance and hides Keyboard Shortcuts", () => {
    render(<SettingsPanel open={true} onOpenChange={vi.fn()} />);
    const searchInput = screen.getByPlaceholderText("Search settings...");
    fireEvent.change(searchInput, { target: { value: "appear" } });
    expect(screen.getByText("Appearance")).toBeInTheDocument();
    expect(screen.queryByText("Keyboard Shortcuts")).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// Test 3: Active nav item has aria-current="page"
// ---------------------------------------------------------------------------
describe("settings_panel_active_nav_item_has_accent_border", () => {
  it("clicking Spend Cap sets aria-current='page' on that item", () => {
    render(<SettingsPanel open={true} onOpenChange={vi.fn()} />);
    const spendCapBtn = screen.getByRole("menuitem", { name: "Spend Cap" });
    fireEvent.click(spendCapBtn);
    expect(spendCapBtn).toHaveAttribute("aria-current", "page");
  });
});

// ---------------------------------------------------------------------------
// Test 4: AppearanceSection theme toggle calls setTheme
// ---------------------------------------------------------------------------
describe("appearance_section_theme_toggle_calls_set_theme", () => {
  it("clicking Light button sets store theme to 'light'", () => {
    render(<AppearanceSection />);
    const lightBtn = screen.getByRole("radio", { name: /light/i });
    fireEvent.click(lightBtn);
    expect(useSettingsStore.getState().theme).toBe("light");
  });
});
