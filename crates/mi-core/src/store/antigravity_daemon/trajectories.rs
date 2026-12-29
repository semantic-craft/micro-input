use super::*;
pub(crate) type ClassifiedAntigravityTrajectories = (
    Vec<FourAppLiveCandidate>,
    BTreeMap<String, String>,
    Option<(NavigationPlace, String)>,
);

pub(super) fn acknowledge_ag_row(
    row: &mut FourAppLiveCandidate,
    transitions: &mut BTreeMap<String, String>,
) -> Option<(NavigationPlace, String)> {
    let NavigationPlace::Antigravity {
        conversation_id, ..
    } = &row.place
    else {
        return None;
    };
    if matches!(
        row.phase,
        FourAppSessionKind::Working | FourAppSessionKind::NeedsAttention
    ) || row.watermark.ends_with(":unread")
    {
        return None;
    }
    transitions.remove(conversation_id);
    row.phase = FourAppSessionKind::Idle;
    row.last_user_view_ms = row.updated_at_ms;
    row.status_detail = None;
    Some((row.place.clone(), row.watermark.clone()))
}

pub(super) fn sort_ag_candidates(candidates: &mut [FourAppLiveCandidate]) {
    candidates.sort_by(|a, b| {
        a.phase
            .cmp(&b.phase)
            .then_with(|| b.last_modified_ms.cmp(&a.last_modified_ms))
            .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
    });
}

mod typed_trajectories;
pub(in crate::store) fn parse_and_classify_antigravity_trajectories(
    body_bytes: &[u8],
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> Option<ClassifiedAntigravityTrajectories> {
    use serde::de::DeserializeSeed;
    let mut de = serde_json::Deserializer::from_slice(body_bytes);
    let streamed = typed_trajectories::ResponseSeed {
        seen_running_ids,
        completed_transition_watermarks,
    }
    .deserialize(&mut de)
    .ok()??;
    de.end().ok()?;
    Some(classify_streamed_antigravity_trajectories(
        streamed,
        active_frontmost_cid,
        seen_running_ids,
        completed_transition_watermarks,
    ))
}

fn classify_streamed_antigravity_trajectories(
    streamed: typed_trajectories::StreamedTrajectories,
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> ClassifiedAntigravityTrajectories {
    for cid in streamed.pruned_ids {
        seen_running_ids.remove(&cid);
        completed_transition_watermarks.remove(&cid);
    }
    let mut descendant_waiting_cids: BTreeSet<String> = BTreeSet::new();
    for start_cid in &streamed.waiting_sources {
        let mut visited = BTreeSet::new();
        visited.insert(start_cid.as_str());
        let mut current = start_cid.as_str();
        for _ in 0..8 {
            let Some(parent) = streamed.parent_map.get(current) else {
                break;
            };
            if !visited.insert(parent.as_str()) {
                break;
            }
            descendant_waiting_cids.insert(parent.clone());
            current = parent.as_str();
        }
    }

    let mut candidates = Vec::new();
    let mut project_ids = BTreeMap::new();
    let mut frontmost_acknowledged = None;
    for (cid, item) in streamed.top_level {
        let ann = item.annotations.as_ref();
        let meta = item.trajectory_metadata.as_ref();
        let summary_str = item.summary.as_deref().unwrap_or_default().trim();
        let title_str = ann
            .and_then(|a| a.title.as_deref())
            .unwrap_or_default()
            .trim();
        let has_user_input = item
            .last_user_input_time
            .as_deref()
            .is_some_and(|s| !s.is_empty());
        if summary_str.is_empty() && title_str.is_empty() && !has_user_input {
            continue;
        }
        let Some(workspace_path) = item.workspace_path() else {
            continue;
        };
        if let Some(pid_str) = meta
            .and_then(|m| m.project_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            project_ids.insert(cid.clone(), pid_str.to_string());
        }
        let title = if !summary_str.is_empty() {
            summary_str.to_string()
        } else if !title_str.is_empty() {
            title_str.to_string()
        } else {
            cid.chars().take(8).collect()
        };

        let status_str = item.status.as_deref().unwrap_or("CASCADE_RUN_STATUS_IDLE");
        let last_mod_str = item
            .last_modified_time
            .as_deref()
            .or(item.created_time.as_deref())
            .unwrap_or_default();
        let view_str = ann
            .and_then(|a| a.last_user_view_time.as_deref())
            .unwrap_or_default();
        let term_str = item
            .latest_executor_termination_reason
            .as_deref()
            .or(item.termination_reason.as_deref())
            .unwrap_or_default();
        let killed = item.killed.unwrap_or(false);
        let waiting_steps = item.waiting_steps;
        let has_running_subagents = item.has_running_subagents.unwrap_or(false);
        let not_fully_idle = item.not_fully_idle.unwrap_or(false);
        let errored = item.errored.unwrap_or(false);
        let marked_unread = ann.and_then(|a| a.marked_as_unread).unwrap_or(false);

        let last_modified_ms = parse_iso8601_utc_ms(last_mod_str);
        let raw_view_ms = parse_iso8601_utc_ms(view_str);
        let descendant_waiting = !killed && descendant_waiting_cids.contains(cid.as_str());
        let has_waiting = waiting_steps || descendant_waiting;
        let mut watermark = if marked_unread {
            format!("{status_str}:{last_mod_str}:{term_str}:unread")
        } else {
            format!("{status_str}:{last_mod_str}:{term_str}")
        };
        if !waiting_steps && descendant_waiting {
            watermark.push_str(":subwait");
        }

        let direct_waiting = waiting_steps
            || matches!(
                status_str,
                "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT"
                    | "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION"
            );
        let (phase, effective_view_ms, status_detail) = if !killed
            && (has_waiting || direct_waiting)
        {
            seen_running_ids.insert(cid.clone());
            let detail = if direct_waiting {
                "等待审批或用户输入"
            } else {
                "子代理等待审批或用户输入"
            };
            (
                FourAppSessionKind::NeedsAttention,
                raw_view_ms,
                Some(detail.to_string()),
            )
        } else if !killed
            && (matches!(
                status_str,
                "CASCADE_RUN_STATUS_RUNNING"
                    | "CASCADE_RUN_STATUS_BUSY"
                    | "CASCADE_RUN_STATUS_CANCELING"
                    | "CASCADE_RUN_STATUS_WAITING_FOR_MODEL"
            ) || has_running_subagents
                || not_fully_idle)
        {
            seen_running_ids.insert(cid.clone());
            (FourAppSessionKind::Working, raw_view_ms, None)
        } else {
            let is_errored = errored
                || matches!(
                    status_str,
                    "CASCADE_RUN_STATUS_ERROR" | "CASCADE_RUN_STATUS_FAILED"
                )
                || term_str == "ERROR"
                || term_str.ends_with("_ERROR");
            if seen_running_ids.remove(&cid) {
                completed_transition_watermarks.insert(cid.clone(), watermark.clone());
            }
            let just_transitioned = completed_transition_watermarks.get(&cid) == Some(&watermark);
            let has_unviewed = marked_unread || last_modified_ms > raw_view_ms.saturating_add(500);
            if has_unviewed || just_transitioned {
                if is_errored {
                    (FourAppSessionKind::Error, raw_view_ms, None)
                } else {
                    let adj_view_ms = if last_modified_ms > raw_view_ms.saturating_add(500) {
                        raw_view_ms
                    } else {
                        last_modified_ms.saturating_sub(1000)
                    };
                    (
                        FourAppSessionKind::BlueDotCompleted,
                        adj_view_ms,
                        Some("已完成未读 · 按键直达".to_string()),
                    )
                }
            } else {
                (FourAppSessionKind::Idle, raw_view_ms, None)
            }
        };

        let mut row = FourAppLiveCandidate {
            place: NavigationPlace::antigravity(cid.clone(), workspace_path),
            title,
            phase,
            watermark,
            last_modified_ms,
            last_user_view_ms: effective_view_ms,
            updated_at_ms: last_modified_ms.max(raw_view_ms),
            status_detail,
        };
        if active_frontmost_cid == Some(cid.as_str()) {
            frontmost_acknowledged = acknowledge_ag_row(&mut row, completed_transition_watermarks);
        }
        candidates.push(row);
    }

    sort_ag_candidates(&mut candidates);
    (candidates, project_ids, frontmost_acknowledged)
}

#[cfg(test)]
pub(crate) fn classify_antigravity_trajectory_summaries(
    summaries: &serde_json::Map<String, Value>,
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> ClassifiedAntigravityTrajectories {
    let wrapped = serde_json::json!({ "trajectorySummaries": summaries });
    let bytes = serde_json::to_vec(&wrapped).expect("serialize trajectory summaries");
    parse_and_classify_antigravity_trajectories(
        &bytes,
        active_frontmost_cid,
        seen_running_ids,
        completed_transition_watermarks,
    )
    .expect("parse wrapped trajectory summaries")
}
