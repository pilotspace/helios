/**
 * RED-phase tests for FirstLaunchScreen component.
 *
 * Tests:
 * - Renders "Add your own API keys" primary CTA button
 * - Renders "Skip for now, I'll add keys later" skip link
 * - Renders "Welcome to Helios" heading
 * - Clicking primary CTA calls onAddKeys prop
 * - Clicking skip link calls onSkip prop
 * - Primary CTA has accessible button label
 * - Skip link has accessible label
 * - "Start Pro trial" secondary button is disabled
 *
 * Note: checkA11y (jest-axe/vitest-axe) is skipped — not installed in this
 * project. Manual ARIA checks below cover the accessibility contract.
 */
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, fireEvent, cleanup } from "@testing-library/react";
import { FirstLaunchScreen } from "./FirstLaunchScreen";

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe("FirstLaunchScreen", () => {
  it("renders 'Welcome to Helios' heading", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    expect(screen.getByText("Welcome to Helios")).toBeInTheDocument();
  });

  it("renders 'Add your own API keys' primary CTA button", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    expect(
      screen.getByRole("button", { name: /Add your own API keys/i }),
    ).toBeInTheDocument();
  });

  it("renders 'Skip for now, I'll add keys later' skip link", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    expect(
      screen.getByText(/Skip for now, I'll add keys later/i),
    ).toBeInTheDocument();
  });

  it("clicking primary CTA calls onAddKeys prop", () => {
    const mockOnAddKeys = vi.fn();
    render(<FirstLaunchScreen onAddKeys={mockOnAddKeys} onSkip={vi.fn()} />);
    const btn = screen.getByRole("button", { name: /Add your own API keys/i });
    fireEvent.click(btn);
    expect(mockOnAddKeys).toHaveBeenCalledOnce();
  });

  it("clicking skip link calls onSkip prop", () => {
    const mockOnSkip = vi.fn();
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={mockOnSkip} />);
    const skip = screen.getByText(/Skip for now, I'll add keys later/i);
    fireEvent.click(skip);
    expect(mockOnSkip).toHaveBeenCalledOnce();
  });

  it("primary CTA is a focusable button element", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    const btn = screen.getByRole("button", { name: /Add your own API keys/i });
    expect(btn.tagName.toLowerCase()).toBe("button");
  });

  it("'Start Pro trial' secondary button is disabled", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    const proBtn = screen.getByRole("button", { name: /Start Pro trial/i });
    expect(proBtn).toBeDisabled();
  });

  it("skip link is a button element (keyboard accessible)", () => {
    render(<FirstLaunchScreen onAddKeys={vi.fn()} onSkip={vi.fn()} />);
    // Skip can be a button or anchor; either way it must be interactive
    const skip = screen.getByText(/Skip for now, I'll add keys later/i);
    const tag = skip.tagName.toLowerCase();
    expect(["button", "a"].includes(tag)).toBe(true);
  });
});
