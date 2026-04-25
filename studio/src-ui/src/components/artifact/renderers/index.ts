/**
 * Barrel export for artifact renderers.
 *
 * Re-exports the RendererRouter component (main entry point for artifact
 * content rendering), the pure routing function, and fallback components.
 */
export { RendererRouter, resolveRenderer, pickRendererCase, SIZE_LIMITS } from "./RendererRouter";
export type { RendererConfig } from "./RendererRouter";
export { LoadingFallback, SizeLimitBanner } from "./LoadingFallback";
