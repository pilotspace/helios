//! HELIOS.md composer contract tests (ENG-08, D-24, D-25).
//!
//! Feature-gated: 05-06a ships the scaffold; 05-06b implements
//! `helios_engine::helios_md::{HeliosMd, MAX_COMPOSED_BYTES}` and enables
//! `wave5-green` so these tests run.

#![cfg(feature = "wave5-green")]

use std::sync::Arc;

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::id::{EpisodeId, HlcStamp, SessionId};
use helios_core::memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode};
use helios_core::traits::{MemoryPort, ScratchpadPort};
use helios_engine::helios_md::{HeliosMd, MAX_COMPOSED_BYTES};
use helios_engine::testing::NoopScratchpad;
use tempfile::tempdir;

// ---------------------------------------------------------------------------
// Test-local MockMemoryForMd — returns scripted episodes from recall().
// Other MemoryPort methods are no-ops copied from NoopMemory.
// ---------------------------------------------------------------------------

struct MockMemoryForMd {
    episodes: Vec<Episode>,
}

impl MockMemoryForMd {
    fn new(episodes: Vec<Episode>) -> Self {
        Self { episodes }
    }
}

#[allow(deprecated)]
#[async_trait]
impl MemoryPort for MockMemoryForMd {
    async fn project_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _event: &AgentEvent,
    ) -> helios_core::error::HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn build_context_by_conversation(
        &self,
        _sid: SessionId,
        _cid: helios_core::id::ConversationId,
        _budget: u32,
    ) -> helios_core::error::HeliosResult<Vec<RetrievedEpisode>> {
        Ok(Vec::new())
    }
    async fn compact_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> helios_core::error::HeliosResult<CompactionReport> {
        Ok(CompactionReport::default())
    }
    async fn as_of_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _hlc: HlcStamp,
    ) -> helios_core::error::HeliosResult<Vec<Episode>> {
        Ok(Vec::new())
    }
    fn scratchpad_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(NoopScratchpad)
    }
    async fn recall_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        query: RecallQuery,
    ) -> helios_core::error::HeliosResult<Vec<Episode>> {
        self.recall(query).await
    }
    async fn wait_for_compaction_by_conversation(
        &self,
        _cid: helios_core::id::ConversationId,
        _lsn: Lsn,
    ) -> helios_core::error::HeliosResult<()> {
        Ok(())
    }
    fn bridge_conversation_id(
        &self,
        _sid: SessionId,
    ) -> helios_core::id::ConversationId {
        helios_core::id::ConversationId::new_single_session()
    }
    async fn recall(&self, _q: RecallQuery) -> helios_core::error::HeliosResult<Vec<Episode>> {
        Ok(self.episodes.clone())
    }
}

fn make_episode(source: &str, content: &str) -> Episode {
    Episode {
        id: EpisodeId::new(),
        source: source.to_owned(),
        content: content.to_owned(),
        t_ref: None,
        hlc: HlcStamp::from_parts(1, 0, 0),
        conversation_id: None,
        metadata: serde_json::Map::new(),
    }
}

#[test]
fn test_composer_order() {
    // Two layers both defining `# Overview` — last-wins merge.
    let dir = tempdir().expect("tempdir");
    let user_dir = dir.path().join("home");
    std::fs::create_dir_all(user_dir.join(".helios")).expect("mk user dir");
    std::fs::write(
        user_dir.join(".helios/HELIOS.md"),
        "# Overview\nuser body\n",
    )
    .expect("write user");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# Overview\nproject body\n").expect("write project");
    let md = HeliosMd::default();
    let s = md.compose(&project, &user_dir).expect("compose");
    assert!(
        s.contains("project body"),
        "project layer must win on last-write"
    );
}

#[test]
fn test_200kib_truncation() {
    let dir = tempdir().expect("tempdir");
    let big = "a".repeat(300_000);
    std::fs::write(dir.path().join("HELIOS.md"), &big).expect("write big");
    let md = HeliosMd::default();
    let s = md.compose(dir.path(), dir.path()).expect("compose");
    assert!(s.len() <= MAX_COMPOSED_BYTES, "200 KiB cap enforced");
}

#[test]
fn test_missing_file_tolerance() {
    let dir = tempdir().expect("tempdir");
    let md = HeliosMd::default();
    let s = md.compose(dir.path(), dir.path()).expect("compose");
    assert!(s.is_empty(), "missing layers compose to empty");
}

#[test]
fn test_section_header_merge() {
    let dir = tempdir().expect("tempdir");
    let user_dir = dir.path().join("home");
    std::fs::create_dir_all(user_dir.join(".helios")).expect("mk user dir");
    std::fs::write(
        user_dir.join(".helios/HELIOS.md"),
        "# A\nuser a\n# B\nuser b\n",
    )
    .expect("write user");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# B\nproject b\n").expect("write project");
    let md = HeliosMd::default();
    let s = md.compose(&project, &user_dir).expect("compose");
    assert!(s.contains("user a"), "non-overridden section preserved");
    assert!(s.contains("project b"), "overridden section wins");
}

// ---- paths: frontmatter glob-conditional gating tests (01-01) ----

#[test]
fn test_paths_frontmatter_matching_glob_includes_file() {
    // HELIOS.md with `paths:` frontmatter listing `**/*.rs`.
    // cwd contains a `.rs` file, so the HELIOS.md MUST be included.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.rs\"\n---\n# Rules\nrust rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Create a .rs file in the project dir so the glob matches.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("rust rules"),
        "HELIOS.md with matching glob pattern must be included, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_non_matching_glob_excludes_file() {
    // HELIOS.md with `paths:` frontmatter listing `**/*.py`.
    // cwd has no `.py` files, so the HELIOS.md MUST be excluded.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.py\"\n---\n# Rules\npython rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // No .py files in the project dir — glob should NOT match.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        !s.contains("python rules"),
        "HELIOS.md with non-matching glob pattern must be excluded, got: {s}"
    );
}

#[test]
fn test_no_frontmatter_always_included() {
    // HELIOS.md with no frontmatter — always included (backward compat).
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "# Rules\nalways rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("always rules"),
        "HELIOS.md without frontmatter must always be included, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_multiple_globs_any_match() {
    // HELIOS.md with two glob patterns: `**/*.rs` and `**/*.toml`.
    // cwd contains a `.toml` file but no `.rs` — any-match means included.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content =
        "---\npaths:\n  - \"**/*.rs\"\n  - \"**/*.toml\"\n---\n# Rules\nmulti rules\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Only a .toml file — second glob matches.
    std::fs::write(project.join("Cargo.toml"), "[package]").expect("write toml");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("multi rules"),
        "HELIOS.md must be included when any glob pattern matches, got: {s}"
    );
}

#[test]
fn test_paths_frontmatter_strips_frontmatter_from_body() {
    // The composed output must NOT contain YAML frontmatter delimiters or
    // the `paths:` key — only the markdown body after the closing `---`.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");

    let helios_content = "---\npaths:\n  - \"**/*.rs\"\n---\n# Rules\nstripped body\n";
    std::fs::write(project.join("HELIOS.md"), helios_content).expect("write helios");

    // Create matching file so the HELIOS.md is included.
    std::fs::write(project.join("foo.rs"), "fn main() {}").expect("write rs");

    let md = HeliosMd::default();
    let s = md.compose(&project, dir.path()).expect("compose");
    assert!(
        s.contains("stripped body"),
        "body content must be present, got: {s}"
    );
    assert!(
        !s.contains("paths:"),
        "YAML frontmatter key must be stripped from output, got: {s}"
    );
    // Check that the `---` delimiters from frontmatter are not in output.
    // (Note: `---` could appear in a markdown HR, but our test content
    // has no such HR so any `---` in output is leaked frontmatter.)
    assert!(
        !s.contains("---"),
        "frontmatter delimiters must be stripped from output, got: {s}"
    );
}

// ---------------------------------------------------------------------------
// Plan 01-02 — compose_with_memory() tests (RED phase: method does not exist yet)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_compose_with_memory_includes_consolidated_facts() {
    // Mock returns one consolidated-facts Episode. compose_with_memory() must
    // include its content alongside the project HELIOS.md content.
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# Project\nproject content\n")
        .expect("write project helios");

    let sid = SessionId::new();
    let episode = make_episode(
        &format!("helios:consolidate/{sid}/fact-001"),
        "# Consolidated\nfact body\n",
    );
    let memory = MockMemoryForMd::new(vec![episode]);
    let md = HeliosMd::default();

    let s = md
        .compose_with_memory(&project, dir.path(), &memory, sid)
        .await
        .expect("compose_with_memory");

    assert!(
        s.contains("fact body"),
        "consolidated facts must appear in output, got: {s}"
    );
    assert!(
        s.contains("project content"),
        "project HELIOS.md must appear in output, got: {s}"
    );
}

#[tokio::test]
async fn test_compose_with_memory_consolidated_layer_before_project() {
    // Both consolidated Episode and project HELIOS.md define `# Overlap`.
    // Project-level wins because consolidated is injected BEFORE project
    // ancestors in the merge order (last-wins → project overrides consolidated).
    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# Overlap\nproject overlap\n")
        .expect("write project helios");

    let sid = SessionId::new();
    let episode = make_episode(
        &format!("helios:consolidate/{sid}/fact-002"),
        "# Overlap\nconsolidated overlap\n",
    );
    let memory = MockMemoryForMd::new(vec![episode]);
    let md = HeliosMd::default();

    let s = md
        .compose_with_memory(&project, dir.path(), &memory, sid)
        .await
        .expect("compose_with_memory");

    assert!(
        s.contains("project overlap"),
        "project layer must win over consolidated on duplicate header, got: {s}"
    );
    assert!(
        !s.contains("consolidated overlap"),
        "consolidated content must be overridden by project layer, got: {s}"
    );
}

#[tokio::test]
async fn test_compose_with_memory_empty_recall_graceful() {
    // NoopMemory returns empty Vec — compose_with_memory() must produce the
    // same output as sync compose() with no extra content or errors.
    use helios_engine::testing::NoopMemory;

    let dir = tempdir().expect("tempdir");
    let project = dir.path().join("proj");
    std::fs::create_dir_all(&project).expect("mk proj");
    std::fs::write(project.join("HELIOS.md"), "# Rules\nsome rules\n")
        .expect("write project helios");

    let sid = SessionId::new();
    let memory = NoopMemory;
    let md = HeliosMd::default();

    let async_out = md
        .compose_with_memory(&project, dir.path(), &memory, sid)
        .await
        .expect("compose_with_memory");
    let sync_out = md.compose(&project, dir.path()).expect("compose sync");

    assert_eq!(
        async_out, sync_out,
        "empty recall must yield identical output to sync compose()"
    );
}

#[tokio::test]
async fn test_seven_layer_merge() {
    // 7-layer hierarchy (skipping /etc/helios which needs root):
    //   Layer 2: user ~/.helios/HELIOS.md
    //   Layer 3: consolidated facts (MockMemoryForMd)
    //   Layer 4-6: project/HELIOS.md, project/sub1/HELIOS.md, project/sub1/sub2/HELIOS.md
    //              deepest first in walk (sub2 is cwd), root last → root wins.
    //
    // All 6 non-enterprise layers must appear in output.
    // Overlap test: both consolidated and project root define `# Shared`;
    // project root must win (last-wins merge order).
    let dir = tempdir().expect("tempdir");

    // Layer 2: user
    let user_dir = dir.path().join("home");
    std::fs::create_dir_all(user_dir.join(".helios")).expect("mk user dir");
    std::fs::write(
        user_dir.join(".helios/HELIOS.md"),
        "# User\nuser body\n",
    )
    .expect("write user");

    // Layer 4-6: project hierarchy
    let project = dir.path().join("project");
    let sub1 = project.join("sub1");
    let sub2 = sub1.join("sub2");
    std::fs::create_dir_all(&sub2).expect("mk sub2");

    // project/HELIOS.md — root (walk order: last pushed → last-wins)
    std::fs::write(
        project.join("HELIOS.md"),
        "# Root\nroot body\n# Shared\nroot shared content\n",
    )
    .expect("write project root");

    // project/sub1/HELIOS.md — mid
    std::fs::write(sub1.join("HELIOS.md"), "# Mid\nmid body\n").expect("write sub1");

    // project/sub1/sub2/HELIOS.md — deep (cwd)
    std::fs::write(sub2.join("HELIOS.md"), "# Deep\ndeep body\n").expect("write sub2");

    // Layer 3: consolidated facts (overlaps with project root on `# Shared`)
    let sid = SessionId::new();
    let consolidated_episode = make_episode(
        &format!("helios:consolidate/{sid}/fact-multi"),
        "# Consolidated\nfact body\n# Shared\nconsolidated shared content\n",
    );
    let memory = MockMemoryForMd::new(vec![consolidated_episode]);

    let md = HeliosMd::default();
    // cwd is sub2; user_home is user_dir
    let s = md
        .compose_with_memory(&sub2, &user_dir, &memory, sid)
        .await
        .expect("compose_with_memory");

    // All 6 testable layers must be present:
    assert!(s.contains("user body"), "layer 2 (user) missing, got: {s}");
    assert!(s.contains("fact body"), "layer 3 (consolidated) missing, got: {s}");
    assert!(s.contains("root body"), "layer 4 (project root) missing, got: {s}");
    assert!(s.contains("mid body"), "layer 5 (sub1) missing, got: {s}");
    assert!(s.contains("deep body"), "layer 6 (sub2/cwd) missing, got: {s}");

    // Project root wins over consolidated on `# Shared` (last-wins semantics):
    assert!(
        s.contains("root shared content"),
        "project root must win over consolidated on shared section, got: {s}"
    );
    assert!(
        !s.contains("consolidated shared content"),
        "consolidated must lose to project root on shared section, got: {s}"
    );
}
