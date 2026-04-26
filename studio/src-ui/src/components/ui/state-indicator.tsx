/**
 * StateIndicator — colorblind-safe status indicator.
 *
 * Displays one of 8 states using both a distinct icon shape AND color, so the
 * indicator is never color-only (WCAG 2.1 SC 1.4.1 Use of Color).
 *
 * Each state maps to a unique Lucide icon so that shape alone conveys the
 * semantic meaning, regardless of color perception.
 *
 * Accessibility contract:
 *   - Wrapping `<span>` carries `role="img"` and `aria-label`.
 *   - `aria-label` is `"<Capitalized state>"` with no description, or
 *     `"<Capitalized state>: <description>"` when `description` is provided.
 *   - The inner SVG icon has `aria-hidden="true"` so screen readers skip it
 *     and use the wrapper's label instead.
 *
 * @module
 */

import {
  CheckCircle,
  AlertTriangle,
  XCircle,
  Loader,
  MinusCircle,
  Wifi,
  WifiOff,
  Clock,
} from "lucide-react";
import type { LucideProps } from "lucide-react";
import { useReducedMotion } from "../../hooks/use-reduced-motion";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** The 8 supported indicator states. */
export type IndicatorState =
  | "success"
  | "warning"
  | "error"
  | "running"
  | "disabled"
  | "connected"
  | "failed"
  | "pending";

/** Available sizes for the indicator icon. */
export type IndicatorSize = "sm" | "md" | "lg";

const SIZE_MAP: Record<IndicatorSize, number> = {
  sm: 12,
  md: 16,
  lg: 20,
};

// ---------------------------------------------------------------------------
// Icon and color configuration
// ---------------------------------------------------------------------------

interface StateConfig {
  /** Lucide icon component for this state. */
  Icon: React.FC<LucideProps>;
  /** CSS color value for the icon. */
  color: string;
}

const STATE_CONFIG: Record<IndicatorState, StateConfig> = {
  success: {
    Icon: CheckCircle,
    color: "var(--color-success, #4ade80)",
  },
  warning: {
    Icon: AlertTriangle,
    color: "var(--color-warning, #fbbf24)",
  },
  error: {
    Icon: XCircle,
    color: "var(--color-error, #f87171)",
  },
  running: {
    Icon: Loader,
    color: "var(--color-accent, #d4a574)",
  },
  disabled: {
    Icon: MinusCircle,
    color: "var(--color-fg-tertiary, #6e6963)",
  },
  connected: {
    Icon: Wifi,
    color: "var(--color-success, #4ade80)",
  },
  failed: {
    Icon: WifiOff,
    color: "var(--color-error, #f87171)",
  },
  pending: {
    Icon: Clock,
    color: "var(--color-fg-secondary, #a8a29a)",
  },
};

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface StateIndicatorProps {
  /**
   * The state to display. Determines both the icon shape and the color.
   * Shape is always distinct to ensure the indicator is not color-only (SC 1.4.1).
   */
  state: IndicatorState;

  /**
   * Optional human-readable description appended to the aria-label.
   * When provided: `aria-label="<State>: <description>"`.
   * When omitted: `aria-label="<State>"`.
   */
  description?: string;

  /**
   * Size of the icon. Defaults to `"md"` (16px).
   * - `"sm"`: 12px
   * - `"md"`: 16px (default)
   * - `"lg"`: 20px
   */
  size?: IndicatorSize;

  /** Additional CSS class names applied to the wrapping span. */
  className?: string;
}

/**
 * Renders a colorblind-safe status indicator with an accessible label.
 *
 * Uses both icon shape and color to convey state — never color alone.
 * The wrapping span carries `role="img"` and `aria-label` for screen readers.
 * The inner SVG has `aria-hidden="true"` so screen readers use the wrapper label.
 *
 * @example
 * // Without description
 * <StateIndicator state="success" />
 * // aria-label="Success"
 *
 * @example
 * // With description
 * <StateIndicator state="connected" description="API key connected" />
 * // aria-label="Connected: API key connected"
 */
export function StateIndicator({
  state,
  description,
  size = "md",
  className,
}: StateIndicatorProps) {
  const reducedMotion = useReducedMotion();
  const { Icon, color } = STATE_CONFIG[state];
  const iconSize = SIZE_MAP[size];

  // Build accessible label: "Success" or "Connected: key connected"
  const capitalized = state.charAt(0).toUpperCase() + state.slice(1);
  const ariaLabel = description ? `${capitalized}: ${description}` : capitalized;

  // The "running" state uses a spin animation, respecting reduced motion preference.
  const isAnimated = state === "running" && !reducedMotion;

  return (
    <span
      role="img"
      aria-label={ariaLabel}
      className={className}
      style={{ display: "inline-flex", alignItems: "center" }}
    >
      <Icon
        size={iconSize}
        aria-hidden="true"
        color={color}
        style={isAnimated ? { animation: "spin 1s linear infinite" } : undefined}
      />
    </span>
  );
}
