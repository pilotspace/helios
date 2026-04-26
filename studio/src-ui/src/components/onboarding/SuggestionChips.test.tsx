/**
 * RED-phase tests for SuggestionChips component.
 *
 * Tests:
 * - Renders 4 chips with correct text content
 * - Each chip has role="button"
 * - First chip aria-label="Suggestion: Build an interactive dashboard for…"
 * - BarChart2 icon present (aria-hidden svg) in first chip
 * - Clicking first chip calls onChipClick with chip text
 * - All 4 chips are keyboard-focusable (tabIndex=0)
 *
 * Note: checkA11y (jest-axe/vitest-axe) is skipped — not installed in this
 * project. Manual ARIA checks below cover the accessibility contract.
 */
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, fireEvent, cleanup } from "@testing-library/react";
import { SuggestionChips } from "./SuggestionChips";

afterEach(() => {
  cleanup();
});

const CHIP_TEXTS = [
  "Build an interactive dashboard for…",
  "Design a landing page for…",
  "Analyze this CSV with Python",
  "Write an explainer with charts",
];

describe("SuggestionChips", () => {
  it("renders 4 chips", () => {
    render(<SuggestionChips onChipClick={vi.fn()} />);
    // Each chip has role="button"
    const buttons = screen.getAllByRole("button");
    expect(buttons).toHaveLength(4);
  });

  it("renders correct text on all 4 chips", () => {
    render(<SuggestionChips onChipClick={vi.fn()} />);
    for (const text of CHIP_TEXTS) {
      expect(screen.getByText(text)).toBeInTheDocument();
    }
  });

  it("first chip has aria-label 'Suggestion: Build an interactive dashboard for…'", () => {
    render(<SuggestionChips onChipClick={vi.fn()} />);
    expect(
      screen.getByRole("button", {
        name: "Suggestion: Build an interactive dashboard for…",
      }),
    ).toBeInTheDocument();
  });

  it("all chips have role='button'", () => {
    render(<SuggestionChips onChipClick={vi.fn()} />);
    const buttons = screen.getAllByRole("button");
    expect(buttons).toHaveLength(4);
    for (const btn of buttons) {
      expect(btn).toHaveAttribute("role", "button");
    }
  });

  it("all chips are keyboard-focusable (tabIndex=0)", () => {
    render(<SuggestionChips onChipClick={vi.fn()} />);
    const buttons = screen.getAllByRole("button");
    for (const btn of buttons) {
      expect(btn).toHaveAttribute("tabindex", "0");
    }
  });

  it("clicking first chip calls onChipClick with the chip text", () => {
    const mockOnChipClick = vi.fn();
    render(<SuggestionChips onChipClick={mockOnChipClick} />);
    const firstChip = screen.getByRole("button", {
      name: "Suggestion: Build an interactive dashboard for…",
    });
    fireEvent.click(firstChip);
    expect(mockOnChipClick).toHaveBeenCalledOnce();
    expect(mockOnChipClick).toHaveBeenCalledWith(
      "Build an interactive dashboard for…",
    );
  });

  it("first chip contains an aria-hidden svg (BarChart2 icon)", () => {
    const { container } = render(<SuggestionChips onChipClick={vi.fn()} />);
    const buttons = container.querySelectorAll('[role="button"]');
    const firstButton = buttons[0];
    expect(firstButton).toBeTruthy();
    const svg = firstButton?.querySelector('svg[aria-hidden="true"]');
    expect(svg).toBeTruthy();
  });
});
