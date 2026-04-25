/**
 * PythonRenderer -- Pyodide Worker-based Python renderer with stdout/chart inline.
 *
 * Layout:
 *  - Top: read-only code view (syntax-highlighted <pre><code>)
 *  - Bottom: output panel (stdout + stderr + matplotlib PNG charts)
 *
 * Key behavior:
 *  - "Run" button is explicit -- Python never auto-executes (ART-04)
 *  - Pyodide cold-start shows "Booting Python runtime..." spinner
 *  - Worker created lazily on first Run click, terminated on unmount
 *  - Content size limit: 500KB (ART-19)
 *  - Image output size limit: 5MB per chart
 *  - Keyboard shortcut: Cmd+Enter when focused
 *  - Default export for React.lazy
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, Loader2, Play } from "lucide-react";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Maximum content size in bytes (500 KB). */
const MAX_CONTENT_SIZE = 500 * 1024;

/** Maximum chart image size in bytes (5 MB). */
const MAX_CHART_SIZE = 5 * 1024 * 1024;

/** Format byte size to human-readable string. */
function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface PythonRendererProps {
  content: string;
  artifactId: string;
}

/** Messages from the Pyodide worker. */
type WorkerMessage =
  | { type: "loading"; message: string }
  | { type: "ready" }
  | { type: "result"; stdout: string; stderr: string; charts: string[] }
  | { type: "error"; message: string; traceback: string };

type ExecutionState =
  | { status: "idle" }
  | { status: "loading"; message: string }
  | { status: "running" }
  | { status: "done"; stdout: string; stderr: string; charts: string[] }
  | { status: "error"; message: string; traceback: string };

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

function PythonRenderer({ content, artifactId }: PythonRendererProps) {
  const workerRef = useRef<Worker | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const [execution, setExecution] = useState<ExecutionState>({ status: "idle" });

  const contentSize = new TextEncoder().encode(content).length;
  const oversized = contentSize > MAX_CONTENT_SIZE;

  // -----------------------------------------------------------------------
  // Worker lifecycle -- lazy create on first Run, terminate on unmount
  // -----------------------------------------------------------------------

  const getOrCreateWorker = useCallback((): Worker => {
    if (workerRef.current) return workerRef.current;
    const worker = new Worker(
      new URL("../../../workers/pyodide-worker.ts", import.meta.url),
      { type: "module" },
    );
    worker.onmessage = (event: MessageEvent<WorkerMessage>) => {
      const msg = event.data;
      switch (msg.type) {
        case "loading":
          setExecution({ status: "loading", message: msg.message });
          break;
        case "ready":
          setExecution({ status: "running" });
          break;
        case "result":
          setExecution({
            status: "done",
            stdout: msg.stdout,
            stderr: msg.stderr,
            charts: msg.charts.filter((c) => c.length <= MAX_CHART_SIZE),
          });
          break;
        case "error":
          setExecution({
            status: "error",
            message: msg.message,
            traceback: msg.traceback,
          });
          break;
      }
    };
    worker.onerror = (err) => {
      setExecution({
        status: "error",
        message: err.message || "Worker failed unexpectedly",
        traceback: "",
      });
    };
    workerRef.current = worker;
    return worker;
  }, []);

  // Terminate worker on unmount
  useEffect(() => {
    return () => {
      workerRef.current?.terminate();
      workerRef.current = null;
    };
  }, []);

  // -----------------------------------------------------------------------
  // Run handler
  // -----------------------------------------------------------------------

  const handleRun = useCallback(() => {
    if (oversized) return;
    const worker = getOrCreateWorker();
    setExecution({ status: "loading", message: "Booting Python runtime..." });
    worker.postMessage({ type: "run", code: content });
  }, [content, oversized, getOrCreateWorker]);

  // -----------------------------------------------------------------------
  // Keyboard shortcut: Cmd+Enter
  // -----------------------------------------------------------------------

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
        // Only fire if this renderer's container is focused or contains focus
        if (containerRef.current?.contains(document.activeElement) || containerRef.current === document.activeElement) {
          e.preventDefault();
          handleRun();
        }
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [handleRun]);

  // -----------------------------------------------------------------------
  // Render helpers
  // -----------------------------------------------------------------------

  const isRunning =
    execution.status === "loading" || execution.status === "running";

  return (
    <div
      ref={containerRef}
      className="flex flex-col h-full"
      data-artifact-id={artifactId}
      tabIndex={0}
    >
      {/* Size limit banner */}
      {oversized && (
        <div
          className="flex items-center gap-2 px-4 py-3 border-l-2"
          style={{
            background: "oklch(0.78 0.12 80 / 0.15)",
            borderColor: "var(--warning, #E0B050)",
          }}
        >
          <AlertTriangle size={16} style={{ color: "var(--warning, #E0B050)" }} />
          <span
            style={{
              fontFamily: "'Geist Sans', system-ui, sans-serif",
              fontSize: "13px",
              color: "var(--fg-primary, #F5F1EB)",
            }}
          >
            Content too large to render ({formatSize(contentSize)} / {formatSize(MAX_CONTENT_SIZE)})
          </span>
        </div>
      )}

      {/* Code area with Run button */}
      <div className="relative flex-1 min-h-0 overflow-auto" style={{ background: "var(--bg-deep, #0F0E0D)" }}>
        {/* Run button -- top right of code area */}
        <div className="sticky top-0 z-10 flex justify-end p-2">
          <button
            onClick={handleRun}
            disabled={isRunning || oversized}
            className="flex items-center gap-1.5 rounded-md px-3 transition-opacity disabled:opacity-50"
            style={{
              height: "28px",
              background: "var(--accent, #E8833A)",
              color: "#FFFFFF",
              fontFamily: "'Geist Sans', system-ui, sans-serif",
              fontSize: "13px",
              fontWeight: 450,
              border: "none",
              cursor: isRunning || oversized ? "not-allowed" : "pointer",
            }}
            aria-label="Run Python code"
          >
            {isRunning ? (
              <Loader2 size={14} className="animate-spin" />
            ) : (
              <Play size={14} fill="currentColor" />
            )}
            Run
          </button>
        </div>

        {/* Python source code */}
        <pre
          className="px-4 pb-4"
          style={{
            fontFamily: "'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
            fontSize: "13px",
            lineHeight: 1.6,
            color: "var(--fg-primary, #F5F1EB)",
            margin: 0,
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
          }}
        >
          <code>{content}</code>
        </pre>
      </div>

      {/* Output panel */}
      {execution.status !== "idle" && (
        <div
          className="flex-shrink-0 overflow-auto border-t"
          style={{
            background: "var(--bg-raised, #24211E)",
            borderColor: "var(--border-subtle, #2A2724)",
            maxHeight: "40%",
            minHeight: "80px",
          }}
        >
          {/* Output header */}
          <div
            className="px-4 py-2 border-b"
            style={{
              borderColor: "var(--border-subtle, #2A2724)",
              fontFamily: "'Geist Sans', system-ui, sans-serif",
              fontSize: "12px",
              fontWeight: 450,
              color: "var(--fg-secondary, #A8A29A)",
            }}
          >
            Output
          </div>

          <div className="p-4">
            {/* Loading state */}
            {execution.status === "loading" && (
              <div className="flex items-center gap-2">
                <Loader2
                  size={16}
                  className="animate-spin"
                  style={{ color: "var(--fg-secondary, #A8A29A)" }}
                />
                <span
                  style={{
                    fontFamily: "'Geist Sans', system-ui, sans-serif",
                    fontSize: "13px",
                    color: "var(--fg-secondary, #A8A29A)",
                  }}
                >
                  {execution.message}
                </span>
              </div>
            )}

            {/* Running state */}
            {execution.status === "running" && (
              <div className="flex items-center gap-2">
                <Loader2
                  size={16}
                  className="animate-spin"
                  style={{ color: "var(--fg-secondary, #A8A29A)" }}
                />
                <span
                  style={{
                    fontFamily: "'Geist Sans', system-ui, sans-serif",
                    fontSize: "13px",
                    color: "var(--fg-secondary, #A8A29A)",
                  }}
                >
                  Running...
                </span>
              </div>
            )}

            {/* Result -- stdout */}
            {execution.status === "done" && (
              <>
                {execution.stdout && (
                  <pre
                    style={{
                      fontFamily: "'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
                      fontSize: "13px",
                      lineHeight: 1.6,
                      color: "var(--fg-primary, #F5F1EB)",
                      margin: 0,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                    }}
                  >
                    {execution.stdout}
                  </pre>
                )}

                {/* stderr */}
                {execution.stderr && (
                  <pre
                    className="mt-2"
                    style={{
                      fontFamily: "'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
                      fontSize: "13px",
                      lineHeight: 1.6,
                      color: "var(--error, #D96565)",
                      margin: 0,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                    }}
                  >
                    {execution.stderr}
                  </pre>
                )}

                {/* Matplotlib charts as inline PNG */}
                {execution.charts.length > 0 && (
                  <div className="mt-3 flex flex-col gap-3">
                    {execution.charts.map((dataUri, i) => (
                      <img
                        key={`${artifactId}-chart-${i}`}
                        src={dataUri}
                        alt={`matplotlib chart ${i + 1}`}
                        style={{
                          maxWidth: "100%",
                          height: "auto",
                          borderRadius: "4px",
                        }}
                      />
                    ))}
                  </div>
                )}
              </>
            )}

            {/* Error state */}
            {execution.status === "error" && (
              <div
                className="rounded-lg p-4 border-2"
                style={{
                  borderColor: "var(--error, #D96565)",
                  background: "oklch(0.55 0.15 20 / 0.15)",
                }}
              >
                <p
                  style={{
                    fontFamily: "'Geist Sans', system-ui, sans-serif",
                    fontSize: "13px",
                    fontWeight: 600,
                    color: "var(--error, #D96565)",
                    margin: 0,
                    marginBottom: execution.traceback ? "8px" : 0,
                  }}
                >
                  {execution.message}
                </p>
                {execution.traceback && (
                  <pre
                    style={{
                      fontFamily: "'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
                      fontSize: "12px",
                      lineHeight: 1.5,
                      color: "var(--error, #D96565)",
                      margin: 0,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                      maxHeight: "200px",
                      overflow: "auto",
                    }}
                  >
                    {execution.traceback}
                  </pre>
                )}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

export default PythonRenderer;
