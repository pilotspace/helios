/**
 * UpdaterToast — non-blocking update available notification.
 *
 * UI-SPEC §Auto-Updater UI Contract (SHL-07):
 * - Position: bottom-right, 16px from edge (managed by sonner caller)
 * - Width: 320px
 * - Padding: 12px vertical / 16px horizontal
 * - Background: var(--color-bg-panel, #1A1816)
 * - Border: 1px var(--color-border-subtle) + 2px left accent #E8833A
 * - Border radius: 8px
 * - role="status" aria-live="polite" aria-label="Update available: Helios {version}"
 * - Primary CTA: "Install & Relaunch" (accent fill)
 * - Secondary: "Later" (text button, --fg-secondary)
 * - Escape key dismisses
 * - Reduced motion: 80ms opacity slide-in (managed by sonner/CSS)
 */

export interface UpdaterToastProps {
  /** Incoming version string, e.g. "0.2.0". */
  version: string;
  /** Called when the user clicks "Install & Relaunch". */
  onInstall: () => void;
  /** Called when the user dismisses via "Later" or Escape. */
  onDismiss: () => void;
}

/**
 * Displays an update available toast per UI-SPEC §Auto-Updater UI Contract.
 *
 * Intended to be rendered inside a sonner `toast.custom()` call so that
 * sonner handles positioning, stacking, and entrance animation.
 *
 * The root element carries `role="status"` and `aria-live="polite"` so
 * screen readers announce the notification on appearance without interrupting
 * current focus (aria-atomic is true implicitly for status role).
 */
export function UpdaterToast({ version, onInstall, onDismiss }: UpdaterToastProps) {
  function handleKeyDown(e: React.KeyboardEvent<HTMLDivElement>) {
    if (e.key === "Escape") {
      onDismiss();
    }
  }

  return (
    <div
      role="status"
      aria-live="polite"
      aria-label={`Update available: Helios ${version}`}
      onKeyDown={handleKeyDown}
      tabIndex={-1}
      style={{
        width: "320px",
        padding: "12px 16px",
        backgroundColor: "var(--color-bg-panel, #1A1816)",
        border: "1px solid var(--color-border-subtle, #2A2724)",
        borderLeft: "2px solid #E8833A",
        borderRadius: "8px",
        display: "flex",
        flexDirection: "column",
        gap: "8px",
      }}
    >
      {/* Heading */}
      <p
        style={{
          margin: 0,
          fontSize: "14px",
          fontWeight: 600,
          lineHeight: 1.3,
          color: "var(--fg-primary, #F5F1EB)",
        }}
      >
        Update available
      </p>

      {/* Body copy */}
      <p
        style={{
          margin: 0,
          fontSize: "13px",
          fontWeight: 400,
          lineHeight: 1.45,
          color: "var(--fg-secondary, #A8A29A)",
        }}
      >
        {`Helios ${version} is ready to install.`}
      </p>

      {/* CTA row */}
      <div style={{ display: "flex", gap: "8px", marginTop: "4px" }}>
        {/* Primary: Install & Relaunch */}
        <button
          type="button"
          onClick={onInstall}
          aria-label="Install & Relaunch"
          style={{
            flex: 1,
            height: "32px",
            backgroundColor: "#E8833A",
            color: "#0F0E0D",
            border: "none",
            borderRadius: "6px",
            fontSize: "13px",
            fontWeight: 600,
            cursor: "pointer",
          }}
        >
          Install &amp; Relaunch
        </button>

        {/* Secondary: Later */}
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Later"
          style={{
            height: "32px",
            padding: "0 12px",
            backgroundColor: "transparent",
            color: "var(--fg-secondary, #A8A29A)",
            border: "none",
            borderRadius: "6px",
            fontSize: "13px",
            fontWeight: 450,
            cursor: "pointer",
          }}
        >
          Later
        </button>
      </div>
    </div>
  );
}
