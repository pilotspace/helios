/**
 * ProviderRow -- expandable row for a single model provider in settings.
 *
 * Handles both cloud providers (API key input) and local providers
 * (endpoint URL + optional API key). Implements the full lifecycle:
 * collapsed (unconfigured), expanded (key input), and active (key set).
 *
 * Per UI-SPEC Section 5:
 * - Collapsed: 56px height, provider icon + name + "Add key" / status
 * - Expanded: key input (password + eye toggle), "Test & save", validation chip
 * - Local: additional endpoint URL input with localhost prefill
 *
 * Security (T-05-12):
 * - Input type="password" by default; reveal requires explicit click
 * - autocomplete="off" prevents browser storage
 * - API key cleared from React state after successful save
 */
import { useState, useCallback, useId, useMemo } from "react";
import { Eye, EyeOff, Plus, X, RefreshCw, Search, Settings2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { KeyValidationChip } from "./KeyValidationChip";
import { commands } from "../../ipc/bindings";
import type { ProviderEntry, ModelInfo } from "../../ipc/bindings";
import type { ValidationState } from "../../hooks/use-provider-settings";

// ---------------------------------------------------------------------------
// Default endpoint URLs for local providers
// ---------------------------------------------------------------------------

const LOCAL_ENDPOINT_DEFAULTS: Record<string, string> = {
  ollama: "http://localhost:11434",
  vllm: "http://localhost:8000",
  lmstudio: "http://localhost:1234",
};

// ---------------------------------------------------------------------------
// ModelRow component -- single model entry with edit/delete actions
// ---------------------------------------------------------------------------

interface ModelRowProps {
  model: ModelInfo;
  providerId: string;
  isLocal: boolean;
  isEditing: boolean;
  onToggleEdit: () => void;
  onRefresh: () => Promise<void>;
}

function ModelRow({
  model,
  providerId,
  isLocal,
  isEditing,
  onToggleEdit,
  onRefresh,
}: ModelRowProps) {
  const [editName, setEditName] = useState(model.name);
  const [editContextWindow, setEditContextWindow] = useState(
    model.context_window.toString()
  );

  const handleSave = async () => {
    await commands.updateModel(
      providerId,
      model.id,
      editName !== model.name ? editName : null,
      editContextWindow !== model.context_window.toString()
        ? parseInt(editContextWindow, 10)
        : null,
      null,
      null
    );
    await onRefresh();
    onToggleEdit();
  };

  const handleDelete = async () => {
    await commands.removeModel(providerId, model.id);
    await onRefresh();
  };

  if (isEditing) {
    return (
      <div
        className="p-[8px] rounded bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)]"
        style={{ fontSize: "12px" }}
      >
        <div className="flex flex-col gap-[8px]">
          <div>
            <label className="block mb-[2px] text-[var(--color-fg-tertiary)]">
              Display Name
            </label>
            <input
              type="text"
              value={editName}
              onChange={(e) => setEditName(e.target.value)}
              className="w-full bg-[var(--color-bg-base)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] outline-none focus:border-[var(--color-border-strong)]"
              style={{
                height: "28px",
                borderRadius: "4px",
                padding: "0 8px",
                fontSize: "12px",
              }}
            />
          </div>
          <div>
            <label className="block mb-[2px] text-[var(--color-fg-tertiary)]">
              Context Window
            </label>
            <input
              type="number"
              value={editContextWindow}
              onChange={(e) => setEditContextWindow(e.target.value)}
              className="w-full bg-[var(--color-bg-base)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] outline-none focus:border-[var(--color-border-strong)]"
              style={{
                height: "28px",
                borderRadius: "4px",
                padding: "0 8px",
                fontSize: "12px",
              }}
            />
          </div>
          <div className="flex justify-end gap-[8px]">
            <button
              type="button"
              onClick={onToggleEdit}
              className="px-[8px] py-[4px] rounded text-[var(--color-fg-secondary)] hover:bg-[var(--color-bg-base)]"
              style={{ fontSize: "11px" }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => void handleSave()}
              className="px-[8px] py-[4px] rounded bg-[var(--color-accent)] text-[var(--color-fg-primary)]"
              style={{ fontSize: "11px" }}
            >
              Save
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div
      className="group flex items-center justify-between px-[8px] py-[6px] rounded hover:bg-[var(--color-bg-raised)]"
      style={{ fontSize: "12px" }}
    >
      <div className="flex items-center gap-[8px]">
        <span
          className="font-mono text-[var(--color-fg-primary)]"
          style={{ fontSize: "11px" }}
        >
          {model.id}
        </span>
        <span className="text-[var(--color-fg-tertiary)]">{model.name}</span>
        {isLocal && (
          <span
            className="px-[4px] py-[1px] rounded text-[10px] font-medium bg-[var(--color-success-muted)] text-[var(--color-success)]"
          >
            Free
          </span>
        )}
      </div>
      <div className="flex items-center gap-[4px] opacity-0 group-hover:opacity-100 transition-opacity">
        <button
          type="button"
          onClick={onToggleEdit}
          className="p-[4px] rounded text-[var(--color-fg-tertiary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-base)]"
          title="Edit model"
        >
          <Settings2 size={12} />
        </button>
        <button
          type="button"
          onClick={() => void handleDelete()}
          className="p-[4px] rounded text-[var(--color-fg-tertiary)] hover:text-[var(--color-error)] hover:bg-[var(--color-bg-base)]"
          title="Remove model"
        >
          <X size={12} />
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface ProviderRowProps {
  /** Provider entry from IPC backend. */
  provider: ProviderEntry;
  /** Whether a mutation is in progress for this provider. */
  isLoading: boolean;
  /** Current validation state for this provider. */
  validationState: ValidationState;
  /** Add/save an API key for this provider. */
  onAddKey: (providerId: string, apiKey: string) => Promise<boolean>;
  /** Remove the API key for this provider. */
  onRemoveKey: (providerId: string) => Promise<boolean>;
  /** Validate an API key for this provider. */
  onValidateKey: (
    providerId: string,
    apiKey: string,
  ) => Promise<unknown>;
  /** Set endpoint URL for a local provider. */
  onSetEndpoint: (providerId: string, endpoint: string) => Promise<boolean>;
  /** Reset validation state to idle. */
  onResetValidation: (providerId: string) => void;
  /** Refresh providers list after model changes. */
  onRefreshProviders: () => Promise<void>;
}

export function ProviderRow({
  provider,
  isLoading,
  validationState,
  onAddKey,
  onRemoveKey,
  onValidateKey,
  onSetEndpoint,
  onResetValidation,
  onRefreshProviders,
}: ProviderRowProps) {
  const [expanded, setExpanded] = useState(false);
  const [apiKey, setApiKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [showModels, setShowModels] = useState(false);
  const [newModelId, setNewModelId] = useState("");
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [modelSearch, setModelSearch] = useState("");
  const [editingModelId, setEditingModelId] = useState<string | null>(null);
  const [endpoint, setEndpoint] = useState(
    provider.endpoint ?? LOCAL_ENDPOINT_DEFAULTS[provider.id] ?? "",
  );

  const hintId = useId();
  const isActive = provider.status === "active";
  const isLocal = provider.kind === "local";

  // Filter models by search query
  const filteredModels = useMemo(() => {
    if (!modelSearch.trim()) return provider.models;
    const q = modelSearch.toLowerCase();
    return provider.models.filter(
      (m) => m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)
    );
  }, [provider.models, modelSearch]);

  // -------------------------------------------------------------------------
  // Handlers
  // -------------------------------------------------------------------------

  const handleToggleExpand = useCallback(() => {
    setExpanded((prev: boolean) => !prev);
    onResetValidation(provider.id);
  }, [provider.id, onResetValidation]);

  const handleTestAndSave = useCallback(async () => {
    if (isLocal) {
      // Save endpoint first for local providers
      if (endpoint.trim() !== "") {
        await onSetEndpoint(provider.id, endpoint.trim());
      }
      // Validate if key provided, otherwise just save endpoint
      if (apiKey.trim() !== "") {
        const result = await onValidateKey(provider.id, apiKey.trim());
        if (result !== null && typeof result === "object" && "success" in result) {
          const validationResult = result as { success: boolean };
          if (validationResult.success) {
            await onAddKey(provider.id, apiKey.trim());
            // T-05-12: clear key from React state after successful save
            setApiKey("");
            setShowKey(false);
          }
        }
      } else {
        // Local provider with just endpoint -- mark success by saving endpoint
        await onSetEndpoint(provider.id, endpoint.trim());
      }
    } else {
      // Cloud provider: validate then save
      if (apiKey.trim() === "") return;

      const result = await onValidateKey(provider.id, apiKey.trim());
      if (result !== null && typeof result === "object" && "success" in result) {
        const validationResult = result as { success: boolean };
        if (validationResult.success) {
          await onAddKey(provider.id, apiKey.trim());
          // T-05-12: clear key from React state after successful save
          setApiKey("");
          setShowKey(false);
        }
      }
    }
  }, [
    apiKey,
    endpoint,
    isLocal,
    provider.id,
    onAddKey,
    onValidateKey,
    onSetEndpoint,
  ]);

  const handleRemove = useCallback(async () => {
    await onRemoveKey(provider.id);
    setApiKey("");
    setShowKey(false);
    setExpanded(false);
    onResetValidation(provider.id);
  }, [provider.id, onRemoveKey, onResetValidation]);

  // -------------------------------------------------------------------------
  // Render
  // -------------------------------------------------------------------------

  return (
    <div
      className="border-b border-[var(--color-border-subtle)]"
      style={{
        overflow: "hidden",
        transition: "max-height 200ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      {/* ----------------------------------------------------------------- */}
      {/* Collapsed header row                                               */}
      {/* ----------------------------------------------------------------- */}
      <div
        className="flex items-center justify-between px-[16px] cursor-pointer select-none"
        style={{ height: "56px" }}
        onClick={handleToggleExpand}
        onKeyDown={(e: React.KeyboardEvent<HTMLDivElement>) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            handleToggleExpand();
          }
        }}
        role="button"
        tabIndex={0}
        aria-expanded={expanded}
        aria-label={`${provider.name} provider settings`}
      >
        {/* Left: provider icon placeholder + name + status dot */}
        <div className="flex items-center gap-[8px]">
          {/* Provider icon -- 20px placeholder circle with first letter */}
          <div
            className="flex items-center justify-center shrink-0 rounded-full bg-[var(--color-bg-raised)] text-[var(--color-fg-secondary)]"
            style={{
              width: "20px",
              height: "20px",
              fontSize: "11px",
              fontWeight: 600,
            }}
          >
            {provider.name.charAt(0)}
          </div>

          <span
            style={{
              fontSize: "15px",
              fontWeight: 400,
              color: "var(--color-fg-primary)",
            }}
          >
            {provider.name}
          </span>

          {/* Green status dot for active providers */}
          {isActive && (
            <div
              className="shrink-0 rounded-full"
              style={{
                width: "8px",
                height: "8px",
                backgroundColor: "var(--color-success)",
              }}
              aria-label="Active"
            />
          )}
        </div>

        {/* Right: action button or model count */}
        <div className="flex items-center gap-[8px]">
          {isActive ? (
            <>
              {/* Model count badge */}
              {provider.models.length > 0 && (
                <span
                  style={{
                    fontSize: "11px",
                    fontWeight: 400,
                    color: "var(--color-fg-tertiary)",
                  }}
                >
                  {provider.models.length} model
                  {provider.models.length !== 1 ? "s" : ""}
                </span>
              )}
              {/* Remove button */}
              <Button
                variant="ghost"
                size="xs"
                onClick={(e: React.MouseEvent) => {
                  e.stopPropagation();
                  void handleRemove();
                }}
                className="text-[var(--color-fg-secondary)] hover:text-[var(--color-error)]"
                style={{ fontSize: "13px", fontWeight: 600 }}
                disabled={isLoading}
              >
                Remove
              </Button>
            </>
          ) : (
            <Button
              variant="ghost"
              size="xs"
              onClick={(e: React.MouseEvent) => {
                e.stopPropagation();
                setExpanded(true);
              }}
              style={{
                fontSize: "13px",
                fontWeight: 600,
                color: "var(--color-accent)",
              }}
            >
              Add key
            </Button>
          )}
        </div>
      </div>

      {/* ----------------------------------------------------------------- */}
      {/* Expanded panel (key input + endpoint + validation)                  */}
      {/* ----------------------------------------------------------------- */}
      {expanded && (
        <div
          className="px-[16px] pb-[16px]"
          style={{
            animation: "expandIn 200ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        >
          {/* Local provider: endpoint URL input */}
          {isLocal && (
            <div className="mb-[12px]">
              <label
                className="block mb-[4px]"
                style={{
                  fontSize: "13px",
                  fontWeight: 400,
                  color: "var(--color-fg-secondary)",
                }}
              >
                Endpoint URL
              </label>
              <input
                type="url"
                value={endpoint}
                onChange={(e: React.ChangeEvent<HTMLInputElement>) => setEndpoint(e.target.value)}
                placeholder={
                  LOCAL_ENDPOINT_DEFAULTS[provider.id] ??
                  "http://localhost:8000"
                }
                className="w-full bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)] outline-none focus:border-[var(--color-border-strong)]"
                style={{
                  height: "40px",
                  borderRadius: "8px",
                  padding: "0 12px",
                  fontSize: "13px",
                  fontFamily: "var(--font-mono, 'Geist Mono', monospace)",
                  transition:
                    "border-color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
                }}
              />
              <span
                className="block mt-[4px]"
                style={{
                  fontSize: "11px",
                  color: "var(--color-fg-tertiary)",
                }}
              >
                OpenAI-compatible endpoint
              </span>
            </div>
          )}

          {/* API key input with password toggle */}
          <div className="relative">
            <input
              type={showKey ? "text" : "password"}
              value={apiKey}
              onChange={(e: React.ChangeEvent<HTMLInputElement>) => setApiKey(e.target.value)}
              placeholder={`Paste your ${provider.name} API key`}
              autoComplete="off"
              aria-describedby={hintId}
              className="w-full bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)] outline-none focus:border-[var(--color-border-strong)] font-mono"
              style={{
                height: "40px",
                borderRadius: "8px",
                padding: "0 40px 0 12px",
                fontSize: "13px",
                fontFamily: "var(--font-mono, 'Geist Mono', monospace)",
                transition:
                  "border-color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
              }}
            />

            {/* Eye toggle for password reveal */}
            <button
              type="button"
              onClick={() => setShowKey((prev: boolean) => !prev)}
              className="absolute right-[12px] top-1/2 -translate-y-1/2 text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
              style={{
                transition:
                  "color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
              }}
              aria-label={showKey ? "Hide API key" : "Reveal API key"}
            >
              {showKey ? (
                <EyeOff size={16} strokeWidth={1.5} />
              ) : (
                <Eye size={16} strokeWidth={1.5} />
              )}
            </button>
          </div>

          {/* Hint text or validation chip */}
          <div className="mt-[8px]">
            {validationState.status === "idle" ? (
              <span
                id={hintId}
                style={{
                  fontSize: "11px",
                  color: "var(--color-fg-tertiary)",
                }}
              >
                Stored in OS keychain. Never leaves your device.
              </span>
            ) : (
              <KeyValidationChip state={validationState} />
            )}
          </div>

          {/* Test & save button */}
          <div className="mt-[12px]">
            <Button
              onClick={() => void handleTestAndSave()}
              disabled={
                isLoading ||
                validationState.status === "pending" ||
                (apiKey.trim() === "" && !isLocal)
              }
              style={{
                height: "36px",
                borderRadius: "8px",
                fontSize: "13px",
                fontWeight: 600,
                backgroundColor: "var(--color-accent)",
                color: "var(--color-fg-primary)",
              }}
            >
              {validationState.status === "pending"
                ? "Testing..."
                : "Test & save"}
            </Button>
          </div>

          {/* Models management section (only for active providers) */}
          {isActive && provider.models.length > 0 && (
            <div className="mt-[16px] pt-[16px] border-t border-[var(--color-border-subtle)]">
              <div className="flex items-center justify-between mb-[8px]">
                <button
                  type="button"
                  onClick={() => setShowModels((prev) => !prev)}
                  className="flex items-center gap-[4px] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
                  style={{ fontSize: "13px", fontWeight: 500 }}
                >
                  Models ({provider.models.length})
                  <span style={{ fontSize: "10px" }}>{showModels ? "▼" : "▶"}</span>
                </button>
                {isLocal && (
                  <button
                    type="button"
                    onClick={async () => {
                      setIsRefreshing(true);
                      try {
                        await commands.refreshProviderModels(provider.id);
                        await onRefreshProviders();
                      } finally {
                        setIsRefreshing(false);
                      }
                    }}
                    disabled={isRefreshing}
                    className="flex items-center gap-[4px] text-[var(--color-fg-tertiary)] hover:text-[var(--color-fg-primary)]"
                    style={{ fontSize: "11px" }}
                    title="Refresh models from endpoint"
                  >
                    <RefreshCw size={12} className={isRefreshing ? "animate-spin" : ""} />
                    Refresh
                  </button>
                )}
              </div>

              {showModels && (
                <div className="space-y-[4px]">
                  {/* Search filter (show if 4+ models) */}
                  {provider.models.length >= 4 && (
                    <div className="relative mb-[8px]">
                      <Search
                        size={14}
                        className="absolute left-[8px] top-1/2 -translate-y-1/2 text-[var(--color-fg-tertiary)]"
                      />
                      <input
                        type="text"
                        value={modelSearch}
                        onChange={(e) => setModelSearch(e.target.value)}
                        placeholder="Filter models..."
                        className="w-full bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)] outline-none focus:border-[var(--color-border-strong)]"
                        style={{
                          height: "28px",
                          borderRadius: "6px",
                          padding: "0 8px 0 28px",
                          fontSize: "12px",
                        }}
                      />
                    </div>
                  )}

                  {/* Model list */}
                  {filteredModels.map((model) => (
                    <ModelRow
                      key={model.id}
                      model={model}
                      providerId={provider.id}
                      isLocal={isLocal}
                      isEditing={editingModelId === model.id}
                      onToggleEdit={() =>
                        setEditingModelId(editingModelId === model.id ? null : model.id)
                      }
                      onRefresh={onRefreshProviders}
                    />
                  ))}

                  {/* No results */}
                  {filteredModels.length === 0 && modelSearch && (
                    <div
                      className="text-center py-[8px]"
                      style={{ fontSize: "12px", color: "var(--color-fg-tertiary)" }}
                    >
                      No models match "{modelSearch}"
                    </div>
                  )}

                  {/* Add custom model */}
                  <div className="flex items-center gap-[8px] mt-[8px]">
                    <input
                      type="text"
                      value={newModelId}
                      onChange={(e) => setNewModelId(e.target.value)}
                      placeholder="Add model ID (e.g., llama3.1:latest)"
                      className="flex-1 bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)] outline-none focus:border-[var(--color-border-strong)]"
                      style={{
                        height: "32px",
                        borderRadius: "6px",
                        padding: "0 8px",
                        fontSize: "12px",
                        fontFamily: "var(--font-mono)",
                      }}
                      onKeyDown={async (e) => {
                        if (e.key === "Enter" && newModelId.trim()) {
                          await commands.addModel(provider.id, newModelId.trim(), null);
                          await onRefreshProviders();
                          setNewModelId("");
                        }
                      }}
                    />
                    <button
                      type="button"
                      onClick={async () => {
                        if (newModelId.trim()) {
                          await commands.addModel(provider.id, newModelId.trim(), null);
                          await onRefreshProviders();
                          setNewModelId("");
                        }
                      }}
                      disabled={!newModelId.trim()}
                      className="shrink-0 p-[6px] rounded bg-[var(--color-accent)] text-[var(--color-fg-primary)] disabled:opacity-50"
                      title="Add model"
                    >
                      <Plus size={16} />
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
