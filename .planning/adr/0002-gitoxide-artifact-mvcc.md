---
status: accepted
date: 2026-04-28
---

# 0002 — gitoxide-native artifact MVCC, separate from the user's project repo

Every Helios Artifact is versioned in a dedicated gitoxide-managed repo at `<project>/.helios/artifacts/.git/`, distinct from the user's own `<project>/.git/`. Artifact history (commits, branches, diffs) is owned by `crates/helios-vcs` and runs in-process via `gix` — no shell-out to the `git` CLI. The user's project repo is read but never written by Helios.

## Considered options

- **gitoxide in a separate `.helios/artifacts/.git/` (chosen):** Pros: pure-Rust, no dep on user's `git` install, no PATH/version drift, async-friendly, in-process commit oids power `VersionRef`, user's history stays clean (no Helios-generated commits polluting `git log`), the artifact repo can be wiped without affecting the user's code. Cons: two repos to reason about, `gix` is younger than libgit2, must implement diff and merge UI ourselves (claude-code reference doesn't help here).
- **Shell out to `git` CLI:** Pros: trivial to implement, leverages user's existing tooling. Cons: process-spawn latency on every artifact write, cross-platform shell quirks, depends on user installing git, harder cancellation, can't run inside a hermetic sandbox without bind-mounting binaries.
- **Single repo, write artifacts into the user's `.git/`:** Pros: one history, native-feeling. Cons: pollutes the user's commit log with machine-generated changes, conflicts with the user's branch model, blocked entirely if the project isn't a git repo, and any `git reset --hard` by the user destroys artifact history.
- **Moon-only artifact MVCC (no git layer):** Pros: one storage system, simpler. Cons: loses the diff/merge ecosystem, no offline portability of artifact history, harder to inspect with standard tools.

## Consequences

`VersionRef` is permanently typed as a gitoxide commit oid; this leaks through `ArtifactStoreApi` and into `ArtifactHistory` recipe rows. Switching backends later means a one-way migration. The `.helios/artifacts/.git/` directory is gitignored from the user's repo — artifact history is **machine-local until cloud sync** (see blueprint §17 v1.1: cloud sync = a separate Git remote on `.helios/`); users on multiple machines won't see artifact history until they configure that remote. This is a deliberate tradeoff to keep the v1.0 surface BYOK and local-first.
