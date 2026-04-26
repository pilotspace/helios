/**
 * ReactRenderer -- esbuild Worker + sandboxed iframe renderer for React/JSX artifacts.
 *
 * Preview mode: transpiles JSX via esbuild Web Worker (400ms debounce), injects
 * transpiled code into sandboxed iframe with CDN React + ReactDOM runtime (T-07-13 mitigation).
 * Code mode: shows raw JSX source (inline fallback until CodeRenderer from 07-04 merges).
 *
 * Shows "Building..." spinner (16px) while Worker processes.
 * Build errors show ErrorBanner in Preview region only (Code tab unaffected).
 *
 * Content size limit: 500KB (build blocked if exceeded).
 * Default export for React.lazy compatibility.
 *
 * Security: Transpiled code runs inside sandbox="allow-scripts allow-same-origin" iframe
 * which restricts top-level navigation, form submission, and popups. Runtime errors inside
 * the iframe are caught and posted back to the parent via postMessage for ErrorBanner display.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { ErrorBanner } from "./ErrorBanner";
import { HELIOS_PICKER_SCRIPT } from "../../../lib/picker-script";
import { ElementPickerOverlay } from "../ElementPickerOverlay";
import type { HighlightedElement } from "../../../hooks/use-element-picker";

/** 500KB content size limit per UI-SPEC. */
const SIZE_LIMIT = 500 * 1024;

/** Debounce delay for rebuild on content change. */
const DEBOUNCE_MS = 400;

/**
 * Build minimal HTML string for the sandboxed iframe.
 * Includes CDN React + ReactDOM and the transpiled module code.
 * Error handling inside the iframe posts errors back to parent via postMessage.
 */
function buildIframeSrcdoc(transpiledCode: string): string {
  // The srcdoc content runs in a sandboxed iframe. The transpiled code
  // is produced by esbuild running in our Worker -- not raw user input.
  // The sandbox attribute restricts capabilities (no top-nav, no popups).
  return [
    "<!DOCTYPE html>",
    "<html><head><meta charset=\"utf-8\" />",
    "<script crossorigin src=\"https://unpkg.com/react@19/umd/react.production.min.js\"></scr" + "ipt>",
    "<script crossorigin src=\"https://unpkg.com/react-dom@19/umd/react-dom.production.min.js\"></scr" + "ipt>",
    "<style>body { margin: 0; padding: 16px; font-family: system-ui, sans-serif; } #root { width: 100%; }</style>",
    "</head><body><div id=\"root\"></div>",
    "<script type=\"module\">",
    "try {",
    transpiledCode,
    "  const Component = typeof App !== 'undefined' ? App : (() => null);",
    "  const root = ReactDOM.createRoot(document.getElementById('root'));",
    "  root.render(React.createElement(Component));",
    "} catch (err) {",
    "  window.parent.postMessage({ type: 'helios:react-error', error: err.message || String(err) }, '*');",
    "  document.getElementById('root').textContent = String(err.message || err);",
    "}",
    "</scr" + "ipt></body></html>",
  ].join("\n");
}

/** Worker response types. */
interface WorkerSuccess {
  output: string;
}
interface WorkerError {
  error: string;
}
type WorkerResponse = WorkerSuccess | WorkerError;

interface ReactRendererProps {
  content: string;
  artifactId: string;
  previewMode: "preview" | "code";
  /** Whether the element picker is active (injects picker script into iframe). */
  pickerActive?: boolean;
  /** Currently highlighted element from the picker. */
  highlightedElement?: HighlightedElement | null;
  /** Ref to forward to the iframe for the picker postMessage protocol. */
  pickerIframeRef?: React.RefObject<HTMLIFrameElement | null>;
}

function ReactRenderer({ content, artifactId, previewMode, pickerActive = false, highlightedElement = null, pickerIframeRef }: ReactRendererProps) {
  const [error, setError] = useState<string | null>(null);
  const [building, setBuilding] = useState(false);
  const [srcdoc, setSrcdoc] = useState<string | null>(null);
  const workerRef = useRef<Worker | null>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleFix = useCallback(() => {
    const event = new CustomEvent("helios:fix-error", {
      detail: {
        artifactId,
        error: error ?? "React/JSX build error",
        kind: "react",
      },
    });
    window.dispatchEvent(event);
  }, [artifactId, error]);

  // Listen for runtime errors from the iframe via postMessage
  useEffect(() => {
    function handleMessage(event: MessageEvent) {
      if (event.data?.type === "helios:react-error") {
        setError(event.data.error);
      }
    }
    window.addEventListener("message", handleMessage);
    return () => window.removeEventListener("message", handleMessage);
  }, []);

  // Initialize worker lazily
  useEffect(() => {
    workerRef.current = new Worker(
      new URL("../../../workers/esbuild-worker.ts", import.meta.url),
      { type: "module" },
    );

    workerRef.current.onmessage = (event: MessageEvent<WorkerResponse>) => {
      setBuilding(false);
      if ("error" in event.data) {
        setError(event.data.error);
        setSrcdoc(null);
      } else {
        setError(null);
        setSrcdoc(buildIframeSrcdoc(event.data.output));
      }
    };

    workerRef.current.onerror = () => {
      setBuilding(false);
      setError("esbuild Worker crashed unexpectedly.");
    };

    return () => {
      workerRef.current?.terminate();
      workerRef.current = null;
    };
  }, []);

  // Debounced build trigger on content change
  useEffect(() => {
    if (previewMode !== "preview") return;
    if (content.length > SIZE_LIMIT) return;

    if (debounceRef.current) {
      clearTimeout(debounceRef.current);
    }

    debounceRef.current = setTimeout(() => {
      if (workerRef.current) {
        setBuilding(true);
        setError(null);
        workerRef.current.postMessage({ code: content });
      }
    }, DEBOUNCE_MS);

    return () => {
      if (debounceRef.current) {
        clearTimeout(debounceRef.current);
      }
    };
  }, [content, previewMode]);

  // Content size limit check
  if (content.length > SIZE_LIMIT) {
    return (
      <ErrorBanner
        error={`Content too large to build (${(content.length / 1024).toFixed(0)} KB / ${(SIZE_LIMIT / 1024).toFixed(0)} KB)`}
        kind="react"
        onFix={handleFix}
      />
    );
  }

  // Code view: inline pre fallback (CodeRenderer from Plan 07-04 will replace this)
  if (previewMode === "code") {
    return (
      <pre
        data-testid={`code-view-${artifactId}`}
        className="overflow-auto p-4"
        style={{
          fontFamily: "var(--font-mono, 'Geist Mono', ui-monospace, monospace)",
          fontSize: "13px",
          lineHeight: 1.6,
          color: "var(--color-fg-primary, #F5F1EB)",
          backgroundColor: "var(--color-bg-deep, #0F0E0D)",
          margin: 0,
          height: "100%",
        }}
      >
        <code>{content}</code>
      </pre>
    );
  }

  // Preview: sandboxed iframe with transpiled React code
  return (
    <div className="relative h-full w-full" data-testid={`react-preview-${artifactId}`}>
      {error != null && (
        <ErrorBanner error={error} kind="react" onFix={handleFix} />
      )}

      {building && (
        <div
          className="absolute inset-0 flex items-center justify-center"
          style={{
            backgroundColor: "rgba(15, 14, 13, 0.7)",
            zIndex: 10,
          }}
        >
          <div className="flex items-center gap-2">
            <div
              className="animate-spin rounded-full border-2 border-t-transparent"
              style={{
                width: "16px",
                height: "16px",
                borderColor: "var(--color-fg-secondary, #A8A29A)",
                borderTopColor: "transparent",
              }}
            />
            <span
              style={{
                fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
                fontSize: "13px",
                color: "var(--color-fg-secondary, #A8A29A)",
              }}
            >
              Building...
            </span>
          </div>
        </div>
      )}

      {srcdoc != null ? (
        <iframe
          ref={pickerIframeRef}
          sandbox="allow-scripts allow-same-origin"
          srcDoc={pickerActive ? srcdoc + HELIOS_PICKER_SCRIPT : srcdoc}
          title={`React preview for artifact ${artifactId}`}
          style={{
            width: "100%",
            height: "100%",
            border: "none",
            backgroundColor: "#FFFFFF",
          }}
        />
      ) : (
        !building && (
          <div
            className="flex items-center justify-center h-full"
            style={{
              color: "var(--color-fg-tertiary, #6E6963)",
              fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
              fontSize: "13px",
            }}
          >
            Waiting for build...
          </div>
        )
      )}
      {pickerActive && pickerIframeRef && (
        <ElementPickerOverlay
          highlightedElement={highlightedElement ?? null}
          iframeRef={pickerIframeRef}
        />
      )}
    </div>
  );
}

export default ReactRenderer;
