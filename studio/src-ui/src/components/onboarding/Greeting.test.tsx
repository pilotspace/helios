/**
 * RED-phase tests for Greeting component.
 *
 * Tests:
 * - Renders time-appropriate greeting text based on mocked hour
 * - role="heading" with aria-level="1" for accessibility
 * - Fraunces font class applied (display typography)
 */
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, cleanup } from "@testing-library/react";
import { Greeting } from "./Greeting";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/**
 * Set the fake system time so new Date().getHours() returns the given hour.
 * Uses vi.useFakeTimers + setSystemTime — the correct pattern for Vitest.
 */
function mockHour(hour: number) {
  const now = new Date();
  now.setHours(hour, 0, 0, 0);
  vi.useFakeTimers();
  vi.setSystemTime(now);
}

describe("Greeting", () => {
  it("renders 'Good morning' when hour is 8", () => {
    mockHour(8);
    render(<Greeting />);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
      /Good morning/i,
    );
  });

  it("renders 'Good afternoon' when hour is 14", () => {
    mockHour(14);
    render(<Greeting />);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
      /Good afternoon/i,
    );
  });

  it("renders 'Good evening' when hour is 20", () => {
    mockHour(20);
    render(<Greeting />);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(
      /Good evening/i,
    );
  });

  it("has role='heading' and aria-level='1'", () => {
    mockHour(10);
    render(<Greeting />);
    const heading = screen.getByRole("heading", { level: 1 });
    expect(heading).toBeInTheDocument();
    expect(heading).toHaveAttribute("aria-level", "1");
  });

  it("applies font class containing 'fraunces' (display typography)", () => {
    mockHour(10);
    render(<Greeting />);
    // Also acceptable: inline style with font-family containing Fraunces
    const headingEl = screen.getByRole("heading", { level: 1 });
    const style = headingEl.getAttribute("style") ?? "";
    const className = headingEl.className ?? "";
    expect(
      style.toLowerCase().includes("fraunces") ||
        className.toLowerCase().includes("fraunces"),
    ).toBe(true);
  });
});
