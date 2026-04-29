#!/usr/bin/env node
/**
 * Captures screenshots of every major Helios Studio screen for visual audit.
 * Run: node screenshot-audit.mjs (requires Vite dev server on :1420)
 */
import { chromium } from "playwright";
import { mkdirSync } from "fs";

const OUT = "/tmp/helios-audit";
mkdirSync(OUT, { recursive: true });

const browser = await chromium.launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });

// Skip onboarding
await page.goto("http://localhost:1420");
await page.evaluate(() => {
  localStorage.setItem("helios_first_launch_dismissed", "true");
  // Add a mock provider so the app doesn't show empty state
  localStorage.setItem("helios-model-store", JSON.stringify({
    state: {
      providers: [{ id: "mock", name: "Anthropic", type: "anthropic", models: [{ id: "claude-sonnet-4-6", name: "Claude Sonnet 4.6", contextWindow: 200000 }] }],
      selectedModelId: "claude-sonnet-4-6",
      autoMode: false,
    },
    version: 0,
  }));
});
await page.reload();
await page.waitForTimeout(2000);

// 1. Main shell
await page.screenshot({ path: `${OUT}/01-shell.png`, fullPage: true });
console.log("✓ 01-shell.png");

// 2. Command palette (Cmd+K)
await page.keyboard.press("Meta+k");
await page.waitForTimeout(500);
await page.screenshot({ path: `${OUT}/02-command-palette.png` });
console.log("✓ 02-command-palette.png");
await page.keyboard.press("Escape");
await page.waitForTimeout(300);

// 3. Keyboard shortcut overlay (?)
await page.keyboard.press("?");
await page.waitForTimeout(500);
await page.screenshot({ path: `${OUT}/03-shortcuts.png` });
console.log("✓ 03-shortcuts.png");
await page.keyboard.press("Escape");
await page.waitForTimeout(300);

// 4. Try opening settings via clicking gear icon
const settingsBtn = await page.$('[aria-label="Settings"], [title="Settings"], button:has(svg)');
if (settingsBtn) {
  // Look for gear icon in sidebar
  const gearBtns = await page.$$('button');
  for (const btn of gearBtns) {
    const text = await btn.textContent();
    const label = await btn.getAttribute("aria-label");
    if (label?.includes("Settings") || label?.includes("settings") || text?.includes("Settings")) {
      await btn.click();
      await page.waitForTimeout(500);
      break;
    }
  }
}
await page.screenshot({ path: `${OUT}/04-settings-attempt.png` });
console.log("✓ 04-settings-attempt.png");

// 5. Focus the composer
const composer = await page.$('textarea, [role="textbox"], [contenteditable], .composer-input');
if (composer) {
  await composer.click();
  await page.waitForTimeout(300);
}
await page.screenshot({ path: `${OUT}/05-composer.png` });
console.log("✓ 05-composer.png");

// 6. Type / to trigger slash menu
if (composer) {
  await composer.type("/");
  await page.waitForTimeout(500);
}
await page.screenshot({ path: `${OUT}/06-slash-menu.png` });
console.log("✓ 06-slash-menu.png");

// 7. Clear and type @ for mention menu
if (composer) {
  await composer.press("Backspace");
  await composer.type("@");
  await page.waitForTimeout(500);
}
await page.screenshot({ path: `${OUT}/07-mention-menu.png` });
console.log("✓ 07-mention-menu.png");

// 8. Model picker (Cmd+P)
await page.keyboard.press("Escape");
await page.waitForTimeout(200);
await page.keyboard.press("Meta+p");
await page.waitForTimeout(500);
await page.screenshot({ path: `${OUT}/08-model-picker.png` });
console.log("✓ 08-model-picker.png");
await page.keyboard.press("Escape");

// 9. Sidebar detail
await page.screenshot({ path: `${OUT}/09-full-page.png`, fullPage: true });
console.log("✓ 09-full-page.png");

// 10. Check for first-launch screen (without skip)
await page.evaluate(() => {
  localStorage.removeItem("helios_first_launch_dismissed");
  localStorage.removeItem("helios-model-store");
});
await page.reload();
await page.waitForTimeout(2000);
await page.screenshot({ path: `${OUT}/10-first-launch.png` });
console.log("✓ 10-first-launch.png");

await browser.close();
console.log(`\nAll screenshots saved to ${OUT}/`);
