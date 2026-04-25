/**
 * RendererRouter — dispatch layer mapping artifact kinds to renderer components.
 *
 * Pure routing function `resolveRenderer` maps each ArtifactKind string to a
 * `RendererConfig` containing the lazy-loaded component, optional language hint,
 * and preview toggle flag. The `RendererRouter` React component uses this to
 * render the correct renderer inside a `<Suspense>` boundary.
 *
 * State selector `pickRendererCase` determines whether to show:
 * - "loading": content is null (still fetching from backend)
 * - "size-limit": content exceeds per-kind byte limit (ART-19)
 * - "render": normal render path
 */
import React, { Suspense } from "react";
import type { ArtifactTab } from "@/stores/artifact-store";
import { LoadingFallback, SizeLimitBanner } from "./LoadingFallback";

// ---------------------------------------------------------------------------
// Size limits (ART-19) — per-kind byte limits
// ---------------------------------------------------------------------------

/** Content size limits in bytes, per artifact kind (ART-19). */
export const SIZE_LIMITS: Record<string, number> = {
  markdown: 200 * 1024, // 200 KB
  code: 500 * 1024, // 500 KB
  html: 1024 * 1024, // 1 MB
  react: 500 * 1024, // 500 KB
  svg: 500 * 1024, // 500 KB
  mermaid: 500 * 1024, // 500 KB
  python: 500 * 1024, // 500 KB
  json: 500 * 1024, // 500 KB
  csv: 500 * 1024, // 500 KB
};

// ---------------------------------------------------------------------------
// Lazy component refs (module-level for stable identity across calls)
// ---------------------------------------------------------------------------

const LazyCodeRenderer = React.lazy(() => import("./CodeRenderer"));
const LazyMarkdownRenderer = React.lazy(() => import("./MarkdownRenderer"));
const LazyHtmlRenderer = React.lazy(() => import("./HtmlRenderer"));
const LazyReactRenderer = React.lazy(() => import("./ReactRenderer"));
const LazySvgRenderer = React.lazy(() => import("./SvgRenderer"));
const LazyMermaidRenderer = React.lazy(() => import("./MermaidRenderer"));
const LazyPythonRenderer = React.lazy(() => import("./PythonRenderer"));
const LazyCsvRenderer = React.lazy(() => import("./CsvRenderer"));

// ---------------------------------------------------------------------------
// RendererConfig type + resolveRenderer pure function
// ---------------------------------------------------------------------------

/** Configuration returned by `resolveRenderer` for a given artifact kind. */
export interface RendererConfig {
  /** Lazy-loaded React component for this kind. */
  component: React.LazyExoticComponent<
    React.ComponentType<{
      content: string;
      language?: string;
      artifactId: string;
    }>
  >;
  /** Monaco language identifier (for code/json/yaml/toml kinds). */
  language?: string;
  /** Whether this kind supports a Preview/Code toggle. */
  hasPreviewToggle: boolean;
}

/**
 * Pure routing function: maps an artifact kind string to its renderer config.
 *
 * Unknown kinds fall back to CodeRenderer with language="plaintext".
 */
export function resolveRenderer(kind: string): RendererConfig {
  switch (kind) {
    case "code":
      return {
        component: LazyCodeRenderer,
        language: "plaintext",
        hasPreviewToggle: false,
      };
    case "markdown":
      return {
        component: LazyMarkdownRenderer,
        hasPreviewToggle: false,
      };
    case "json":
      return {
        component: LazyCodeRenderer,
        language: "json",
        hasPreviewToggle: false,
      };
    case "html":
      return {
        component: LazyHtmlRenderer,
        hasPreviewToggle: true,
      };
    case "react":
      return {
        component: LazyReactRenderer,
        hasPreviewToggle: true,
      };
    case "svg":
      return {
        component: LazySvgRenderer,
        hasPreviewToggle: true,
      };
    case "mermaid":
      return {
        component: LazyMermaidRenderer,
        hasPreviewToggle: true,
      };
    case "python":
      return {
        component: LazyPythonRenderer,
        hasPreviewToggle: false,
      };
    case "csv":
      return {
        component: LazyCsvRenderer,
        hasPreviewToggle: false,
      };
    default:
      // Unknown kind — fall back to code renderer
      return {
        component: LazyCodeRenderer,
        language: "plaintext",
        hasPreviewToggle: false,
      };
  }
}

// ---------------------------------------------------------------------------
// pickRendererCase — pure state selector
// ---------------------------------------------------------------------------

/** Input shape for pickRendererCase (subset of ArtifactTab). */
interface RendererCaseInput {
  content: string | null;
  contentSize: number;
  kind: string;
}

/** Determines the renderer case for a given tab state. */
export function pickRendererCase(
  input: RendererCaseInput,
): "loading" | "size-limit" | "render" {
  if (input.content === null) {
    return "loading";
  }

  const limit = SIZE_LIMITS[input.kind] ?? SIZE_LIMITS.code!;
  if (input.contentSize > limit) {
    return "size-limit";
  }

  return "render";
}

// ---------------------------------------------------------------------------
// RendererRouter component
// ---------------------------------------------------------------------------

interface RendererRouterProps {
  tab: ArtifactTab;
}

/**
 * RendererRouter — dispatches artifact tab to the correct renderer.
 *
 * Handles three cases:
 * 1. Content loading (null) -> LoadingFallback
 * 2. Content over size limit -> SizeLimitBanner
 * 3. Normal -> resolved renderer inside Suspense
 */
export function RendererRouter({ tab }: RendererRouterProps) {
  const renderCase = pickRendererCase(tab);

  if (renderCase === "loading") {
    return <LoadingFallback />;
  }

  if (renderCase === "size-limit") {
    const limit = SIZE_LIMITS[tab.kind] ?? SIZE_LIMITS.code!;
    return <SizeLimitBanner actualSize={tab.contentSize} limitSize={limit} />;
  }

  const config = resolveRenderer(tab.kind);
  const Component = config.component;

  return (
    <Suspense fallback={<LoadingFallback />}>
      <Component
        content={tab.content!}
        language={config.language}
        artifactId={tab.artifactId}
      />
    </Suspense>
  );
}
