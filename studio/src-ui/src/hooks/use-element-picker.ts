/**
 * useElementPicker — hook for the element picker postMessage protocol.
 *
 * State machine: OFF -> ACTIVE (cursor crosshair) -> HIGHLIGHT (ring on element) -> CHIP_INSERTED (off)
 *
 * PostMessage protocol (T-08-15, T-08-18):
 * - Parent sends "helios:picker-enable" / "helios:picker-disable" to iframe
 * - Iframe reports "helios:element-hover" with {elementId, boundingRect}
 * - Iframe reports "helios:element-selected" with {elementId}
 * - Validates event.source === iframeRef.contentWindow (not any other source)
 * - Validates event.data.type starts with "helios:" prefix
 *
 * @module
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useComposerStore } from "../stores/composer-store";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** Element picker state machine states. */
export type PickerState = "OFF" | "ACTIVE" | "HIGHLIGHT";

/** Data about the currently highlighted element. */
export interface HighlightedElement {
  elementId: string;
  boundingRect: { top: number; left: number; width: number; height: number };
}

/** Options for the picker controller factory. */
export interface PickerControllerOptions {
  getIframeWindow: () => Window | null;
  onStateChange: (state: PickerState) => void;
  onHighlightChange: (element: HighlightedElement | null) => void;
}

// ---------------------------------------------------------------------------
// Core state machine (testable without React)
// ---------------------------------------------------------------------------

/**
 * Creates a picker controller with the core state machine logic.
 *
 * This is extracted from the React hook so it can be tested directly
 * without needing @testing-library/react or renderHook.
 */
export function createPickerController(options: PickerControllerOptions) {
  const { getIframeWindow, onStateChange, onHighlightChange } = options;
  let currentState: PickerState = "OFF";

  function setState(s: PickerState) {
    currentState = s;
    onStateChange(s);
  }

  function postToIframe(type: string) {
    const win = getIframeWindow();
    if (win) {
      win.postMessage({ type }, "*");
    }
  }

  function activate() {
    setState("ACTIVE");
    postToIframe("helios:picker-enable");
  }

  function deactivate() {
    setState("OFF");
    onHighlightChange(null);
    postToIframe("helios:picker-disable");
  }

  function handleMessage(event: MessageEvent) {
    // T-08-15: Validate message type starts with "helios:" prefix
    if (!event.data || typeof event.data.type !== "string" || !event.data.type.startsWith("helios:")) {
      return;
    }

    // T-08-18: Validate event.source is our iframe's contentWindow
    const iframeWin = getIframeWindow();
    if (event.source !== iframeWin || !iframeWin) {
      return;
    }

    // Only process picker messages when not OFF
    if (currentState === "OFF") {
      return;
    }

    const msgType = event.data.type as string;

    if (msgType === "helios:element-hover") {
      const { elementId, boundingRect } = event.data;
      if (typeof elementId === "string" && boundingRect) {
        setState("HIGHLIGHT");
        onHighlightChange({ elementId, boundingRect });
      }
    } else if (msgType === "helios:element-selected") {
      const { elementId } = event.data;
      if (typeof elementId === "string") {
        // Insert @element#id chip into composer
        const composerState = useComposerStore.getState();
        composerState.addChip({
          id: `element-${elementId}-${Date.now()}`,
          category: "element",
          label: `@element#${elementId}`,
          value: elementId,
        });

        // Deactivate after selection
        setState("OFF");
        onHighlightChange(null);
        postToIframe("helios:picker-disable");
      }
    }
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape" && currentState !== "OFF") {
      deactivate();
    }
  }

  function installListeners(): () => void {
    window.addEventListener("message", handleMessage);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("message", handleMessage);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }

  return { activate, deactivate, installListeners };
}

// ---------------------------------------------------------------------------
// React hook
// ---------------------------------------------------------------------------

/**
 * React hook wrapping the element picker state machine.
 *
 * Returns state, controls, highlighted element data, and an iframe ref
 * that must be forwarded to the target iframe element.
 */
export function useElementPicker() {
  const [pickerState, setPickerState] = useState<PickerState>("OFF");
  const [highlightedElement, setHighlightedElement] = useState<HighlightedElement | null>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);

  const controllerRef = useRef<ReturnType<typeof createPickerController> | null>(null);

  // Lazily create or update the controller
  if (!controllerRef.current) {
    controllerRef.current = createPickerController({
      getIframeWindow: () => iframeRef.current?.contentWindow ?? null,
      onStateChange: setPickerState,
      onHighlightChange: setHighlightedElement,
    });
  }

  // Install/cleanup message + keyboard listeners
  useEffect(() => {
    const cleanup = controllerRef.current?.installListeners();
    return () => cleanup?.();
  }, []);

  const activate = useCallback(() => {
    controllerRef.current?.activate();
  }, []);

  const deactivate = useCallback(() => {
    controllerRef.current?.deactivate();
  }, []);

  return {
    pickerState,
    highlightedElement,
    iframeRef,
    activate,
    deactivate,
  };
}
