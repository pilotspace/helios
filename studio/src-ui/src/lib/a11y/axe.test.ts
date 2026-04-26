/**
 * TDD RED tests for axe-core test harness scaffold (Plan 13-01 Task 1).
 *
 * Tests cover:
 *   1. checkA11y on a valid landmark fragment -> returns empty array (no throw)
 *   2. checkA11y on a button with no accessible name -> throws with violation message
 *
 * RED phase: tests fail until lib/a11y/axe.ts is implemented.
 * GREEN phase: all tests pass.
 *
 * Note on innerHTML: test-only code in jsdom. No user-supplied data. Safe for testing.
 */
import { describe, it, expect } from "vitest";

// ---------------------------------------------------------------------------
// Import the helper -- fails during RED because axe.ts doesn't exist yet
// ---------------------------------------------------------------------------
import { checkA11y } from "./axe";

function makeContainer(html: string): HTMLElement {
  const div = document.createElement("div");
  // Safe: test-only, static literal HTML strings only, no user input
  // eslint-disable-next-line no-unsanitized/property
  div.innerHTML = html;
  document.body.appendChild(div);
  return div;
}

function cleanup(el: HTMLElement) {
  el.remove();
}

describe("checkA11y", () => {
  it("returns empty array for a valid landmark fragment (no violations)", async () => {
    const container = makeContainer(`
      <div role="main">
        <nav aria-label="test navigation">
          <ul role="list">
            <li role="listitem">item</li>
          </ul>
        </nav>
      </div>
    `);

    let result: unknown;
    try {
      result = await checkA11y(container);
    } finally {
      cleanup(container);
    }

    expect(Array.isArray(result)).toBe(true);
    expect((result as unknown[]).length).toBe(0);
  });

  it("throws with violation description when a button has no accessible name", async () => {
    const container = makeContainer(`
      <div role="main">
        <button></button>
      </div>
    `);

    let thrownError: Error | null = null;
    try {
      await checkA11y(container);
    } catch (err) {
      thrownError = err as Error;
    } finally {
      cleanup(container);
    }

    expect(thrownError).not.toBeNull();
    expect(thrownError?.message).toMatch(/accessibility violation/i);
  });
});
