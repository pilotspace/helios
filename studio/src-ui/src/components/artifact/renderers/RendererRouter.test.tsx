/**
 * TDD tests for RendererRouter dispatch logic.
 *
 * RED phase: tests written against the contract defined in 07-04-PLAN.
 * Tests the pure routing function `resolveRenderer` and the state selector
 * `pickRendererCase` without requiring React rendering (no @testing-library).
 *
 * Coverage:
 * - resolveRenderer maps all 9 artifact kinds to correct renderer configs
 * - Unknown kinds fall back to CodeRenderer
 * - pickRendererCase returns "loading" when content is null
 * - pickRendererCase returns "size-limit" when content exceeds limit
 * - pickRendererCase returns "render" for normal content
 */
import { describe, it, expect } from "vitest";
import {
  resolveRenderer,
  pickRendererCase,
  SIZE_LIMITS,
} from "./RendererRouter";

describe("resolveRenderer", () => {
  it('maps "code" to CodeRenderer with language="plaintext"', () => {
    const config = resolveRenderer("code");
    expect(config.language).toBe("plaintext");
    expect(config.hasPreviewToggle).toBe(false);
    // Verify the lazy component is defined (not null/undefined)
    expect(config.component).toBeDefined();
  });

  it('maps "markdown" to MarkdownRenderer with no language', () => {
    const config = resolveRenderer("markdown");
    expect(config.language).toBeUndefined();
    expect(config.hasPreviewToggle).toBe(false);
    expect(config.component).toBeDefined();
  });

  it('maps "json" to CodeRenderer with language="json"', () => {
    const config = resolveRenderer("json");
    expect(config.language).toBe("json");
    expect(config.hasPreviewToggle).toBe(false);
    expect(config.component).toBeDefined();
  });

  it('maps "html" to HtmlRenderer with hasPreviewToggle=true', () => {
    const config = resolveRenderer("html");
    expect(config.hasPreviewToggle).toBe(true);
    expect(config.component).toBeDefined();
  });

  it('maps "react" to ReactRenderer with hasPreviewToggle=true', () => {
    const config = resolveRenderer("react");
    expect(config.hasPreviewToggle).toBe(true);
    expect(config.component).toBeDefined();
  });

  it('maps "svg" to SvgRenderer with hasPreviewToggle=true', () => {
    const config = resolveRenderer("svg");
    expect(config.hasPreviewToggle).toBe(true);
    expect(config.component).toBeDefined();
  });

  it('maps "mermaid" to MermaidRenderer with hasPreviewToggle=true', () => {
    const config = resolveRenderer("mermaid");
    expect(config.hasPreviewToggle).toBe(true);
    expect(config.component).toBeDefined();
  });

  it('maps "python" to PythonRenderer with hasPreviewToggle=false', () => {
    const config = resolveRenderer("python");
    expect(config.hasPreviewToggle).toBe(false);
    expect(config.component).toBeDefined();
  });

  it('maps "csv" to CsvRenderer with hasPreviewToggle=false', () => {
    const config = resolveRenderer("csv");
    expect(config.hasPreviewToggle).toBe(false);
    expect(config.component).toBeDefined();
  });

  it("falls back to CodeRenderer for unknown kinds", () => {
    const config = resolveRenderer("unknown");
    expect(config.language).toBe("plaintext");
    expect(config.hasPreviewToggle).toBe(false);
    expect(config.component).toBeDefined();
  });

  it("code and json share the same lazy component ref", () => {
    const codeConfig = resolveRenderer("code");
    const jsonConfig = resolveRenderer("json");
    expect(codeConfig.component).toBe(jsonConfig.component);
  });
});

describe("pickRendererCase", () => {
  it('returns "loading" when content is null', () => {
    const result = pickRendererCase({
      content: null,
      contentSize: 0,
      kind: "code",
    });
    expect(result).toBe("loading");
  });

  it('returns "render" for normal content within size limit', () => {
    const result = pickRendererCase({
      content: 'console.log("hello");',
      contentSize: 22,
      kind: "code",
    });
    expect(result).toBe("render");
  });

  it('returns "size-limit" when content exceeds code limit (500KB)', () => {
    const result = pickRendererCase({
      content: "x".repeat(600_000),
      contentSize: 600_000,
      kind: "code",
    });
    expect(result).toBe("size-limit");
  });

  it('returns "size-limit" when content exceeds markdown limit (200KB)', () => {
    const result = pickRendererCase({
      content: "x".repeat(250_000),
      contentSize: 250_000,
      kind: "markdown",
    });
    expect(result).toBe("size-limit");
  });

  it('returns "size-limit" for json at 500KB limit', () => {
    const result = pickRendererCase({
      content: "x".repeat(600_000),
      contentSize: 600_000,
      kind: "json",
    });
    expect(result).toBe("size-limit");
  });

  it('returns "size-limit" for html at 1MB limit', () => {
    const result = pickRendererCase({
      content: "x".repeat(1_100_000),
      contentSize: 1_100_000,
      kind: "html",
    });
    expect(result).toBe("size-limit");
  });

  it("uses contentSize for limit check, not content.length", () => {
    // contentSize reports over limit, even though content string might differ
    const result = pickRendererCase({
      content: "short",
      contentSize: 600_000,
      kind: "code",
    });
    expect(result).toBe("size-limit");
  });

  it('returns "render" for content exactly at limit boundary', () => {
    const limit = SIZE_LIMITS.code!;
    const result = pickRendererCase({
      content: "x".repeat(limit),
      contentSize: limit,
      kind: "code",
    });
    expect(result).toBe("render");
  });
});

describe("SIZE_LIMITS", () => {
  it("defines limits for all 9 artifact kinds", () => {
    expect(SIZE_LIMITS.markdown).toBe(200 * 1024);
    expect(SIZE_LIMITS.code).toBe(500 * 1024);
    expect(SIZE_LIMITS.html).toBe(1024 * 1024);
    expect(SIZE_LIMITS.react).toBe(500 * 1024);
    expect(SIZE_LIMITS.svg).toBe(500 * 1024);
    expect(SIZE_LIMITS.mermaid).toBe(500 * 1024);
    expect(SIZE_LIMITS.python).toBe(500 * 1024);
    expect(SIZE_LIMITS.json).toBe(500 * 1024);
    expect(SIZE_LIMITS.csv).toBe(500 * 1024);
  });
});
