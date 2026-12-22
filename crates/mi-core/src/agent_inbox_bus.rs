use crate::session_strip::{FourAppLiveCandidate, FourAppSessionKind, FourAppSlotTable};
use crate::sidebar::CanonicalAgent;
use mi_model::slot_table::{SlotEntry, SlotMode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CognitiveLoadTier {
    Calm,
    SlowPulse,
    FastAlert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedInboxFrame {
    pub ranked_candidates: Vec<FourAppLiveCandidate>,
    pub urgent_count: u32,
    pub has_error: bool,
    pub load_tier: CognitiveLoadTier,
}

/// Pure stateless StateBus merger and cognitive-load radar classifier for
/// cross-agent Unified Inbox Mode (`Antigravity + Codex + Rex + Cursor`).
pub struct AgentInboxBus;

impl AgentInboxBus {
    pub const MAX_RANKED_CANDIDATES: usize = 24;

    pub const fn classify_load(urgent_count: u32, _has_error: bool) -> CognitiveLoadTier {
        match urgent_count {
            0 => CognitiveLoadTier::Calm,
            1 => CognitiveLoadTier::SlowPulse,
            _ => CognitiveLoadTier::FastAlert,
        }
    }

    pub fn merge(
        antigravity: &[FourAppLiveCandidate],
        codex: &[FourAppLiveCandidate],
        extra_feeds: &[&[FourAppLiveCandidate]],
        pinned_slots: &[SlotEntry],
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> MergedInboxFrame {
        let mut feeds: Vec<&[FourAppLiveCandidate]> = Vec::with_capacity(2 + extra_feeds.len());
        feeds.push(antigravity);
        feeds.push(codex);
        feeds.extend_from_slice(extra_feeds);
        Self::merge_feeds(&feeds, pinned_slots, acknowledged_watermarks)
    }

    pub fn merge_feeds(
        feeds: &[&[FourAppLiveCandidate]],
        pinned_slots: &[SlotEntry],
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> MergedInboxFrame {
        let total_len: usize = feeds.iter().map(|feed| feed.len()).sum();
        let mut combined: Vec<FourAppLiveCandidate> = Vec::with_capacity(total_len);
        for feed in feeds {
            combined.extend(feed.iter().cloned());
        }

        combined.sort_by(|a, b| {
            a.effective_kind(acknowledged_watermarks)
                .cmp(&b.effective_kind(acknowledged_watermarks))
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
        });

        let mut seen_targets = BTreeSet::new();
        combined.retain(|cand| seen_targets.insert(cand.place.target_id()));

        let (urgent_count, has_error, load_tier) =
            Self::summarize_candidates(&combined, acknowledged_watermarks);

        let ranked_candidates = combined
            .into_iter()
            .enumerate()
            .filter(|(idx, cand)| {
                *idx < Self::MAX_RANKED_CANDIDATES
                    || pinned_slots.iter().any(|slot| {
                        slot.mode == SlotMode::Pinned && slot.place.as_ref() == Some(&cand.place)
                    })
            })
            .map(|(_, cand)| cand)
            .collect();

        MergedInboxFrame {
            ranked_candidates,
            urgent_count,
            has_error,
            load_tier,
        }
    }

    pub fn summarize_candidates(
        candidates: &[FourAppLiveCandidate],
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> (u32, bool, CognitiveLoadTier) {
        let mut urgent_count: u32 = 0;
        let mut has_error = false;
        for cand in candidates {
            match cand.effective_kind(acknowledged_watermarks) {
                FourAppSessionKind::NeedsAttention => {
                    urgent_count = urgent_count.saturating_add(1);
                }
                FourAppSessionKind::Error => {
                    urgent_count = urgent_count.saturating_add(1);
                    has_error = true;
                }
                FourAppSessionKind::BlueDotCompleted
                | FourAppSessionKind::Working
                | FourAppSessionKind::Idle => {}
            }
        }
        let load_tier = Self::classify_load(urgent_count, has_error);
        (urgent_count, has_error, load_tier)
    }

    pub fn summarize_table(
        table: &FourAppSlotTable,
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> (u32, bool, CognitiveLoadTier) {
        Self::summarize_candidates(table.candidates(), acknowledged_watermarks)
    }

    pub fn count_urgent(
        candidates: &[FourAppLiveCandidate],
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> u32 {
        Self::summarize_candidates(candidates, acknowledged_watermarks).0
    }

    pub fn has_urgent(
        candidates: &[FourAppLiveCandidate],
        acknowledged_watermarks: &BTreeMap<String, String>,
    ) -> bool {
        Self::count_urgent(candidates, acknowledged_watermarks) > 0
    }
}

pub const fn agent_badge(agent: CanonicalAgent) -> &'static str {
    match agent {
        CanonicalAgent::Antigravity => "AG",
        CanonicalAgent::Codex => "CX",
        CanonicalAgent::DeepseekHarness => "DS",
        CanonicalAgent::Rex => "RX",
        CanonicalAgent::Cursor => "CU",
        CanonicalAgent::OtherApps => "APP",
    }
}

pub const fn canonical_agent_slug(agent: CanonicalAgent) -> Option<&'static str> {
    agent.adapter()
}

pub fn parse_canonical_agent_slug(raw: &str) -> Option<CanonicalAgent> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "antigravity" => Some(CanonicalAgent::Antigravity),
        "codex" => Some(CanonicalAgent::Codex),
        "dsh" | "dsh-desktop" => Some(CanonicalAgent::DeepseekHarness),
        "rex" => Some(CanonicalAgent::Rex),
        "cursor" => Some(CanonicalAgent::Cursor),
        _ => None,
    }
}
