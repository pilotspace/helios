/**
 * TDD tests for useElementPicker hook (Plan 08-06 Task 1).
 *
 * Tests the element picker state machine and postMessage protocol.
 * Since the hook uses React hooks internally, we test the core logic
 * by calling the exported state machine functions directly and simulating
 * the window message events that the hook's useEffect would handle.
 *
 * RED phase: all tests fail until use-element-picker.ts is implemented.
 * GREEN phase: all tests pass.
 *
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core — jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock composer store — track chip insertions
// ---------------------------------------------------------------------------
const mockAddChip = vi.fn();
vi.mock("../../stores/composer-store", () => ({
  useComposerStore: Object.assign(
    (selector: (s: Record<string, unknown>) => unknown) =>
      selector({ addChip: mockAddChip, setText: vi.fn(), text: "" }),
    {
      getState: () => ({ addChip: mockAddChip, setText: vi.fn(), text: "" }),
    },
  ),
}));

// Import the core state machine functions (tested without React rendering)
import {
  createPickerController,
  type PickerState,
  type HighlightedElement,
} from "../use-element-picker";

describe("useElementPicker — core state machine", () => {
  let iframeEl: HTMLIFrameElement;
  let controller: ReturnType<typeof createPickerController>;
  let cleanup: (() => void) | undefined;

  beforeEach(() => {
    vi.clearAllMocks();
    iframeEl = document.createElement("iframe");
    document.body.appendChild(iframeEl);

    const stateRef = { current: "OFF" as PickerState };
    const highlightRef = { current: null as HighlightedElement | null };
    const onStateChange = (s: PickerState) => { stateRef.current = s; };
    const onHighlightChange = (h: HighlightedElement | null) => { highlightRef.current = h; };

    controller = createPickerController({
      getIframeWindow: () => iframeEl.contentWindow,
      onStateChange,
      onHighlightChange,
    });

    // Install the message + keyboard listeners (simulates the useEffect)
    cleanup = controller.installListeners();

    // Expose refs for assertions
    (controller as Record<string, unknown>)._stateRef = stateRef;
    (controller as Record<string, unknown>)._highlightRef = highlightRef;
  });

  afterEach(() => {
    cleanup?.();
    if (iframeEl.parentNode) document.body.removeChild(iframeEl);
  });

  function getState(): PickerState {
    return ((controller as Record<string, unknown>)._stateRef as { current: PickerState }).current;
  }

  function getHighlight(): HighlightedElement | null {
    return ((controller as Record<string, unknown>)._highlightRef as { current: HighlightedElement | null }).current;
  }

  // -------------------------------------------------------------------------
  // State machine: OFF -> ACTIVE
  // -------------------------------------------------------------------------
  it("starts in OFF state and transitions to ACTIVE on activate()", () => {
    expect(getState()).toBe("OFF");
    controller.activate();
    expect(getState()).toBe("ACTIVE");
  });

  // -------------------------------------------------------------------------
  // Message validation: reject messages without "helios:" prefix
  // -------------------------------------------------------------------------
  it("rejects messages without helios: prefix", () => {
    controller.activate();

    const event = new MessageEvent("message", {
      data: { type: "evil:element-hover", elementId: "div_0", boundingRect: { top: 0, left: 0, width: 100, height: 50 } },
      source: iframeEl.contentWindow,
    });
    window.dispatchEvent(event);

    expect(getState()).toBe("ACTIVE");
    expect(getHighlight()).toBeNull();
  });

  // -------------------------------------------------------------------------
  // Message validation: reject messages from non-iframe source
  // -------------------------------------------------------------------------
  it("rejects messages from non-iframe source", () => {
    controller.activate();

    const event = new MessageEvent("message", {
      data: { type: "helios:element-hover", elementId: "div_0", boundingRect: { top: 0, left: 0, width: 100, height: 50 } },
      source: null, // Not from our iframe
    });
    window.dispatchEvent(event);

    expect(getState()).toBe("ACTIVE");
    expect(getHighlight()).toBeNull();
  });

  // -------------------------------------------------------------------------
  // Escape deactivates
  // -------------------------------------------------------------------------
  it("deactivates on Escape key press", () => {
    controller.activate();
    expect(getState()).toBe("ACTIVE");

    const event = new KeyboardEvent("keydown", { key: "Escape" });
    window.dispatchEvent(event);

    expect(getState()).toBe("OFF");
  });

  // -------------------------------------------------------------------------
  // element-hover transitions to HIGHLIGHT
  // -------------------------------------------------------------------------
  it("transitions to HIGHLIGHT on valid element-hover message", () => {
    controller.activate();

    const event = new MessageEvent("message", {
      data: {
        type: "helios:element-hover",
        elementId: "my-button",
        boundingRect: { top: 10, left: 20, width: 100, height: 40 },
      },
      source: iframeEl.contentWindow,
    });
    window.dispatchEvent(event);

    expect(getState()).toBe("HIGHLIGHT");
    expect(getHighlight()).toEqual({
      elementId: "my-button",
      boundingRect: { top: 10, left: 20, width: 100, height: 40 },
    });
  });

  // -------------------------------------------------------------------------
  // element-selected inserts chip and deactivates
  // -------------------------------------------------------------------------
  it("inserts @element chip into composer on element-selected and deactivates", () => {
    controller.activate();

    const event = new MessageEvent("message", {
      data: {
        type: "helios:element-selected",
        elementId: "hero-section",
      },
      source: iframeEl.contentWindow,
    });
    window.dispatchEvent(event);

    expect(getState()).toBe("OFF");
    expect(mockAddChip).toHaveBeenCalledWith(
      expect.objectContaining({
        category: "element",
        label: "@element#hero-section",
        value: "hero-section",
      }),
    );
  });

  // -------------------------------------------------------------------------
  // deactivate() resets state
  // -------------------------------------------------------------------------
  it("deactivate() resets to OFF and clears highlight", () => {
    controller.activate();

    // Simulate a hover
    const event = new MessageEvent("message", {
      data: {
        type: "helios:element-hover",
        elementId: "div_0",
        boundingRect: { top: 0, left: 0, width: 50, height: 50 },
      },
      source: iframeEl.contentWindow,
    });
    window.dispatchEvent(event);
    expect(getState()).toBe("HIGHLIGHT");

    controller.deactivate();
    expect(getState()).toBe("OFF");
    expect(getHighlight()).toBeNull();
  });

  // -------------------------------------------------------------------------
  // Ignores messages when picker is OFF
  // -------------------------------------------------------------------------
  it("ignores element-hover messages when picker is OFF", () => {
    // Don't activate — picker stays OFF
    const event = new MessageEvent("message", {
      data: {
        type: "helios:element-hover",
        elementId: "div_0",
        boundingRect: { top: 0, left: 0, width: 50, height: 50 },
      },
      source: iframeEl.contentWindow,
    });
    window.dispatchEvent(event);

    expect(getState()).toBe("OFF");
    expect(getHighlight()).toBeNull();
  });
});
