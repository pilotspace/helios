/**
 * Tauri IPC mock utilities for Playwright E2E tests.
 *
 * Tauri 2 wires its IPC through window.__TAURI_INTERNALS__ (not window.__TAURI__).
 * When the app runs inside a Playwright browser (not inside a Tauri WebView),
 * that object is absent — any call to `invoke()` from @tauri-apps/api/core
 * will throw immediately.
 *
 * This module provides:
 *   - buildTauriInternals()  — generates the script string injected by addInitScript()
 *   - MockIpcMap             — type-safe map of command → resolver function
 *   - DEFAULT_RESPONSES      — sane defaults that cover all commands Shell calls on mount
 *
 * Usage in a test file:
 *
 *   import { injectTauriMock, DEFAULT_RESPONSES } from "./helpers/tauri-mock";
 *
 *   test.beforeEach(async ({ page }) => {
 *     await injectTauriMock(page, DEFAULT_RESPONSES);
 *   });
 *
 * Per Tauri 2 source, the minimal shape `invoke` reads is:
 *   window.__TAURI_INTERNALS__.invoke(cmd, args, options) => Promise<unknown>
 *   window.__TAURI_INTERNALS__.transformCallback(cb, once) => number
 *   window.__TAURI_INTERNALS__.metadata  — object (version info, not critical for mocks)
 */
import type { Page } from "@playwright/test";

/** Map of Tauri command name → response factory. */
export type MockIpcMap = Record<string, (args?: unknown) => unknown>;

/**
 * Default IPC responses for commands Shell.tsx calls automatically on mount.
 *
 * Shell calls:
 *   - check_for_updates  (SHL-07, 2s delayed)
 *
 * ChatPane / Composer may call others lazily; add them here as tests grow.
 */
export const DEFAULT_RESPONSES: MockIpcMap = {
  check_for_updates: () => ({ kind: "UpToDate" }),
  get_session_list: () => [],
  get_agent_status: () => ({ status: "idle" }),
};

/**
 * Serialise the mock map into a JSON-safe structure that can cross the
 * addInitScript boundary (functions cannot be serialised; responses are
 * eagerly evaluated here and stored as plain values).
 */
function serialiseResponses(map: MockIpcMap): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [cmd, fn] of Object.entries(map)) {
    out[cmd] = fn();
  }
  return out;
}

/**
 * Inject the __TAURI_INTERNALS__ stub into the page before the app loads.
 *
 * Must be called before page.goto() — use in test.beforeEach or test setup.
 * Uses addInitScript so the stub is present from the very first JS execution
 * on every navigation.
 */
export async function injectTauriMock(
  page: Page,
  responses: MockIpcMap = DEFAULT_RESPONSES,
): Promise<void> {
  const serialised = serialiseResponses(responses);

  await page.addInitScript((responseMap: Record<string, unknown>) => {
    // Build the __TAURI_INTERNALS__ object that @tauri-apps/api/core reads.
    // transformCallback is used for event listeners; stub returns 0 (ignored in mocks).
    (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"] = {
      invoke(cmd: string): Promise<unknown> {
        const response = responseMap[cmd];
        if (response !== undefined) {
          return Promise.resolve(response);
        }
        // Unknown command: resolve with null rather than reject, so the app
        // degrades gracefully instead of showing unhandled promise rejection UI.
        console.warn(`[tauri-mock] Unknown IPC command: ${cmd}`);
        return Promise.resolve(null);
      },
      transformCallback(
        _callback: unknown,
        _once: boolean,
      ): number {
        return 0;
      },
      metadata: {
        version: "0.0.0-e2e-mock",
      },
    };
  }, serialised);
}

/**
 * Seed specific localStorage keys before the page loads.
 *
 * Playwright gives each test its own fresh BrowserContext (and therefore fresh
 * localStorage), so there is no need to clear keys from a prior test run.
 * This function only sets the keys you explicitly request.
 *
 * addInitScript runs on every navigation including page.reload(). To avoid
 * stomping state that a test intentionally wrote (e.g. test 6 which writes
 * helios_first_launch_dismissed by clicking Skip then reloads), the script
 * gates each write on a sessionStorage sentinel: keys are only written once
 * per browser context lifetime, not on every reload.
 *
 * @param dismissFirstLaunch  When true, seeds helios_first_launch_dismissed=true
 *                            so the greeting + chips are visible on first load.
 *                            When false (default), nothing is written, so the
 *                            first-launch screen shows on a fresh context.
 */
export async function seedLocalStorage(
  page: Page,
  {
    dismissFirstLaunch = false,
  }: { dismissFirstLaunch?: boolean } = {},
): Promise<void> {
  await page.addInitScript(({ dismissFirstLaunch }: { dismissFirstLaunch: boolean }) => {
    // Guard: only seed on the first navigation, not on subsequent reloads.
    // This lets tests that write localStorage (e.g. by clicking Skip) then
    // reload the page see their own written state rather than having it
    // overwritten by the init script.
    const SEED_SENTINEL = "__helios_e2e_seeded";
    if (sessionStorage.getItem(SEED_SENTINEL) === "true") return;
    sessionStorage.setItem(SEED_SENTINEL, "true");

    if (dismissFirstLaunch) {
      localStorage.setItem("helios_first_launch_dismissed", "true");
    }
  }, { dismissFirstLaunch });
}
