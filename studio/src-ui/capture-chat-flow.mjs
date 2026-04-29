import { chromium } from '@playwright/test';

const SCREENSHOTS_DIR = '/Users/tindang/workspaces/tind-repo/helios/tmp/screenshots';
let stepNum = 10;

function step(name) {
  const num = stepNum++;
  return `${SCREENSHOTS_DIR}/${String(num).padStart(2, '0')}-${name}.png`;
}

async function capture() {
  const browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    colorScheme: 'dark',
  });

  // Mock Tauri IPC with realistic responses
  await context.addInitScript(() => {
    const sessions = [];
    const messages = {};
    let streamCallback = null;

    // Callback registry for Channel support
    const callbackRegistry = {};
    let callbackId = 0;

    window.__TAURI_INTERNALS__ = {
      transformCallback: (callback, once = false) => {
        const id = callbackId++;
        callbackRegistry[id] = { callback, once };
        return id;
      },
      invoke: async (cmd, args) => {
        console.log('[IPC]', cmd, JSON.stringify(args).slice(0, 200));

        switch (cmd) {
          case 'health_check':
            return { status: 'ok', version: '0.1.0-alpha' };
          case 'list_sessions':
            return sessions;
          case 'create_session': {
            const s = {
              id: `session-${Date.now()}`,
              title: 'New Chat',
              pinned: false,
              created_at: Date.now(),
              updated_at: Date.now(),
              project_id: null,
              parent_session_id: null,
            };
            sessions.push(s);
            return s;
          }
          case 'send_message': {
            // Channel arg is the numeric callback ID from transformCallback
            const chId = args?.channel;
            const sendEvent = (idx, msg) => {
              const entry = callbackRegistry[chId];
              if (entry) entry.callback({ index: idx, message: msg });
            };

            let eventIdx = 0;
            setTimeout(() => sendEvent(eventIdx++, { event: 'phase_start', phase: 'act' }), 100);

            const responseText = "Here's a simple pricing page with 3 tiers using Tailwind CSS:\n\n```tsx\nexport function PricingPage() {\n  return (\n    <div className=\"grid grid-cols-3 gap-8 p-12\">\n      <div className=\"border rounded-xl p-6\">\n        <h3>Starter</h3>\n        <p className=\"text-3xl font-bold\">$9/mo</p>\n      </div>\n      <div className=\"border-2 border-blue-500 rounded-xl p-6\">\n        <h3>Pro</h3>\n        <p className=\"text-3xl font-bold\">$29/mo</p>\n      </div>\n      <div className=\"border rounded-xl p-6\">\n        <h3>Enterprise</h3>\n        <p className=\"text-3xl font-bold\">$99/mo</p>\n      </div>\n    </div>\n  );\n}\n```\n\nThis creates three equal columns with:\n- **Starter** at $9/mo — basic tier\n- **Pro** at $29/mo — highlighted with blue border\n- **Enterprise** at $99/mo — premium tier";

            const words = responseText.split(' ');
            let i = 0;
            const streamWords = () => {
              if (i < words.length) {
                const chunk = words[i] + (i < words.length - 1 ? ' ' : '');
                sendEvent(eventIdx++, { event: 'token_chunk', text: chunk });
                i++;
                setTimeout(streamWords, 20);
              } else {
                sendEvent(eventIdx++, {
                  event: 'assistant_message',
                  message_id: `msg-${Date.now()}`,
                  model: 'claude-sonnet-4-6',
                  input_tokens: 42,
                  output_tokens: 187,
                  cost_usd: 0.0023,
                });
                sendEvent(eventIdx++, { event: 'phase_complete', success: true });
              }
            };
            setTimeout(streamWords, 200);

            return null;
          }
          case 'stop_session':
            return null;
          case 'resume_session':
            return { messages: messages[args?.sessionId] ?? [] };
          case 'memory_list':
            return [];
          case 'memory_get_settings':
            return { storage_enabled: true, incognito: false, storage_path: null, override_attempted: false, global_memory_enabled: true };
          case 'memory_update_settings':
            return null;
          case 'mcp_list_servers':
            return [];
          case 'get_agent_cost':
            return { inputTokens: 0, outputTokens: 0, costUsd: 0, steps: 0 };
          case 'list_model_providers':
            return [
              { id: 'anthropic', name: 'Anthropic', provider: 'Anthropic', kind: 'cloud', status: 'active', has_key: true, endpoint: null, models: [
                { id: 'claude-sonnet-4-6', name: 'Claude Sonnet 4.6', cost_tier: 'medium' },
                { id: 'claude-opus-4-7', name: 'Claude Opus 4.7', cost_tier: 'heavy' },
              ]},
            ];
          case 'get_available_models':
            return [
              { id: 'claude-sonnet-4-6', name: 'Claude Sonnet 4.6', provider: 'Anthropic', cost_tier: 'medium' },
            ];
          case 'set_spend_cap':
            return null;
          case 'session_export':
            return { content: '# Exported session\n\nHello world', filename_hint: 'chat.md', mime_type: 'text/markdown' };
          case 'check_for_updates':
            return { type: 'NoUpdate' };
          default:
            console.log('[IPC] unhandled:', cmd);
            return null;
        }
      },
      convertFileSrc: (path) => path,
    };

    // Dismiss first launch — must match FIRST_LAUNCH_KEY in onboarding.ts
    localStorage.setItem('helios_first_launch_dismissed', 'true');
  });

  const page = await context.newPage();

  // Navigate to app
  await page.goto('http://localhost:1420');
  await page.waitForTimeout(2000);
  await page.screenshot({ path: step('main-app-ready'), fullPage: true });
  console.log('Main app ready');

  // Click a suggestion chip
  const chip = page.getByRole('button', { name: /Build an interactive/ });
  if (await chip.isVisible()) {
    await chip.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('chip-clicked-prefill'), fullPage: true });
    console.log('Chip clicked, composer pre-filled');
  }

  // Clear and type a custom message
  const composer = page.locator('textarea').first();
  if (await composer.isVisible()) {
    await composer.fill('Build me a pricing page with 3 tiers using Tailwind');
    await page.waitForTimeout(300);
    await page.screenshot({ path: step('typed-message'), fullPage: true });
    console.log('Message typed');
  }

  // Click send button
  const sendBtn = page.locator('button[aria-label="Send message"], button:has(svg)').last();
  await sendBtn.click();
  await page.waitForTimeout(500);
  await page.screenshot({ path: step('message-sent-streaming'), fullPage: true });
  console.log('Message sent, streaming started');

  // Wait for streaming to complete
  await page.waitForTimeout(4000);
  await page.screenshot({ path: step('response-complete'), fullPage: true });
  console.log('Response complete');

  // Check sidebar for new session
  await page.waitForTimeout(500);
  await page.screenshot({ path: step('sidebar-with-session'), fullPage: true });
  console.log('Sidebar with session');

  // Open settings (Cmd+,)
  await page.keyboard.press('Meta+,');
  await page.waitForTimeout(800);
  await page.screenshot({ path: step('settings-open'), fullPage: true });
  console.log('Settings open');

  // Navigate to API Keys section
  const apiKeysNav = page.getByText('API Keys', { exact: true });
  if (await apiKeysNav.isVisible()) {
    await apiKeysNav.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('settings-api-keys'), fullPage: true });
    console.log('API Keys section');
  }

  // Navigate to Spend Cap
  const spendCapNav = page.getByText('Spend Cap', { exact: true });
  if (await spendCapNav.isVisible()) {
    await spendCapNav.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('settings-spend-cap'), fullPage: true });
    console.log('Spend Cap section');
  }

  // Navigate to Export Data
  const exportNav = page.getByText('Export Data', { exact: true });
  if (await exportNav.isVisible()) {
    await exportNav.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('settings-export'), fullPage: true });
    console.log('Export Data section');
  }

  // Navigate to Memory
  const memoryNav = page.getByText('Project Memory', { exact: true });
  if (await memoryNav.isVisible()) {
    await memoryNav.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('settings-memory'), fullPage: true });
    console.log('Memory section');
  }

  // Navigate to Global Memory
  const globalMemNav = page.getByText('Global Memory', { exact: true });
  if (await globalMemNav.isVisible()) {
    await globalMemNav.click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: step('settings-global-memory'), fullPage: true });
    console.log('Global Memory section');
  }

  // Close settings
  await page.keyboard.press('Escape');
  await page.waitForTimeout(500);

  // Open command palette
  await page.keyboard.press('Meta+k');
  await page.waitForTimeout(800);
  await page.screenshot({ path: step('command-palette'), fullPage: true });
  console.log('Command palette');

  await browser.close();
  console.log('Done! All screenshots saved.');
}

capture().catch(console.error);
