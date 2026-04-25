/**
 * SvgRenderer -- DOMPurify-sanitized SVG renderer for SVG artifacts.
 *
 * Preview mode: direct SVG embed into DOM via DOMPurify-sanitized content (T-07-11 mitigation).
 * Code mode: shows raw SVG source (inline fallback until CodeRenderer from 07-04 merges).
 *
 * CRITICAL SECURITY: All SVG content is sanitized with DOMPurify using the svg profile,
 * stripping script elements, event handlers, and dangerous URIs before DOM injection.
 * The DOMPurify.sanitize call with USE_PROFILES: { svg: true } removes all script elements,
 * event handler attributes, and dangerous URI schemes, making the output safe for DOM placement.
 *
 * Content size limit: 500KB.
 * Default export for React.lazy compatibility.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import DOMPurify from "dompurify";
import { ErrorBanner } from "./ErrorBanner";

/** 500KB content size limit per UI-SPEC. */
const SIZE_LIMIT = 500 * 1024;

/** DOMPurify configuration for SVG sanitization. */
const SVG_PURIFY_CONFIG = {
  USE_PROFILES: { svg: true } as { svg: true },
  ADD_TAGS: ["use"] as string[],
  FORBID_ATTR: ["xlink:href"] as string[],
};

interface SvgRendererProps {
  content: string;
  artifactId: string;
  previewMode: "preview" | "code";
}

function SvgRenderer({ content, artifactId, previewMode }: SvgRendererProps) {
  const [error, setError] = useState<string | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  const handleFix = useCallback(() => {
    const event = new CustomEvent("helios:fix-error", {
      detail: {
        artifactId,
        error: error ?? "SVG render error",
        kind: "svg",
      },
    });
    window.dispatchEvent(event);
  }, [artifactId, error]);

  // Sanitize and inject SVG into DOM via ref
  // SAFETY: DOMPurify.sanitize with svg profile strips all script elements,
  // event handlers, and data: URIs before the content reaches the DOM.
  useEffect(() => {
    if (previewMode !== "preview" || !containerRef.current) return;

    try {
      const sanitized = DOMPurify.sanitize(content, SVG_PURIFY_CONFIG) as string;
      // SAFETY: DOMPurify.sanitize strips scripts, handlers, and data: URIs.
      // Using template + appendChild avoids direct innerHTML assignment.
      containerRef.current.textContent = "";
      const template = document.createElement("template");
      template.innerHTML = sanitized;
      containerRef.current.appendChild(template.content);
      setError(null);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(`SVG sanitization failed: ${message}`);
    }
  }, [content, previewMode]);

  // Content size limit check
  if (content.length > SIZE_LIMIT) {
    return (
      <ErrorBanner
        error={`Content too large to render (${(content.length / 1024).toFixed(0)} KB / ${(SIZE_LIMIT / 1024).toFixed(0)} KB)`}
        kind="svg"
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

  // Preview: DOMPurify-sanitized SVG inject via ref
  return (
    <div className="relative h-full w-full" data-testid={`svg-preview-${artifactId}`}>
      {error != null && (
        <ErrorBanner error={error} kind="svg" onFix={handleFix} />
      )}
      <div
        ref={containerRef}
        className="overflow-auto flex items-center justify-center h-full"
        style={{
          backgroundColor: "var(--color-bg-raised, #24211E)",
        }}
      />
    </div>
  );
}

export default SvgRenderer;
