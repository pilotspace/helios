import { useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { commands } from "./ipc/bindings";
import type { StudioEvent } from "./ipc/bindings";

function App() {
  const [health, setHealth] = useState<string>("");
  const [events, setEvents] = useState<StudioEvent[]>([]);
  const [error, setError] = useState<string>("");
  const [streaming, setStreaming] = useState(false);

  async function checkHealth() {
    setError("");
    const result = await commands.healthCheck();
    if (result.status === "ok") {
      setHealth(result.data);
    } else {
      setError(`Health check failed: ${result.error}`);
    }
  }

  async function testStreaming() {
    setEvents([]);
    setError("");
    setStreaming(true);
    try {
      const channel = new Channel<StudioEvent>();
      channel.onmessage = (event) => {
        setEvents((prev) => [...prev, event]);
      };
      const result = await commands.testStream(channel);
      if (result.status === "error") {
        setError(`Stream error: ${result.error}`);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setStreaming(false);
    }
  }

  return (
    <div style={{ padding: 40, fontFamily: "system-ui", maxWidth: 800 }}>
      <h1>Helios Studio</h1>
      <p style={{ color: "#888" }}>Phase 2, Plan 02: IPC Bridge Validation</p>

      <div style={{ marginBottom: 24 }}>
        <button onClick={checkHealth} style={{ marginRight: 8 }}>
          Health Check
        </button>
        {health && (
          <span style={{ color: "green", fontSize: 14 }}>{health}</span>
        )}
      </div>

      <div style={{ marginBottom: 24 }}>
        <button onClick={testStreaming} disabled={streaming}>
          {streaming ? "Streaming..." : "Test Streaming"}
        </button>
      </div>

      {events.length > 0 && (
        <div>
          <h3>Received Events ({events.length}):</h3>
          <pre
            style={{
              background: "#1a1a1a",
              color: "#eee",
              padding: 16,
              borderRadius: 8,
              overflow: "auto",
              fontSize: 13,
            }}
          >
            {JSON.stringify(events, null, 2)}
          </pre>
        </div>
      )}

      {error && (
        <p style={{ color: "red", marginTop: 16 }}>Error: {error}</p>
      )}
    </div>
  );
}

export default App;
