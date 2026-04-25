/**
 * MermaidRenderer -- mermaid-js diagram renderer for Mermaid artifacts.
 *
 * Preview mode: renders mermaid diagram syntax as SVG via mermaid-js library.
 * Code mode: shows raw mermaid source (inline fallback until CodeRenderer from 07-04 merges).
 *
 * CRITICAL SECURITY: Mermaid SVG output is sanitized with DOMPurify (svg profile)
 * before DOM injection (T-07-12 mitigation). DOMPurify.sanitize with USE_PROFILES: { svg: true }
 * removes all script elements, event handler attributes, and dangerous URI schemes.
 *
 * Dark theme config matches Helios tokens.
 * Content size limit: 500KB.
 * Default export for React.lazy compatibility.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import DOMPurify from "dompurify";
import { ErrorBanner } from "./ErrorBanner";

/** 500KB content size limit per UI-SPEC. */
const SIZE_LIMIT = 500 * 1024;

/** Mermaid initialization state -- only initialize once. */
let mermaidInitialized = false;

/** Lazy-load and initialize mermaid with Helios dark theme. */
async function getMermaid() {
  const mermaid = (await import("mermaid")).default;
  if (!mermaidInitialized) {
    mermaid.initialize({
      startOnLoad: false,
      theme: "dark",
      themeVariables: {
        primaryColor: "#E8833A",
        primaryTextColor: "#F5F1EB",
        primaryBorderColor: "#3A3633",
        lineColor: "#A8A29A",
        secondaryColor: "#24211E",
        tertiaryColor: "#1A1816",
        background: "#0F0E0D",
        mainBkg: "#24211E",
        nodeBorder: "#3A3633",
        clusterBkg: "#1A1816",
        titleColor: "#F5F1EB",
        edgeLabelBackground: "#1A1816",
      },
    });
    mermaidInitialized = true;
  }
  return mermaid;
}

interface MermaidRendererProps {
  content: string;
  artifactId: string;
  previewMode: "preview" | "code";
}

function MermaidRenderer({ content, artifactId, previewMode }: MermaidRendererProps) {
  const [error, setError] = useState<string | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const renderIdRef = useRef(0);

  const handleFix = useCallback(() => {
    const event = new CustomEvent("helios:fix-error", {
      detail: {
        artifactId,
        error: error ?? "Mermaid render error",
        kind: "mermaid",
      },
    });
    window.dispatchEvent(event);
  }, [artifactId, error]);

  // Render mermaid diagram when content changes
  useEffect(() => {
    if (previewMode !== "preview" || !containerRef.current) return;

    // Track render ID to prevent stale renders
    const currentRenderId = ++renderIdRef.current;

    let cancelled = false;

    async function renderDiagram() {
      try {
        const mermaid = await getMermaid();
        // mermaid v10+ returns Promise<{ svg, bindFunctions }>
        const renderId = `mermaid-${artifactId.replace(/[^a-zA-Z0-9]/g, "-")}-${currentRenderId}`;
        const { svg } = await mermaid.render(renderId, content);

        if (cancelled || currentRenderId !== renderIdRef.current) return;

        // SAFETY: DOMPurify.sanitize strips scripts, event handlers, and data: URIs
        const sanitized = DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true } });
        if (containerRef.current) {
          containerRef.current.textContent = "";
          const template = document.createElement("template");
          template.innerHTML = sanitized;
          containerRef.current.appendChild(template.content);
        }
        setError(null);
      } catch (err) {
        if (cancelled || currentRenderId !== renderIdRef.current) return;
        const message = err instanceof Error ? err.message : String(err);
        setError(`Mermaid render failed: ${message}`);
      }
    }

    void renderDiagram();

    return () => {
      cancelled = true;
    };
  }, [content, artifactId, previewMode]);

  // Content size limit check
  if (content.length > SIZE_LIMIT) {
    return (
      <ErrorBanner
        error={`Content too large to render (${(content.length / 1024).toFixed(0)} KB / ${(SIZE_LIMIT / 1024).toFixed(0)} KB)`}
        kind="mermaid"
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

  // Preview: mermaid-rendered SVG (sanitized via DOMPurify)
  return (
    <div className="relative h-full w-full" data-testid={`mermaid-preview-${artifactId}`}>
      {error != null && (
        <ErrorBanner error={error} kind="mermaid" onFix={handleFix} />
      )}
      <div
        ref={containerRef}
        className="overflow-auto flex items-center justify-center h-full"
        style={{
          backgroundColor: "var(--color-bg-deep, #0F0E0D)",
        }}
      />
    </div>
  );
}

export default MermaidRenderer;
