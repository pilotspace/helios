/**
 * E2E-06: Command Palette + Keyboard Navigation
 *
 * Scenario: The user opens the command palette with ⌘K, searches for commands,
 * navigates by keyboard, then opens the shortcut overlay with ?.
 *
 * What this test validates with real browser DOM:
 *   1. ⌘K (Meta+k) opens the command palette dialog
 *   2. Palette contains a search input with aria-label="Search commands"
 *   3. All command groups are visible (Navigate, Actions, Settings, Help)
 *   4. Specific commands are visible: "New Chat", "Toggle Sidebar",
 *      "Search Sessions", "Appearance", "Model Providers", "Keyboard Shortcuts"
 *   5. Typing in the search box filters results (cmdk fuzzy search)
 *   6. Escape closes the palette
 *   7. ? key opens the shortcut overlay (guarded: not inside text input)
 *   8. Shortcut overlay has role="dialog" aria-label="Keyboard Shortcuts"
 *   9. Shortcut overlay contains all 5 groups: General, Chat, Artifacts, Agent, Navigation
 *   10. "Close keyboard shortcuts" button closes the overlay
 *   11. Tab ordering is logical within the shell (accessibility)
 *
 * Architecture:
 *   CommandPalette uses cmdk's raw <CommandDialog> (imported directly from "cmdk"),
 *   which renders [role="dialog"] with aria-labelledby pointing to a Radix-generated
 *   DialogTitle id. However, cmdk's CommandDialog places the DialogTitle outside
 *   the DialogContent portal, so the aria-labelledby target never renders in the DOM.
 *   Playwright's getByRole(dialog, { name: "Command palette" }) therefore cannot
 *   resolve the accessible name.
 *
 *   Workaround: locate the palette via its unique child — the cmdk search input
 *   with aria-label="Search commands". We use:
 *     page.locator('[role="dialog"]').filter({ has: page.locator('[aria-label="Search commands"]') })
 *
 *   The ShortcutOverlay and SettingsPanel use the project's own DialogContent
 *   with aria-label directly on the [role="dialog"] element, so getByRole works
 *   normally for those dialogs.
 *
 *   Keyboard shortcuts use e.metaKey which maps to the Meta key on macOS.
 *   Playwright's Meta+k fires correctly on macOS CI (darwin).
 */
import { test, expect } from "@playwright/test";
import { injectTauriMock, seedLocalStorage, DEFAULT_RESPONSES } from "./helpers/tauri-mock";
import type { MockIpcMap } from "./helpers/tauri-mock";

// ---------------------------------------------------------------------------
// Extended IPC responses for palette tests
// ---------------------------------------------------------------------------
const PALETTE_RESPONSES: MockIpcMap = {
  ...DEFAULT_RESPONSES,
  // Palette "New Chat" calls create_session
  create_session: () => ({
    status: "ok",
    data: {
      id: "session-e2e-new",
      title: "New Chat",
      pinned: false,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
      project_id: null,
      parent_session_id: null,
    },
  }),
  // Open docs calls plugin-shell — stub as null (no-op)
  plugin_shell_open: () => null,
};

// ---------------------------------------------------------------------------
// Shared setup
// ---------------------------------------------------------------------------
test.beforeEach(async ({ page }) => {
  await injectTauriMock(page, PALETTE_RESPONSES);
  await seedLocalStorage(page, { dismissFirstLaunch: true });
  await page.goto("/");
  await page.waitForSelector('[data-testid="chat-pane"]', { timeout: 10_000 });
});

// ---------------------------------------------------------------------------
// Helper: get the command palette locator.
//
// cmdk's CommandDialog renders [role="dialog"] with a broken aria-labelledby
// (the DialogTitle is outside the portal, so the id target is never in DOM).
// We identify the palette by its unique child: the search input.
// ---------------------------------------------------------------------------
function getPalette(page: import("@playwright/test").Page) {
  return page
    .locator('[role="dialog"]')
    .filter({ has: page.locator('[aria-label="Search commands"]') });
}

// ---------------------------------------------------------------------------
// Test 1 — ⌘K opens the command palette
// ---------------------------------------------------------------------------
test("Meta+k opens the command palette dialog", async ({ page }) => {
  // useKeyboardShortcuts: e.metaKey && !e.shiftKey && e.key === "k"
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 2 — Command palette has search input and default commands
// ---------------------------------------------------------------------------
test("command palette renders search input and navigate group commands", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  // Search input — cmdk renders CommandInput with aria-label="Search commands"
  const searchInput = palette.locator('input[aria-label="Search commands"]');
  await expect(searchInput).toBeVisible();
  await expect(searchInput).toBeFocused();

  // "New Chat" command should be visible
  await expect(palette.getByText("New Chat")).toBeVisible();

  // "Toggle Sidebar" command should be visible
  await expect(palette.getByText("Toggle Sidebar")).toBeVisible();

  // "Search Sessions" command should be visible
  await expect(palette.getByText("Search Sessions")).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 3 — Settings group commands are visible in the palette
// ---------------------------------------------------------------------------
test("command palette renders settings group with Appearance and Model Providers", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  await expect(palette.getByText("Appearance")).toBeVisible();
  await expect(palette.getByText("Model Providers")).toBeVisible();
  await expect(palette.getByText("Memory")).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 4 — Help group commands are visible in the palette
// ---------------------------------------------------------------------------
test("command palette renders help group with Keyboard Shortcuts command", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  await expect(palette.getByText("Keyboard Shortcuts")).toBeVisible();
  await expect(palette.getByText("Documentation")).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 5 — Typing in search filters commands (cmdk fuzzy match)
// ---------------------------------------------------------------------------
test("typing in command palette search filters results to matching commands", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  const searchInput = palette.locator('input[aria-label="Search commands"]');

  // Type "appear" — should match "Appearance" but not "New Chat"
  await searchInput.fill("appear");

  // "Appearance" should still be visible
  await expect(palette.getByText("Appearance")).toBeVisible();

  // "New Chat" should NOT be visible (doesn't match "appear")
  // cmdk filters CommandItems that don't match the query
  await expect(palette.getByText("New Chat")).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 6 — "No results" empty state appears for unmatched query
// ---------------------------------------------------------------------------
test("command palette shows no-results message for unmatched search query", async ({
  page,
}) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  const searchInput = palette.locator('input[aria-label="Search commands"]');

  // Type something that matches nothing
  await searchInput.fill("zzzznotrealcommand");

  // CommandEmpty renders "No results found"
  await expect(palette.getByText("No results found")).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 7 — Escape closes the command palette
// ---------------------------------------------------------------------------
test("Escape closes the command palette", async ({ page }) => {
  await page.keyboard.press("Meta+k");

  const palette = getPalette(page);
  await expect(palette).toBeVisible();

  await page.keyboard.press("Escape");

  await expect(palette).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 8 — ? key opens the shortcut overlay (from document body focus)
// ---------------------------------------------------------------------------
test("pressing ? while focused on document body opens keyboard shortcut overlay", async ({
  page,
}) => {
  // Ensure focus is on document body (not a text input)
  // Click on a non-interactive part of the shell (outside the composer)
  await page.locator("body").click();

  // The ? key guard: e.target is NOT HTMLInputElement / HTMLTextAreaElement
  // We verify this by focusing body directly
  await page.evaluate(() => document.body.focus());

  await page.keyboard.press("?");

  // ShortcutOverlay uses project's DialogContent so aria-label is on [role="dialog"]
  const shortcutOverlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(shortcutOverlay).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 9 — Shortcut overlay renders all 5 groups
// ---------------------------------------------------------------------------
test("keyboard shortcut overlay renders all 5 shortcut groups", async ({
  page,
}) => {
  await page.evaluate(() => document.body.focus());
  await page.keyboard.press("?");

  const overlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(overlay).toBeVisible();

  // All 5 groups from SHORTCUT_GROUPS constant — use heading role to avoid
  // ambiguity with shortcut labels like "New chat" matching "Chat"
  for (const groupName of ["General", "Chat", "Artifacts", "Agent", "Navigation"]) {
    await expect(overlay.getByRole("heading", { name: groupName })).toBeVisible();
  }
});

// ---------------------------------------------------------------------------
// Test 10 — Shortcut overlay lists key shortcuts for General group
// ---------------------------------------------------------------------------
test("keyboard shortcut overlay shows correct shortcuts for General group", async ({
  page,
}) => {
  await page.evaluate(() => document.body.focus());
  await page.keyboard.press("?");

  const overlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(overlay).toBeVisible();

  // General group shortcuts from SHORTCUT_GROUPS
  await expect(overlay.getByText("New chat")).toBeVisible();
  await expect(overlay.getByText("Command palette")).toBeVisible();
  await expect(overlay.getByText("Show shortcuts")).toBeVisible();
  await expect(overlay.getByText("Settings")).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 11 — Escape closes the shortcut overlay
// ---------------------------------------------------------------------------
test("Escape closes the keyboard shortcut overlay", async ({ page }) => {
  await page.evaluate(() => document.body.focus());
  await page.keyboard.press("?");

  const overlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(overlay).toBeVisible();

  await page.keyboard.press("Escape");
  await expect(overlay).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 12 — Close button in shortcut overlay dismisses it
// ---------------------------------------------------------------------------
test("close button in keyboard shortcut overlay dismisses the dialog", async ({
  page,
}) => {
  await page.evaluate(() => document.body.focus());
  await page.keyboard.press("?");

  const overlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(overlay).toBeVisible();

  // ShortcutOverlay: button aria-label="Close keyboard shortcuts"
  const closeBtn = overlay.getByRole("button", { name: "Close keyboard shortcuts" });
  await expect(closeBtn).toBeVisible();
  await closeBtn.click();

  await expect(overlay).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 13 — ? key is guarded inside text inputs (should NOT open overlay)
// ---------------------------------------------------------------------------
test("pressing ? inside the composer textarea does not open shortcut overlay", async ({
  page,
}) => {
  // Focus the composer textarea
  const composer = page.getByRole("textbox", { name: "Message Helios" });
  await composer.click();
  await expect(composer).toBeFocused();

  // Press ? — should be treated as regular character, not open overlay
  await page.keyboard.press("?");

  // Shortcut overlay should NOT appear
  const overlay = page.getByRole("dialog", { name: "Keyboard Shortcuts" });
  await expect(overlay).not.toBeVisible();

  // The ? character should be inserted into the composer
  await expect(composer).toHaveValue("?");
});

// ---------------------------------------------------------------------------
// Test 14 — SkipToContent link is the first focusable element
// ---------------------------------------------------------------------------
test("Tab from page start reaches SkipToContent link first", async ({
  page,
}) => {
  // Press Tab once — SkipToContent should be first focusable (before TitleBar)
  await page.keyboard.press("Tab");

  // SkipToContent renders a link "Skip to main content"
  const skipLink = page.getByRole("link", { name: /Skip to main content/i });
  await expect(skipLink).toBeFocused();
});
