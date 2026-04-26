/**
 * E2E-05: Settings → BYOK Key Management
 *
 * Scenario: The user opens the settings panel via keyboard shortcut (⌘,),
 * navigates to the API Keys section, and manages provider keys.
 *
 * What this test validates with real browser DOM:
 *   1. Settings panel opens with Meta+, keyboard shortcut
 *   2. Settings dialog has role="dialog" aria-label="Settings"
 *   3. SettingsSidebar nav renders (role="navigation" aria-label="Settings sections")
 *   4. "API Keys" nav item is present and clickable
 *   5. "Model Providers" section heading renders after clicking "API Keys"
 *   6. Provider rows render with the provider name and "Add key" buttons
 *   7. Clicking "Add key" expands the row showing the key input
 *   8. Key input has type="password" (security contract T-05-12)
 *   9. Eye toggle reveals / conceals the key
 *   10. "Stored in OS keychain" hint text is visible
 *   11. Escape closes the settings dialog
 *   12. Settings panel search input filters nav items
 *
 * What is intentionally deferred (marked test.fixme):
 *   - Actual key validation via IPC keychain call (requires native bridge)
 *   - Provider row showing "active" status after key is saved
 *   - "Remove" button successfully removing a configured key
 *   - Local provider endpoint configuration
 *
 * IPC notes:
 *   ModelProviders calls commands.listProviders() on mount, which maps to
 *   the Tauri command "list_providers". We mock it to return a realistic
 *   provider list for cloud + local sections.
 */
import { test, expect } from "@playwright/test";
import { injectTauriMock, seedLocalStorage, DEFAULT_RESPONSES } from "./helpers/tauri-mock";
import type { MockIpcMap } from "./helpers/tauri-mock";

// ---------------------------------------------------------------------------
// IPC mock with realistic provider list
// ---------------------------------------------------------------------------
const BYOK_RESPONSES: MockIpcMap = {
  ...DEFAULT_RESPONSES,
  list_providers: () => [
    {
      id: "anthropic",
      name: "Anthropic",
      kind: "cloud",
      status: "unconfigured",
      has_key: false,
      endpoint: null,
      models: [],
    },
    {
      id: "openai",
      name: "OpenAI",
      kind: "cloud",
      status: "unconfigured",
      has_key: false,
      endpoint: null,
      models: [],
    },
    {
      id: "gemini",
      name: "Gemini",
      kind: "cloud",
      status: "unconfigured",
      has_key: false,
      endpoint: null,
      models: [],
    },
    {
      id: "ollama",
      name: "Ollama",
      kind: "local",
      status: "unconfigured",
      has_key: false,
      endpoint: "http://localhost:11434",
      models: [],
    },
  ],
  add_provider: () => ({ status: "ok", data: null }),
  remove_provider: () => ({ status: "ok", data: null }),
  validate_provider: () => ({ status: "ok", data: { success: true } }),
};

// ---------------------------------------------------------------------------
// Shared setup
// ---------------------------------------------------------------------------
test.beforeEach(async ({ page }) => {
  await injectTauriMock(page, BYOK_RESPONSES);
  await seedLocalStorage(page, { dismissFirstLaunch: true });
  await page.goto("/");
  await page.waitForSelector('[data-testid="chat-pane"]', { timeout: 10_000 });
});

// ---------------------------------------------------------------------------
// Test 1 — Settings panel opens via Meta+, keyboard shortcut
// ---------------------------------------------------------------------------
test("settings panel opens when Meta+Comma shortcut is pressed", async ({
  page,
}) => {
  // Trigger the settings shortcut
  // useKeyboardShortcuts: e.metaKey && !e.shiftKey && e.key === ","
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 2 — Settings sidebar nav renders with expected sections
// ---------------------------------------------------------------------------
test("settings sidebar navigation renders sections including API Keys", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  // SettingsSidebar: role="navigation" aria-label="Settings sections"
  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });
  await expect(sidebarNav).toBeVisible();

  // API Keys nav item — label is "API Keys" in NAV_CONFIG
  const apiKeysItem = sidebarNav.getByRole("menuitem", { name: "API Keys" });
  await expect(apiKeysItem).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 3 — Clicking "API Keys" nav item shows Model Providers section
// ---------------------------------------------------------------------------
test("navigating to API Keys section renders Model Providers heading", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  await sidebarNav.getByRole("menuitem", { name: "API Keys" }).click();

  // ModelProviders renders h2 "Model Providers"
  const heading = settingsDialog.getByRole("heading", { name: "Model Providers" });
  await expect(heading).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 4 — Provider rows render with cloud providers after list_providers mock
// ---------------------------------------------------------------------------
test("cloud provider rows render for Anthropic and OpenAI after API Keys navigation", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  await sidebarNav.getByRole("menuitem", { name: "API Keys" }).click();

  // Wait for providers to load (useEffect → listProviders → state update)
  // ProviderRow: role="button" aria-label="${provider.name} provider settings"
  const anthropicRow = settingsDialog.getByRole("button", {
    name: "Anthropic provider settings",
  });
  await expect(anthropicRow).toBeVisible();

  const openaiRow = settingsDialog.getByRole("button", {
    name: "OpenAI provider settings",
  });
  await expect(openaiRow).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 5 — "Add key" button expands row to show key input (password type)
// ---------------------------------------------------------------------------
test("clicking Add key expands provider row with password-type key input", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });
  await sidebarNav.getByRole("menuitem", { name: "API Keys" }).click();

  // Wait for the Anthropic row to appear
  const anthropicRow = settingsDialog.getByRole("button", {
    name: "Anthropic provider settings",
  });
  await expect(anthropicRow).toBeVisible();

  // Click the "Add key" button on the Anthropic row
  // ProviderRow: Button with text "Add key" is inside the row
  const addKeyBtn = settingsDialog
    .locator("button:has-text('Add key')")
    .first();
  await addKeyBtn.click();

  // The expanded panel should now contain a password input
  // ProviderRow: input type="password" placeholder="Paste your Anthropic API key"
  const keyInput = settingsDialog.locator('input[type="password"]').first();
  await expect(keyInput).toBeVisible();

  // Security contract T-05-12: must be type="password"
  await expect(keyInput).toHaveAttribute("type", "password");
});

// ---------------------------------------------------------------------------
// Test 6 — Eye toggle reveals the API key (type changes to "text")
// ---------------------------------------------------------------------------
test("eye toggle changes key input from password to text type", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await settingsDialog
    .getByRole("navigation", { name: "Settings sections" })
    .getByRole("menuitem", { name: "API Keys" })
    .click();

  const anthropicRow = settingsDialog.getByRole("button", {
    name: "Anthropic provider settings",
  });
  await expect(anthropicRow).toBeVisible();

  // Expand the row
  const addKeyBtn = settingsDialog
    .locator("button:has-text('Add key')")
    .first();
  await addKeyBtn.click();

  // Confirm input starts as password
  const keyInput = settingsDialog.locator('input[type="password"]').first();
  await expect(keyInput).toBeVisible();

  // Type a fake key to make the eye toggle interactive
  await keyInput.fill("sk-test-fake-key-12345");

  // Click the eye reveal button (aria-label="Reveal API key")
  const eyeToggle = settingsDialog.getByRole("button", {
    name: "Reveal API key",
  });
  await eyeToggle.click();

  // Input should now be type="text"
  const revealedInput = settingsDialog.locator('input[type="text"]').first();
  await expect(revealedInput).toBeVisible();
  await expect(revealedInput).toHaveValue("sk-test-fake-key-12345");
});

// ---------------------------------------------------------------------------
// Test 7 — "Stored in OS keychain" hint text is visible on expanded row
// ---------------------------------------------------------------------------
test("expanded provider row shows OS keychain security hint", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await settingsDialog
    .getByRole("navigation", { name: "Settings sections" })
    .getByRole("menuitem", { name: "API Keys" })
    .click();

  const anthropicRow = settingsDialog.getByRole("button", {
    name: "Anthropic provider settings",
  });
  await expect(anthropicRow).toBeVisible();

  const addKeyBtn = settingsDialog
    .locator("button:has-text('Add key')")
    .first();
  await addKeyBtn.click();

  // Hint text from ProviderRow: "Stored in OS keychain. Never leaves your device."
  const hint = settingsDialog.getByText("Stored in OS keychain. Never leaves your device.");
  await expect(hint).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 8 — Escape closes the settings dialog
// ---------------------------------------------------------------------------
test("Escape key closes the settings dialog", async ({ page }) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  await page.keyboard.press("Escape");

  await expect(settingsDialog).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 9 — Settings search filters nav items
// ---------------------------------------------------------------------------
test("settings sidebar search filters nav items to matching results", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  // SettingsSidebar has input aria-label="Search settings"
  const searchInput = settingsDialog.getByRole("searchbox", {
    name: "Search settings",
  });
  await expect(searchInput).toBeVisible();

  // Type "spend" — should filter to "Spend Cap" item only
  await searchInput.fill("spend");

  // "Spend Cap" menu item should be visible
  const spendCapItem = settingsDialog.getByRole("menuitem", {
    name: "Spend Cap",
  });
  await expect(spendCapItem).toBeVisible();

  // "API Keys" should be hidden (doesn't match "spend")
  const apiKeysItem = settingsDialog.getByRole("menuitem", { name: "API Keys" });
  await expect(apiKeysItem).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Deferred — requires native keychain bridge
// ---------------------------------------------------------------------------
test.fixme(
  "Test & save button validates and persists key to OS keychain",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-05-ext): Requires native Tauri binary (not Vite dev server):
     *   1. Fill key input with a valid Anthropic API key
     *   2. Click "Test & save" button
     *   3. KeyValidationChip shows "valid" status
     *   4. Provider row collapses and shows green status dot
     *   5. "Remove" button appears
     */
  },
);

test.fixme(
  "Remove button deletes key from keychain and resets provider to unconfigured",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-05-ext): Requires key to be saved first (above fixme) plus:
     *   1. Click "Remove" button
     *   2. Provider row reverts to "Add key" state
     *   3. No active status dot
     */
  },
);
