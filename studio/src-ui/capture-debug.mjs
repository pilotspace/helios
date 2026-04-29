import { chromium } from '@playwright/test';

const SCREENSHOTS_DIR = '/Users/tindang/workspaces/tind-repo/helios/tmp/screenshots';

async function capture() {
  const browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    colorScheme: 'dark',
  });

  await context.addInitScript(() => {
    const callbackRegistry = {};
    let callbackId = 0;

    window.__TAURI_INTERNALS__ = {
      transformCallback: (callback, once = false) => {
        const id = callbackId++;
        callbackRegistry[id] = { callback, once };
        return id;
      },
      invoke: async (cmd, args) => {
        if (cmd === 'send_message') {
          const chId = args?.channel;
          console.log('[MOCK] send_message called, channel ID:', chId, 'registry keys:', Object.keys(callbackRegistry));

          const sendEvent = (idx, msg) => {
            const entry = callbackRegistry[chId];
            if (entry) {
              console.log('[MOCK] Delivering event', idx, msg.event);
              entry.callback({ index: idx, message: msg });
            } else {
              console.error('[MOCK] No callback for channel', chId);
            }
          };

          let eventIdx = 0;
          setTimeout(() => sendEvent(eventIdx++, { event: 'phase_start', phase: 'act' }), 100);
          setTimeout(() => {
            sendEvent(eventIdx++, { event: 'token_chunk', text: 'Hello, ' });
            sendEvent(eventIdx++, { event: 'token_chunk', text: 'this is a test response.' });
            setTimeout(() => {
              sendEvent(eventIdx++, { event: 'assistant_message', message_id: 'msg-1', model: 'mock', input_tokens: 10, output_tokens: 20, cost_usd: 0.001 });
              sendEvent(eventIdx++, { event: 'phase_complete', success: true });
            }, 200);
          }, 200);

          return null;
        }
        if (cmd === 'health_check') return { status: 'ok', version: '0.1.0' };
        if (cmd === 'list_sessions') return [];
        if (cmd === 'create_session') return { id: 's1', title: 'New Chat', pinned: false, created_at: Date.now(), updated_at: Date.now(), project_id: null, parent_session_id: null };
        if (cmd === 'memory_list') return [];
        if (cmd === 'memory_get_settings') return { storage_enabled: true, incognito: false, storage_path: null, override_attempted: false, global_memory_enabled: true };
        if (cmd === 'mcp_list_servers') return [];
        if (cmd === 'get_agent_cost') return { inputTokens: 0, outputTokens: 0, costUsd: 0, steps: 0 };
        if (cmd === 'list_model_providers') return [];
        if (cmd === 'get_available_models') return [];
        if (cmd === 'check_for_updates') return { type: 'NoUpdate' };
        if (cmd === 'stop_session') return null;
        console.log('[MOCK] unhandled:', cmd);
        return null;
      },
      convertFileSrc: (path) => path,
    };

    localStorage.setItem('helios_first_launch_dismissed', 'true');
  });

  const page = await context.newPage();

  // Capture all console output
  page.on('console', msg => console.log(`[BROWSER ${msg.type()}]`, msg.text()));
  page.on('pageerror', err => console.error('[BROWSER ERROR]', err.message));

  await page.goto('http://localhost:1420');
  await page.waitForTimeout(2000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/debug-01-ready.png` });
  console.log('Ready');

  // Type and send
  const composer = page.locator('textarea').first();
  await composer.fill('Hello');
  await page.waitForTimeout(300);

  // Click send
  const sendBtn = page.locator('button').last();
  await sendBtn.click();
  console.log('Send clicked');

  await page.waitForTimeout(1000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/debug-02-after-send.png` });

  await page.waitForTimeout(3000);
  await page.screenshot({ path: `${SCREENSHOTS_DIR}/debug-03-after-wait.png` });

  await browser.close();
  console.log('Done');
}

capture().catch(console.error);
