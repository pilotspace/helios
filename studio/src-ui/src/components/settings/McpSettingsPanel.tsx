/**
 * McpSettingsPanel — MCP server configuration UI (Phase 11, MCP-03).
 *
 * Renders two sections:
 * 1. External Servers — user-managed stdio/HTTP servers with add/remove/test
 * 2. Built-in Servers — helios-artifact, helios-session, helios-memory (read-only)
 *
 * Per UI-SPEC Phase 11:
 * - Connection state indicators: shape + color encoding (SET-09 colorblind-safe)
 * - Add server form: inline expansion with stdio/HTTP transport selector
 * - Test button: shows "Testing…" + spinner then inline success/error
 * - Remove confirmation: inline DEFAULT-tier card (not blocking modal)
 * - OAuth NeedsAuth state: 5-step flow UI per UI-SPEC States 1-5
 * - Real-time updates via McpServerStatusChanged events
 *
 * Typography:
 * - Section headings: 20px/600 --fg-primary
 * - Server names: 14px/450 --fg-primary
 * - Transport badge: 12px/450 --fg-secondary uppercase
 * - Namespace strings: Geist Mono 13px/400
 * - Sub-labels: 12px/400 --fg-tertiary
 */
import {
  useState,
  useEffect,
  useCallback,
  useRef,
} from "react";
import {
  ChevronDown,
  ChevronRight,
  Loader2,
  Plus,
  TestTube2,
  Pencil,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { Tooltip } from "@/components/ui/tooltip";
import {
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { Badge } from "@/components/ui/badge";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import type {
  McpServerInfo,
  McpServerConfigInput,
  McpToolInfo,
  StudioEvent,
} from "../../ipc/bindings";

// ---------------------------------------------------------------------------
// ConnectionStateIndicator — shape + color (SET-09)
// ---------------------------------------------------------------------------

interface ConnectionStateIndicatorProps {
  /** Connection state string from backend. */
  state: McpServerInfo["state"];
}

/**
 * Renders an 8×8px shape indicator satisfying SET-09 (shape redundant with color).
 * Each state uses a distinct geometric shape AND color.
 *
 * - Connected:  filled circle ● #5FB580
 * - Failed:     filled square ■ #D96565
 * - NeedsAuth:  filled triangle ▲ #E0B050
 * - Pending:    open circle ○ rotating 1.2s #A8A29A
 * - Disabled:   diagonal-strike circle ⊘ #6E6963
 */
function ConnectionStateIndicator({ state }: ConnectionStateIndicatorProps) {
  const labels: Record<string, string> = {
    connected: "Connected",
    failed: "Failed",
    needs_auth: "Needs auth",
    pending: "Connecting…",
    disabled: "Disabled",
  };

  const label = labels[state] ?? state;

  const renderShape = () => {
    switch (state) {
      case "connected":
        return (
          <svg
            width="8"
            height="8"
            viewBox="0 0 8 8"
            fill="none"
            aria-hidden="true"
          >
            <circle cx="4" cy="4" r="4" fill="#5FB580" />
          </svg>
        );
      case "failed":
        return (
          <svg
            width="8"
            height="8"
            viewBox="0 0 8 8"
            fill="none"
            aria-hidden="true"
          >
            <rect width="8" height="8" fill="#D96565" />
          </svg>
        );
      case "needs_auth":
        return (
          <svg
            width="8"
            height="8"
            viewBox="0 0 8 8"
            fill="none"
            aria-hidden="true"
          >
            <polygon points="4,0 8,8 0,8" fill="#E0B050" />
          </svg>
        );
      case "pending":
        return (
          <svg
            width="8"
            height="8"
            viewBox="0 0 8 8"
            fill="none"
            aria-hidden="true"
            style={{
              animation: "spin 1.2s linear infinite",
            }}
          >
            <circle
              cx="4"
              cy="4"
              r="3"
              stroke="#A8A29A"
              strokeWidth="1.5"
              fill="none"
            />
          </svg>
        );
      case "disabled":
        return (
          <svg
            width="8"
            height="8"
            viewBox="0 0 8 8"
            fill="none"
            aria-hidden="true"
          >
            <circle
              cx="4"
              cy="4"
              r="3.5"
              stroke="#6E6963"
              strokeWidth="1"
              fill="none"
            />
            <line
              x1="1.5"
              y1="6.5"
              x2="6.5"
              y2="1.5"
              stroke="#6E6963"
              strokeWidth="1"
            />
          </svg>
        );
      default:
        return null;
    }
  };

  return (
    <span
      role="img"
      aria-label={label}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 4,
        flexShrink: 0,
      }}
    >
      {renderShape()}
      <span
        style={{
          fontSize: 12,
          fontWeight: 450,
          lineHeight: 1.4,
          color: "var(--color-fg-secondary, #A8A29A)",
          letterSpacing: "0.003em",
        }}
      >
        {label}
      </span>
      <style>{`
        @keyframes spin {
          from { transform: rotate(0deg); }
          to   { transform: rotate(360deg); }
        }
        @media (prefers-reduced-motion: reduce) {
          .mcp-pending-spinner {
            animation-duration: 0ms !important;
            opacity: 0.5;
          }
        }
      `}</style>
    </span>
  );
}

// ---------------------------------------------------------------------------
// OAuthStatePanel — NeedsAuth / OAuth in progress UI
// ---------------------------------------------------------------------------

interface OAuthStatePanelProps {
  server: McpServerInfo;
  onCancel: () => void;
  onRetry: () => void;
}

function OAuthStatePanel({ server, onCancel, onRetry }: OAuthStatePanelProps) {
  // State 1: NeedsAuth with auth URL available (stored in error_message for display)
  if (server.state === "needs_auth") {
    const authUrl = server.error_message?.startsWith("http")
      ? server.error_message
      : null;

    return (
      <div
        aria-live="polite"
        style={{
          padding: "12px 16px",
          background: "var(--color-bg-raised, #24211E)",
          border: "1px solid var(--color-border-subtle, #2A2724)",
          borderRadius: 6,
          marginTop: 8,
        }}
      >
        <p
          style={{
            fontSize: 14,
            fontWeight: 600,
            color: "var(--color-fg-primary, #F5F1EB)",
            marginBottom: 8,
          }}
        >
          Authorize {server.name} in your browser
        </p>
        <p
          style={{
            fontSize: 14,
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: 12,
          }}
        >
          Helios is opening your browser to authorize this server. If your
          browser didn&apos;t open, click the link below:
        </p>
        {authUrl && (
          <div
            style={{
              fontFamily: "'Geist Mono', monospace",
              fontSize: 13,
              color: "var(--color-fg-secondary, #A8A29A)",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              marginBottom: 12,
            }}
          >
            {authUrl}
          </div>
        )}
        <div style={{ display: "flex", gap: 8 }}>
          {authUrl && (
            <Button
              variant="outline"
              size="sm"
              onClick={() => window.open(authUrl, "_blank")}
            >
              Open browser link
            </Button>
          )}
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
        </div>
      </div>
    );
  }

  // State 2: Pending during OAuth (connecting)
  if (server.state === "pending") {
    return (
      <div
        aria-live="polite"
        style={{
          padding: "12px 16px",
          background: "var(--color-bg-raised, #24211E)",
          border: "1px solid var(--color-border-subtle, #2A2724)",
          borderRadius: 6,
          marginTop: 8,
        }}
      >
        <p
          style={{
            fontSize: 14,
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: 12,
          }}
        >
          Waiting for authorization… Complete the sign-in in your browser.
        </p>
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    );
  }

  // State 4: Failed with OAuth error
  if (server.state === "failed" && server.error_message) {
    const errorCopy = server.error_message.includes("timed out")
      ? "Authorization timed out. The browser didn't complete sign-in within 2 minutes."
      : server.error_message.includes("denied")
        ? "Authorization was denied. The server reported access was not granted."
        : server.error_message.includes("exchange")
          ? "Could not exchange authorization code for access token. Check server logs for details."
          : server.error_message;

    return (
      <div
        aria-live="polite"
        style={{
          padding: "12px 16px",
          background: "var(--color-bg-raised, #24211E)",
          border: "1px solid var(--color-border-subtle, #2A2724)",
          borderRadius: 6,
          marginTop: 8,
        }}
      >
        <p
          style={{
            fontSize: 14,
            color: "var(--color-error, #D96565)",
            marginBottom: 12,
          }}
        >
          {errorCopy.length > 120 ? errorCopy.slice(0, 120) + "…" : errorCopy}
        </p>
        <div style={{ display: "flex", gap: 8 }}>
          <Button variant="outline" size="sm" onClick={onRetry}>
            Retry
          </Button>
        </div>
      </div>
    );
  }

  return null;
}

// ---------------------------------------------------------------------------
// RemoveConfirmCard — inline DEFAULT-tier confirmation (no blocking modal)
// ---------------------------------------------------------------------------

interface RemoveConfirmCardProps {
  server: McpServerInfo;
  onCancel: () => void;
  onConfirm: () => void;
}

function RemoveConfirmCard({
  server,
  onCancel,
  onConfirm,
}: RemoveConfirmCardProps) {
  const hasActiveToolCalls = false; // active_tool_calls not yet exposed in McpServerInfo

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`Remove ${server.name}?`}
      style={{
        padding: "12px 16px",
        background: "var(--color-bg-raised, #24211E)",
        border: "1px solid var(--color-border-strong, #3A3633)",
        borderRadius: 6,
        marginTop: 8,
      }}
    >
      <p
        style={{
          fontSize: 14,
          fontWeight: 450,
          color: "var(--color-fg-primary, #F5F1EB)",
          marginBottom: 4,
        }}
      >
        Remove {server.name}?
      </p>
      <p
        style={{
          fontSize: 14,
          color: "var(--color-fg-secondary, #A8A29A)",
          marginBottom: 12,
        }}
      >
        This will disconnect {server.name} and remove all its tools from
        Helios. Tools from this server cannot be undone in current sessions.
      </p>
      {hasActiveToolCalls && (
        <p
          style={{
            fontSize: 14,
            color: "var(--color-error, #D96565)",
            marginBottom: 12,
          }}
        >
          This server has tool calls in progress. Removing it now may cause
          errors in the current session.
        </p>
      )}
      <div style={{ display: "flex", gap: 8 }}>
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="destructive"
          size="sm"
          onClick={onConfirm}
          style={{ background: "#D96565", color: "#fff" }}
        >
          Remove server
        </Button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// AddServerForm — inline expansion with 300ms easeOutQuint animation
// ---------------------------------------------------------------------------

interface AddServerFormProps {
  onConnect: (config: McpServerConfigInput) => Promise<void>;
  onCancel: () => void;
}

function AddServerForm({ onConnect, onCancel }: AddServerFormProps) {
  const [name, setName] = useState("");
  const [transport, setTransport] = useState<"stdio" | "http">("stdio");
  const [commandOrUrl, setCommandOrUrl] = useState("");
  const [args, setArgs] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleConnect = async () => {
    if (!name.trim()) {
      setError("Server name is required.");
      return;
    }
    if (!commandOrUrl.trim()) {
      setError(
        transport === "stdio" ? "Command path is required." : "URL is required.",
      );
      return;
    }
    setError(null);
    setConnecting(true);
    try {
      await onConnect({
        name: name.trim(),
        transport_type: transport,
        command_or_url: commandOrUrl.trim(),
        args: args
          .split(" ")
          .map((a) => a.trim())
          .filter(Boolean),
        env: {},
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setConnecting(false);
    }
  };

  return (
    <div
      style={{
        padding: "12px 16px",
        background: "var(--color-bg-raised, #24211E)",
        border: "1px solid var(--color-border-subtle, #2A2724)",
        borderRadius: 6,
        marginTop: 8,
        animation: "slideDown 300ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      <style>{`
        @keyframes slideDown {
          from { opacity: 0; transform: translateY(-6px); }
          to   { opacity: 1; transform: translateY(0); }
        }
      `}</style>

      {/* Server name */}
      <div style={{ marginBottom: 12 }}>
        <label
          style={{
            display: "block",
            fontSize: 12,
            fontWeight: 450,
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: 4,
          }}
        >
          Server name
        </label>
        <Input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="My GitHub MCP server"
          style={{ fontSize: 14 }}
        />
      </div>

      {/* Transport selector */}
      <div style={{ marginBottom: 12 }}>
        <label
          style={{
            display: "block",
            fontSize: 12,
            fontWeight: 450,
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: 4,
          }}
        >
          Transport
        </label>
        <div
          style={{
            display: "flex",
            gap: 4,
            background: "var(--color-bg-panel, #1A1816)",
            borderRadius: 6,
            padding: 2,
            width: "fit-content",
          }}
        >
          {(["stdio", "http"] as const).map((t) => (
            <button
              key={t}
              onClick={() => setTransport(t)}
              style={{
                padding: "4px 12px",
                borderRadius: 4,
                fontSize: 12,
                fontWeight: 450,
                cursor: "pointer",
                border: "none",
                background:
                  transport === t
                    ? "var(--color-bg-raised, #24211E)"
                    : "transparent",
                color:
                  transport === t
                    ? "var(--color-fg-primary, #F5F1EB)"
                    : "var(--color-fg-secondary, #A8A29A)",
                transition: "all 150ms",
              }}
            >
              {t === "stdio" ? "stdio" : "HTTP"}
            </button>
          ))}
        </div>
      </div>

      {/* Command / URL */}
      <div style={{ marginBottom: 12 }}>
        <label
          style={{
            display: "block",
            fontSize: 12,
            fontWeight: 450,
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: 4,
          }}
        >
          {transport === "stdio" ? "Command (absolute path)" : "URL"}
        </label>
        <Input
          value={commandOrUrl}
          onChange={(e) => setCommandOrUrl(e.target.value)}
          placeholder={
            transport === "stdio"
              ? "/usr/local/bin/uvx mcp-server"
              : "https://mcp.example.com/v1"
          }
          style={{ fontSize: 14 }}
        />
      </div>

      {/* Args (stdio only) */}
      {transport === "stdio" && (
        <div style={{ marginBottom: 12 }}>
          <label
            style={{
              display: "block",
              fontSize: 12,
              fontWeight: 450,
              color: "var(--color-fg-secondary, #A8A29A)",
              marginBottom: 4,
            }}
          >
            Arguments (space-separated)
          </label>
          <Input
            value={args}
            onChange={(e) => setArgs(e.target.value)}
            placeholder="--port 3000 --verbose"
            style={{ fontSize: 14 }}
          />
        </div>
      )}

      {/* Error message */}
      {error && (
        <p
          style={{
            fontSize: 14,
            color: "var(--color-error, #D96565)",
            marginBottom: 12,
          }}
        >
          {error}
        </p>
      )}

      {/* CTAs */}
      <div style={{ display: "flex", gap: 8 }}>
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          size="sm"
          onClick={handleConnect}
          disabled={connecting}
          style={{
            background: "var(--color-accent, #E8833A)",
            color: "#fff",
          }}
        >
          {connecting ? (
            <>
              <Loader2
                style={{
                  width: 14,
                  height: 14,
                  marginRight: 4,
                  animation: "spin 1s linear infinite",
                }}
              />
              Connecting…
            </>
          ) : (
            "Connect"
          )}
        </Button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// McpServerRow
// ---------------------------------------------------------------------------

interface McpServerRowProps {
  server: McpServerInfo;
  tools: McpToolInfo[];
  onTest: () => Promise<void>;
  onRemove: () => void;
  onCancelOAuth: () => void;
  onRetryOAuth: () => void;
  isBuiltin?: boolean;
}

function McpServerRow({
  server,
  tools,
  onTest,
  onRemove,
  onCancelOAuth,
  onRetryOAuth,
  isBuiltin = false,
}: McpServerRowProps) {
  const [testState, setTestState] = useState<
    "idle" | "testing" | "success" | "failed"
  >("idle");
  const [testError, setTestError] = useState<string | null>(null);
  const [showRemoveConfirm, setShowRemoveConfirm] = useState(false);
  const [toolsOpen, setToolsOpen] = useState(false);
  const testTimerRef = useRef<ReturnType<typeof setTimeout>>(undefined);

  // Show OAuth state panel when server is in needs_auth or pending (HTTP)
  const isHttp = server.transport_type === "http";
  const showOAuth =
    isHttp &&
    !isBuiltin &&
    (server.state === "needs_auth" ||
      (server.state === "pending" &&
        server.error_message?.includes("OAuth")));

  const handleTest = async () => {
    setTestState("testing");
    setTestError(null);
    try {
      await onTest();
      setTestState("success");
      // Auto-dismiss success after 3s
      testTimerRef.current = setTimeout(() => setTestState("idle"), 3000);
    } catch (e) {
      setTestState("failed");
      setTestError(String(e));
    }
  };

  // Cleanup timer on unmount
  useEffect(() => {
    return () => {
      if (testTimerRef.current !== undefined) {
        clearTimeout(testTimerRef.current);
      }
    };
  }, []);

  const serverTools = tools.filter((t) => t.server_name === server.name);

  return (
    <div
      style={{
        borderBottom: "1px solid var(--color-border-subtle, #2A2724)",
      }}
    >
      {/* Row — CSS Grid: auto 1fr auto auto */}
      <div
        className="group"
        style={{
          display: "grid",
          gridTemplateColumns: "auto 1fr auto auto",
          alignItems: "center",
          height: 40,
          paddingLeft: 16,
          paddingRight: 16,
          gap: 8,
        }}
      >
        {/* Status indicator */}
        <ConnectionStateIndicator state={server.state} />

        {/* Server name + transport badge + built-in label */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 6,
            overflow: "hidden",
          }}
        >
          <span
            style={{
              fontSize: 14,
              fontWeight: 450,
              color: "var(--color-fg-primary, #F5F1EB)",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {server.name}
          </span>
          <Badge
            variant="secondary"
            style={{
              fontSize: 12,
              fontWeight: 450,
              background: "var(--color-bg-raised, #24211E)",
              color: "var(--color-fg-secondary, #A8A29A)",
              borderRadius: 4,
              textTransform: "uppercase",
              padding: "0 4px",
              border: "none",
            }}
          >
            {server.transport_type}
          </Badge>
          {isBuiltin && (
            <span
              style={{
                fontSize: 11,
                fontWeight: 400,
                color: "var(--color-fg-tertiary, #6E6963)",
              }}
            >
              Built-in
            </span>
          )}
        </div>

        {/* Tool count badge / expand trigger */}
        <div>
          {serverTools.length > 0 && (
            <CollapsibleTrigger
              asChild
              onClick={() => setToolsOpen((o) => !o)}
            >
              <button
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 2,
                  fontSize: 11,
                  color: "var(--color-fg-tertiary, #6E6963)",
                  background: "none",
                  border: "none",
                  cursor: "pointer",
                  padding: "2px 4px",
                }}
                aria-label={`${toolsOpen ? "Collapse" : "Expand"} tools for ${server.name}`}
              >
                {serverTools.length} tools
                {toolsOpen ? (
                  <ChevronDown style={{ width: 12, height: 12 }} />
                ) : (
                  <ChevronRight style={{ width: 12, height: 12 }} />
                )}
              </button>
            </CollapsibleTrigger>
          )}
        </div>

        {/* Action cluster — opacity 0 at rest, 1 on group hover */}
        <div
          className="group-hover:opacity-100"
          style={{
            display: "flex",
            alignItems: "center",
            gap: 2,
            opacity: 0,
            transition: "opacity 150ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        >
          {/* Test button */}
          <TooltipProvider>
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  aria-label={`Test ${server.name}`}
                  onClick={handleTest}
                  disabled={testState === "testing"}
                  style={{ width: 24, height: 24 }}
                >
                  {testState === "testing" ? (
                    <Loader2
                      style={{
                        width: 13,
                        height: 13,
                        animation: "spin 1s linear infinite",
                      }}
                    />
                  ) : (
                    <TestTube2 style={{ width: 13, height: 13 }} />
                  )}
                </Button>
              </TooltipTrigger>
              <TooltipContent>
                {testState === "testing"
                  ? "Testing…"
                  : testState === "success"
                    ? "Connected successfully"
                    : "Test"}
              </TooltipContent>
            </Tooltip>
          </TooltipProvider>

          {/* Edit (external only) */}
          {!isBuiltin && (
            <TooltipProvider>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={`Edit ${server.name} settings`}
                    style={{ width: 24, height: 24 }}
                  >
                    <Pencil style={{ width: 13, height: 13 }} />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>Edit</TooltipContent>
              </Tooltip>
            </TooltipProvider>
          )}

          {/* Remove (external only) — disabled with tooltip for built-ins */}
          {isBuiltin ? (
            <TooltipProvider>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-disabled="true"
                    aria-describedby={`builtin-remove-tooltip-${server.name}`}
                    style={{ width: 24, height: 24, opacity: 0.3 }}
                    tabIndex={-1}
                  >
                    <Trash2 style={{ width: 13, height: 13 }} />
                  </Button>
                </TooltipTrigger>
                <TooltipContent
                  id={`builtin-remove-tooltip-${server.name}`}
                  style={{ maxWidth: 200 }}
                >
                  Built-in servers cannot be removed
                </TooltipContent>
              </Tooltip>
            </TooltipProvider>
          ) : (
            <TooltipProvider>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={`Remove ${server.name}`}
                    onClick={() => setShowRemoveConfirm(true)}
                    style={{ width: 24, height: 24 }}
                  >
                    <Trash2 style={{ width: 13, height: 13 }} />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>Remove</TooltipContent>
              </Tooltip>
            </TooltipProvider>
          )}
        </div>
      </div>

      {/* Sub-label for helios-session / helios-memory */}
      {isBuiltin &&
        (server.name === "helios-session" ||
          server.name === "helios-memory") && (
          <div
            style={{
              paddingLeft: 16,
              paddingBottom: 6,
              fontSize: 12,
              fontWeight: 400,
              color: "var(--color-fg-tertiary, #6E6963)",
            }}
          >
            No tools available yet
          </div>
        )}

      {/* Test result inline feedback */}
      {testState === "success" && (
        <div
          style={{
            paddingLeft: 16,
            paddingBottom: 8,
            fontSize: 14,
            color: "#5FB580",
            animation: "fadeIn 150ms ease-out",
          }}
        >
          Connected successfully
        </div>
      )}
      {testState === "failed" && testError && (
        <div
          style={{
            paddingLeft: 16,
            paddingBottom: 8,
            fontSize: 14,
            color: "var(--color-error, #D96565)",
          }}
        >
          {testError.length > 120
            ? testError.slice(0, 120) + "…"
            : testError}{" "}
          <button
            onClick={handleTest}
            style={{
              color: "var(--color-error, #D96565)",
              background: "none",
              border: "none",
              cursor: "pointer",
              textDecoration: "underline",
            }}
          >
            Retry
          </button>
        </div>
      )}

      {/* OAuth state panel */}
      {showOAuth && (
        <div style={{ paddingLeft: 16, paddingRight: 16, paddingBottom: 12 }}>
          <OAuthStatePanel
            server={server}
            onCancel={onCancelOAuth}
            onRetry={onRetryOAuth}
          />
        </div>
      )}

      {/* Remove confirmation card */}
      {showRemoveConfirm && (
        <div style={{ paddingLeft: 16, paddingRight: 16, paddingBottom: 12 }}>
          <RemoveConfirmCard
            server={server}
            onCancel={() => setShowRemoveConfirm(false)}
            onConfirm={() => {
              setShowRemoveConfirm(false);
              onRemove();
            }}
          />
        </div>
      )}

      {/* Expandable tool list */}
      <Collapsible open={toolsOpen}>
        <CollapsibleContent>
          <div
            style={{
              paddingLeft: 40,
              borderLeft: "1px solid var(--color-border-subtle, #2A2724)",
              marginLeft: 16,
              marginBottom: 8,
            }}
          >
            {serverTools.map((tool) => (
              <div
                key={tool.name}
                style={{
                  height: 32,
                  display: "flex",
                  alignItems: "center",
                  paddingLeft: 16,
                  gap: 12,
                }}
              >
                <span
                  style={{
                    fontFamily: "'Geist Mono', monospace",
                    fontSize: 13,
                    fontWeight: 400,
                    color: "var(--color-fg-secondary, #A8A29A)",
                  }}
                >
                  {tool.name}
                </span>
                {tool.description && (
                  <span
                    style={{
                      fontSize: 14,
                      fontWeight: 400,
                      color: "var(--color-fg-secondary, #A8A29A)",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {tool.description}
                  </span>
                )}
              </div>
            ))}
          </div>
        </CollapsibleContent>
      </Collapsible>
    </div>
  );
}

// ---------------------------------------------------------------------------
// McpSettingsPanel — main export
// ---------------------------------------------------------------------------

/** MCP settings panel rendered in the Settings overlay MCP tab. */
export function McpSettingsPanel() {
  const [servers, setServers] = useState<McpServerInfo[]>([]);
  const [tools, setTools] = useState<McpToolInfo[]>([]);
  const [showAddForm, setShowAddForm] = useState(false);
  const [loading, setLoading] = useState(true);

  // Load servers on mount
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.mcpListServers();
      if (!cancelled) {
        if ("data" in result) {
          setServers(result.data);
        }
        setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Load tools (best-effort, non-blocking)
  useEffect(() => {
    (async () => {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.mcpGetTools([]);
      if ("data" in result) {
        setTools(result.data);
      }
    })();
  }, [servers]);

  // Listen for McpServerStatusChanged events and update server list state
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      const { events } = await import("../../ipc/bindings");
      unlisten = await events.studioEvent.listen((event) => {
        const payload = event.payload as StudioEvent;
        if (payload.type === "mcp_server_status_changed") {
          setServers((prev) =>
            prev.map((s) =>
              s.name === payload.data.server_name
                ? {
                    ...s,
                    state: payload.data.state,
                    error_message: payload.data.error_message,
                  }
                : s,
            ),
          );
        }
      });
    })();
    return () => {
      unlisten?.();
    };
  }, []);

  const handleAddServer = useCallback(
    async (config: McpServerConfigInput) => {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.mcpAddServer(config);
      if ("error" in result) {
        throw new Error(result.error);
      }
      // Reload server list after adding
      const listResult = await commands.mcpListServers();
      if ("data" in listResult) {
        setServers(listResult.data);
      }
      setShowAddForm(false);
    },
    [],
  );

  const handleRemoveServer = useCallback(async (name: string) => {
    const { commands } = await import("../../ipc/bindings");
    await commands.mcpRemoveServer(name);
    setServers((prev) => prev.filter((s) => s.name !== name));
  }, []);

  const handleTestServer = useCallback(async (name: string) => {
    const { commands } = await import("../../ipc/bindings");
    const result = await commands.mcpTestServer(name);
    if ("data" in result) {
      if (!result.data.connected) {
        throw new Error(result.data.error ?? "Connection test failed");
      }
    }
  }, []);

  const externalServers = servers.filter((s) => !s.is_builtin);
  const builtinServers = servers.filter((s) => s.is_builtin);

  if (loading) {
    return (
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          height: 120,
          color: "var(--color-fg-tertiary, #6E6963)",
          fontSize: 14,
        }}
      >
        <Loader2
          style={{ width: 16, height: 16, marginRight: 8, animation: "spin 1s linear infinite" }}
        />
        Loading MCP servers…
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 24 }}>
      {/* Section: External Servers */}
      <section>
        <h2
          style={{
            fontSize: 20,
            fontWeight: 600,
            lineHeight: 1.3,
            letterSpacing: "-0.01em",
            color: "var(--color-fg-primary, #F5F1EB)",
            marginBottom: 12,
          }}
        >
          External Servers
        </h2>

        {/* Server list or empty state */}
        {externalServers.length === 0 && !showAddForm ? (
          <div
            style={{
              padding: "20px 16px",
              background: "var(--color-bg-panel, #1A1816)",
              border: "1px solid var(--color-border-subtle, #2A2724)",
              borderRadius: 6,
              textAlign: "center",
              marginBottom: 12,
            }}
          >
            <p
              style={{
                fontSize: 14,
                fontWeight: 450,
                color: "var(--color-fg-secondary, #A8A29A)",
                marginBottom: 4,
              }}
            >
              No external servers
            </p>
            <p
              style={{
                fontSize: 14,
                color: "var(--color-fg-tertiary, #6E6963)",
              }}
            >
              Connect stdio or HTTP servers to extend what Helios can do.
              Built-in servers are always available below.
            </p>
          </div>
        ) : (
          <div
            style={{
              background: "var(--color-bg-panel, #1A1816)",
              border: "1px solid var(--color-border-subtle, #2A2724)",
              borderRadius: 6,
              overflow: "hidden",
              marginBottom: 12,
            }}
          >
            {externalServers.map((server: McpServerInfo) => (
              <McpServerRow
                key={server.name}
                server={server}
                tools={tools as McpToolInfo[]}
                onTest={() => handleTestServer(server.name)}
                onRemove={() => handleRemoveServer(server.name)}
                onCancelOAuth={() => {
                  // Cancel OAuth — server state transitions back to NeedsAuth
                  // via McpServerStatusChanged event
                }}
                onRetryOAuth={() => {
                  handleTestServer(server.name).catch(() => {});
                }}
              />
            ))}
          </div>
        )}

        {/* Add server form or button */}
        {showAddForm ? (
          <AddServerForm
            onConnect={handleAddServer}
            onCancel={() => setShowAddForm(false)}
          />
        ) : (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setShowAddForm(true)}
            style={{
              display: "flex",
              alignItems: "center",
              gap: 4,
              fontSize: 14,
              fontWeight: 450,
              color: "var(--color-fg-secondary, #A8A29A)",
            }}
          >
            <Plus style={{ width: 14, height: 14 }} />
            {externalServers.length === 0 ? "Add your first server" : "Add server"}
          </Button>
        )}
      </section>

      <Separator
        style={{
          background: "var(--color-border-subtle, #2A2724)",
          margin: "0 -24px",
        }}
      />

      {/* Section: Built-in Servers */}
      <section>
        <h2
          style={{
            fontSize: 20,
            fontWeight: 600,
            lineHeight: 1.3,
            letterSpacing: "-0.01em",
            color: "var(--color-fg-primary, #F5F1EB)",
            marginBottom: 12,
          }}
        >
          Built-in Servers
        </h2>

        <div
          style={{
            background: "var(--color-bg-panel, #1A1816)",
            border: "1px solid var(--color-border-subtle, #2A2724)",
            borderRadius: 6,
            overflow: "hidden",
          }}
        >
          {builtinServers.length === 0 ? (
            <div
              style={{
                padding: "12px 16px",
                fontSize: 14,
                color: "var(--color-fg-tertiary, #6E6963)",
              }}
            >
              Built-in servers are loading…
            </div>
          ) : (
            builtinServers.map((server: McpServerInfo) => (
              <McpServerRow
                key={server.name}
                server={server}
                tools={tools as McpToolInfo[]}
                onTest={() => handleTestServer(server.name)}
                onRemove={() => {}}
                onCancelOAuth={() => {}}
                onRetryOAuth={() => {}}
                isBuiltin
              />
            ))
          )}
        </div>
      </section>
    </div>
  );
}
