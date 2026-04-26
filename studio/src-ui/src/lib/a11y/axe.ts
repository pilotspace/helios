/**
 * axe-core test harness helper.
 *
 * Wraps axe-core's `run()` function to provide a simple throw-on-violation API
 * for use in Vitest/jsdom component tests.
 *
 * Usage:
 * ```ts
 * import { checkA11y } from "@/lib/a11y/axe";
 *
 * const { container } = render(<MyComponent />);
 * await checkA11y(container);
 * ```
 *
 * Note: the `color-contrast` rule is disabled because jsdom cannot compute
 * computed styles (no layout engine). This is an intentional deviation from
 * default axe-core behavior. Color contrast must be verified separately via
 * Playwright/real-browser integration tests or manual Stark/DevTools audit.
 */
import { run as axeRun, type Result } from "axe-core";

/**
 * Runs axe-core accessibility checks against a DOM container.
 *
 * Throws if any violations are found (excluding `color-contrast` which cannot
 * be checked in jsdom). Returns the (empty) violations array on success.
 *
 * @param container - The root DOM element to audit
 * @returns Promise resolving to an empty Result[] on success
 * @throws Error with violation details if axe finds issues
 */
export async function checkA11y(container: HTMLElement): Promise<Result[]> {
  const results = await axeRun(container, {
    rules: {
      // jsdom has no layout engine — computed styles always return empty strings,
      // causing color-contrast to report false positives on every element.
      "color-contrast": { enabled: false },
    },
  });

  if (results.violations.length > 0) {
    throw new Error(
      `axe found ${results.violations.length} accessibility violation(s):\n` +
        results.violations
          .map((v) => `  [${v.id}] ${v.description}`)
          .join("\n")
    );
  }

  return results.violations;
}
