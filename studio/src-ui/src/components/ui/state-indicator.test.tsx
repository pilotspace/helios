/**
 * TDD RED tests for StateIndicator component (Plan 13-01 Task 1).
 *
 * Tests cover:
 *   - Each of the 8 state variants renders the correct icon
 *   - aria-label contains the capitalized state name
 *   - With description: aria-label="Connected: key connected"
 *   - Without description: aria-label="Connected"
 *   - Icon SVG has aria-hidden="true"
 *   - Size prop: sm=12px, md=16px, lg=20px
 *   - All state variants pass axe accessibility audit
 *
 * RED phase: tests fail until state-indicator.tsx is implemented.
 * GREEN phase: all tests pass.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen } from "@testing-library/react";
import { checkA11y } from "../../lib/a11y/axe";

// ---------------------------------------------------------------------------
// Mock matchMedia for useReducedMotion used inside StateIndicator
// ---------------------------------------------------------------------------
beforeEach(() => {
  vi.stubGlobal("matchMedia", vi.fn(() => ({
    matches: false,
    media: "(prefers-reduced-motion: reduce)",
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

// ---------------------------------------------------------------------------
// Import the component — fails during RED because file doesn't exist yet
// ---------------------------------------------------------------------------
import { StateIndicator } from "./state-indicator";

// ---------------------------------------------------------------------------
// State variants — icon data-testid is determined by aria-label on the SVG
// ---------------------------------------------------------------------------
const ALL_STATES = [
  "success",
  "warning",
  "error",
  "running",
  "disabled",
  "connected",
  "failed",
  "pending",
] as const;

describe("StateIndicator — aria-label", () => {
  it("renders aria-label='Success' for success state (no description)", () => {
    render(<StateIndicator state="success" />);
    expect(screen.getByRole("img", { name: "Success" })).toBeInTheDocument();
  });

  it("renders aria-label='Warning' for warning state (no description)", () => {
    render(<StateIndicator state="warning" />);
    expect(screen.getByRole("img", { name: "Warning" })).toBeInTheDocument();
  });

  it("renders aria-label='Error' for error state (no description)", () => {
    render(<StateIndicator state="error" />);
    expect(screen.getByRole("img", { name: "Error" })).toBeInTheDocument();
  });

  it("renders aria-label='Running' for running state (no description)", () => {
    render(<StateIndicator state="running" />);
    expect(screen.getByRole("img", { name: "Running" })).toBeInTheDocument();
  });

  it("renders aria-label='Disabled' for disabled state (no description)", () => {
    render(<StateIndicator state="disabled" />);
    expect(screen.getByRole("img", { name: "Disabled" })).toBeInTheDocument();
  });

  it("renders aria-label='Connected' for connected state (no description)", () => {
    render(<StateIndicator state="connected" />);
    expect(screen.getByRole("img", { name: "Connected" })).toBeInTheDocument();
  });

  it("renders aria-label='Failed' for failed state (no description)", () => {
    render(<StateIndicator state="failed" />);
    expect(screen.getByRole("img", { name: "Failed" })).toBeInTheDocument();
  });

  it("renders aria-label='Pending' for pending state (no description)", () => {
    render(<StateIndicator state="pending" />);
    expect(screen.getByRole("img", { name: "Pending" })).toBeInTheDocument();
  });

  it("renders aria-label='Connected: key connected' when description is provided", () => {
    render(<StateIndicator state="connected" description="key connected" />);
    expect(screen.getByRole("img", { name: "Connected: key connected" })).toBeInTheDocument();
  });

  it("renders aria-label='Success: operation complete' when description is provided", () => {
    render(<StateIndicator state="success" description="operation complete" />);
    expect(screen.getByRole("img", { name: "Success: operation complete" })).toBeInTheDocument();
  });
});

describe("StateIndicator — icon aria-hidden", () => {
  it("the SVG icon has aria-hidden='true' so screen readers skip the icon", () => {
    const { container } = render(<StateIndicator state="success" />);
    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    expect(svg?.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("StateIndicator — size prop", () => {
  it("sm size: renders icon at 12px", () => {
    const { container } = render(<StateIndicator state="success" size="sm" />);
    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    // Lucide icons accept size and render it as width/height attributes
    expect(svg?.getAttribute("width")).toBe("12");
    expect(svg?.getAttribute("height")).toBe("12");
  });

  it("md size (default): renders icon at 16px", () => {
    const { container } = render(<StateIndicator state="success" />);
    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    expect(svg?.getAttribute("width")).toBe("16");
    expect(svg?.getAttribute("height")).toBe("16");
  });

  it("lg size: renders icon at 20px", () => {
    const { container } = render(<StateIndicator state="success" size="lg" />);
    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    expect(svg?.getAttribute("width")).toBe("20");
    expect(svg?.getAttribute("height")).toBe("20");
  });
});

describe("StateIndicator — axe accessibility audit", () => {
  it.each(ALL_STATES)("state '%s' passes axe audit", async (state) => {
    const { container } = render(
      <div role="main">
        <StateIndicator state={state} />
      </div>
    );
    // checkA11y disables color-contrast rule (jsdom can't compute styles)
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});
