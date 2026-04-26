/**
 * Playwright E2E configuration for Helios Studio WebView layer.
 *
 * Strategy: tests run against the Vite dev server (port 1420), which serves
 * the exact same HTML/JS/CSS that Tauri loads in its WebView. Tauri IPC
 * (window.__TAURI_INTERNALS__) is injected via addInitScript before each
 * test, so components that call `invoke()` get deterministic mock responses
 * instead of crashing on the missing native bridge.
 *
 * Run: pnpm exec playwright test
 * Run single file: pnpm exec playwright test e2e/e2e-01-first-launch.e2e.ts
 * UI mode: pnpm exec playwright test --ui
 *
 * Tests are named *.e2e.ts (not *.spec.ts) so vitest's default glob does
 * not accidentally pick them up. The vitest exclude list in vite.config.ts
 * provides a second safety net.
 */
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "./e2e",
  testMatch: "**/*.e2e.ts",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: process.env.CI ? 1 : undefined,
  reporter: "list",

  use: {
    baseURL: "http://localhost:1420",
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },

  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],

  /**
   * Start the Vite dev server before running tests.
   * reuseExistingServer lets developers keep `pnpm dev` running in a
   * terminal and skip the cold-start wait during test iteration.
   */
  webServer: {
    command: "pnpm dev",
    port: 1420,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
