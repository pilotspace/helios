/**
 * ModelProviders -- settings section listing all BYOK model providers.
 *
 * Shows 8 providers grouped into cloud (5) and local (3) sections.
 * Each provider renders as a ProviderRow with key input, validation,
 * and endpoint configuration.
 *
 * Empty state: shown when no providers have keys configured.
 * Populated state: cloud section + divider + local section.
 *
 * Per UI-SPEC Copywriting Contract:
 * - Section heading: "Model Providers" (20px/600, -0.01em)
 * - Empty state: "Add your first API key to start chatting"
 * - Empty body: "Use any model -- Anthropic, OpenAI, Gemini, or a local model on your machine."
 */
import { useEffect } from "react";
import { ProviderRow } from "./ProviderRow";
import { useProviderSettings } from "../../hooks/use-provider-settings";
import type { ProviderEntry } from "../../ipc/bindings";

// ---------------------------------------------------------------------------
// Provider grouping helpers
// ---------------------------------------------------------------------------

function isCloud(p: ProviderEntry): boolean {
  return p.kind === "cloud";
}

function isLocal(p: ProviderEntry): boolean {
  return p.kind === "local";
}

function hasAnyConfigured(providers: ProviderEntry[]): boolean {
  return providers.some((p) => p.status === "active" || p.has_key);
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function ModelProviders() {
  const {
    providers,
    loading,
    validation,
    addKey,
    removeKey,
    validateKey,
    setEndpoint,
    resetValidation,
    refreshProviders,
  } = useProviderSettings();

  // Fetch providers on mount
  useEffect(() => {
    void refreshProviders();
  }, [refreshProviders]);

  const cloudProviders = providers.filter(isCloud);
  const localProviders = providers.filter(isLocal);
  const anyConfigured = hasAnyConfigured(providers);

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Section heading */}
      <h2
        style={{
          fontSize: "20px",
          fontWeight: 600,
          lineHeight: 1.3,
          letterSpacing: "-0.01em",
          color: "var(--color-fg-primary)",
          margin: 0,
        }}
      >
        Model Providers
      </h2>

      {/* Empty state -- no providers configured */}
      {!anyConfigured && providers.length > 0 && (
        <div
          className="flex flex-col items-center justify-center text-center py-[48px]"
          style={{ gap: "12px" }}
        >
          {/* Subtle key icon placeholder */}
          <div
            className="flex items-center justify-center rounded-full"
            style={{
              width: "48px",
              height: "48px",
              backgroundColor: "var(--color-bg-raised)",
              color: "var(--color-fg-tertiary)",
              fontSize: "24px",
            }}
          >
            {"\u{1F511}"}
          </div>
          <h3
            style={{
              fontSize: "15px",
              fontWeight: 600,
              color: "var(--color-fg-primary)",
              margin: 0,
            }}
          >
            Add your first API key to start chatting
          </h3>
          <p
            style={{
              fontSize: "13px",
              fontWeight: 400,
              color: "var(--color-fg-secondary)",
              margin: 0,
              maxWidth: "360px",
            }}
          >
            {"Use any model — Anthropic, OpenAI, Gemini, or a local model on your machine."}
          </p>
        </div>
      )}

      {/* Cloud providers section */}
      {cloudProviders.length > 0 && (
        <div>
          <div
            style={{
              fontSize: "11px",
              fontWeight: 600,
              color: "var(--color-fg-tertiary)",
              textTransform: "uppercase" as const,
              letterSpacing: "0.04em",
              marginBottom: "8px",
              paddingLeft: "16px",
            }}
          >
            Cloud
          </div>
          <div className="border-t border-[var(--color-border-subtle)]">
            {cloudProviders.map((provider) => (
              <ProviderRow
                key={provider.id}
                provider={provider}
                isLoading={loading.get(provider.id) ?? false}
                validationState={
                  validation.get(provider.id) ?? { status: "idle" as const }
                }
                onAddKey={addKey}
                onRemoveKey={removeKey}
                onValidateKey={validateKey}
                onSetEndpoint={setEndpoint}
                onResetValidation={resetValidation}
                onRefreshProviders={refreshProviders}
              />
            ))}
          </div>
        </div>
      )}

      {/* Local providers section */}
      {localProviders.length > 0 && (
        <div>
          <div
            style={{
              fontSize: "11px",
              fontWeight: 600,
              color: "var(--color-fg-tertiary)",
              textTransform: "uppercase" as const,
              letterSpacing: "0.04em",
              marginBottom: "8px",
              paddingLeft: "16px",
            }}
          >
            Local
          </div>
          <div className="border-t border-[var(--color-border-subtle)]">
            {localProviders.map((provider) => (
              <ProviderRow
                key={provider.id}
                provider={provider}
                isLoading={loading.get(provider.id) ?? false}
                validationState={
                  validation.get(provider.id) ?? { status: "idle" as const }
                }
                onAddKey={addKey}
                onRemoveKey={removeKey}
                onValidateKey={validateKey}
                onSetEndpoint={setEndpoint}
                onResetValidation={resetValidation}
                onRefreshProviders={refreshProviders}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
