/**
 * HtmlRenderer -- sandboxed iframe renderer for HTML artifacts.
 *
 * Preview mode: renders HTML content inside a sandboxed iframe with
 * `allow-scripts allow-same-origin` (T-07-10 mitigation).
 * Code mode: shows raw HTML source (inline fallback until CodeRenderer from 07-04 merges).
 *
 * Content size limit: 1MB. Exceeding shows ErrorBanner.
 * Catches iframe load errors and displays ErrorBanner with "Fix with Helios" CTA.
 *
 * Default export for React.lazy compatibility.
 */
import { useCallback, useRef, useState } from "react";
import { ErrorBanner } from "./ErrorBanner";

/** 1MB content size limit per UI-SPEC. */
const SIZE_LIMIT = 1024 * 1024;

interface HtmlRendererProps {
  content: string;
  artifactId: string;
  previewMode: "preview" | "code";
}

function HtmlRenderer({ content, artifactId, previewMode }: HtmlRendererProps) {
  const [error, setError] = useState<string | null>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);

  const handleIframeError = useCallback(() => {
    setError("Failed to load HTML content in iframe.");
  }, []);

  const handleFix = useCallback(() => {
    // Pre-fill composer with error context (wired by parent via event bus)
    const event = new CustomEvent("helios:fix-error", {
      detail: {
        artifactId,
        error: error ?? "HTML render error",
        kind: "html",
      },
    });
    window.dispatchEvent(event);
  }, [artifactId, error]);

  // Content size limit check
  if (content.length > SIZE_LIMIT) {
    return (
      <ErrorBanner
        error={`Content too large to render (${(content.length / 1024).toFixed(0)} KB / ${(SIZE_LIMIT / 1024).toFixed(0)} KB)`}
        kind="html"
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

  // Preview: sandboxed iframe with srcdoc
  return (
    <div className="relative h-full w-full" data-testid={`html-preview-${artifactId}`}>
      {error != null && (
        <ErrorBanner error={error} kind="html" onFix={handleFix} />
      )}
      <iframe
        ref={iframeRef}
        sandbox="allow-scripts allow-same-origin"
        srcDoc={content}
        onError={handleIframeError}
        title={`HTML preview for artifact ${artifactId}`}
        style={{
          width: "100%",
          height: "100%",
          border: "none",
          backgroundColor: "#FFFFFF",
        }}
      />
    </div>
  );
}

export default HtmlRenderer;
