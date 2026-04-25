import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

function App() {
  const [greeting, setGreeting] = useState("");

  async function greet() {
    const result = await invoke<string>("greet", { name: "Helios" });
    setGreeting(result);
  }

  return (
    <div style={{ padding: 40, fontFamily: "system-ui" }}>
      <h1>Helios Studio</h1>
      <p>Tauri 2 + React 19 scaffold. Phase 2, Plan 01.</p>
      <button onClick={greet}>Test IPC</button>
      {greeting && <p>{greeting}</p>}
    </div>
  );
}

export default App;
