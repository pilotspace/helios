/**
 * E2E-07: Session Export
 *
 * Scenario: The user opens the settings panel, navigates to the Export Data
 * section, and observes the export placeholder.
 *
 * IMPORTANT ARCHITECTURAL NOTE:
 *   The Export feature is not yet implemented. In SettingsPanel.tsx, the
 *   "Export Data" section renders <ExportPlaceholder>, which displays:
 *   "Data export will be available in Plan 08."
 *
 *   The CommandPalette has an "Export Session" item in the Actions group,
 *   but it only calls `close()` (no actual export action). There is no
 *   working save_file dialog IPC or file content generation at this stage.
 *
 *   Active tests validate the placeholder UI renders correctly and the
 *   export command item exists in the palette. All functional export steps
 *   are deferred with test.fixme().
 *
 * What this test validates with real browser DOM:
 *   1. Settings panel opens with Meta+,
 *   2. "Export Data" nav item exists in the Account section
 *   3. Clicking "Export Data" shows the placeholder message
 *   4. CommandPalette contains an "Export Session" command item
 *   5. "Export Session" command closes the palette when selected
 *
 * What is intentionally deferred (marked test.fixme):
 *   - Actual file save dialog (requires tauri-plugin-dialog save_file IPC)
 *   - Export file content validation (Markdown / JSON format)
 *   - Export progress indicator
 *   - Export cancellation flow
 */
import { test, expect } from "@playwright/test";
import { injectTauriMock, seedLocalStorage, DEFAULT_RESPONSES } from "./helpers/tauri-mock";
import type { MockIpcMap } from "./helpers/tauri-mock";

// ---------------------------------------------------------------------------
// Extended IPC responses — include file dialog stub for when export lands
// ---------------------------------------------------------------------------
const EXPORT_RESPONSES: MockIpcMap = {
  ...DEFAULT_RESPONSES,
  // tauri-plugin-dialog: save_file — stub for future use
  save_file: () => "/tmp/helios-export-session.md",
  // tauri-plugin-fs: write_file — stub for future use
  write_file: () => null,
  // Session export IPC (bindings.ts: exportSession)
  export_session: () => ({
    status: "ok",
    data: { path: "/tmp/helios-export-session.md", format: "markdown" },
  }),
  // Providers (settings sidebar loads these)
  list_providers: () => [],
};

// ---------------------------------------------------------------------------
// Shared setup
// ---------------------------------------------------------------------------
test.beforeEach(async ({ page }) => {
  await injectTauriMock(page, EXPORT_RESPONSES);
  await seedLocalStorage(page, { dismissFirstLaunch: true });
  await page.goto("/");
  await page.waitForSelector('[data-testid="chat-pane"]', { timeout: 10_000 });
});

// ---------------------------------------------------------------------------
// Test 1 — "Export Data" nav item exists in settings Account section
// ---------------------------------------------------------------------------
test("Export Data nav item is present in settings Account section", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  // "Export Data" is in the Account section of NAV_CONFIG
  const exportItem = sidebarNav.getByRole("menuitem", { name: "Export Data" });
  await expect(exportItem).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 2 — Clicking Export Data shows the placeholder message
// ---------------------------------------------------------------------------
test("Export Data section shows placeholder message for Plan 08 feature", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  // Navigate to Export Data
  await sidebarNav.getByRole("menuitem", { name: "Export Data" }).click();

  // ExportPlaceholder renders h2 "Export Data"
  const heading = settingsDialog.getByRole("heading", { name: "Export Data" });
  await expect(heading).toBeVisible();

  // Placeholder body text
  const placeholderText = settingsDialog.getByText(
    "Data export will be available in Plan 08.",
  );
  await expect(placeholderText).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 3 — CommandPalette contains "Export Session" in the Actions group
// ---------------------------------------------------------------------------
test("command palette contains Export Session in the Actions group", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  // cmdk's CommandDialog has a broken aria-labelledby (DialogTitle is outside the
  // portal, so the id target never exists in DOM). Locate by unique child instead.
  const palette = page
    .locator('[role="dialog"]')
    .filter({ has: page.locator('[aria-label="Search commands"]') });
  await expect(palette).toBeVisible();

  // "Export Session" is listed in the Actions group of CommandPalette
  const exportItem = palette.getByText("Export Session");
  await expect(exportItem).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 4 — Selecting Export Session from palette closes the palette
// ---------------------------------------------------------------------------
test("selecting Export Session from command palette closes the palette", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = page
    .locator('[role="dialog"]')
    .filter({ has: page.locator('[aria-label="Search commands"]') });
  await expect(palette).toBeVisible();

  // Click the Export Session command item
  // CommandPalette: CommandItem onSelect calls close() for Export Session
  const exportItem = palette.getByText("Export Session");
  await exportItem.click();

  // Palette should close after selection
  await expect(palette).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 5 — Profile nav item also exists in Account section (peer of Export)
// ---------------------------------------------------------------------------
test("Profile nav item is present alongside Export Data in Account section", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  // Both "Profile" and "Export Data" should be in the Account section
  await expect(sidebarNav.getByRole("menuitem", { name: "Profile" })).toBeVisible();
  await expect(sidebarNav.getByRole("menuitem", { name: "Export Data" })).toBeVisible();
});

// ---------------------------------------------------------------------------
// Deferred — requires tauri-plugin-dialog + tauri-plugin-fs + export logic
// ---------------------------------------------------------------------------
test.fixme(
  "export dialog opens when export is triggered via IPC save_file",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-07-ext): Requires Plan 08 implementation of export feature:
     *   1. A working export button or command that calls commands.exportSession()
     *   2. tauri-plugin-dialog save_file dialog appears (mocked via IPC stub)
     *   3. export_session IPC called with sessionId + format
     *   4. Mock returns { status: "ok", data: { path: "/tmp/...", format: "markdown" } }
     *   5. A success toast appears confirming the export
     *
     * See: src/ipc/bindings.ts — exportSession command (commands.exportSession)
     */
  },
);

test.fixme(
  "exported Markdown file contains session title and message history",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-07-ext): Requires working export (above fixme) plus:
     *   1. Read the exported file at the mocked path
     *   2. Verify it starts with "# Session Title"
     *   3. Contains each message in chronological order
     *   4. Human messages prefixed with "**User:**", assistant with "**Helios:**"
     */
  },
);

test.fixme(
  "cancelling the save dialog does not produce an export file",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-07-ext): Requires save_file mock that returns null (cancelled):
     *   1. Mock save_file to return null
     *   2. Trigger export
     *   3. No success toast appears
     *   4. No file written
     */
  },
);
