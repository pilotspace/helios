/**
 * E2E-08: Spend Cap → Graceful Downgrade
 *
 * Scenario: The user configures a spend cap via settings, the cost accumulates
 * to 80% triggering a warning toast, and at 100% the model downgrades gracefully.
 *
 * What this test validates with real browser DOM:
 *   1. Settings panel opens and "Spend Cap" nav item is accessible
 *   2. SpendCapPanel renders section heading "Spend Cap"
 *   3. "Enable spend cap" toggle switch is present (role="switch")
 *   4. Enabling the toggle shows the cap amount input and fallback model select
 *   5. Cap amount input has type="number" and id="spend-cap-amount"
 *   6. Minimum cap validation: entering < $0.50 shows error "Minimum cap is $0.50"
 *   7. Save button is disabled when cap amount is invalid
 *   8. Valid cap amount enables the Save button
 *   9. Clicking Save shows "Spend cap updated" success state
 *   10. Current session cost bar renders when spend cap is enabled
 *   11. Disabling the toggle hides the cap amount inputs
 *
 * What is intentionally deferred (marked test.fixme):
 *   - Cost accumulation via live streaming events (requires real agent loop)
 *   - Warning toast at 80% threshold (requires agentStore.cost.costUsd >= 0.8 * cap)
 *   - Model downgrade at 100% (requires isCapReached() to return true)
 *   - CostTicker pulsing animation at thresholds
 *   - Chat remaining functional after downgrade
 *
 * Architecture:
 *   SpendCapPanel reads from useAgentStore (spendCap, cost, availableModels).
 *   In the default Zustand state, cost.costUsd=0, spendCap.enabled=false,
 *   availableModels=[]. The panel is a pure form — its local state is
 *   sufficient for the active tests below.
 *
 *   IPC: SpendCapPanel does NOT make IPC calls directly (the TODO comment in
 *   the component says set_spend_cap is not yet wired). Store mutations only.
 */
import { test, expect } from "@playwright/test";
import { injectTauriMock, seedLocalStorage, DEFAULT_RESPONSES } from "./helpers/tauri-mock";
import type { MockIpcMap } from "./helpers/tauri-mock";

// ---------------------------------------------------------------------------
// Extended IPC responses
// ---------------------------------------------------------------------------
const SPEND_CAP_RESPONSES: MockIpcMap = {
  ...DEFAULT_RESPONSES,
  list_providers: () => [],
  // Spend cap IPC — not yet implemented in the backend, stub gracefully
  set_spend_cap: () => null,
};

// ---------------------------------------------------------------------------
// Shared setup
// ---------------------------------------------------------------------------
test.beforeEach(async ({ page }) => {
  await injectTauriMock(page, SPEND_CAP_RESPONSES);
  await seedLocalStorage(page, { dismissFirstLaunch: true });
  await page.goto("/");
  await page.waitForSelector('[data-testid="chat-pane"]', { timeout: 10_000 });
});

// ---------------------------------------------------------------------------
// Helper: navigate to Spend Cap section in settings
// ---------------------------------------------------------------------------
async function openSpendCapSection(page: import("@playwright/test").Page) {
  await page.keyboard.press("Meta+,");
  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await settingsDialog
    .getByRole("navigation", { name: "Settings sections" })
    .getByRole("menuitem", { name: "Spend Cap" })
    .click();
  return settingsDialog;
}

// ---------------------------------------------------------------------------
// Test 1 — Spend Cap nav item exists in the Models section
// ---------------------------------------------------------------------------
test("Spend Cap nav item is present in settings Models section", async ({
  page,
}) => {
  await page.keyboard.press("Meta+,");

  const settingsDialog = page.getByRole("dialog", { name: "Settings" });
  await expect(settingsDialog).toBeVisible();

  const sidebarNav = settingsDialog.getByRole("navigation", {
    name: "Settings sections",
  });

  // "Spend Cap" is in the Models section of NAV_CONFIG
  const spendCapItem = sidebarNav.getByRole("menuitem", { name: "Spend Cap" });
  await expect(spendCapItem).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 2 — SpendCapPanel renders with section heading and toggle switch
// ---------------------------------------------------------------------------
test("SpendCapPanel renders Spend Cap heading and enable toggle switch", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  // SpendCapPanel renders h3 "Spend Cap" (it's in a settings content area)
  const heading = dialog.getByRole("heading", { name: "Spend Cap" });
  await expect(heading).toBeVisible();

  // Enable toggle: role="switch" aria-label="Enable spend cap"
  const toggle = dialog.getByRole("switch", { name: "Enable spend cap" });
  await expect(toggle).toBeVisible();

  // Toggle starts OFF (aria-checked="false" by default)
  await expect(toggle).toHaveAttribute("aria-checked", "false");
});

// ---------------------------------------------------------------------------
// Test 3 — Enabling the toggle shows cap amount input and fallback select
// ---------------------------------------------------------------------------
test("enabling spend cap toggle reveals cap amount input and fallback model select", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  const toggle = dialog.getByRole("switch", { name: "Enable spend cap" });
  await toggle.click();

  // Toggle should now be checked
  await expect(toggle).toHaveAttribute("aria-checked", "true");

  // Cap amount input: id="spend-cap-amount", type="number"
  const capInput = dialog.locator("#spend-cap-amount");
  await expect(capInput).toBeVisible();
  await expect(capInput).toHaveAttribute("type", "number");

  // Fallback model select: id="spend-cap-fallback"
  const fallbackSelect = dialog.locator("#spend-cap-fallback");
  await expect(fallbackSelect).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 4 — Minimum cap validation: < $0.50 shows error message
// ---------------------------------------------------------------------------
test("entering cap amount below minimum shows validation error", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  // Enable the toggle
  await dialog.getByRole("switch", { name: "Enable spend cap" }).click();

  // Set cap amount to $0.10 (below $0.50 minimum)
  const capInput = dialog.locator("#spend-cap-amount");
  await capInput.fill("0.10");

  // Trigger change event by tabbing away
  await capInput.press("Tab");

  // Validation error: "Minimum cap is $0.50"
  const error = dialog.getByText("Minimum cap is $0.50");
  await expect(error).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 5 — Save button is disabled when cap amount is invalid
// ---------------------------------------------------------------------------
test("Save button is disabled when cap amount is below minimum", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  await dialog.getByRole("switch", { name: "Enable spend cap" }).click();

  const capInput = dialog.locator("#spend-cap-amount");
  await capInput.fill("0.10");
  await capInput.press("Tab");

  // Save button is disabled due to validation error
  // SpendCapPanel: <button disabled={!!capAmountError}>Save</button>
  const saveBtn = dialog.getByRole("button", { name: "Save" });
  await expect(saveBtn).toBeDisabled();
});

// ---------------------------------------------------------------------------
// Test 6 — Valid cap amount enables Save button
// ---------------------------------------------------------------------------
test("entering valid cap amount above minimum enables Save button", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  await dialog.getByRole("switch", { name: "Enable spend cap" }).click();

  // Set a valid cap amount ($5.00)
  const capInput = dialog.locator("#spend-cap-amount");
  await capInput.fill("5.00");
  await capInput.press("Tab");

  const saveBtn = dialog.getByRole("button", { name: "Save" });
  await expect(saveBtn).toBeEnabled();
});

// ---------------------------------------------------------------------------
// Test 7 — Clicking Save shows success state ("Spend cap updated")
// ---------------------------------------------------------------------------
test("clicking Save button shows Spend cap updated success state", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  await dialog.getByRole("switch", { name: "Enable spend cap" }).click();

  // Set a valid cap
  const capInput = dialog.locator("#spend-cap-amount");
  await capInput.fill("10.00");
  await capInput.press("Tab");

  const saveBtn = dialog.getByRole("button", { name: "Save" });
  await expect(saveBtn).toBeEnabled();
  await saveBtn.click();

  // After save, button text changes to "Spend cap updated"
  await expect(dialog.getByRole("button", { name: "Spend cap updated" })).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 8 — Disabling the toggle hides cap amount input
// ---------------------------------------------------------------------------
test("disabling spend cap toggle hides the cap amount and fallback inputs", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  const toggle = dialog.getByRole("switch", { name: "Enable spend cap" });

  // Enable first
  await toggle.click();
  await expect(dialog.locator("#spend-cap-amount")).toBeVisible();

  // Disable
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", "false");

  // Cap amount should be hidden (only renders when enabled=true)
  await expect(dialog.locator("#spend-cap-amount")).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 9 — Current session cost display renders when cap is enabled
// ---------------------------------------------------------------------------
test("current session cost bar renders after enabling spend cap", async ({
  page,
}) => {
  const dialog = await openSpendCapSection(page);

  // Enable the toggle with a valid cap
  await dialog.getByRole("switch", { name: "Enable spend cap" }).click();
  const capInput = dialog.locator("#spend-cap-amount");
  await capInput.fill("5.00");

  // The "Current session" section should be visible
  // SpendCapPanel always renders the current session stats
  const currentSection = dialog.getByText("Current session");
  await expect(currentSection).toBeVisible();

  // Cost display: "$0.00 / $5.00" (cost.costUsd=0 in default store state)
  const costDisplay = dialog.getByText(/\$0\.00\s*\/\s*\$5\.00/);
  await expect(costDisplay).toBeVisible();
});

// ---------------------------------------------------------------------------
// Deferred — requires real agent cost accumulation and event streaming
// ---------------------------------------------------------------------------
test.fixme(
  "warning toast appears at 80% of spend cap threshold",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-08-ext): Requires __heliosStores shim or live agent streaming:
     *   1. Set spend cap to $1.00 via settings Save
     *   2. Inject cost event: useAgentStore.setState({ cost: { costUsd: 0.80 } })
     *   3. A warning toast appears (role="status" aria-live="polite")
     *   4. Toast text mentions 80% or "approaching limit"
     *
     * Note: SpendCapPanel shows progressColor = warning amber at 80%.
     * The actual toast is not yet implemented in SpendCapPanel — only the
     * color change on the progress bar is documented in the UI spec.
     */
  },
);

test.fixme(
  "model downgrades gracefully when cost reaches 100% of spend cap",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-08-ext): Requires live cost tracking plus:
     *   1. Cost reaches capAmount (isCapReached()=true in agent-store)
     *   2. CostTicker shows "Cap reached" in red
     *   3. Model picker pill switches to fallback model ID
     *   4. Chat composer remains functional (not blocked)
     *   5. Cost bar shows red color (--color-error)
     */
  },
);

test.fixme(
  "CostTicker appears in header when agent is running",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-08-ext): Requires agentRunning=true in agent store:
     *   1. Seed agent store with agentRunning=true via __heliosStores shim
     *   2. CostTicker renders: aria-live="polite" with "0m 0s · $0.00 · 0 steps"
     *   3. At contextWindowPercent >= 80: CostTicker has animate-pulse class
     */
  },
);
