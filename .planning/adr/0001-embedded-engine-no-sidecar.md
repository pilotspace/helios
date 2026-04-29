---
status: accepted
date: 2026-04-28
---

# 0001 — Embedded engine, no sidecar in v1.0

Helios Studio's Tauri backend imports the Helios engine crates directly as Cargo path deps; tool calls cross no JSON IPC boundary inside the app. The only IPC is the UI ↔ Tauri-backend `Channel<StudioEvent>` projection. Decided to ship one binary, eliminate a serde hop on every tool dispatch, and keep `Session<S>` typestate guarantees end-to-end across the chat surface.

## Considered options

- **Embedded engine (chosen):** Tauri backend = thin orchestration over `helios-engine::run`; engine events project to `StudioEvent` via Tauri Channel. Pros: zero IPC overhead on the hot path, single tokio runtime, single crash boundary, atomic engine+studio releases. Cons: engine bugs can take down the whole app; no out-of-process upgrade story.
- **Sidecar daemon (Helios-engine running as a separate process, JSON-RPC over Unix socket):** Pros: fault isolation, hot-swap engine without UI restart. Cons: extra serde on every tool call, harder cancellation propagation, two binaries to ship/sign, duplicated state.
- **WASM engine in the WebView:** Pros: simplest bundling. Cons: kills sandbox/Tokio/native crates (gitoxide, lunaris-storage-moon, microsandbox); not viable.

## Consequences

v1.0 has no path to swap models or hot-reload skills without restarting Studio. v1.1 adds a `helios-daemon` sidecar process for **schedules + Telegram + computer-use only** (see blueprint §17); the in-Studio loop stays embedded. If we later need fault isolation for the loop itself, this ADR is superseded by extracting the engine behind a stable IPC contract — non-trivial migration, recorded so future readers don't assume sidecar is "obviously the right shape."
