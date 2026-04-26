/**
 * RED-phase tests for FirstArtifactToast component.
 *
 * Tests:
 * - Renders heading "Your first artifact!"
 * - Renders body text "Export it or keep chatting to refine it."
 * - Has role="status" and aria-live="polite"
 * - Has aria-label containing "Your first artifact"
 * - Contains an aria-hidden svg (CheckCircle icon)
 * - Share button is disabled
 * - onDismiss called when "×" close button clicked
 */
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, fireEvent, cleanup } from "@testing-library/react";
import { FirstArtifactToast } from "./FirstArtifactToast";

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe("FirstArtifactToast", () => {
  it("renders heading 'Your first artifact!'", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    expect(screen.getByText("Your first artifact!")).toBeInTheDocument();
  });

  it("renders body text about exporting", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    expect(
      screen.getByText(/Export it or keep chatting to refine it/i),
    ).toBeInTheDocument();
  });

  it("has role='status'", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    expect(screen.getByRole("status")).toBeInTheDocument();
  });

  it("has aria-live='polite'", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    const status = screen.getByRole("status");
    expect(status).toHaveAttribute("aria-live", "polite");
  });

  it("has aria-label containing 'Your first artifact'", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    const status = screen.getByRole("status");
    expect(status.getAttribute("aria-label")).toMatch(/Your first artifact/i);
  });

  it("contains an aria-hidden svg (CheckCircle icon)", () => {
    const { container } = render(<FirstArtifactToast onDismiss={vi.fn()} />);
    const svg = container.querySelector('svg[aria-hidden="true"]');
    expect(svg).toBeTruthy();
  });

  it("Share button is disabled", () => {
    render(<FirstArtifactToast onDismiss={vi.fn()} />);
    const shareButton = screen.getByRole("button", { name: /share/i });
    expect(shareButton).toBeDisabled();
  });

  it("calls onDismiss when close button is clicked", () => {
    const mockDismiss = vi.fn();
    render(<FirstArtifactToast onDismiss={mockDismiss} />);
    const closeButton = screen.getByRole("button", { name: /close|dismiss|×/i });
    fireEvent.click(closeButton);
    expect(mockDismiss).toHaveBeenCalledOnce();
  });
});
