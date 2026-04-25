/**
 * esbuild Web Worker -- JSX/TSX transpilation via esbuild-wasm.
 *
 * Receives `{ code: string }` messages, transforms JSX using esbuild-wasm,
 * and posts back `{ output: string }` or `{ error: string }`.
 *
 * esbuild-wasm must be initialized exactly once before any transform() calls.
 * Uses CDN-hosted WASM binary for the esbuild runtime.
 */
import * as esbuild from "esbuild-wasm";

/** Whether esbuild has been initialized. Must only happen once per Worker. */
let initialized = false;

/** Promise that resolves when init completes (serializes concurrent requests). */
let initPromise: Promise<void> | null = null;

/** Initialize esbuild-wasm exactly once. */
async function ensureInitialized(): Promise<void> {
  if (initialized) return;
  if (initPromise) {
    await initPromise;
    return;
  }

  initPromise = esbuild.initialize({
    wasmURL: "https://unpkg.com/esbuild-wasm@0.28.0/esbuild.wasm",
  });

  try {
    await initPromise;
    initialized = true;
  } catch (err) {
    initPromise = null;
    throw err;
  }
}

/** Message payload sent to this worker. */
interface WorkerInput {
  code: string;
}

/** Success response from this worker. */
interface WorkerOutputSuccess {
  output: string;
}

/** Error response from this worker. */
interface WorkerOutputError {
  error: string;
}

type WorkerOutput = WorkerOutputSuccess | WorkerOutputError;

/**
 * Handle incoming messages from the main thread.
 * Expects `{ code: string }` payload.
 * Responds with `{ output: string }` or `{ error: string }`.
 */
self.onmessage = async (event: MessageEvent<WorkerInput>) => {
  const { code } = event.data;

  try {
    await ensureInitialized();

    const result = await esbuild.transform(code, {
      loader: "jsx",
      format: "esm",
      target: "es2020",
    });

    const response: WorkerOutput = { output: result.code };
    self.postMessage(response);
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    const response: WorkerOutput = { error: message };
    self.postMessage(response);
  }
};
