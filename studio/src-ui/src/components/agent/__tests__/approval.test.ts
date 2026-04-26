/**
 * TDD RED gate tests for Permission Cascade UI (AGT-11 / 10-10).
 *
 * Tests exercise pure helper functions extracted from components:
 * - `resolveApproval(requestId, decision, submitApprovalFn)` from ApprovalCard
 * - `formatCountdown(deadlineAt, now)` from CriticalApprovalModal
 * - `routeApprovalTier(tier)` from ApprovalRenderer
 *
 * No React DOM, no @testing-library/react. Pure function tests only.
 * Pattern matches the existing agent-store.test.ts pattern.
 */

import { describe, it, expect, vi } from "vitest";

// ---------------------------------------------------------------------------
// ApprovalCard: resolveApproval pure helper (Task 1)
// ---------------------------------------------------------------------------

// Import the pure helper — will fail until ApprovalCard.tsx is created.
import { resolveApproval } from "../ApprovalCard";

describe("resolveApproval pure helper (Task 1 — AGT-11)", () => {
  it("Test 1: passes requestId and 'allow-session' decision through to submitApprovalFn", async () => {
    const mockSubmit = vi.fn().mockResolvedValue(undefined);
    await resolveApproval("req-001", "allow-session", mockSubmit);
    expect(mockSubmit).toHaveBeenCalledWith("req-001", "allow-session");
  });

  it("Test 2: passes requestId and 'always-allow' decision through to submitApprovalFn", async () => {
    const mockSubmit = vi.fn().mockResolvedValue(undefined);
    await resolveApproval("req-002", "always-allow", mockSubmit);
    expect(mockSubmit).toHaveBeenCalledWith("req-002", "always-allow");
  });

  it("Test 3: passes requestId and 'deny' decision through to submitApprovalFn", async () => {
    const mockSubmit = vi.fn().mockResolvedValue(undefined);
    await resolveApproval("req-003", "deny", mockSubmit);
    expect(mockSubmit).toHaveBeenCalledWith("req-003", "deny");
  });

  it("Test 4: calls submitApprovalFn exactly once per invocation", async () => {
    const mockSubmit = vi.fn().mockResolvedValue(undefined);
    await resolveApproval("req-004", "allow-session", mockSubmit);
    expect(mockSubmit).toHaveBeenCalledTimes(1);
  });

  it("Test 5: passes requestId and 'allow' decision through to submitApprovalFn", async () => {
    const mockSubmit = vi.fn().mockResolvedValue(undefined);
    await resolveApproval("req-005", "allow", mockSubmit);
    expect(mockSubmit).toHaveBeenCalledWith("req-005", "allow");
  });
});

// ---------------------------------------------------------------------------
// CriticalApprovalModal: formatCountdown pure helper (Task 2)
// ---------------------------------------------------------------------------

// Import the pure helper — will fail until CriticalApprovalModal.tsx is created.
import { formatCountdown } from "../CriticalApprovalModal";

describe("formatCountdown pure helper (Task 2 — AGT-11 CRITICAL)", () => {
  it("Test 1: returns 'M:SS' format — given 300s from deadline, returns '4:59' after 1 tick", () => {
    const now = 1_000_000;
    const deadlineAt = now + 300_000; // 5 minutes
    const result = formatCountdown(deadlineAt, now + 1_000); // 1 second elapsed
    expect(result.text).toBe("4:59");
    expect(result.isUrgent).toBe(false);
    expect(result.expired).toBe(false);
  });

  it("Test 2: fires auto-reject when countdown reaches 0 (expired: true)", () => {
    const now = 1_000_000;
    const deadlineAt = now - 1; // already past deadline
    const result = formatCountdown(deadlineAt, now);
    expect(result.expired).toBe(true);
  });

  it("Test 3: isUrgent = true when 60s or fewer remain", () => {
    const now = 1_000_000;
    const deadlineAt = now + 60_000; // exactly 60s left
    const result = formatCountdown(deadlineAt, now);
    expect(result.isUrgent).toBe(true);
    expect(result.expired).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// ApprovalRenderer: routeApprovalTier (Task 2)
// ---------------------------------------------------------------------------

// Import the routing helper — will fail until ApprovalRenderer.tsx is created.
import { routeApprovalTier } from "../ApprovalRenderer";

describe("routeApprovalTier helper (Task 2 — ApprovalRenderer)", () => {
  it("Test 1: 'auto' tier routes to null (no UI rendered)", () => {
    expect(routeApprovalTier("auto")).toBe("none");
  });

  it("Test 2: 'default' tier routes to 'card'", () => {
    expect(routeApprovalTier("default")).toBe("card");
  });

  it("Test 3: 'critical' tier routes to 'modal'", () => {
    expect(routeApprovalTier("critical")).toBe("modal");
  });
});
