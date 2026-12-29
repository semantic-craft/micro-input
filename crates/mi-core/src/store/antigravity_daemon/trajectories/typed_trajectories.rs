use serde::de::{
    self, DeserializeOwned, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;

fn drain_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

fn drain_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

fn de_opt_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<bool>, D::Error> {
    struct OptBoolVisitor;
    impl<'de> Visitor<'de> for OptBoolVisitor {
        type Value = Option<bool>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("optional bool")
        }
        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            drain_map(map)?;
            Ok(None)
        }
    }
    deserializer.deserialize_any(OptBoolVisitor)
}

fn de_opt_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    struct OptStrVisitor;
    impl<'de> Visitor<'de> for OptStrVisitor {
        type Value = Option<String>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("optional string")
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.to_owned()))
        }
        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            drain_map(map)?;
            Ok(None)
        }
    }
    deserializer.deserialize_any(OptStrVisitor)
}

fn de_opt_i64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    struct OptI64Visitor;
    impl<'de> Visitor<'de> for OptI64Visitor {
        type Value = Option<i64>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("optional i64")
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(i64::try_from(v).ok())
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            drain_map(map)?;
            Ok(None)
        }
    }
    deserializer.deserialize_any(OptI64Visitor)
}

fn de_is_subagent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    struct IsSubagentVisitor;
    impl<'de> Visitor<'de> for IsSubagentVisitor {
        type Value = bool;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bool or string subagent marker")
        }
        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(v)
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.eq_ignore_ascii_case("true"))
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(false)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            drain_map(map)?;
            Ok(false)
        }
    }
    deserializer.deserialize_any(IsSubagentVisitor)
}

fn de_non_empty_array<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    struct NonEmptyArrayVisitor;
    impl<'de> Visitor<'de> for NonEmptyArrayVisitor {
        type Value = bool;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("optional array")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut non_empty = false;
            while seq.next_element::<IgnoredAny>()?.is_some() {
                non_empty = true;
            }
            Ok(non_empty)
        }
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(false)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            drain_map(map)?;
            Ok(false)
        }
    }
    deserializer.deserialize_any(NonEmptyArrayVisitor)
}

fn de_present_non_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<IgnoredAny>::deserialize(deserializer)?.is_some())
}

fn de_opt_object<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    struct OptObjVisitor<T>(PhantomData<T>);
    impl<'de, T: DeserializeOwned> Visitor<'de> for OptObjVisitor<T> {
        type Value = Option<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("optional object")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Some)
        }
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
    }
    deserializer.deserialize_any(OptObjVisitor(PhantomData))
}

#[derive(Debug, Default)]
pub(super) enum FieldList<T> {
    #[default]
    Missing,
    Valid(Vec<T>),
    Invalid,
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for FieldList<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ListVisitor<T>(PhantomData<T>);
        impl<'de, T: DeserializeOwned> Visitor<'de> for ListVisitor<T> {
            type Value = FieldList<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array or invalid non-array field")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(item) = seq.next_element::<T>()? {
                    out.push(item);
                }
                Ok(FieldList::Valid(out))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(FieldList::Invalid)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(FieldList::Invalid)
            }
        }
        deserializer.deserialize_any(ListVisitor(PhantomData))
    }
}

#[derive(Debug, Default)]
pub(super) struct LenientOptString(pub(super) Option<String>);

impl<'de> Deserialize<'de> for LenientOptString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        de_opt_string(deserializer).map(Self)
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawWorkspaceEntry {
    #[serde(
        default,
        rename = "workspaceFolderAbsolutePath",
        deserialize_with = "de_opt_string"
    )]
    workspace_folder_absolute_path: Option<String>,
    #[serde(
        default,
        rename = "workspaceFolderAbsoluteUri",
        deserialize_with = "de_opt_string"
    )]
    workspace_folder_absolute_uri: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct AgWorkspaceEntry {
    pub(super) workspace_folder_absolute_path: Option<String>,
    pub(super) workspace_folder_absolute_uri: Option<String>,
}

impl<'de> Deserialize<'de> for AgWorkspaceEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw: Option<RawWorkspaceEntry> = de_opt_object(deserializer)?;
        Ok(match raw {
            Some(entry) => Self {
                workspace_folder_absolute_path: entry.workspace_folder_absolute_path,
                workspace_folder_absolute_uri: entry.workspace_folder_absolute_uri,
            },
            None => Self::default(),
        })
    }
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AgAnnotations {
    #[serde(default, deserialize_with = "de_opt_bool")]
    pub(super) archived: Option<bool>,
    #[serde(
        default,
        rename = "antigravity.isSubagent",
        deserialize_with = "de_is_subagent"
    )]
    pub(super) is_subagent: bool,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub(super) title: Option<String>,
    #[serde(
        default,
        rename = "lastUserViewTime",
        deserialize_with = "de_opt_string"
    )]
    pub(super) last_user_view_time: Option<String>,
    #[serde(default, rename = "markedAsUnread", deserialize_with = "de_opt_bool")]
    pub(super) marked_as_unread: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AgSourceMetadata {
    #[serde(
        default,
        rename = "hideFromConversationList",
        deserialize_with = "de_opt_bool"
    )]
    pub(super) hide_from_conversation_list: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AgTrajectoryMetadata {
    #[serde(
        default,
        rename = "parentConversationId",
        deserialize_with = "de_opt_string"
    )]
    pub(super) parent_conversation_id: Option<String>,
    #[serde(
        default,
        rename = "subagentSpec",
        deserialize_with = "de_present_non_null"
    )]
    pub(super) has_subagent_spec: bool,
    #[serde(default, rename = "isBattleModeFork", deserialize_with = "de_opt_bool")]
    pub(super) is_battle_mode_fork: Option<bool>,
    #[serde(default, rename = "nestingDepth", deserialize_with = "de_opt_i64")]
    pub(super) nesting_depth: Option<i64>,
    #[serde(default, rename = "sourceMetadata", deserialize_with = "de_opt_object")]
    pub(super) source_metadata: Option<AgSourceMetadata>,
    #[serde(default, rename = "trajectoryType", deserialize_with = "de_opt_string")]
    pub(super) trajectory_type: Option<String>,
    #[serde(default, rename = "projectId", deserialize_with = "de_opt_string")]
    pub(super) project_id: Option<String>,
    #[serde(default)]
    pub(super) workspaces: FieldList<AgWorkspaceEntry>,
    #[serde(default, rename = "workspaceUris")]
    pub(super) workspace_uris: FieldList<LenientOptString>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AgTrajectorySummary {
    #[serde(default, deserialize_with = "de_opt_object")]
    pub(super) annotations: Option<AgAnnotations>,
    #[serde(
        default,
        rename = "trajectoryMetadata",
        deserialize_with = "de_opt_object"
    )]
    pub(super) trajectory_metadata: Option<AgTrajectoryMetadata>,
    #[serde(default, deserialize_with = "de_opt_bool")]
    pub(super) killed: Option<bool>,
    #[serde(
        default,
        rename = "waitingSteps",
        deserialize_with = "de_non_empty_array"
    )]
    pub(super) waiting_steps: bool,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub(super) status: Option<String>,
    #[serde(default, rename = "trajectoryType", deserialize_with = "de_opt_string")]
    pub(super) trajectory_type: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub(super) summary: Option<String>,
    #[serde(
        default,
        rename = "lastUserInputTime",
        deserialize_with = "de_opt_string"
    )]
    pub(super) last_user_input_time: Option<String>,
    #[serde(
        default,
        rename = "lastModifiedTime",
        deserialize_with = "de_opt_string"
    )]
    pub(super) last_modified_time: Option<String>,
    #[serde(default, rename = "createdTime", deserialize_with = "de_opt_string")]
    pub(super) created_time: Option<String>,
    #[serde(
        default,
        rename = "latestExecutorTerminationReason",
        deserialize_with = "de_opt_string"
    )]
    pub(super) latest_executor_termination_reason: Option<String>,
    #[serde(
        default,
        rename = "terminationReason",
        deserialize_with = "de_opt_string"
    )]
    pub(super) termination_reason: Option<String>,
    #[serde(
        default,
        rename = "hasRunningSubagents",
        deserialize_with = "de_opt_bool"
    )]
    pub(super) has_running_subagents: Option<bool>,
    #[serde(default, rename = "notFullyIdle", deserialize_with = "de_opt_bool")]
    pub(super) not_fully_idle: Option<bool>,
    #[serde(default, deserialize_with = "de_opt_bool")]
    pub(super) errored: Option<bool>,
    #[serde(default)]
    pub(super) workspaces: FieldList<AgWorkspaceEntry>,
}

impl AgTrajectorySummary {
    pub(super) fn workspace_path(&self) -> Option<String> {
        let mut workspaces = BTreeSet::new();
        for source in [
            &self.workspaces,
            self.trajectory_metadata
                .as_ref()
                .map_or(&FieldList::Missing, |m| &m.workspaces),
        ] {
            match source {
                FieldList::Missing => {}
                FieldList::Invalid => return None,
                FieldList::Valid(items) => {
                    for entry in items {
                        let mut had_field = false;
                        for raw in [
                            entry.workspace_folder_absolute_path.as_deref(),
                            entry.workspace_folder_absolute_uri.as_deref(),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            had_field = true;
                            workspaces.insert(
                                crate::store::state::sessions::normalize_workspace_path(raw)?,
                            );
                        }
                        if !had_field {
                            return None;
                        }
                    }
                }
            }
        }
        if let Some(meta) = &self.trajectory_metadata {
            match &meta.workspace_uris {
                FieldList::Missing => {}
                FieldList::Invalid => return None,
                FieldList::Valid(uris) => {
                    for uri in uris {
                        let raw = uri.0.as_deref()?;
                        workspaces.insert(crate::store::state::sessions::normalize_workspace_path(
                            raw,
                        )?);
                    }
                }
            }
        }
        if workspaces.len() == 1 {
            workspaces.into_iter().next()
        } else {
            None
        }
    }
}

struct LenientSummaryObject(Option<AgTrajectorySummary>);

impl<'de> Deserialize<'de> for LenientSummaryObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        de_opt_object(deserializer).map(Self)
    }
}

#[derive(Debug, Default)]
pub(super) struct StreamedTrajectories {
    pub(super) parent_map: BTreeMap<String, String>,
    pub(super) waiting_sources: Vec<String>,
    pub(super) pruned_ids: Vec<String>,
    pub(super) top_level: Vec<(String, AgTrajectorySummary)>,
}

struct SummariesMapSeed<'a> {
    seen_running_ids: &'a BTreeSet<String>,
    completed_transition_watermarks: &'a BTreeMap<String, String>,
}

impl<'de> DeserializeSeed<'de> for SummariesMapSeed<'_> {
    type Value = Option<StreamedTrajectories>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for SummariesMapSeed<'_> {
    type Value = Option<StreamedTrajectories>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("trajectorySummaries map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut out = StreamedTrajectories::default();
        while let Some((cid, LenientSummaryObject(entry))) =
            map.next_entry::<String, LenientSummaryObject>()?
        {
            let Some(item) = entry else {
                continue;
            };
            let archived = item.annotations.as_ref().and_then(|a| a.archived) == Some(true);
            let killed = item.killed.unwrap_or(false);
            let parent_id = item
                .trajectory_metadata
                .as_ref()
                .and_then(|m| m.parent_conversation_id.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if !archived && !killed {
                if let Some(pid) = parent_id {
                    out.parent_map.insert(cid.clone(), pid.to_owned());
                }
                let status_str = item.status.as_deref().unwrap_or("CASCADE_RUN_STATUS_IDLE");
                if item.waiting_steps
                    || matches!(
                        status_str,
                        "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT"
                            | "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION"
                    )
                {
                    out.waiting_sources.push(cid.clone());
                }
            }
            let is_subagent_ann = item.annotations.as_ref().is_some_and(|a| a.is_subagent);
            let hidden_meta = item.trajectory_metadata.as_ref().is_some_and(|m| {
                parent_id.is_some()
                    || m.has_subagent_spec
                    || m.is_battle_mode_fork == Some(true)
                    || m.nesting_depth.is_some_and(|d| d > 0)
                    || m.source_metadata
                        .as_ref()
                        .and_then(|sm| sm.hide_from_conversation_list)
                        == Some(true)
            });
            let trajectory_type = item
                .trajectory_type
                .as_deref()
                .or_else(|| {
                    item.trajectory_metadata
                        .as_ref()
                        .and_then(|m| m.trajectory_type.as_deref())
                })
                .unwrap_or_default();
            let side_or_commit = trajectory_type.ends_with("SIDE_QUESTION")
                || trajectory_type.ends_with("COMMIT_MESSAGE_GENERATION");
            if archived || is_subagent_ann || hidden_meta || side_or_commit {
                if self.seen_running_ids.contains(&cid)
                    || self.completed_transition_watermarks.contains_key(&cid)
                {
                    out.pruned_ids.push(cid);
                }
                continue;
            }
            out.top_level.push((cid, item));
        }
        Ok(Some(out))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
        d.deserialize_any(self)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        drain_seq(seq)?;
        Ok(None)
    }
}

pub(super) struct ResponseSeed<'a> {
    pub(super) seen_running_ids: &'a BTreeSet<String>,
    pub(super) completed_transition_watermarks: &'a BTreeMap<String, String>,
}

impl<'de> DeserializeSeed<'de> for ResponseSeed<'_> {
    type Value = Option<StreamedTrajectories>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ResponseSeed<'_> {
    type Value = Option<StreamedTrajectories>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Antigravity trajectories response object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut result = None;
        while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
            if key == "trajectorySummaries" {
                result = map.next_value_seed(SummariesMapSeed {
                    seen_running_ids: self.seen_running_ids,
                    completed_transition_watermarks: self.completed_transition_watermarks,
                })?;
            } else {
                let _: IgnoredAny = map.next_value()?;
            }
        }
        Ok(result)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
        d.deserialize_any(self)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        drain_seq(seq)?;
        Ok(None)
    }
}
