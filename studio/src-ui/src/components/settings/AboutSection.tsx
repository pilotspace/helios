/**
 * AboutSection — Settings → General → About panel.
 *
 * UI-SPEC §Auto-Updater UI Contract (SHL-07):
 * - Version display: "Helios Studio v{version}"
 * - "Check for Updates" button: invokes `check_for_updates` IPC command
 * - Spinner during check, inline state (checking / up-to-date / available)
 * - "Reset onboarding tips" button (placeholder for Plan 13-05)
 *
 * ARIA:
 * - Check button: aria-label="Check for Updates" (loading: aria-label="Checking for updates…" + disabled)
 * - Result region: aria-live="polite" for inline status text
 */
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { UpdaterToast } from "@/components/updater/UpdaterToast";

/** App version constant injected by Vite at build time. */
declare const __APP_VERSION__: string | undefined;
const APP_VERSION =
  typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "0.1.0";

type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "up-to-date" }
  | { kind: "available"; version: string }
  | { kind: "error"; message: string };

type UpdateCheckResult =
  | { kind: "UpdateAvailable"; version: string; body: string | null }
  | { kind: "UpToDate" };

/**
 * About section for the Settings General group.
 *
 * Shows the current version and a "Check for Updates" button that invokes
 * the Tauri `check_for_updates` command and displays inline status feedback.
 */
export function AboutSection() {
  const [updateState, setUpdateState] = useState<UpdateState>({ kind: "idle" });

  async function handleCheckForUpdates() {
    setUpdateState({ kind: "checking" });
    try {
      const result = await invoke<UpdateCheckResult>("check_for_updates");
      if (result.kind === "UpdateAvailable") {
        setUpdateState({ kind: "available", version: result.version });
      } else {
        setUpdateState({ kind: "up-to-date" });
        // Revert after 3 seconds per UI-SPEC
        setTimeout(() => setUpdateState({ kind: "idle" }), 3000);
      }
    } catch (err) {
      setUpdateState({
        kind: "error",
        message: err instanceof Error ? err.message : String(err),
      });
    }
  }

  function handleInstall() {
    // Fire and forget: the app will relaunch once download completes.
    void invoke("install_update").catch((err: unknown) => {
      setUpdateState({
        kind: "error",
        message: err instanceof Error ? err.message : String(err),
      });
    });
  }

  function handleDismissUpdate() {
    setUpdateState({ kind: "idle" });
  }

  function handleResetOnboardingTips() {
    // Placeholder for Plan 13-05: clear all helios_tooltip_dismissed_* keys.
    const keysToRemove: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (key?.startsWith("helios_tooltip_dismissed_")) {
        keysToRemove.push(key);
      }
    }
    keysToRemove.forEach((k) => localStorage.removeItem(k));
  }

  const isChecking = updateState.kind === "checking";

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Section heading */}
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary,#F5F1EB)" }}
      >
        About
      </h2>

      {/* Version row */}
      <div
        className="rounded-[12px] border p-[16px] flex flex-col gap-[16px]"
        style={{
          backgroundColor: "var(--bg-raised,#24211E)",
          borderColor: "var(--border-subtle,#2A2724)",
        }}
      >
        {/* Version display */}
        <div className="flex items-center justify-between">
          <span
            className="text-[14px] font-medium"
            style={{ color: "var(--fg-primary,#F5F1EB)" }}
          >
            Helios Studio
          </span>
          <span
            className="text-[12px] font-[450]"
            style={{ color: "var(--fg-tertiary,#6E6963)" }}
          >
            v{APP_VERSION}
          </span>
        </div>

        {/* Check for Updates button + inline status */}
        <div className="flex flex-col gap-[8px]">
          <button
            type="button"
            onClick={() => void handleCheckForUpdates()}
            disabled={isChecking}
            aria-label={isChecking ? "Checking for updates…" : "Check for Updates"}
            className="flex items-center justify-center gap-[8px] rounded-[8px] text-[13px] font-medium"
            style={{
              height: "36px",
              padding: "0 16px",
              backgroundColor: "var(--bg-panel,#1A1816)",
              border: "1px solid var(--border-subtle,#2A2724)",
              color: isChecking
                ? "var(--fg-secondary,#A8A29A)"
                : "var(--fg-primary,#F5F1EB)",
              cursor: isChecking ? "not-allowed" : "pointer",
              opacity: isChecking ? 0.7 : 1,
              alignSelf: "flex-start",
            }}
          >
            {isChecking && (
              /* Simple CSS spinner */
              <span
                aria-hidden="true"
                style={{
                  display: "inline-block",
                  width: "14px",
                  height: "14px",
                  border: "2px solid var(--border-subtle,#2A2724)",
                  borderTopColor: "#E8833A",
                  borderRadius: "50%",
                  animation: "spin 0.7s linear infinite",
                }}
              />
            )}
            {isChecking ? "Checking for updates…" : "Check for Updates"}
          </button>

          {/* Inline status region */}
          <div aria-live="polite" aria-atomic="true">
            {updateState.kind === "up-to-date" && (
              <p
                className="text-[12px]"
                style={{ color: "var(--fg-secondary,#A8A29A)", margin: 0 }}
              >
                You&apos;re up to date.
              </p>
            )}
            {updateState.kind === "error" && (
              <p
                className="text-[12px]"
                style={{ color: "#D96565", margin: 0 }}
              >
                {updateState.message}
              </p>
            )}
            {updateState.kind === "available" && (
              <UpdaterToast
                version={updateState.version}
                onInstall={handleInstall}
                onDismiss={handleDismissUpdate}
              />
            )}
          </div>
        </div>

        {/* Reset onboarding tips */}
        <div
          style={{
            borderTop: "1px solid var(--border-subtle,#2A2724)",
            paddingTop: "16px",
          }}
        >
          <button
            type="button"
            onClick={handleResetOnboardingTips}
            aria-label="Reset onboarding tips"
            className="text-[13px] font-[450]"
            style={{
              background: "none",
              border: "none",
              color: "var(--fg-secondary,#A8A29A)",
              cursor: "pointer",
              padding: 0,
            }}
          >
            Reset onboarding tips
          </button>
        </div>
      </div>

      {/* CSS keyframe for spinner */}
      <style>{`
        @keyframes spin { to { transform: rotate(360deg); } }
        @media (prefers-reduced-motion: reduce) {
          @keyframes spin { to { transform: none; } }
        }
      `}</style>
    </div>
  );
}
