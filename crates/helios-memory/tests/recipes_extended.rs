//! Cross-recipe integration tests for the Phase 20 extended memory recipes
//! (REC-07 `SkillMemory`, REC-09 `ErrorPatterns`, REC-10 `UserPreferences`,
//! REC-11 `CrossSessionRecall`) and the `ExtendedCompactor` (T7).
//!
//! These tests verify that multiple recipes sharing the same [`MemoryPort`]
//! instance do not contaminate each other's episodes and that the compactor
//! correctly reads across recipes without mixing data.
//!
//! [`MemoryPort`]: helios_core::traits::MemoryPort

use std::sync::{Arc, Mutex};

use helios_core::{
    error::HeliosResult,
    event::AgentEvent,
    id::{ConversationId, EpisodeId, HlcStamp, SessionId},
    memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
    traits::{MemoryPort, ScratchpadPort},
};
use helios_memory::{
    compaction::ExtendedCompactor,
    recipes::{
        error_patterns::ErrorPatterns,
        skill_memory::SkillMemory,
        user_preferences::{PreferenceSource, UserPreferences},
    },
};

// ── Shared stub port ─────────────────────────────────────────────────────────

#[derive(Debug, Default)]
struct StubPort {
    episodes: Mutex<Vec<Episode>>,
    lsn_counter: Mutex<u64>,
}

impl StubPort {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
}

struct StubScratchpad;

#[async_trait::async_trait]
impl ScratchpadPort for StubScratchpad {
    async fn read(&self, _path: &str) -> HeliosResult<Option<String>> {
        Ok(None)
    }
    async fn write(&self, _path: &str, _content: &str) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn edit(
        &self,
        _path: &str,
        _old: &str,
        _new: &str,
        _replace_all: bool,
    ) -> HeliosResult<Lsn> {
        Ok(Lsn::default())
    }
    async fn grep(&self, _pattern: &str, _k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
        Ok(vec![])
    }
    async fn ls(&self, _prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        Ok(vec![])
    }
}

#[async_trait::async_trait]
impl MemoryPort for StubPort {
    async fn project_by_conversation(
        &self,
        session_id: SessionId,
        conversation_id: ConversationId,
        event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        let content = match event {
            AgentEvent::UserPrompt { text } => text.clone(),
            _ => format!("{event:?}"),
        };
        let mut metadata = serde_json::Map::new();
        if let Ok(payload) =
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&content)
        {
            for (k, v) in &payload {
                metadata.insert(k.clone(), v.clone());
            }
        }
        let mut ctr = self.lsn_counter.lock().expect("lsn lock");
        *ctr += 1;
        let wall_ms = *ctr;
        drop(ctr);
        let ep = Episode {
            id: EpisodeId::new(),
            source: format!("helios:transcript/{session_id}/user"),
            content,
            t_ref: None,
            hlc: HlcStamp::from_parts(wall_ms, 0, 0),
            conversation_id: Some(conversation_id),
            metadata,
        };
        self.episodes.lock().expect("episodes lock").push(ep);
        Ok(Lsn {
            wall_ms,
            counter: 0,
        })
    }

    async fn build_context_by_conversation(
        &self,
        _session_id: SessionId,
        _conversation_id: ConversationId,
        _budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        Ok(vec![])
    }

    async fn compact_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> HeliosResult<CompactionReport> {
        Ok(CompactionReport::default())
    }

    async fn as_of_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        Ok(vec![])
    }

    fn scratchpad_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(StubScratchpad)
    }

    async fn recall_by_conversation(
        &self,
        conversation_id: ConversationId,
        _query: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        let eps = self.episodes.lock().expect("recall lock");
        Ok(eps
            .iter()
            .filter(|ep| ep.conversation_id == Some(conversation_id))
            .cloned()
            .collect())
    }

    async fn wait_for_compaction_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        Ok(())
    }

    async fn recall(&self, _query: RecallQuery) -> HeliosResult<Vec<Episode>> {
        let eps = self.episodes.lock().expect("recall lock");
        Ok(eps.to_vec())
    }
}

// ── Integration test 1: ErrorPatterns + SkillMemory share port, no cross-contamination ──

/// Two recipes writing to the same port must not see each other's episodes.
#[tokio::test]
async fn error_patterns_and_skill_memory_no_cross_contamination() {
    let port = StubPort::new();

    let error_recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);
    let skill_recipe = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "my-skill".to_owned());

    error_recipe
        .record_pattern("segfault on null dereference".to_string(), vec![], 5)
        .await
        .expect("error pattern record");

    skill_recipe
        .write("cached-result".to_owned(), "the value".to_owned(), None)
        .await
        .expect("skill memory write");

    // ErrorPatterns recall must not return skill_memory episodes.
    let error_results = error_recipe
        .recall("segfault", 10)
        .await
        .expect("error recall");
    assert_eq!(
        error_results.len(),
        1,
        "error_patterns recall must return exactly one episode"
    );
    assert_eq!(error_results[0].signature, "segfault on null dereference");

    // SkillMemory read must not return error_patterns episodes.
    let skill_result = skill_recipe
        .read("cached-result")
        .await
        .expect("skill memory read");
    assert!(
        skill_result.is_some(),
        "skill memory must return the stored entry"
    );
    assert_eq!(skill_result.unwrap(), "the value");
}

// ── Integration test 2: UserPreferences + ErrorPatterns share port, distinct CIDs ──

/// `UserPreferences` and `ErrorPatterns` use different prefix schemes.
/// Both can coexist on the same port without episode collision.
#[tokio::test]
async fn user_preferences_and_error_patterns_distinct_conversation_ids() {
    let port = StubPort::new();

    let pref_recipe =
        UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "user-42".to_owned());
    let error_recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);

    pref_recipe
        .set(
            "theme".to_owned(),
            "dark".to_owned(),
            PreferenceSource::Explicit,
        )
        .await
        .expect("set preference");

    error_recipe
        .record_pattern("division by zero".to_string(), vec![], 2)
        .await
        .expect("record error pattern");

    // Preferences recall must not surface error-pattern episodes.
    let pref = pref_recipe.get("theme").await.expect("get preference");
    assert!(pref.is_some(), "preference must be found");
    assert_eq!(pref.unwrap().value, "dark");

    // Error recall must not surface preference episodes.
    let errors = error_recipe
        .find_by_signature("division by zero", 10)
        .await
        .expect("find by signature");
    assert_eq!(errors.len(), 1, "one error pattern returned");
    assert_eq!(errors[0].occurrences, 2);
}

// ── Integration test 3: ExtendedCompactor.merge_error_patterns leaves other recipes intact ──

/// After merging ErrorPatterns duplicates, SkillMemory entries on the same
/// port must remain unchanged.
#[tokio::test]
async fn compactor_merge_does_not_disturb_skill_memory() {
    let port = StubPort::new();
    let error_cid = ErrorPatterns::global_conversation_id();

    let error_recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);
    let skill_recipe = SkillMemory::new(
        port.clone() as Arc<dyn MemoryPort>,
        "route-planner".to_owned(),
    );

    // Write two duplicate error patterns.
    error_recipe
        .record_pattern("timeout error".to_string(), vec![], 1)
        .await
        .expect("record error 1");
    error_recipe
        .record_pattern("timeout error".to_string(), vec![], 3)
        .await
        .expect("record error 2");

    // Write a skill memory entry.
    skill_recipe
        .write("cache-key".to_owned(), "route-data".to_owned(), None)
        .await
        .expect("write skill entry");

    let compactor = ExtendedCompactor::new(port.clone() as Arc<dyn MemoryPort>, Arc::new(|| 1000));

    let merges = compactor
        .merge_error_patterns(error_cid)
        .await
        .expect("merge");
    assert_eq!(merges, 1, "one signature merged");

    // Skill memory must still return its entry.
    let result = skill_recipe
        .read("cache-key")
        .await
        .expect("read skill entry after compaction");
    assert!(
        result.is_some(),
        "skill memory entry must survive error pattern compaction"
    );
}

// ── Integration test 4: ExtendedCompactor.expire_skill_memory is CID-scoped ──

/// `expire_skill_memory` called with a skill CID must not count episodes
/// from `ErrorPatterns` stored under a different CID.
#[tokio::test]
async fn expire_counts_only_skill_memory_cid_episodes() {
    let port = StubPort::new();

    let error_recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);
    let error_cid = ErrorPatterns::global_conversation_id();

    // Write an error pattern episode under the global error CID.
    error_recipe
        .record_pattern("stack overflow".to_string(), vec![], 1)
        .await
        .expect("record error pattern");

    // Derive the skill CID for a different skill — completely different CID.
    let skill_recipe_empty = SkillMemory::new(
        port.clone() as Arc<dyn MemoryPort>,
        "nonexistent-skill".to_owned(),
    );
    let skill_cid = skill_recipe_empty.skill_conversation_id();

    // Confirm the two CIDs are distinct.
    assert_ne!(
        error_cid, skill_cid,
        "ErrorPatterns CID must differ from SkillMemory CID"
    );

    let compactor = ExtendedCompactor::new(
        port.clone() as Arc<dyn MemoryPort>,
        Arc::new(|| 9_999_999), // now far future — everything would be expired if present
    );

    // Expire should find 0 because the skill CID has no episodes.
    let expired = compactor
        .expire_skill_memory(skill_cid)
        .await
        .expect("expire");
    assert_eq!(
        expired, 0,
        "no skill_memory episodes under the skill CID — count must be 0"
    );
}

// ── Integration test 5: Multiple recipes write to same port, total episode count is additive ──

/// Writing N episodes via each of M recipes results in exactly N×M total
/// episodes in the store — no silent drops, no silent merges.
#[tokio::test]
async fn multiple_recipes_episode_count_is_additive() {
    let port = StubPort::new();

    let error_recipe = ErrorPatterns::new(port.clone() as Arc<dyn MemoryPort>);
    let pref_recipe =
        UserPreferences::new(port.clone() as Arc<dyn MemoryPort>, "user-1".to_owned());
    let skill_recipe = SkillMemory::new(port.clone() as Arc<dyn MemoryPort>, "skill-X".to_owned());

    // 2 error patterns
    error_recipe
        .record_pattern("err-A".to_string(), vec![], 1)
        .await
        .expect("error A");
    error_recipe
        .record_pattern("err-B".to_string(), vec![], 2)
        .await
        .expect("error B");

    // 2 preferences
    pref_recipe
        .set(
            "lang".to_owned(),
            "en".to_owned(),
            PreferenceSource::Explicit,
        )
        .await
        .expect("pref lang");
    pref_recipe
        .set(
            "tz".to_owned(),
            "UTC".to_owned(),
            PreferenceSource::Explicit,
        )
        .await
        .expect("pref tz");

    // 2 skill entries
    skill_recipe
        .write("k1".to_owned(), "v1".to_owned(), None)
        .await
        .expect("skill k1");
    skill_recipe
        .write("k2".to_owned(), "v2".to_owned(), None)
        .await
        .expect("skill k2");

    let total = port.episodes.lock().expect("lock").len();
    assert_eq!(
        total, 6,
        "6 episodes (2 per recipe × 3 recipes) must be stored — no drops, no merges"
    );
}
