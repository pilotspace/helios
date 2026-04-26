/**
 * Onboarding components barrel export.
 *
 * Provides:
 * - Greeting: time-aware heading for the empty chat state
 * - SuggestionChips: four prompt-starter chips that pre-fill Composer
 * - FirstArtifactToast: one-time celebration toast (localStorage gate)
 * - triggerFirstArtifactToast: call-site function for showing the toast
 */
export { Greeting } from "./Greeting";
export { SuggestionChips } from "./SuggestionChips";
export { FirstArtifactToast, triggerFirstArtifactToast } from "./FirstArtifactToast";
