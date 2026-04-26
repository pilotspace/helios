/**
 * RED-phase tests for ContextualTip component.
 *
 * Tests:
 * - Renders tip body copy text
 * - Has role="tooltip" on root
 * - Has id="tooltip-tip-slash-menu" for tip-slash-menu variant
 * - Has "Got it" dismiss button
 * - "Got it" button calls onDismiss
 * - Pressing Escape triggers onDismiss
 * - Dismiss button has aria-label="Dismiss this tip forever"
 *
 * Note: checkA11y (jest-axe/vitest-axe) is skipped — not installed in this
 * project. Manual ARIA checks below cover the accessibility contract.
 */
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, fireEvent, cleanup } from "@testing-library/react";
import { ContextualTip } from "./ContextualTip";

afterEach(() => {
  cleanup();
});

const TIP_COPY = "Type / to access commands like /plan, /remember, and /diff.";

describe("ContextualTip", () => {
  it("renders tip body copy text", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    expect(screen.getByText(TIP_COPY)).toBeInTheDocument();
  });

  it("has role='tooltip' on root element", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    expect(screen.getByRole("tooltip")).toBeInTheDocument();
  });

  it("has id='tooltip-tip-slash-menu' for tip-slash-menu variant", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip).toHaveAttribute("id", "tooltip-tip-slash-menu");
  });

  it("has id='tooltip-tip-at-mention' for tip-at-mention variant", () => {
    render(
      <ContextualTip
        id="tip-at-mention"
        body="Use @ to attach files."
        onDismiss={vi.fn()}
      />,
    );
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip).toHaveAttribute("id", "tooltip-tip-at-mention");
  });

  it("renders 'Got it' dismiss button", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    expect(screen.getByText("Got it")).toBeInTheDocument();
  });

  it("dismiss button has aria-label='Dismiss this tip forever'", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    const btn = screen.getByRole("button", { name: "Dismiss this tip forever" });
    expect(btn).toBeInTheDocument();
  });

  it("clicking 'Got it' button calls onDismiss", () => {
    const mockDismiss = vi.fn();
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={mockDismiss}
      />,
    );
    const btn = screen.getByRole("button", { name: "Dismiss this tip forever" });
    fireEvent.click(btn);
    expect(mockDismiss).toHaveBeenCalledOnce();
  });

  it("pressing Escape on the tooltip triggers onDismiss", () => {
    const mockDismiss = vi.fn();
    render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={mockDismiss}
      />,
    );
    const tooltip = screen.getByRole("tooltip");
    fireEvent.keyDown(tooltip, { key: "Escape" });
    expect(mockDismiss).toHaveBeenCalledOnce();
  });

  it("renders optional title when provided", () => {
    render(
      <ContextualTip
        id="tip-slash-menu"
        title="Slash commands"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    expect(screen.getByText("Slash commands")).toBeInTheDocument();
  });

  it("does not render title element when title prop is not provided", () => {
    const { container } = render(
      <ContextualTip
        id="tip-slash-menu"
        body={TIP_COPY}
        onDismiss={vi.fn()}
      />,
    );
    // Should not have any tip-title element
    expect(container.querySelector(".tip-title")).toBeNull();
  });
});
