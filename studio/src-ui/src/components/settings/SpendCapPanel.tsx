/**
 * SpendCapPanel -- spend cap configuration UI (AGT-13).
 *
 * Allows users to set a hard spend limit per session with a graceful model
 * downgrade at 100% (not a hard stop). Shows a warning toast at 80%.
 *
 * Wires to:
 *   - `useAgentStore` for spendCap state and setSpendCap / setSpendCapEnabled actions
 *   - `useModelStore` for available models (fallback model dropdown)
 *   - IPC `commands.setSpendCap(capUsd, fallbackModel)`:
 *       cap_usd = 0.0 is the backend disable signal.
 *       Store is updated only after a successful IPC round-trip.
 *
 * Design contract: 10-UI-SPEC.md §6 (Cost Ticker + Spend Cap section), AGT-13.
 */
import { useState, useEffect, useRef } from "react";
import { commands } from "../../ipc/bindings";
import { useAgentStore } from "../../stores/agent-store";
import { useModelStore } from "../../stores/model-store";

// ---------------------------------------------------------------------------
// Cost tier badge label (light models shown as "Light" etc.)
// ---------------------------------------------------------------------------
function costTierLabel(tier: string): string {
  switch (tier) {
    case "light":
      return "Light";
    case "medium":
      return "Medium";
    case "heavy":
      return "Heavy";
    default:
      return tier;
  }
}

// ---------------------------------------------------------------------------
// SpendCapPanel
// ---------------------------------------------------------------------------

/** Spend cap settings section rendered inside SettingsOverlay Agent tab. */
export function SpendCapPanel() {
  const spendCap = useAgentStore((s) => s.spendCap);
  const setSpendCap = useAgentStore((s) => s.setSpendCap);
  const setSpendCapEnabled = useAgentStore((s) => s.setSpendCapEnabled);
  const cost = useAgentStore((s) => s.cost);
  const availableModels = useModelStore((s) => s.availableModels);

  // ---------------------------------------------------------------------------
  // Local form state (mirrors store; only committed on Save)
  // ---------------------------------------------------------------------------
  const [enabled, setEnabled] = useState(spendCap.enabled);
  const [capAmount, setCapAmount] = useState(
    spendCap.capUsd > 0 ? spendCap.capUsd : 5.0,
  );
  const [fallbackModelId, setFallbackModelId] = useState<string>(
    spendCap.fallbackModelId ?? "",
  );
  const [capAmountError, setCapAmountError] = useState<string | null>(null);
  const [saveStatus, setSaveStatus] = useState<"idle" | "saving" | "saved" | "error">(
    "idle",
  );
  const [saveError, setSaveError] = useState<string | null>(null);
  const isSavingRef = useRef(false);

  // Sync local state when store changes externally
  useEffect(() => {
    setEnabled(spendCap.enabled);
    if (spendCap.capUsd > 0) setCapAmount(spendCap.capUsd);
    if (spendCap.fallbackModelId) setFallbackModelId(spendCap.fallbackModelId);
  }, [spendCap.enabled, spendCap.capUsd, spendCap.fallbackModelId]);

  // Default fallback to cheapest available model when models load
  useEffect(() => {
    if (!fallbackModelId && availableModels.length > 0) {
      const cheapest = availableModels.find((m) => m.costTier === "light");
      if (cheapest) setFallbackModelId(cheapest.id);
    }
  }, [availableModels, fallbackModelId]);

  // ---------------------------------------------------------------------------
  // Derived values
  // ---------------------------------------------------------------------------
  const capRatio = capAmount > 0 ? cost.costUsd / capAmount : 0;
  const capPercent = Math.min(Math.round(capRatio * 100), 100);
  const progressColor =
    capPercent >= 100
      ? "var(--color-error, #D96565)"
      : capPercent >= 80
        ? "var(--color-warning, #E0B050)"
        : "var(--color-success, #5FB580)";

  // ---------------------------------------------------------------------------
  // Handlers
  // ---------------------------------------------------------------------------
  function handleToggle() {
    const next = !enabled;
    setEnabled(next);
  }

  function handleCapAmountChange(e: React.ChangeEvent<HTMLInputElement>) {
    const raw = parseFloat(e.target.value);
    setCapAmount(isNaN(raw) ? 0 : raw);
    if (!isNaN(raw) && raw < 0.5) {
      setCapAmountError("Minimum cap is $0.50");
    } else {
      setCapAmountError(null);
    }
  }

  async function handleSave() {
    // Validate before saving
    if (enabled && capAmount < 0.5) {
      setCapAmountError("Minimum cap is $0.50");
      return;
    }

    // Prevent double-submit
    if (isSavingRef.current) return;
    isSavingRef.current = true;

    setSaveStatus("saving");
    setSaveError(null);

    // cap_usd = 0.0 is the backend disable signal.
    const capUsd = enabled ? capAmount : 0.0;
    const fallbackModel = enabled && fallbackModelId ? fallbackModelId : null;

    const result = await commands.setSpendCap(capUsd, fallbackModel);

    isSavingRef.current = false;

    if (result.status === "error") {
      setSaveStatus("error");
      setSaveError(result.error ?? "Failed to save spend cap");
      return;
    }

    // IPC succeeded — now update the store to reflect persisted state.
    if (!enabled) {
      setSpendCapEnabled(false);
    } else {
      setSpendCap(capAmount, fallbackModelId || undefined);
    }

    setSaveStatus("saved");
    setTimeout(() => setSaveStatus("idle"), 2000);
  }

  // ---------------------------------------------------------------------------
  // Render
  // ---------------------------------------------------------------------------
  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: "16px",
        padding: "0 0 8px 0",
      }}
    >
      {/* Section header */}
      <div>
        <h3
          style={{
            fontSize: "14px",
            fontWeight: 600,
            color: "var(--color-fg-primary, #F5F1EB)",
            margin: "0 0 4px 0",
          }}
        >
          Spend Cap
        </h3>
        <p
          style={{
            fontSize: "14px",
            fontWeight: 400,
            color: "var(--color-fg-secondary, #A8A29A)",
            margin: 0,
            lineHeight: 1.45,
          }}
        >
          Set a maximum spend per session. When reached, Helios will switch to a
          cheaper model.
        </p>
      </div>

      {/* Enable toggle */}
      <label
        style={{
          display: "flex",
          alignItems: "center",
          gap: "10px",
          cursor: "pointer",
          userSelect: "none",
        }}
      >
        <button
          role="switch"
          aria-checked={enabled}
          aria-label="Enable spend cap"
          onClick={handleToggle}
          style={{
            width: "36px",
            height: "20px",
            borderRadius: "10px",
            border: "none",
            cursor: "pointer",
            position: "relative",
            flexShrink: 0,
            backgroundColor: enabled
              ? "var(--color-accent, #E8833A)"
              : "var(--color-border-subtle, #2A2724)",
            transition: "background-color 200ms ease",
            padding: 0,
          }}
        >
          <span
            style={{
              position: "absolute",
              top: "2px",
              left: enabled ? "18px" : "2px",
              width: "16px",
              height: "16px",
              borderRadius: "50%",
              backgroundColor: "#fff",
              transition: "left 200ms ease",
              display: "block",
            }}
          />
        </button>
        <span
          style={{
            fontSize: "14px",
            fontWeight: 450,
            color: "var(--color-fg-primary, #F5F1EB)",
          }}
        >
          Enable spend cap
        </span>
      </label>

      {/* Cap amount + fallback model (only when enabled) */}
      {enabled && (
        <div
          style={{ display: "flex", flexDirection: "column", gap: "12px" }}
        >
          {/* Cap amount input */}
          <div>
            <label
              htmlFor="spend-cap-amount"
              style={{
                display: "block",
                fontSize: "12px",
                fontWeight: 500,
                color: "var(--color-fg-secondary, #A8A29A)",
                marginBottom: "6px",
              }}
            >
              Cap amount
            </label>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: "0",
                border: `1px solid ${
                  capAmountError
                    ? "var(--color-error, #D96565)"
                    : "var(--color-border-subtle, #2A2724)"
                }`,
                borderRadius: "6px",
                overflow: "hidden",
                backgroundColor: "var(--color-bg-raised, #24211E)",
                maxWidth: "160px",
              }}
            >
              <span
                style={{
                  padding: "6px 8px",
                  fontSize: "14px",
                  color: "var(--color-fg-secondary, #A8A29A)",
                  borderRight:
                    "1px solid var(--color-border-subtle, #2A2724)",
                  backgroundColor: "var(--color-bg-panel, #1A1816)",
                  flexShrink: 0,
                }}
              >
                $
              </span>
              <input
                id="spend-cap-amount"
                type="number"
                step={0.5}
                min={0.5}
                value={capAmount}
                onChange={handleCapAmountChange}
                style={{
                  padding: "6px 8px",
                  fontSize: "14px",
                  fontFamily: "var(--font-mono, monospace)",
                  color: "var(--color-fg-primary, #F5F1EB)",
                  backgroundColor: "transparent",
                  border: "none",
                  outline: "none",
                  width: "100%",
                  minWidth: 0,
                }}
              />
            </div>
            {capAmountError && (
              <p
                style={{
                  fontSize: "11px",
                  color: "var(--color-error, #D96565)",
                  margin: "4px 0 0 0",
                }}
              >
                {capAmountError}
              </p>
            )}
          </div>

          {/* Fallback model dropdown */}
          <div>
            <label
              htmlFor="spend-cap-fallback"
              style={{
                display: "block",
                fontSize: "12px",
                fontWeight: 500,
                color: "var(--color-fg-secondary, #A8A29A)",
                marginBottom: "6px",
              }}
            >
              Fallback model when cap reached
            </label>
            <select
              id="spend-cap-fallback"
              value={fallbackModelId}
              onChange={(e) => setFallbackModelId(e.target.value)}
              disabled={availableModels.length === 0}
              style={{
                width: "100%",
                maxWidth: "320px",
                padding: "6px 10px",
                fontSize: "14px",
                color: "var(--color-fg-primary, #F5F1EB)",
                backgroundColor: "var(--color-bg-raised, #24211E)",
                border:
                  "1px solid var(--color-border-subtle, #2A2724)",
                borderRadius: "6px",
                outline: "none",
                cursor: "pointer",
                appearance: "auto",
              }}
            >
              {availableModels.length === 0 ? (
                <option value="">No models configured</option>
              ) : (
                availableModels.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name} · {costTierLabel(m.costTier)}
                  </option>
                ))
              )}
            </select>
          </div>

          {/* Behavior description */}
          <div
            style={{
              padding: "10px 12px",
              borderRadius: "6px",
              backgroundColor: "var(--color-bg-raised, #24211E)",
              border: "1px solid var(--color-border-subtle, #2A2724)",
            }}
          >
            <p
              style={{
                fontSize: "11px",
                color: "var(--color-fg-tertiary, #6E6963)",
                margin: 0,
                lineHeight: 1.55,
              }}
            >
              At 80% of cap: warning toast
              <br />
              At 100%: switches to fallback model (graceful downgrade — agent
              continues with cheaper model)
              <br />
              You can override the cap mid-session at any time
            </p>
          </div>
        </div>
      )}

      {/* Current session stats */}
      <div>
        <p
          style={{
            fontSize: "12px",
            fontWeight: 500,
            color: "var(--color-fg-secondary, #A8A29A)",
            margin: "0 0 6px 0",
          }}
        >
          Current session
        </p>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "10px",
          }}
        >
          <span
            style={{
              fontFamily: "var(--font-mono, monospace)",
              fontSize: "11px",
              color:
                capPercent >= 100
                  ? "var(--color-error, #D96565)"
                  : capPercent >= 80
                    ? "var(--color-warning, #E0B050)"
                    : "var(--color-fg-secondary, #A8A29A)",
            }}
          >
            ${cost.costUsd.toFixed(2)} /{" "}
            {enabled ? `$${capAmount.toFixed(2)}` : "no cap"}
          </span>
          {enabled && capAmount > 0 && (
            <div
              style={{
                flex: 1,
                height: "4px",
                borderRadius: "2px",
                backgroundColor: "var(--color-bg-panel, #1A1816)",
                overflow: "hidden",
                maxWidth: "160px",
              }}
            >
              <div
                style={{
                  height: "100%",
                  width: `${capPercent}%`,
                  backgroundColor: progressColor,
                  transition: "width 300ms ease, background-color 300ms ease",
                  borderRadius: "2px",
                }}
              />
            </div>
          )}
        </div>
      </div>

      {/* Save button */}
      <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
        <button
          onClick={() => void handleSave()}
          disabled={!!capAmountError || saveStatus === "saving"}
          style={{
            padding: "7px 16px",
            fontSize: "14px",
            fontWeight: 500,
            color:
              saveStatus === "saved"
                ? "var(--color-success, #5FB580)"
                : saveStatus === "error"
                  ? "var(--color-error, #D96565)"
                  : "var(--color-fg-primary, #F5F1EB)",
            backgroundColor:
              saveStatus === "saved" || saveStatus === "error"
                ? "transparent"
                : "var(--color-accent, #E8833A)",
            border:
              saveStatus === "saved"
                ? "1px solid var(--color-success, #5FB580)"
                : saveStatus === "error"
                  ? "1px solid var(--color-error, #D96565)"
                  : "1px solid var(--color-accent, #E8833A)",
            borderRadius: "6px",
            cursor: capAmountError || saveStatus === "saving" ? "not-allowed" : "pointer",
            opacity: capAmountError || saveStatus === "saving" ? 0.5 : 1,
            transition: "background-color 200ms ease, color 200ms ease, border-color 200ms ease",
          }}
        >
          {saveStatus === "saving"
            ? "Saving..."
            : saveStatus === "saved"
              ? "Spend cap updated"
              : saveStatus === "error"
                ? "Save failed — retry"
                : "Save"}
        </button>
        {saveStatus === "error" && saveError && (
          <p
            style={{
              fontSize: "11px",
              color: "var(--color-error, #D96565)",
              margin: 0,
            }}
          >
            {saveError}
          </p>
        )}
      </div>
    </div>
  );
}
