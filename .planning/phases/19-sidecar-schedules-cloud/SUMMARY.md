# Phase 19 — Sidecar Daemon / Schedules / Telegram / Cloud Sync: SUMMARY

**Status:** Complete (T1–T11)
**Total tests in helios-daemon:** 82 (all passing)
**MSRV:** 1.94, edition 2024, `#![forbid(unsafe_code)]`

---

## Task Table

| Task | Description | Commit SHA | Tests |
|------|-------------|------------|-------|
| T1–T3 | `helios-daemon` binary, Unix socket IPC, login item self-registration | `8238608` | 24 |
| T4 | Cron parser + TOML schedule store | `478d5ed` | 13 |
| T5 | HeadlessContext + scheduler loop fires sessions | `18ff253` | 6 |
| T6 | Schedule management UI + `/schedule run every <cron>` chat command | `4ef7a80` | — |
| T7 | Telegram bot token keychain storage + `getMe` validation | `030e6b3` | 6 |
| T8 | Telegram polling worker — `getUpdates`, `sendMessage`, inline approval keyboard | `fbb4833` | 8 |
| T9 | Inbound whitelist routing + bounded task queue | `c635bdb` | 7 |
| T10+T11 | `~/.helios/` git init + debounced commit + push-via-CLI + HLC LWW conflict resolution | `8266e1f` | 18 |

---

## Decisions Confirmed

| ID | Decision | Chosen Option |
|----|----------|---------------|
| D1 | Daemon process model | **C** — Tauri sidecar with launchd/systemd self-registration |
| D2 | Telegram bot token strategy | **A** — Per-user BYO token via `@BotFather`, stored in OS keychain |
| D3 | Telegram library | **C** — `reqwest` raw HTTP (3 API methods only) |
| D4 | Cloud sync mechanism | **A** — Git remote (gitoxide init; `git` CLI for add/commit/push/fetch) |
| D5 | Cloud sync scope | **A** — Settings + skills + agents + hooks only (no Moon DB blobs) |
| D6 | Conflict resolution | **A+B** — HLC LWW for `*.json`/`*.toml`; git markers for `*.md` |

---

## gix 0.83 API Gaps (Documented)

| Operation | Tool used | Reason for shell-out |
|-----------|-----------|----------------------|
| `git init` | gix `ThreadSafeRepository::init` | Fully supported |
| `git add -A` | `std::process::Command` | `add_to_index` absent in 0.83 |
| `git commit` | `std::process::Command` | `write_tree_to` absent in 0.83 |
| `git push` | `tokio::process::Command` | Push API absent in 0.83 (predecessor decision) |
| `git fetch` | `tokio::process::Command` | Fetch API absent in 0.83 |
| `git branch`, `git merge --ff-only` | `tokio::process::Command` | Conflict resolution helpers |

---

## launchd/systemd Test-by-Hand

### macOS
```bash
cat ~/Library/LaunchAgents/dev.helios.daemon.plist
launchctl load ~/Library/LaunchAgents/dev.helios.daemon.plist
launchctl list | grep helios
# Quit Studio → ps aux | grep helios-daemon  (should still appear)
# After reboot: launchctl list | grep helios  (should auto-start)
```

### Linux
```bash
cat ~/.config/systemd/user/helios-daemon.service
systemctl --user enable helios-daemon && systemctl --user start helios-daemon
systemctl --user status helios-daemon
systemctl --user is-enabled helios-daemon   # → enabled
```

---

## Known Limitations

- **`git` binary required on host PATH** — macOS: Xcode CLT; Linux: `apt/dnf install git`. Daemon logs `GitNotFound` and disables sync gracefully.
- **gix 0.83 `add_to_index`/`write_tree_to` absent** — shelled out to `git add -A && git commit`; functionally equivalent. Track gix changelog.
- **HLC sidecar emission is producer-side TBD** — `conflict.rs` consumes sidecars; Studio settings writers don't yet emit `.hlc` files. mtime fallback active. Wire in future phase.
- **Debounce trigger sources only partially wired** — `sync_commit_tx` exposed on `ServerState`; Studio settings-save IPC handlers need to call `tx.send(path)` incrementally.
- **SSH transport not tested in CI** — HTTPS is primary transport for v1.1.
- **Windows Named Pipe out of scope** — Unix socket primary; Windows deferred to v1.2.
- **Moon DB / episode blobs not synced** — D5=A scope (settings+skills only); episode sync deferred to Phase 20.
