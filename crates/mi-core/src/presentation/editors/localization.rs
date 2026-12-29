use crate::i18n::{en_lookup, tr};
use mi_model::ResolvedLocale;
fn localize_comparison_entity_en(entity: &str) -> String {
    if entity == "文档" {
        return "Document".to_string();
    }
    if let Some(p) = entity.strip_prefix("配置 ") {
        return format!(
            "Profile {}",
            mi_model::i18n::localize_profile_name(p, ResolvedLocale::En)
        );
    }
    if let Some(l) = entity.strip_prefix("层 ") {
        return format!(
            "Layer {}",
            mi_model::i18n::localize_layer_name(l, ResolvedLocale::En)
        );
    }
    if let Some(a) = entity.strip_prefix("动作 ") {
        return format!(
            "Action {}",
            mi_model::i18n::localize_action_label(a, ResolvedLocale::En)
        );
    }
    if let Some((layer, ctrl)) = entity.split_once(" / ") {
        return format!(
            "{} / {ctrl}",
            mi_model::i18n::localize_layer_name(layer, ResolvedLocale::En)
        );
    }
    en_lookup(entity).unwrap_or(entity).to_string()
}

fn localize_comparison_label_en(label: &str) -> String {
    if let Some(en) = en_lookup(label) {
        return en.to_string();
    }
    if let Some((context, field)) = label.rsplit_once(" · ") {
        let context_en = localize_comparison_entity_en(context);
        let field_en = match field {
            "名称" => "Name",
            "配置顺序" => "Profile order",
            "层顺序" => "Layer order",
            "控件顺序" => "Control order",
            "对象或绑定" => "Object or binding",
            other => en_lookup(other).unwrap_or(other),
        };
        return format!("{context_en} · {field_en}");
    }
    localize_comparison_entity_en(label)
}

fn localize_comparison_summary_en(summary: &str) -> String {
    if let Some(en) = en_lookup(summary) {
        return en.to_string();
    }
    if let Some(act) = summary.strip_prefix("本地动作：") {
        return format!(
            "Local action: {}",
            mi_model::i18n::localize_action_label(act, ResolvedLocale::En)
        );
    }
    if let Some(token) = summary.strip_prefix("按键 ") {
        return format!("Key {token}");
    }
    if let Some(count) = summary.strip_suffix(" 项（展开查看）") {
        return format!("{count} item(s)");
    }
    if summary.contains(" → ") {
        return summary
            .split(" → ")
            .map(localize_comparison_entity_en)
            .collect::<Vec<_>>()
            .join(" → ");
    }
    let act = mi_model::i18n::localize_action_label(summary, ResolvedLocale::En);
    if act != summary {
        return act;
    }
    let prof = mi_model::i18n::localize_profile_name(summary, ResolvedLocale::En);
    if prof != summary {
        return prof;
    }
    let layer = mi_model::i18n::localize_layer_name(summary, ResolvedLocale::En);
    if layer != summary {
        return layer;
    }
    localize_comparison_entity_en(summary)
}

fn localize_comparison_conflict_en(conflict: &str) -> String {
    if let Some(en) = en_lookup(conflict) {
        return en.to_string();
    }
    if let Some(rest) = conflict.strip_prefix("未知 raw 绑定变化：") {
        return format!(
            "Unknown raw binding change: {}",
            localize_comparison_label_en(rest)
        );
    }
    if let Some(label) = conflict.strip_suffix("：本地与设备变化不同") {
        return format!(
            "{}: local and device changes differ",
            localize_comparison_label_en(label)
        );
    }
    if let Some(err) = conflict.strip_prefix("引用校验：") {
        return format!("Reference check: {}", tr(err, ResolvedLocale::En));
    }
    conflict.to_string()
}

pub fn localize_comparison_modal(
    modal: &mut crate::editors::ReconnectComparisonModalProjection,
    locale: ResolvedLocale,
) {
    if locale == ResolvedLocale::ZhHans {
        return;
    }
    for row in &mut modal.rows {
        row.result_badge = match row.result_badge.as_str() {
            "共同值" => "Common".to_string(),
            "设备" => "Device".to_string(),
            "本地" => "Local".to_string(),
            "冲突" => "Conflict".to_string(),
            other => tr(other, locale).to_string(),
        };
        row.label = localize_comparison_label_en(&row.label);
        row.base_summary = localize_comparison_summary_en(&row.base_summary);
        row.local_summary = localize_comparison_summary_en(&row.local_summary);
        row.device_summary = localize_comparison_summary_en(&row.device_summary);
    }
    for conflict in &mut modal.conflicts {
        *conflict = localize_comparison_conflict_en(conflict);
    }
    if let Some(err) = &mut modal.error_message {
        *err = tr(err, locale).to_string();
    }
}

fn localize_apply_summary_en(summary: &str) -> String {
    if let Some(en) = en_lookup(summary) {
        return en.to_string();
    }
    if let Some((keys, rest)) = summary.split_once(" 个键位、") {
        if let Some(lights) = rest.strip_suffix(" 个灯光字段") {
            if let Some((joysticks, lights_only)) = lights.split_once(" 个摇杆模式、") {
                return format!(
                    "{keys} key(s), {joysticks} joystick mode(s), {lights_only} lighting field(s)"
                );
            }
            return format!("{keys} key(s), {lights} lighting field(s)");
        }
    }
    summary.to_string()
}

fn localize_apply_cell_en(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        if let Ok(inner) = serde_json::from_str::<String>(raw) {
            let localized = localize_comparison_summary_en(&inner);
            if let Ok(quoted) = serde_json::to_string(&localized) {
                return quoted;
            }
        }
    }
    localize_comparison_summary_en(raw)
}

pub fn localize_apply_modal(
    modal: &mut crate::editors::ApplyPreparationModalProjection,
    locale: ResolvedLocale,
) {
    if locale == ResolvedLocale::ZhHans {
        return;
    }
    modal.unavailable_reason = tr(&modal.unavailable_reason, locale).to_string();
    modal.before_summary = localize_apply_summary_en(&modal.before_summary);
    modal.after_summary = localize_apply_summary_en(&modal.after_summary);
    for row in &mut modal.changes {
        row.before = localize_apply_cell_en(&row.before);
        row.after = localize_apply_cell_en(&row.after);
        row.location_label = localize_comparison_label_en(&row.location_label);
    }
    if let Some(err) = &mut modal.error_message {
        *err = tr(err, locale).to_string();
    }
}
