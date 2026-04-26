/**
 * Vitest global test setup.
 *
 * Runs once per worker before any test file.
 * 1. Patches localStorage: vitest's jsdom integration copies the window object
 *    via populateGlobal(), but the Storage proxy object loses its prototype methods.
 *    We replace global.localStorage with the real Storage from jsdom's own window.
 * 2. Extends vitest's expect with @testing-library/jest-dom matchers so that
 *    toBeInTheDocument, toHaveAttribute, etc. are available.
 */
import "@testing-library/jest-dom";

// Restore real jsdom localStorage (has proper setItem/getItem/etc.)
// The real Storage instance lives on the jsdom dom window, accessible via window.jsdom.window
if (typeof window !== "undefined" && typeof (window as unknown as { jsdom: { window: Window } }).jsdom !== "undefined") {
  const jsdomWindow = (window as unknown as { jsdom: { window: Window & typeof globalThis } }).jsdom.window;
  Object.defineProperty(window, "localStorage", {
    value: jsdomWindow.localStorage,
    writable: true,
    configurable: true,
  });
  Object.defineProperty(window, "sessionStorage", {
    value: jsdomWindow.sessionStorage,
    writable: true,
    configurable: true,
  });
}
