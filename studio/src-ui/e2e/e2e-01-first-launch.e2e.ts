/**
 * E2E-01: First Launch → First Artifact
 *
 * Scenario: A brand-new user opens Helios Studio for the first time.
 * No API keys are configured, no sessions exist. The app shows the BYOK
 * first-launch screen. The user skips key setup, sees the time-aware
 * greeting and suggestion chips, clicks a chip, and types in the composer.
 *
 * What this test validates end-to-end (with real browser DOM):
 *   1. FirstLaunchScreen renders with correct heading and CTAs
 *   2. "Skip for now" button dismisses the screen and persists the flag
 *   3. Time-aware greeting is visible in the empty state
 *   4. All 4 suggestion chips are present with correct accessible labels
 *   5. Clicking a chip pre-fills the Composer textarea (no auto-submit)
 *   6. Composer textarea accepts additional keyboard input after chip click
 *
 * What is intentionally deferred (marked test.fixme):
 *   - Full message submission (requires real or deeply-mocked streaming pipeline)
 *   - Artifact pane appearing with rendered output
 *   - FirstArtifactToast celebration (tied to artifact emit from message-store)
 *
 * Architecture:
 *   Runs against the Vite dev server (port 1420). Tauri IPC is stubbed via
 *   window.__TAURI_INTERNALS__ injection before page load. Playwright provides
 *   each test with an isolated BrowserContext (fresh localStorage), so no
 *   manual cleanup is needed between tests.
 *
 * Selector scoping:
 *   Unscoped getByRole() calls are dangerous in a rich layout (Sidebar has
 *   its own lists and headings). All post-dismiss assertions are scoped to
 *   [data-testid="chat-pane"] which is the stable anchor on ChatPane.
 */
import { test, expect } from "@playwright/test";
import { injectTauriMock, seedLocalStorage, DEFAULT_RESPONSES } from "./helpers/tauri-mock";

// ---------------------------------------------------------------------------
// Shared setup — runs before every test in this file
// ---------------------------------------------------------------------------
test.beforeEach(async ({ page }) => {
  // 1. Inject Tauri IPC mock BEFORE navigation (addInitScript fires on load)
  await injectTauriMock(page, DEFAULT_RESPONSES);

  // 2. Seed localStorage state — fresh context per test, sentinel guards reloads
  await seedLocalStorage(page, { dismissFirstLaunch: false });

  // 3. Navigate to the app root
  await page.goto("/");

  // 4. Wait for the React tree to be hydrated (first-launch dialog is the
  //    earliest stable landmark we can wait on)
  await page.waitForSelector('[role="dialog"][aria-label="Welcome to Helios"]', {
    timeout: 10_000,
  });
});

// ---------------------------------------------------------------------------
// Test 1 — First-launch screen renders correctly
// ---------------------------------------------------------------------------
test("renders first-launch BYOK screen on first open with no providers", async ({
  page,
}) => {
  // The FirstLaunchScreen is role="dialog" aria-modal="true"
  const dialog = page.getByRole("dialog", { name: "Welcome to Helios" });
  await expect(dialog).toBeVisible();

  // Heading inside the dialog (scoped — avoids matching Sidebar h-elements)
  const heading = dialog.getByRole("heading", { level: 1 });
  await expect(heading).toHaveText("Welcome to Helios");

  // Primary CTA
  const primaryCta = dialog.getByRole("button", { name: "Add your own API keys" });
  await expect(primaryCta).toBeVisible();
  await expect(primaryCta).toBeEnabled();

  // Secondary CTA — disabled in v1
  const secondaryCta = dialog.getByRole("button", { name: /Start Pro trial/ });
  await expect(secondaryCta).toBeVisible();
  await expect(secondaryCta).toBeDisabled();

  // Skip link
  const skipBtn = dialog.getByRole("button", { name: /Skip for now/ });
  await expect(skipBtn).toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 2 — "Skip for now" dismisses the screen and shows empty state
// ---------------------------------------------------------------------------
test("skip button dismisses first-launch screen and shows greeting + chips", async ({
  page,
}) => {
  const dialog = page.getByRole("dialog", { name: "Welcome to Helios" });

  // Dismiss the first-launch screen
  await dialog.getByRole("button", { name: /Skip for now/ }).click();

  // Dialog should disappear
  await expect(dialog).not.toBeVisible();

  // Scope all subsequent assertions to chat-pane to avoid Sidebar collisions
  const chatPane = page.locator('[data-testid="chat-pane"]');

  // Greeting heading — scoped to chat-pane
  // Matches "Good morning.", "Good afternoon.", "Good evening."
  const greeting = chatPane.getByRole("heading", { level: 1 });
  await expect(greeting).toBeVisible();
  await expect(greeting).toHaveText(/Good (morning|afternoon|evening)\./);

  // All 4 suggestion chips — scoped to the chip list inside chat-pane
  const chipList = chatPane.getByRole("list");
  await expect(chipList).toBeVisible();

  const chips = chipList.getByRole("button");
  await expect(chips).toHaveCount(4);
});

// ---------------------------------------------------------------------------
// Test 3 — Suggestion chips have correct accessible labels
// ---------------------------------------------------------------------------
test("suggestion chips have accessible labels matching UI-SPEC Section J", async ({
  page,
}) => {
  await page.getByRole("dialog").getByRole("button", { name: /Skip for now/ }).click();
  await expect(page.getByRole("dialog")).not.toBeVisible();

  // Scope to chat-pane — chip buttons are inside the list inside chat-pane
  const chatPane = page.locator('[data-testid="chat-pane"]');

  const expectedLabels = [
    "Suggestion: Build an interactive dashboard for…",
    "Suggestion: Design a landing page for…",
    "Suggestion: Analyze this CSV with Python",
    "Suggestion: Write an explainer with charts",
  ] as const;

  for (const label of expectedLabels) {
    const chip = chatPane.getByRole("button", { name: label });
    await expect(chip).toBeVisible();
  }
});

// ---------------------------------------------------------------------------
// Test 4 — Clicking a chip pre-fills the Composer textarea
// ---------------------------------------------------------------------------
test("clicking a suggestion chip pre-fills composer textarea without submitting", async ({
  page,
}) => {
  await page.getByRole("dialog").getByRole("button", { name: /Skip for now/ }).click();
  await expect(page.getByRole("dialog")).not.toBeVisible();

  const chatPane = page.locator('[data-testid="chat-pane"]');

  // Click the first chip (scoped to chat-pane chip list)
  const firstChip = chatPane.getByRole("button", {
    name: "Suggestion: Build an interactive dashboard for…",
  });
  await firstChip.click();

  // Composer textarea — aria-label="Message Helios" is unique in the DOM
  const composer = page.getByRole("textbox", { name: "Message Helios" });
  await expect(composer).toHaveValue("Build an interactive dashboard for…");

  // Chip list disappears once composer has text
  // (ChatPane hides onboarding when composerText.length > 0)
  await expect(chatPane.getByRole("list")).not.toBeVisible();
});

// ---------------------------------------------------------------------------
// Test 5 — Composer accepts additional keyboard input after chip click
// ---------------------------------------------------------------------------
test("composer textarea accepts keyboard input after chip pre-fill", async ({
  page,
}) => {
  await page.getByRole("dialog").getByRole("button", { name: /Skip for now/ }).click();
  await expect(page.getByRole("dialog")).not.toBeVisible();

  const chatPane = page.locator('[data-testid="chat-pane"]');

  await chatPane
    .getByRole("button", { name: "Suggestion: Analyze this CSV with Python" })
    .click();

  const composer = page.getByRole("textbox", { name: "Message Helios" });
  await expect(composer).toHaveValue("Analyze this CSV with Python");

  // User refines the prompt — pressSequentially avoids deprecated .type()
  await composer.press("End");
  await composer.pressSequentially(" — sales data from Q1");

  await expect(composer).toHaveValue(
    "Analyze this CSV with Python — sales data from Q1",
  );
});

// ---------------------------------------------------------------------------
// Test 6 — Skip dismissal is persisted across page reloads
// ---------------------------------------------------------------------------
test("first-launch dismissed state persists across page navigation", async ({
  page,
}) => {
  // Dismiss first-launch screen — this writes helios_first_launch_dismissed=true
  // to localStorage (done by markFirstLaunchDismissed() inside FirstLaunchScreen)
  await page.getByRole("dialog").getByRole("button", { name: /Skip for now/ }).click();
  await expect(page.getByRole("dialog")).not.toBeVisible();

  // Reload the page. The seedLocalStorage addInitScript fires again on reload,
  // but its sessionStorage sentinel prevents it from touching localStorage again,
  // so helios_first_launch_dismissed=true survives.
  await page.reload();
  await page.waitForLoadState("domcontentloaded");

  // Allow React to remount — the Shell reads isFirstLaunchDismissed() synchronously
  // in useState initialiser, so by domcontentloaded it should already be decided.
  // Extra wait guards against slow CI environments.
  await page.waitForTimeout(1_500);

  // Dialog must not be present after reload
  const dialog = page.getByRole("dialog", { name: "Welcome to Helios" });
  await expect(dialog).not.toBeVisible();

  // Greeting must be visible in chat-pane instead
  const chatPane = page.locator('[data-testid="chat-pane"]');
  const greeting = chatPane.getByRole("heading", { level: 1 });
  await expect(greeting).toBeVisible();
  await expect(greeting).toHaveText(/Good (morning|afternoon|evening)\./);
});

// ---------------------------------------------------------------------------
// Deferred — requires full streaming + artifact pipeline
// ---------------------------------------------------------------------------
test.fixme(
  "sending a message produces an artifact in the right pane",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-01-ext): Wire this once the following are available:
     *   1. A mock streaming endpoint that the Vite proxy can intercept
     *      OR a window.__heliosStores shim (gated on import.meta.env.DEV)
     *      that lets tests drive useArtifactStore directly via page.evaluate()
     *   2. Composer send button fires correctly with the mocked invoke()
     *   3. artifact-store.setActiveArtifact() is triggered by the mock stream
     *
     * Sequence:
     *   - Skip first-launch screen
     *   - Click a chip to fill composer
     *   - Click "Send message" button
     *   - Wait for artifact pane to appear (role="region" aria-label="Artifact viewer")
     *   - Assert artifact content panel is visible
     *   - Assert FirstArtifactToast appears (role="status" aria-live="polite")
     */
  },
);

test.fixme(
  "FirstArtifactToast celebration fires exactly once on first artifact",
  async ({ page: _page }) => {
    /**
     * TODO (E2E-01-ext): Depends on E2E artifact pipeline above.
     * Verify:
     *   - Toast with role="status" and aria-label matching "Your first artifact..."
     *   - Toast auto-dismisses after ~6 seconds
     *   - On second artifact: toast does NOT appear (helios_first_artifact_celebrated=true)
     */
  },
);
