/**
 * TDD tests for UpdaterToast component.
 *
 * RED phase: tests written against the UI-SPEC contract before any
 * implementation exists. All tests must fail on import error.
 *
 * Coverage per 13-02-PLAN Task 1:
 * - Renders heading "Update available"
 * - Renders version string "Helios 0.2.0 is ready to install."
 * - Renders "Install & Relaunch" button
 * - Renders "Later" button
 * - "Later" button calls onDismiss prop
 * - "Install & Relaunch" button calls onInstall prop
 * - Root element has role="status"
 * - Root element has aria-live="polite"
 * - aria-label contains "Update available: Helios 0.2.0"
 */
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { UpdaterToast } from "./UpdaterToast";

describe("UpdaterToast", () => {
  const defaultProps = {
    version: "0.2.0",
    onInstall: vi.fn(),
    onDismiss: vi.fn(),
  };

  it('renders heading "Update available"', () => {
    render(<UpdaterToast {...defaultProps} />);
    expect(
      screen.getByText("Update available"),
    ).toBeInTheDocument();
  });

  it('renders version string "Helios 0.2.0 is ready to install."', () => {
    render(<UpdaterToast {...defaultProps} />);
    expect(
      screen.getByText("Helios 0.2.0 is ready to install."),
    ).toBeInTheDocument();
  });

  it('renders "Install & Relaunch" button', () => {
    render(<UpdaterToast {...defaultProps} />);
    expect(
      screen.getByRole("button", { name: "Install & Relaunch" }),
    ).toBeInTheDocument();
  });

  it('renders "Later" button', () => {
    render(<UpdaterToast {...defaultProps} />);
    expect(
      screen.getByRole("button", { name: "Later" }),
    ).toBeInTheDocument();
  });

  it('"Later" button calls onDismiss prop', () => {
    const onDismiss = vi.fn();
    render(<UpdaterToast {...defaultProps} onDismiss={onDismiss} />);
    fireEvent.click(screen.getByRole("button", { name: "Later" }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it('"Install & Relaunch" button calls onInstall prop', () => {
    const onInstall = vi.fn();
    render(<UpdaterToast {...defaultProps} onInstall={onInstall} />);
    fireEvent.click(screen.getByRole("button", { name: "Install & Relaunch" }));
    expect(onInstall).toHaveBeenCalledTimes(1);
  });

  it('has role="status" on root element', () => {
    const { container } = render(<UpdaterToast {...defaultProps} />);
    const root = container.firstChild as HTMLElement;
    expect(root).toHaveAttribute("role", "status");
  });

  it('has aria-live="polite" on root element', () => {
    const { container } = render(<UpdaterToast {...defaultProps} />);
    const root = container.firstChild as HTMLElement;
    expect(root).toHaveAttribute("aria-live", "polite");
  });

  it('aria-label contains "Update available: Helios 0.2.0"', () => {
    const { container } = render(<UpdaterToast {...defaultProps} />);
    const root = container.firstChild as HTMLElement;
    expect(root).toHaveAttribute(
      "aria-label",
      "Update available: Helios 0.2.0",
    );
  });

  it("Escape key on root element calls onDismiss", () => {
    const onDismiss = vi.fn();
    const { container } = render(
      <UpdaterToast {...defaultProps} onDismiss={onDismiss} />,
    );
    const root = container.firstChild as HTMLElement;
    fireEvent.keyDown(root, { key: "Escape", code: "Escape" });
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
