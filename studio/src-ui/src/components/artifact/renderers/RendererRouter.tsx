/**
 * RendererRouter -- dispatch layer mapping artifact kinds to renderer components.
 *
 * Pure routing function `resolveRenderer` maps each ArtifactKind string to a
 * `RendererConfig` containing the lazy-loaded component, optional language hint,
 * and preview toggle flag. The `RendererRouter` React component uses this to
 * render the correct renderer inside a `<Suspense>` boundary.
 *
 * Phase 8 (ART-06): passes editing props (onEdit, onContentChange, onStartEditing,
 * onSave) through to CodeRenderer and MarkdownRenderer. Uses the useArtifactEditing
 * hook to wire editing lifecycle at the router level.
 *
 * State selector `pickRendererCase` determines whether to show:
 * - "loading": content is null (still fetching from backend)
 * - "size-limit": content exceeds per-kind byte limit (ART-19)
 * - "render": normal render path
 */
import React, { Suspense } from "react";
import type { ArtifactTab } from "@/stores/artifact-store";
import { useArtifactEditing } from "@/hooks/use-artifact-editing";
import { LoadingFallback, SizeLimitBanner } from "./LoadingFallback";

// ---------------------------------------------------------------------------
// Size limits (ART-19) -- per-kind byte limits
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
  pdf: 10 * 1024 * 1024, // 10 MB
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
const LazyPdfRenderer = React.lazy(() => import("./PdfRenderer"));

// ---------------------------------------------------------------------------
// RendererConfig type + resolveRenderer pure function
// ---------------------------------------------------------------------------

/** Full props shape that renderers may accept (union of all renderer props). */
interface RendererProps {
  content: string;
  language?: string;
  artifactId: string;
  onEdit?: boolean;
  onContentChange?: (content: string) => void;
  onStartEditing?: () => void;
  onSave?: () => void;
}

/** Configuration returned by `resolveRenderer` for a given artifact kind. */
export interface RendererConfig {
  /** Lazy-loaded React component for this kind. */
  component: React.LazyExoticComponent<React.ComponentType<RendererProps>>;
  /** Monaco language identifier (for code/json/yaml/toml kinds). */
  language?: string;
  /** Whether this kind supports a Preview/Code toggle. */
  hasPreviewToggle: boolean;
  /** Whether this kind supports direct inline editing. */
  supportsEditing: boolean;
}

/**
 * Pure routing function: maps an artifact kind string to its renderer config.
 *
 * Unknown kinds fall back to CodeRenderer with language="plaintext".
 *
 * Kinds that support direct inline editing: code, markdown, json.
 * Preview kinds (html, react, svg, mermaid, python): edited via Code view toggle.
 */
export function resolveRenderer(kind: string): RendererConfig {
  switch (kind) {
    case "code":
      return {
        component: LazyCodeRenderer as RendererConfig["component"],
        language: "plaintext",
        hasPreviewToggle: false,
        supportsEditing: true,
      };
    case "markdown":
      return {
        component: LazyMarkdownRenderer as RendererConfig["component"],
        hasPreviewToggle: false,
        supportsEditing: true,
      };
    case "json":
      return {
        component: LazyCodeRenderer as RendererConfig["component"],
        language: "json",
        hasPreviewToggle: false,
        supportsEditing: true,
      };
    case "html":
      return {
        component: LazyHtmlRenderer as RendererConfig["component"],
        hasPreviewToggle: true,
        supportsEditing: false,
      };
    case "react":
      return {
        component: LazyReactRenderer as RendererConfig["component"],
        hasPreviewToggle: true,
        supportsEditing: false,
      };
    case "svg":
      return {
        component: LazySvgRenderer as RendererConfig["component"],
        hasPreviewToggle: true,
        supportsEditing: false,
      };
    case "mermaid":
      return {
        component: LazyMermaidRenderer as RendererConfig["component"],
        hasPreviewToggle: true,
        supportsEditing: false,
      };
    case "python":
      return {
        component: LazyPythonRenderer as RendererConfig["component"],
        hasPreviewToggle: false,
        supportsEditing: false,
      };
    case "csv":
      return {
        component: LazyCsvRenderer as RendererConfig["component"],
        hasPreviewToggle: false,
        supportsEditing: false,
      };
    case "pdf":
      return {
        component: LazyPdfRenderer as RendererConfig["component"],
        hasPreviewToggle: false,
        supportsEditing: false,
      };
    default:
      // Unknown kind -- fall back to code renderer
      return {
        component: LazyCodeRenderer as RendererConfig["component"],
        language: "plaintext",
        hasPreviewToggle: false,
        supportsEditing: true,
      };
  }
}

// ---------------------------------------------------------------------------
// pickRendererCase -- pure state selector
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
 * RendererRouter -- dispatches artifact tab to the correct renderer.
 *
 * Handles three cases:
 * 1. Content loading (null) -> LoadingFallback
 * 2. Content over size limit -> SizeLimitBanner
 * 3. Normal -> resolved renderer inside Suspense
 *
 * Phase 8 (ART-06): wires editing lifecycle via useArtifactEditing hook.
 * For preview-mode artifacts (html, react, svg, mermaid, python) in Code view,
 * editing is supported through CodeRenderer. In Preview view, editing is not
 * available (sandboxed iframe). Users switch to Code view to edit.
 */
export function RendererRouter({ tab }: RendererRouterProps) {
  const renderCase = pickRendererCase(tab);
  const config = resolveRenderer(tab.kind);

  // Editing hook -- wired at router level for all renderers
  const editing = useArtifactEditing(tab.artifactId);

  if (renderCase === "loading") {
    return <LoadingFallback />;
  }

  if (renderCase === "size-limit") {
    const limit = SIZE_LIMITS[tab.kind] ?? SIZE_LIMITS.code!;
    return <SizeLimitBanner actualSize={tab.contentSize} limitSize={limit} />;
  }

  const Component = config.component;

  // Determine if this renderer should receive editing props.
  // Code/JSON/markdown kinds always get editing.
  // Preview kinds get editing only when in "code" view mode (using CodeRenderer).
  const isCodeView = tab.previewMode === "code";
  const shouldPassEditing = config.supportsEditing || isCodeView;

  // For preview-kind artifacts in code view, we render CodeRenderer instead
  if (config.hasPreviewToggle && isCodeView) {
    return (
      <Suspense fallback={<LoadingFallback />}>
        <LazyCodeRenderer
          content={tab.content!}
          language={tab.kind === "html" ? "html" : tab.kind === "react" ? "typescriptreact" : tab.kind}
          artifactId={tab.artifactId}
          onEdit={editing.isEditing}
          onContentChange={editing.handleContentChange}
          onStartEditing={editing.startEditing}
        />
      </Suspense>
    );
  }

  return (
    <Suspense fallback={<LoadingFallback />}>
      <Component
        content={tab.content!}
        language={config.language}
        artifactId={tab.artifactId}
        {...(shouldPassEditing
          ? {
              onEdit: editing.isEditing,
              onContentChange: editing.handleContentChange,
              onStartEditing: editing.startEditing,
              onSave: editing.handleSave,
            }
          : {})}
      />
    </Suspense>
  );
}
