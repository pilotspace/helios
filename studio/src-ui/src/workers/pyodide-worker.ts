/**
 * Pyodide Web Worker for Python code execution.
 *
 * Runs Python code in an isolated WASM sandbox via Pyodide.
 * Handles stdout/stderr capture, matplotlib chart extraction as base64 PNG,
 * and lifecycle messages (loading, ready, result, error).
 *
 * Worker is reused across runs once initialized (warm after first load).
 */

import { loadPyodide, type PyodideInterface } from "pyodide";

// ---------------------------------------------------------------------------
// Message types
// ---------------------------------------------------------------------------

/** Messages the main thread sends to this worker. */
interface RunMessage {
  type: "run";
  code: string;
}

/** Messages this worker sends back to the main thread. */
type WorkerResponse =
  | { type: "loading"; message: string }
  | { type: "ready" }
  | {
      type: "result";
      stdout: string;
      stderr: string;
      charts: string[];
    }
  | { type: "error"; message: string; traceback: string };

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

let pyodide: PyodideInterface | null = null;
let initializing = false;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function post(msg: WorkerResponse): void {
  self.postMessage(msg);
}

/**
 * Initialize Pyodide runtime. Called lazily on first "run" message.
 * Posts loading/ready status messages during init.
 */
async function ensureReady(): Promise<PyodideInterface> {
  if (pyodide) return pyodide;

  if (initializing) {
    // Wait for in-progress init
    while (!pyodide) {
      await new Promise((r) => setTimeout(r, 50));
    }
    return pyodide;
  }

  initializing = true;
  post({ type: "loading", message: "Booting Python runtime..." });

  try {
    pyodide = await loadPyodide({
      indexURL: "https://cdn.jsdelivr.net/pyodide/v0.27.5/full/",
    });
    // Pre-load matplotlib detection setup
    await pyodide.runPythonAsync(`
import sys
import io
`);
    post({ type: "ready" });
    return pyodide;
  } catch (err) {
    initializing = false;
    const message = err instanceof Error ? err.message : String(err);
    post({ type: "error", message: `Failed to load Pyodide: ${message}`, traceback: "" });
    throw err;
  }
}

/**
 * Extract matplotlib figures as base64 PNG data URIs.
 * Returns empty array if matplotlib was not used.
 */
async function extractCharts(py: PyodideInterface): Promise<string[]> {
  try {
    const hasPlots = await py.runPythonAsync(`
import sys
_has_mpl = "matplotlib.pyplot" in sys.modules
_has_mpl
`);
    if (!hasPlots) return [];

    const chartsJson = await py.runPythonAsync(`
import json
_charts = []
if "matplotlib.pyplot" in sys.modules:
    import matplotlib.pyplot as plt
    import io, base64
    for fig_num in plt.get_fignums():
        fig = plt.figure(fig_num)
        buf = io.BytesIO()
        fig.savefig(buf, format="png", bbox_inches="tight", dpi=100)
        buf.seek(0)
        _b64 = base64.b64encode(buf.read()).decode("ascii")
        _charts.append(f"data:image/png;base64,{_b64}")
        buf.close()
    plt.close("all")
json.dumps(_charts)
`);
    return JSON.parse(chartsJson as string) as string[];
  } catch {
    // matplotlib not available or extraction failed -- non-fatal
    return [];
  }
}

/**
 * Run user Python code with stdout/stderr capture.
 */
async function runCode(code: string): Promise<void> {
  try {
    const py = await ensureReady();

    // Set up stdout/stderr capture
    await py.runPythonAsync(`
import sys, io
_stdout_buf = io.StringIO()
_stderr_buf = io.StringIO()
sys.stdout = _stdout_buf
sys.stderr = _stderr_buf
`);

    // Execute user code
    try {
      await py.runPythonAsync(code);
    } catch (pyErr) {
      // Python execution error -- capture stderr and report
      const stderr = (await py.runPythonAsync(`
sys.stdout = sys.__stdout__
sys.stderr = sys.__stderr__
_stderr_buf.getvalue()
`)) as string;

      const stdout = (await py.runPythonAsync(`_stdout_buf.getvalue()`)) as string;

      const message = pyErr instanceof Error ? pyErr.message : String(pyErr);
      // Try to get a traceback
      let traceback = "";
      try {
        traceback = (await py.runPythonAsync(`
import traceback as _tb
_tb.format_exc()
`)) as string;
      } catch {
        traceback = message;
      }

      // Still send partial stdout + charts even on error
      const charts = await extractCharts(py);
      if (stdout || charts.length > 0) {
        post({ type: "result", stdout, stderr: stderr + "\n" + message, charts });
      } else {
        post({ type: "error", message, traceback });
      }
      return;
    }

    // Success path -- collect output
    const stdout = (await py.runPythonAsync(`
sys.stdout = sys.__stdout__
sys.stderr = sys.__stderr__
_stdout_buf.getvalue()
`)) as string;

    const stderr = (await py.runPythonAsync(`_stderr_buf.getvalue()`)) as string;

    // Extract matplotlib charts if any
    const charts = await extractCharts(py);

    post({ type: "result", stdout, stderr, charts });
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    post({ type: "error", message, traceback: "" });
  }
}

// ---------------------------------------------------------------------------
// Message handler
// ---------------------------------------------------------------------------

self.onmessage = (event: MessageEvent<RunMessage>) => {
  const { data } = event;
  if (data.type === "run") {
    void runCode(data.code);
  }
};
