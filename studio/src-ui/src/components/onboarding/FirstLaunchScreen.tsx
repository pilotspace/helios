/**
 * FirstLaunchScreen — full-screen BYOK entry point shown on first launch.
 *
 * Shown when: no API providers are configured AND first launch has not been
 * dismissed. Parent component (Shell) is responsible for rendering this
 * conditionally based on those checks.
 *
 * Layout: full-screen centered, fixed inset-0, flex items-center justify-center.
 *
 * UI-SPEC (13-UI-SPEC §BYOK Setup Within 60 Seconds):
 * - Primary CTA: "Add your own API keys" (accent fill) → opens Settings → Models
 * - Secondary CTA: "Start Pro trial — 7 days free" (border style, disabled in v1)
 * - Skip link: "Skip for now, I'll add keys later" (text link)
 *
 * Keyboard: Tab moves Primary → Secondary → Skip (3 presses max per SESS-05).
 */
import { markFirstLaunchDismissed } from "@/lib/onboarding";

/** Props for FirstLaunchScreen. */
export interface FirstLaunchScreenProps {
  /** Called when user clicks "Add your own API keys". Opens Settings → Models tab. */
  onAddKeys: () => void;
  /**
   * Called when user clicks "Skip for now, I'll add keys later".
   * Marks first launch as dismissed so screen never re-appears.
   */
  onSkip: () => void;
}

/**
 * Full-screen first-launch screen.
 *
 * Displayed over the shell when the user has not yet added any API provider
 * and has not previously dismissed this screen.
 */
export function FirstLaunchScreen({ onAddKeys, onSkip }: FirstLaunchScreenProps) {
  function handleSkip() {
    markFirstLaunchDismissed();
    onSkip();
  }

  return (
    <div
      role="dialog"
      aria-label="Welcome to Helios"
      aria-modal="true"
      style={{
        position: "fixed",
        inset: 0,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: "var(--bg-deep, #0F0E0D)",
        zIndex: 50,
        padding: "var(--spacing-3xl, 64px)",
      }}
    >
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          gap: "var(--spacing-lg, 24px)",
          maxWidth: "400px",
          width: "100%",
          textAlign: "center",
        }}
      >
        {/* Heading */}
        <h1
          role="heading"
          aria-level={1}
          style={{
            margin: 0,
            fontSize: "40px",
            fontWeight: 500,
            lineHeight: 1.1,
            letterSpacing: "-0.025em",
            color: "var(--fg-primary, #F5F1EB)",
            fontFamily: "var(--font-display, Fraunces, serif)",
          }}
        >
          Welcome to Helios
        </h1>

        {/* Subtitle */}
        <p
          style={{
            margin: 0,
            fontSize: "15px",
            fontWeight: 400,
            lineHeight: 1.55,
            color: "var(--fg-secondary, #A8A29A)",
            fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
          }}
        >
          Bring your own API key to get started.
        </p>

        {/* Button group */}
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: "var(--spacing-sm, 8px)",
            width: "100%",
          }}
        >
          {/* Primary CTA */}
          <button
            type="button"
            onClick={onAddKeys}
            aria-label="Add your own API keys"
            style={{
              height: "44px",
              padding: "0 var(--spacing-md, 16px)",
              backgroundColor: "var(--color-accent, #E8833A)",
              border: "none",
              borderRadius: "8px",
              fontSize: "15px",
              fontWeight: 500,
              color: "#FFFFFF",
              cursor: "pointer",
              fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
              width: "100%",
            }}
          >
            Add your own API keys
          </button>

          {/* Secondary CTA — disabled in v1 */}
          <button
            type="button"
            disabled
            aria-label="Start Pro trial — coming soon"
            title="Coming soon"
            style={{
              height: "44px",
              padding: "0 var(--spacing-md, 16px)",
              backgroundColor: "transparent",
              border: "1px solid var(--border-subtle, #2A2724)",
              borderRadius: "8px",
              fontSize: "15px",
              fontWeight: 500,
              color: "var(--fg-tertiary, #6E6963)",
              cursor: "not-allowed",
              fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
              width: "100%",
              opacity: 0.5,
            }}
          >
            Start Pro trial — 7 days free
          </button>
        </div>

        {/* Skip link */}
        <button
          type="button"
          onClick={handleSkip}
          aria-label="Skip for now, I'll add keys later"
          style={{
            background: "none",
            border: "none",
            padding: 0,
            fontSize: "13px",
            fontWeight: 450,
            lineHeight: 1.4,
            color: "var(--fg-secondary, #A8A29A)",
            cursor: "pointer",
            fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
            textDecoration: "underline",
          }}
        >
          Skip for now, I&apos;ll add keys later
        </button>
      </div>
    </div>
  );
}
