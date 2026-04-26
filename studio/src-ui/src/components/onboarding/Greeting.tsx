/**
 * Time-aware greeting heading for the empty chat state.
 *
 * Renders a time-appropriate salutation ("Good morning / afternoon / evening")
 * using the Fraunces display typeface at 40px/500/1.1, centered horizontally.
 *
 * Accessibility:
 * - role="heading" aria-level={1} — landmark for screen readers
 *
 * Per UI-SPEC Section J:
 *   40px, weight 500, line-height 1.1, Fraunces/editorial font
 *   letter-spacing -0.025em, --fg-primary color, horizontally centered
 */
import { getGreeting } from "@/lib/onboarding";

interface GreetingProps {
  /** Optional user name appended after the greeting: "Good morning, Alex." */
  userName?: string;
}

/**
 * Greeting renders a time-aware heading for the onboarding empty state.
 */
export function Greeting({ userName }: GreetingProps) {
  const hour = new Date().getHours();
  const greeting = getGreeting(hour);
  const text = userName ? `${greeting}, ${userName}.` : `${greeting}.`;

  return (
    <h1
      role="heading"
      aria-level={1}
      className="text-center text-[var(--color-fg-primary)]"
      style={{
        fontFamily: "var(--font-editorial, 'Fraunces Variable', Fraunces, Georgia, serif)",
        fontSize: "40px",
        fontWeight: 500,
        lineHeight: 1.1,
        letterSpacing: "-0.025em",
      }}
    >
      {text}
    </h1>
  );
}
