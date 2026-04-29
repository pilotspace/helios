import { chromium } from '@playwright/test';

const SCREENSHOTS_DIR = '/Users/tindang/workspaces/tind-repo/helios/tmp/screenshots';

async function capture() {
  const browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    colorScheme: 'dark',
  });

  // Mock Tauri IPC
  await context.addInitScript(() => {
    window.__TAURI_INTERNALS__ = {
      invoke: async (cmd, args) => {
        const mocks = {
          health_check: { status: 'ok', version: '0.1.0-alpha' },
          list_sessions: [
            { id: 's1', title: 'Build a pricing page', pinned: false, createdAt: Date.now() - 3600000, updatedAt: Date.now() - 1800000, projectId: null, parentSessionId: null },
            { id: 's2', title: 'Draft Q2 analysis', pinned: true, createdAt: Date.now() - 86400000, updatedAt: Date.now() - 7200000, projectId: null, parentSessionId: null },
            { id: 's3', title: 'React component refactor', pinned: false, createdAt: Date.now() - 172800000, updatedAt: Date.now() - 86400000, projectId: null, parentSessionId: null },
          ],
          create_session: { id: 'new-1', title: 'New Chat', pinned: false, createdAt: Date.now(), updatedAt: Date.now(), projectId: null, parentSessionId: null },
          memory_list: [],
          memory_get_settings: { storage_enabled: true, incognito: false, storage_path: null, override_attempted: false },
          mcp_list_servers: [],
          get_agent_cost: { inputTokens: 0, outputTokens: 0, costUsd: 0, steps: 0 },
          list_model_providers: [],
          get_available_models: [],
        };
        return mocks[cmd] ?? null;
      },
      convertFileSrc: (path) => path,
    };
    // Mark first launch as dismissed for main app screenshots
    if (!window.__FIRST_LAUNCH_DONE__) {
      // Don't dismiss on first load - we want to see the first launch screen
    }
  });

  const page = await context.newPage();

  // 1. First launch screen
  await page.goto('http://localhost:1420');
  await page.waitForTimeout(2000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/01-first-launch.png`, fullPage: true });
  console.log('01-first-launch.png captured');

  // 2. Click "Skip for now" to get to main app
  const skipButton = page.getByText('Skip for now');
  if (await skipButton.isVisible()) {
    await skipButton.click();
    await page.waitForTimeout(1500);
  }
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/02-main-app-empty.png`, fullPage: true });
  console.log('02-main-app-empty.png captured');

  // 3. Try to open Settings (Cmd+,)
  await page.keyboard.press('Meta+,');
  await page.waitForTimeout(1000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/03-settings-panel.png`, fullPage: true });
  console.log('03-settings-panel.png captured');

  // Close settings
  await page.keyboard.press('Escape');
  await page.waitForTimeout(500);

  // 4. Try Command Palette (Cmd+K)
  await page.keyboard.press('Meta+k');
  await page.waitForTimeout(1000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/04-command-palette.png`, fullPage: true });
  console.log('04-command-palette.png captured');

  // Close palette
  await page.keyboard.press('Escape');
  await page.waitForTimeout(500);

  // 5. Type in composer
  const composer = page.locator('textarea, [contenteditable="true"], input[type="text"]').first();
  if (await composer.isVisible()) {
    await composer.click();
    await composer.fill('Build me a pricing page with 3 tiers');
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${SCREENSHOTS_DIR}/05-composer-with-text.png`, fullPage: true });
    console.log('05-composer-with-text.png captured');
  }

  // 6. Try shortcuts overlay (?)
  await page.keyboard.press('?');
  await page.waitForTimeout(1000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/06-shortcuts-overlay.png`, fullPage: true });
  console.log('06-shortcuts-overlay.png captured');

  await browser.close();
  console.log('Done! All screenshots saved to', SCREENSHOTS_DIR);
}

capture().catch(console.error);
