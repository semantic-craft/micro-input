use crate::overlay::{ModelEffortHudProjection, ModelHudRow};
use mi_macos::HostActionReceipt;
use mi_model::host_router::ResolvedHostAction;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

pub const ENCODER_HOLD_THRESHOLD: Duration = Duration::from_millis(350);
pub const MODEL_PICKER_IDLE_TIMEOUT: Duration = Duration::from_secs(12);
pub const LOCAL_MODEL_HUD_IDLE_TIMEOUT: Duration = Duration::from_secs(4);
pub const MAX_MODELS_CACHE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelCatalogItem {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelDispatchCapability {
    DirectRpc,
    AxMenuFallback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalModelHudState {
    pub agent: String,
    pub models: Vec<ModelCatalogItem>,
    pub selected_model_index: usize,
    pub efforts: Vec<String>,
    pub selected_effort_index: usize,
    pub dispatch_mode: ModelDispatchCapability,
    pub last_activity_at: Instant,
}

impl LocalModelHudState {
    pub fn selected_model(&self) -> Option<&ModelCatalogItem> {
        self.models.get(self.selected_model_index)
    }

    pub fn selected_effort(&self) -> Option<&str> {
        self.efforts
            .get(self.selected_effort_index)
            .map(String::as_str)
    }

    fn sync_efforts_for_selected_model(&mut self) {
        let prev_effort = self.selected_effort().map(str::to_owned);
        if let Some(model) = self.models.get(self.selected_model_index) {
            if !model.efforts.is_empty() {
                self.efforts = model.efforts.clone();
                if let Some(prev) = prev_effort {
                    if let Some(pos) = self.efforts.iter().position(|e| e == &prev) {
                        self.selected_effort_index = pos;
                        return;
                    }
                }
                if let Some(default_effort) = model.default_effort.as_deref() {
                    if let Some(pos) = self.efforts.iter().position(|e| e == default_effort) {
                        self.selected_effort_index = pos;
                        return;
                    }
                }
            }
        }
        if self.efforts.is_empty() {
            self.selected_effort_index = 0;
        } else {
            self.selected_effort_index = self.selected_effort_index.min(self.efforts.len() - 1);
        }
    }

    pub fn to_hud_projection(&self, current_model_id: Option<&str>) -> ModelEffortHudProjection {
        let is_ax_fallback = self.dispatch_mode == ModelDispatchCapability::AxMenuFallback;
        let models = self
            .models
            .iter()
            .map(|item| ModelHudRow {
                id: item.id.clone(),
                label: item.label.clone(),
                is_current: current_model_id == Some(item.id.as_str()),
            })
            .collect();
        let hint_text = if is_ax_fallback {
            "旋转选模型 · 按压旋转调推理 · 短按 AX 确认".to_string()
        } else {
            "旋转选模型 · 按压旋转调推理 · 短按确认".to_string()
        };
        ModelEffortHudProjection {
            agent_id: self.agent.clone(),
            agent_label: agent_display_label(&self.agent).to_string(),
            models,
            selected_model_index: self.selected_model_index,
            efforts: self.efforts.clone(),
            selected_effort_index: self.selected_effort_index,
            is_ax_fallback,
            hint_text,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelCatalogEntry {
    pub models: Vec<ModelCatalogItem>,
    pub default_efforts: Vec<String>,
    pub dispatch_mode: ModelDispatchCapability,
    pub current_model_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ModelCatalogCache {
    entries: HashMap<String, ModelCatalogEntry>,
}

impl Default for ModelCatalogCache {
    fn default() -> Self {
        Self::with_defaults()
    }
}

pub fn normalize_model_hud_agent(agent: &str) -> String {
    match agent.trim().to_ascii_lowercase().as_str() {
        "dsh" | "deepseek" | "dsh-desktop" => "dsh-desktop".to_string(),
        "antigravity" => "antigravity".to_string(),
        "codex" => "codex".to_string(),
        "cursor" => "cursor".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "antigravity".to_string(),
    }
}

fn agent_display_label(agent: &str) -> &str {
    match agent {
        "antigravity" => "Antigravity",
        "codex" => "Codex",
        "cursor" => "Cursor",
        "dsh-desktop" => "DeepSeek",
        other => other,
    }
}

fn curated_codex_efforts() -> Vec<String> {
    vec![
        "low".to_string(),
        "medium".to_string(),
        "high".to_string(),
        "xhigh".to_string(),
    ]
}

fn curated_standard_efforts() -> Vec<String> {
    vec!["low".to_string(), "medium".to_string(), "high".to_string()]
}

fn curated_codex_models() -> Vec<ModelCatalogItem> {
    let efforts = curated_codex_efforts();
    vec![
        ModelCatalogItem {
            id: "gpt-5.4".to_string(),
            label: "GPT-5.4".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("high".to_string()),
        },
        ModelCatalogItem {
            id: "gpt-5.4-mini".to_string(),
            label: "GPT-5.4 Mini".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("medium".to_string()),
        },
        ModelCatalogItem {
            id: "gpt-5.3-codex".to_string(),
            label: "GPT-5.3 Codex".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("high".to_string()),
        },
        ModelCatalogItem {
            id: "o3".to_string(),
            label: "o3".to_string(),
            efforts,
            default_effort: Some("high".to_string()),
        },
    ]
}

fn curated_antigravity_models() -> Vec<ModelCatalogItem> {
    let efforts = curated_standard_efforts();
    vec![
        ModelCatalogItem {
            id: "gemini-2.5-pro".to_string(),
            label: "Gemini 2.5 Pro".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("medium".to_string()),
        },
        ModelCatalogItem {
            id: "gemini-2.5-flash".to_string(),
            label: "Gemini 2.5 Flash".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("low".to_string()),
        },
        ModelCatalogItem {
            id: "claude-sonnet-4.5".to_string(),
            label: "Claude Sonnet 4.5".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("medium".to_string()),
        },
        ModelCatalogItem {
            id: "claude-opus-4.5".to_string(),
            label: "Claude Opus 4.5".to_string(),
            efforts,
            default_effort: Some("high".to_string()),
        },
    ]
}

fn curated_cursor_models() -> Vec<ModelCatalogItem> {
    let efforts = curated_standard_efforts();
    vec![
        ModelCatalogItem {
            id: "claude-4-sonnet".to_string(),
            label: "Claude 4 Sonnet".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("medium".to_string()),
        },
        ModelCatalogItem {
            id: "gpt-5.4".to_string(),
            label: "GPT-5.4".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("high".to_string()),
        },
        ModelCatalogItem {
            id: "gemini-2.5-pro".to_string(),
            label: "Gemini 2.5 Pro".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("medium".to_string()),
        },
        ModelCatalogItem {
            id: "auto".to_string(),
            label: "Auto".to_string(),
            efforts,
            default_effort: Some("medium".to_string()),
        },
    ]
}

fn curated_dsh_models() -> Vec<ModelCatalogItem> {
    let efforts = vec!["standard".to_string(), "deep".to_string()];
    vec![
        ModelCatalogItem {
            id: "deepseek-chat".to_string(),
            label: "DeepSeek V3".to_string(),
            efforts: efforts.clone(),
            default_effort: Some("standard".to_string()),
        },
        ModelCatalogItem {
            id: "deepseek-reasoner".to_string(),
            label: "DeepSeek R1".to_string(),
            efforts,
            default_effort: Some("deep".to_string()),
        },
    ]
}

fn open_readonly_capped(path: &Path) -> Option<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(mi_macos::regular_file_nofollow_open_flags());
    }
    let file = opts.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_MODELS_CACHE_BYTES {
        return None;
    }
    Some(file)
}

fn parse_efforts_array(value: &serde_json::Value) -> Vec<String> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let candidate = item
            .as_str()
            .or_else(|| item.get("effort").and_then(serde_json::Value::as_str))
            .or_else(|| item.get("id").and_then(serde_json::Value::as_str))
            .or_else(|| item.get("level").and_then(serde_json::Value::as_str));
        if let Some(raw) = candidate.map(str::trim).filter(|s| !s.is_empty()) {
            let owned = raw.to_string();
            if !out.contains(&owned) {
                out.push(owned);
            }
        }
    }
    out
}

impl ModelCatalogCache {
    pub fn with_defaults() -> Self {
        let mut entries = HashMap::new();
        entries.insert(
            "codex".to_string(),
            ModelCatalogEntry {
                models: curated_codex_models(),
                default_efforts: curated_codex_efforts(),
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            },
        );
        entries.insert(
            "antigravity".to_string(),
            ModelCatalogEntry {
                models: curated_antigravity_models(),
                default_efforts: curated_standard_efforts(),
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            },
        );
        entries.insert(
            "cursor".to_string(),
            ModelCatalogEntry {
                models: curated_cursor_models(),
                default_efforts: curated_standard_efforts(),
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            },
        );
        entries.insert(
            "dsh-desktop".to_string(),
            ModelCatalogEntry {
                models: curated_dsh_models(),
                default_efforts: vec!["standard".to_string(), "deep".to_string()],
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            },
        );
        Self { entries }
    }

    pub fn load_startup() -> Self {
        let mut cache = Self::with_defaults();
        if let Some(codex_home) = mi_macos::default_codex_home() {
            cache.populate_from_codex_home(&codex_home);
        }
        cache
    }

    pub fn load_codex_models_from_path(path: &Path) -> Option<Vec<ModelCatalogItem>> {
        let file = open_readonly_capped(path)?;
        let mut bytes = Vec::new();
        file.take(MAX_MODELS_CACHE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_MODELS_CACHE_BYTES {
            return None;
        }
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let arr = parsed
            .get("models")
            .and_then(serde_json::Value::as_array)
            .or_else(|| parsed.as_array())?;

        let fallback_efforts = curated_codex_efforts();
        let mut out = Vec::new();
        for item in arr {
            if item
                .get("visibility")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| v.eq_ignore_ascii_case("hidden"))
            {
                continue;
            }
            let id = item
                .get("slug")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("model"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(id) = id else {
                continue;
            };
            let label = item
                .get("display_name")
                .or_else(|| item.get("name"))
                .or_else(|| item.get("label"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            let parsed_efforts = item
                .get("supported_reasoning_levels")
                .or_else(|| item.get("reasoning_efforts"))
                .or_else(|| item.get("efforts"))
                .map(parse_efforts_array)
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| fallback_efforts.clone());
            let default_effort = item
                .get("default_reasoning_level")
                .or_else(|| item.get("default_effort"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            if !out
                .iter()
                .any(|existing: &ModelCatalogItem| existing.id == id)
            {
                out.push(ModelCatalogItem {
                    id: id.to_string(),
                    label: label.to_string(),
                    efforts: parsed_efforts,
                    default_effort,
                });
            }
        }
        (!out.is_empty()).then_some(out)
    }

    pub fn populate_from_codex_home(&mut self, codex_home: &Path) -> bool {
        let Some(models) = Self::load_codex_models_from_path(&codex_home.join("models_cache.json"))
        else {
            return false;
        };
        self.set_models("codex", models);
        true
    }

    pub fn entry_for(&self, agent: &str) -> ModelCatalogEntry {
        let key = normalize_model_hud_agent(agent);
        if let Some(entry) = self.entries.get(&key) {
            return entry.clone();
        }
        self.entries
            .get("antigravity")
            .cloned()
            .unwrap_or_else(|| ModelCatalogEntry {
                models: curated_antigravity_models(),
                default_efforts: curated_standard_efforts(),
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            })
    }

    pub fn set_models(&mut self, agent: &str, models: Vec<ModelCatalogItem>) {
        if models.is_empty() {
            return;
        }
        let key = normalize_model_hud_agent(agent);
        let entry = self
            .entries
            .entry(key)
            .or_insert_with(|| ModelCatalogEntry {
                models: Vec::new(),
                default_efforts: curated_standard_efforts(),
                dispatch_mode: ModelDispatchCapability::AxMenuFallback,
                current_model_id: None,
            });
        entry.models = models;
    }

    pub fn set_current_model(&mut self, agent: &str, model_id: Option<String>) {
        let key = normalize_model_hud_agent(agent);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.current_model_id = model_id;
        }
    }

    pub fn set_dispatch_capability(&mut self, agent: &str, capability: ModelDispatchCapability) {
        let key = normalize_model_hud_agent(agent);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.dispatch_mode = capability;
        }
    }
}

pub fn commit_local_model_host_action(
    agent: &str,
    model_id: &str,
    effort: Option<&str>,
    dispatch_mode: ModelDispatchCapability,
) -> ResolvedHostAction {
    let prefix = match dispatch_mode {
        ModelDispatchCapability::DirectRpc => "model-apply-rpc",
        ModelDispatchCapability::AxMenuFallback => "model-apply-ax",
    };
    let effort_str = effort.unwrap_or("");
    ResolvedHostAction::AgentCommand {
        adapter: normalize_model_hud_agent(agent),
        command: format!("{prefix}:{model_id}:{effort_str}"),
    }
}

pub fn is_local_model_hud_turn_action(action: &ResolvedHostAction) -> bool {
    matches!(
        action,
        ResolvedHostAction::AgentCommand { command, .. }
            if matches!(
                command.as_str(),
                "model" | "model-picker-open" | "model-picker-prev" | "model-picker-next"
            )
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderOverlayKind {
    ModelPicker,
    SearchConversations,
    SubagentPicker,
}

impl EncoderOverlayKind {
    pub fn from_action(action: &ResolvedHostAction) -> Option<Self> {
        match action {
            ResolvedHostAction::AgentCommand { command, .. } => match command.as_str() {
                "model" | "model-picker-open" | "model-picker-prev" | "model-picker-next" => {
                    Some(Self::ModelPicker)
                }
                "search" => Some(Self::SearchConversations),
                "subagent" | "subagent-open" | "subagent-prev" | "subagent-next" => {
                    Some(Self::SubagentPicker)
                }
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncoderHoldState {
    pub session_id: u64,
    pub pressed_at: Instant,
    pub hold_generation: u64,
    pub turned_while_pressed: bool,
    pub hold_fired: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveModelPickerSession {
    pub adapter: String,
    pub kind: EncoderOverlayKind,
    pub opened_at: Instant,
    pub last_activity_at: Instant,
}

#[derive(Clone, Debug)]
struct ActiveOverlay {
    session: ActiveModelPickerSession,
    route: Option<EncoderRoute>,
}

#[derive(Clone, Debug)]
struct ActiveLocalHud {
    state: LocalModelHudState,
    route: Option<EncoderRoute>,
    current_model_id: Option<String>,
}

impl ActiveLocalHud {
    fn to_projection(&self) -> ModelEffortHudProjection {
        self.state
            .to_hud_projection(self.current_model_id.as_deref())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelPickerCommand {
    ModelPickerOpen,
    ModelPickerPrev,
    ModelPickerNext,
    ModelPickerConfirm,
    EffortRight,
    EffortLeft,
    ModelPickerCancel,
    SearchPrev,
    SearchNext,
    SearchConfirm,
    SubagentPrev,
    SubagentNext,
    SubagentConfirm,
}

impl ModelPickerCommand {
    pub const fn as_command_str(self) -> &'static str {
        match self {
            Self::ModelPickerOpen => "model-picker-open",
            Self::ModelPickerPrev => "model-picker-prev",
            Self::ModelPickerNext => "model-picker-next",
            Self::ModelPickerConfirm => "model-picker-confirm",
            Self::EffortRight => "model-picker-effort-right",
            Self::EffortLeft => "model-picker-effort-left",
            Self::ModelPickerCancel => "model-picker-cancel",
            Self::SearchPrev => "search-prev",
            Self::SearchNext => "search-next",
            Self::SearchConfirm => "search-confirm",
            Self::SubagentPrev => "subagent-prev",
            Self::SubagentNext => "subagent-next",
            Self::SubagentConfirm => "subagent-confirm",
        }
    }

    pub fn into_host_action(self, adapter: impl Into<String>) -> ResolvedHostAction {
        ResolvedHostAction::AgentCommand {
            adapter: adapter.into(),
            command: self.as_command_str().to_string(),
        }
    }

    pub fn is_open_model_picker_action(action: &ResolvedHostAction) -> bool {
        matches!(
            action,
            ResolvedHostAction::AgentCommand { command, .. }
                if matches!(command.as_str(), "model" | "model-picker-open")
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncoderHoldTimerOutcome {
    Ignored,
    FiredHold {
        adapter: Option<String>,
        overlay_kind: Option<EncoderOverlayKind>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderTurnOutcome {
    NormalSlot,
    FastScroll { clockwise: bool },
    ModelPicker(ModelPickerCommand),
    LocalHudUpdated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncoderReleaseOutcome {
    Consumed,
    ShortPress,
    FiredHold {
        adapter: Option<String>,
        overlay_kind: Option<EncoderOverlayKind>,
    },
    ModelPickerConfirm {
        adapter: String,
        command: ModelPickerCommand,
    },
    CommitLocalModel {
        agent: String,
        model_id: String,
        effort: Option<String>,
        dispatch_mode: ModelDispatchCapability,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayTransition {
    None,
    Entered(EncoderOverlayKind),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmExecutionDisposition {
    Completed,
    FallbackToShortPress,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncoderRoute {
    pub profile_id: String,
    pub layer: u8,
    pub bundle_id: Option<String>,
}

#[derive(Clone, Debug)]
struct Press<T> {
    state: EncoderHoldState,
    context: Option<HoldContext<T>>,
    opened_during_local_hud: bool,
}

// T carries the caller's admission token without coupling the picker to a transport.
#[derive(Clone, Debug)]
struct HoldContext<T> {
    route: EncoderRoute,
    hold_action: Option<ResolvedHostAction>,
    adapter: Option<String>,
    target_overlay_kind: Option<EncoderOverlayKind>,
    token: T,
}

pub(crate) enum EncoderStep {
    Slot,
    Consumed,
    LocalHudUpdated(ModelEffortHudProjection),
    Hold(
        EncoderRoute,
        ResolvedHostAction,
        Option<String>,
        Option<EncoderOverlayKind>,
    ),
    Confirm(String, ResolvedHostAction),
    Turn(String, ResolvedHostAction),
    CommitLocalModel {
        profile_id: String,
        agent: String,
        model_id: String,
        effort: Option<String>,
        dispatch_mode: ModelDispatchCapability,
    },
}

impl EncoderStep {
    pub(crate) fn resolved_action(&self) -> Option<ResolvedHostAction> {
        match self {
            Self::Slot | Self::Consumed | Self::LocalHudUpdated(_) => None,
            Self::Hold(_, action, ..) | Self::Confirm(_, action) | Self::Turn(_, action) => {
                Some(action.clone())
            }
            Self::CommitLocalModel {
                agent,
                model_id,
                effort,
                dispatch_mode,
                ..
            } => Some(commit_local_model_host_action(
                agent,
                model_id,
                effort.as_deref(),
                *dispatch_mode,
            )),
        }
    }
}

pub(crate) enum EncoderResult {
    Slot,
    LocalHud(ModelEffortHudProjection),
    Handled(Option<HostActionReceipt>, OverlayTransition),
}

#[derive(Clone, Debug)]
pub struct EncoderModelPicker<T = ()> {
    next_hold_generation: u64,
    hold: Option<Press<T>>,
    // With no hold binding the slot runs on press, but scroll still accelerates until release.
    immediate_press: Option<u64>,
    active: Option<ActiveOverlay>,
    local_hud: Option<ActiveLocalHud>,
}

pub type EncoderModelPickerState = EncoderModelPicker;

impl<T> Default for EncoderModelPicker<T> {
    fn default() -> Self {
        Self {
            next_hold_generation: 0,
            hold: None,
            immediate_press: None,
            active: None,
            local_hud: None,
        }
    }
}

impl EncoderModelPicker {
    pub fn new() -> Self {
        Self::default()
    }
}

fn already_closed(detail: &str) -> bool {
    detail.ends_with("/model-picker-already-closed")
        || detail.ends_with("/subagent-picker-already-closed")
}

pub(crate) fn is_closed_confirmation(receipt: &HostActionReceipt) -> bool {
    receipt.succeeded() && already_closed(&receipt.detail)
}

impl EncoderHoldState {
    fn due(&self, now: Instant) -> bool {
        !self.hold_fired
            && !self.turned_while_pressed
            && now.saturating_duration_since(self.pressed_at) >= ENCODER_HOLD_THRESHOLD
    }
}

impl<T> EncoderModelPicker<T> {
    pub fn local_hud_state(&self) -> Option<&LocalModelHudState> {
        self.local_hud.as_ref().map(|hud| &hud.state)
    }

    pub fn local_hud_projection(&self) -> Option<ModelEffortHudProjection> {
        self.local_hud.as_ref().map(ActiveLocalHud::to_projection)
    }

    pub fn is_local_hud_active(&self, now: Instant) -> bool {
        self.local_hud.as_ref().is_some_and(|hud| {
            now.saturating_duration_since(hud.state.last_activity_at)
                <= LOCAL_MODEL_HUD_IDLE_TIMEOUT
        })
    }

    pub fn open_local_hud(
        &mut self,
        agent: &str,
        catalog: &ModelCatalogCache,
        initial_delta: Option<isize>,
        now: Instant,
    ) -> ModelEffortHudProjection {
        self.open_local_hud_with_route(agent, catalog, initial_delta, None, now)
    }

    pub(crate) fn open_local_hud_with_route(
        &mut self,
        agent: &str,
        catalog: &ModelCatalogCache,
        initial_delta: Option<isize>,
        route: Option<EncoderRoute>,
        now: Instant,
    ) -> ModelEffortHudProjection {
        let normalized = normalize_model_hud_agent(agent);
        let entry = catalog.entry_for(&normalized);
        let models = if entry.models.is_empty() {
            curated_antigravity_models()
        } else {
            entry.models
        };
        let base_index = entry
            .current_model_id
            .as_deref()
            .and_then(|cur| models.iter().position(|m| m.id == cur))
            .unwrap_or(0);
        let max_idx = models.len().saturating_sub(1);
        let selected_model_index = match initial_delta {
            Some(delta) if delta > 0 => base_index.saturating_add(delta as usize).min(max_idx),
            Some(delta) if delta < 0 => base_index.saturating_sub((-delta) as usize),
            _ => base_index.min(max_idx),
        };
        let efforts = models
            .get(selected_model_index)
            .filter(|m| !m.efforts.is_empty())
            .map(|m| m.efforts.clone())
            .unwrap_or_else(|| entry.default_efforts.clone());
        let selected_effort_index = models
            .get(selected_model_index)
            .and_then(|m| m.default_effort.as_deref())
            .and_then(|def| efforts.iter().position(|e| e == def))
            .unwrap_or(0)
            .min(efforts.len().saturating_sub(1));

        self.active = None;
        let state = LocalModelHudState {
            agent: normalized,
            models,
            selected_model_index,
            efforts,
            selected_effort_index,
            dispatch_mode: entry.dispatch_mode,
            last_activity_at: now,
        };
        let hud = ActiveLocalHud {
            state,
            route,
            current_model_id: entry.current_model_id,
        };
        let projection = hud.to_projection();
        self.local_hud = Some(hud);
        projection
    }

    pub fn step_local_model(
        &mut self,
        clockwise: bool,
        now: Instant,
    ) -> Option<ModelEffortHudProjection> {
        self.expire_local_hud_if_idle(now);
        let hud = self.local_hud.as_mut()?;
        let max_idx = hud.state.models.len().saturating_sub(1);
        if clockwise {
            hud.state.selected_model_index = hud
                .state
                .selected_model_index
                .saturating_add(1)
                .min(max_idx);
        } else {
            hud.state.selected_model_index = hud.state.selected_model_index.saturating_sub(1);
        }
        hud.state.sync_efforts_for_selected_model();
        hud.state.last_activity_at = now;
        Some(hud.to_projection())
    }

    pub fn step_local_effort(
        &mut self,
        clockwise: bool,
        now: Instant,
    ) -> Option<ModelEffortHudProjection> {
        self.expire_local_hud_if_idle(now);
        let hud = self.local_hud.as_mut()?;
        if !hud.state.efforts.is_empty() {
            let max_idx = hud.state.efforts.len().saturating_sub(1);
            if clockwise {
                hud.state.selected_effort_index = hud
                    .state
                    .selected_effort_index
                    .saturating_add(1)
                    .min(max_idx);
            } else {
                hud.state.selected_effort_index = hud.state.selected_effort_index.saturating_sub(1);
            }
        }
        hud.state.last_activity_at = now;
        Some(hud.to_projection())
    }

    pub fn expire_local_hud_if_idle(&mut self, now: Instant) -> Option<LocalModelHudState> {
        if self.local_hud.as_ref().is_some_and(|hud| {
            now.saturating_duration_since(hud.state.last_activity_at) > LOCAL_MODEL_HUD_IDLE_TIMEOUT
        }) {
            return self.local_hud.take().map(|hud| hud.state);
        }
        None
    }

    pub fn expire_any_if_idle(&mut self, now: Instant) -> bool {
        let local = self.expire_local_hud_if_idle(now).is_some();
        let remote = self.expire_if_idle(now).is_some();
        local || remote
    }

    pub(crate) fn press(
        &mut self,
        session_id: u64,
        now: Instant,
        route: EncoderRoute,
        hold_action: Option<ResolvedHostAction>,
        adapter: Option<&str>,
        token: T,
    ) -> EncoderStep {
        self.expire_any_if_idle(now);
        if hold_action.is_none() && self.active.is_none() && self.local_hud.is_none() {
            self.hold = None;
            self.immediate_press = Some(session_id);
            return EncoderStep::Slot;
        }
        let adapter = match &hold_action {
            Some(ResolvedHostAction::AgentCommand { adapter, .. })
                if matches!(
                    adapter.as_str(),
                    "antigravity" | "codex" | "dsh-desktop" | "cursor"
                ) =>
            {
                Some(adapter.clone())
            }
            _ => adapter
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned),
        };
        let target_overlay_kind = hold_action
            .as_ref()
            .and_then(EncoderOverlayKind::from_action);
        self.on_encoder_press(session_id, now);
        self.hold.as_mut().unwrap().context = Some(HoldContext {
            route,
            hold_action,
            adapter,
            target_overlay_kind,
            token,
        });
        EncoderStep::Consumed
    }

    pub(crate) fn hold_route(&self) -> Option<&EncoderRoute> {
        Some(&self.hold.as_ref()?.context.as_ref()?.route)
    }

    pub(crate) fn active_route(&self) -> Option<&EncoderRoute> {
        self.local_hud
            .as_ref()
            .and_then(|hud| hud.route.as_ref())
            .or_else(|| self.active.as_ref()?.route.as_ref())
    }

    pub(crate) fn due_hold(&self, now: Instant) -> Option<(u64, u64, &T)> {
        let press = self.hold.as_ref()?;
        let state = &press.state;
        let ctx = press.context.as_ref()?;
        (ctx.hold_action.is_some() && state.due(now)).then_some((
            state.session_id,
            state.hold_generation,
            &ctx.token,
        ))
    }

    pub(crate) fn timer(&mut self, now: Instant) -> EncoderStep {
        self.expire_any_if_idle(now);
        let Some(press) = self.hold.as_mut().filter(|p| p.state.due(now)) else {
            return EncoderStep::Consumed;
        };
        let Some(ctx) = press.context.as_mut() else {
            return EncoderStep::Consumed;
        };
        let Some(action) = ctx.hold_action.take() else {
            return EncoderStep::Consumed;
        };
        press.state.hold_fired = true;
        EncoderStep::Hold(
            ctx.route.clone(),
            action,
            ctx.adapter.take(),
            ctx.target_overlay_kind,
        )
    }

    pub(crate) fn timer_with_catalog(
        &mut self,
        now: Instant,
        catalog: &ModelCatalogCache,
    ) -> EncoderStep {
        self.expire_any_if_idle(now);
        let should_open_local = self
            .hold
            .as_ref()
            .filter(|p| p.state.due(now))
            .and_then(|p| p.context.as_ref())
            .and_then(|ctx| ctx.hold_action.as_ref())
            .is_some_and(ModelPickerCommand::is_open_model_picker_action);
        if should_open_local {
            let press = self.hold.as_mut().unwrap();
            let ctx = press.context.as_mut().unwrap();
            let action = ctx.hold_action.take();
            let route = ctx.route.clone();
            let adapter = ctx
                .adapter
                .take()
                .or_else(|| match action {
                    Some(ResolvedHostAction::AgentCommand { adapter, .. })
                        if !matches!(adapter.as_str(), "host" | "active-agent") =>
                    {
                        Some(adapter)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "antigravity".to_string());
            press.state.hold_fired = true;
            if let Some(proj) = self.local_hud_projection() {
                return EncoderStep::LocalHudUpdated(proj);
            }
            let proj = self.open_local_hud_with_route(&adapter, catalog, None, Some(route), now);
            return EncoderStep::LocalHudUpdated(proj);
        }
        self.timer(now)
    }

    #[cfg(test)]
    pub(crate) fn release(&mut self, session_id: u64, now: Instant) -> EncoderStep {
        self.release_inner(session_id, now, None)
    }

    pub(crate) fn release_with_catalog(
        &mut self,
        session_id: u64,
        now: Instant,
        catalog: &ModelCatalogCache,
    ) -> EncoderStep {
        self.release_inner(session_id, now, Some(catalog))
    }

    fn release_inner(
        &mut self,
        session_id: u64,
        now: Instant,
        catalog: Option<&ModelCatalogCache>,
    ) -> EncoderStep {
        if self.immediate_press == Some(session_id) {
            self.immediate_press = None;
        }
        if self.hold_state().is_none_or(|h| h.session_id != session_id) {
            return EncoderStep::Consumed;
        }
        // A delayed timer and the first release after the threshold fire exactly the same step.
        if self.due_hold(now).is_some() {
            let step = match catalog {
                Some(cache) => self.timer_with_catalog(now, cache),
                None => self.timer(now),
            };
            self.hold = None;
            return step;
        }
        let local_profile = self
            .local_hud
            .as_ref()
            .and_then(|hud| hud.route.as_ref())
            .map(|r| r.profile_id.clone());
        let profile = local_profile.or_else(|| self.hold_route().map(|r| r.profile_id.clone()));
        match self.on_encoder_release(session_id, None, false, now) {
            EncoderReleaseOutcome::ShortPress => EncoderStep::Slot,
            EncoderReleaseOutcome::ModelPickerConfirm { adapter, command } => EncoderStep::Confirm(
                profile.unwrap_or_default(),
                command.into_host_action(adapter),
            ),
            EncoderReleaseOutcome::CommitLocalModel {
                agent,
                model_id,
                effort,
                dispatch_mode,
            } => EncoderStep::CommitLocalModel {
                profile_id: profile.unwrap_or_default(),
                agent,
                model_id,
                effort,
                dispatch_mode,
            },
            _ => EncoderStep::Consumed,
        }
    }

    pub(crate) fn turn(
        &mut self,
        clockwise: bool,
        now: Instant,
        profile: &str,
        adapter: &str,
    ) -> EncoderStep {
        match self.on_encoder_turn(clockwise, now) {
            EncoderTurnOutcome::NormalSlot => EncoderStep::Slot,
            EncoderTurnOutcome::FastScroll { clockwise } => EncoderStep::Turn(
                profile.into(),
                ResolvedHostAction::AgentCommand {
                    adapter: adapter.into(),
                    command: if clockwise {
                        "scroll-down-fast"
                    } else {
                        "scroll-up-fast"
                    }
                    .into(),
                },
            ),
            EncoderTurnOutcome::ModelPicker(cmd) => {
                let active = self.active.as_ref().unwrap();
                let profile = active.route.as_ref().map_or(profile, |r| &r.profile_id);
                EncoderStep::Turn(
                    profile.into(),
                    cmd.into_host_action(&active.session.adapter),
                )
            }
            EncoderTurnOutcome::LocalHudUpdated => self
                .local_hud_projection()
                .map_or(EncoderStep::Consumed, EncoderStep::LocalHudUpdated),
        }
    }

    pub(crate) fn turn_with_catalog(
        &mut self,
        clockwise: bool,
        now: Instant,
        route: EncoderRoute,
        adapter: &str,
        slot_action: Option<&ResolvedHostAction>,
        catalog: &ModelCatalogCache,
    ) -> EncoderStep {
        self.expire_any_if_idle(now);
        if self.local_hud.is_some() {
            if let Some(press) = self.hold.as_mut() {
                press.state.turned_while_pressed = true;
                return self
                    .step_local_effort(clockwise, now)
                    .map_or(EncoderStep::Consumed, EncoderStep::LocalHudUpdated);
            }
            return self
                .step_local_model(clockwise, now)
                .map_or(EncoderStep::Consumed, EncoderStep::LocalHudUpdated);
        }
        if self.active.is_some() || self.hold.as_ref().is_some_and(|p| !p.state.hold_fired) {
            return self.turn(clockwise, now, &route.profile_id, adapter);
        }
        if let Some(action) = slot_action.filter(|a| is_local_model_hud_turn_action(a)) {
            let target_agent = match action {
                ResolvedHostAction::AgentCommand { adapter: a, .. }
                    if !matches!(a.as_str(), "host" | "active-agent") =>
                {
                    a.as_str()
                }
                _ => adapter,
            };
            let delta = if clockwise { 1 } else { -1 };
            let proj = self.open_local_hud_with_route(
                target_agent,
                catalog,
                Some(delta),
                Some(route),
                now,
            );
            return EncoderStep::LocalHudUpdated(proj);
        }
        EncoderStep::Slot
    }

    pub fn on_encoder_turn_with_catalog(
        &mut self,
        clockwise: bool,
        agent: &str,
        bound_to_model_picker: bool,
        catalog: &ModelCatalogCache,
        now: Instant,
    ) -> EncoderTurnOutcome {
        self.expire_any_if_idle(now);
        if self.local_hud.is_some()
            || self.active.is_some()
            || self.hold.as_ref().is_some_and(|p| !p.state.hold_fired)
        {
            return self.on_encoder_turn(clockwise, now);
        }
        if bound_to_model_picker {
            let delta = if clockwise { 1 } else { -1 };
            let _ = self.open_local_hud(agent, catalog, Some(delta), now);
            return EncoderTurnOutcome::LocalHudUpdated;
        }
        EncoderTurnOutcome::NormalSlot
    }

    fn prepare_slot(&self, binding: &str, action: &mut ResolvedHostAction, adapter: Option<&str>) {
        if let ResolvedHostAction::AgentCommand {
            adapter: target,
            command,
        } = action
        {
            if binding == "ENC_CLK"
                && matches!(target.as_str(), "host" | "active-agent")
                && !mi_model::is_host_global_command(command)
            {
                if let Some(adapter) = adapter {
                    *target = adapter.into();
                }
            }
            if self.is_encoder_pressed()
                && matches!(binding, "AG13" | "AG14" | "ENC_CC" | "ENC_CCW" | "ENC_CW")
                && matches!(command.as_str(), "scroll-up" | "scroll-down")
            {
                command.push_str("-fast");
            }
        }
    }

    pub(crate) fn run_slot(
        &mut self,
        route: EncoderRoute,
        binding: &str,
        mut action: ResolvedHostAction,
        adapter: Option<&str>,
        now: Instant,
        execute: impl FnOnce(&ResolvedHostAction) -> Option<HostActionReceipt>,
    ) -> (Option<HostActionReceipt>, OverlayTransition) {
        self.prepare_slot(binding, &mut action, adapter);
        let receipt = execute(&action);
        let Some(ok) = receipt.as_ref().filter(|r| r.succeeded()) else {
            return (receipt, OverlayTransition::None);
        };
        let adapter = match &action {
            ResolvedHostAction::AgentCommand { adapter, .. }
                if !matches!(adapter.as_str(), "host" | "active-agent") =>
            {
                adapter.as_str()
            }
            _ => adapter.unwrap_or("antigravity"),
        };
        let transition =
            self.activate_overlay_after_action_with_detail(adapter, &action, &ok.detail, now);
        if let (OverlayTransition::Entered(_), Some(active)) = (transition, &mut self.active) {
            active.route = Some(route);
        }
        (receipt, transition)
    }

    pub(crate) fn run(
        &mut self,
        step: EncoderStep,
        now: Instant,
        mut execute: impl FnMut(&str, &ResolvedHostAction) -> Option<HostActionReceipt>,
    ) -> EncoderResult {
        match step {
            EncoderStep::Slot => EncoderResult::Slot,
            EncoderStep::Consumed => EncoderResult::Handled(None, OverlayTransition::None),
            EncoderStep::LocalHudUpdated(proj) => EncoderResult::LocalHud(proj),
            EncoderStep::Turn(profile, action) => {
                EncoderResult::Handled(execute(&profile, &action), OverlayTransition::None)
            }
            EncoderStep::CommitLocalModel {
                profile_id,
                agent,
                model_id,
                effort,
                dispatch_mode,
            } => {
                self.local_hud = None;
                let action = commit_local_model_host_action(
                    &agent,
                    &model_id,
                    effort.as_deref(),
                    dispatch_mode,
                );
                let receipt = execute(&profile_id, &action);
                EncoderResult::Handled(receipt, OverlayTransition::Cancelled)
            }
            EncoderStep::Confirm(profile, action) => {
                let receipt = execute(&profile, &action);
                let disposition = self.apply_confirm_execution_outcome(
                    receipt.as_ref().is_some_and(HostActionReceipt::succeeded),
                    receipt.as_ref().map_or("", |r| &r.detail),
                );
                if disposition == ConfirmExecutionDisposition::FallbackToShortPress {
                    EncoderResult::Slot
                } else {
                    EncoderResult::Handled(receipt, OverlayTransition::None)
                }
            }
            EncoderStep::Hold(route, mut action, adapter, kind) => {
                let kind = kind.filter(|_| adapter.is_some());
                if let (true, Some(target)) =
                    (self.prepare_for_hold_action(kind), adapter.as_deref())
                {
                    let cancel = ModelPickerCommand::ModelPickerCancel.into_host_action(target);
                    execute(&route.profile_id, &cancel);
                }
                self.prepare_slot("ENC_CLK", &mut action, adapter.as_deref());
                let receipt = execute(&route.profile_id, &action);
                let transition = self.apply_hold_execution_outcome(
                    adapter.unwrap_or_default(),
                    kind,
                    receipt.as_ref().is_some_and(HostActionReceipt::succeeded),
                    now,
                );
                if let Some(active) = self.active.as_mut() {
                    active.route = Some(route);
                }
                EncoderResult::Handled(receipt, transition)
            }
        }
    }

    pub fn hold_state(&self) -> Option<&EncoderHoldState> {
        self.hold.as_ref().map(|p| &p.state)
    }

    pub fn is_encoder_pressed(&self) -> bool {
        self.hold.is_some() || self.immediate_press.is_some()
    }

    pub fn turned_while_pressed(&self) -> bool {
        self.hold_state()
            .is_some_and(|hold| hold.turned_while_pressed)
    }

    pub fn active_session(&self) -> Option<&ActiveModelPickerSession> {
        self.active.as_ref().map(|active| &active.session)
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        let hold_deadline = self.hold.as_ref().and_then(|press| {
            let ctx = press.context.as_ref()?;
            (ctx.hold_action.is_some()
                && !press.state.hold_fired
                && !press.state.turned_while_pressed)
                .then(|| press.state.pressed_at + ENCODER_HOLD_THRESHOLD)
        });
        let local_hud_deadline = self.local_hud.as_ref().map(|hud| {
            hud.state.last_activity_at + LOCAL_MODEL_HUD_IDLE_TIMEOUT + Duration::from_millis(1)
        });
        let idle_deadline = self.active.as_ref().map(|active| {
            active.session.last_activity_at + MODEL_PICKER_IDLE_TIMEOUT + Duration::from_millis(1)
        });
        [hold_deadline, local_hud_deadline, idle_deadline]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.is_local_hud_active(now)
            || self.active_session().is_some_and(|session| {
                now.saturating_duration_since(session.last_activity_at) <= MODEL_PICKER_IDLE_TIMEOUT
            })
    }

    pub fn active_adapter(&self, now: Instant) -> Option<&str> {
        if self.is_local_hud_active(now) {
            return self.local_hud_state().map(|hud| hud.agent.as_str());
        }
        self.is_active(now)
            .then(|| self.active_session().map(|s| s.adapter.as_str()))
            .flatten()
    }

    pub fn active_kind(&self, now: Instant) -> Option<EncoderOverlayKind> {
        if self.is_local_hud_active(now) {
            return Some(EncoderOverlayKind::ModelPicker);
        }
        self.is_active(now)
            .then(|| self.active_session().map(|s| s.kind))
            .flatten()
    }

    pub fn expire_if_idle(&mut self, now: Instant) -> Option<ActiveModelPickerSession> {
        if self.active_session().is_some_and(|session| {
            now.saturating_duration_since(session.last_activity_at) > MODEL_PICKER_IDLE_TIMEOUT
        }) {
            return self.active.take().map(|a| a.session);
        }
        None
    }

    pub fn on_encoder_press(&mut self, session_id: u64, now: Instant) -> u64 {
        self.expire_any_if_idle(now);
        self.next_hold_generation = self.next_hold_generation.wrapping_add(1).max(1);
        let generation = self.next_hold_generation;
        let opened_during_local_hud = self.local_hud.is_some();
        self.immediate_press = None;
        self.hold = Some(Press {
            context: None,
            opened_during_local_hud,
            state: EncoderHoldState {
                session_id,
                pressed_at: now,
                hold_generation: generation,
                turned_while_pressed: false,
                hold_fired: false,
            },
        });
        generation
    }

    pub fn prepare_for_hold_action(&mut self, next_kind: Option<EncoderOverlayKind>) -> bool {
        let was_popup_overlay = self.active_session().is_some_and(|s| {
            matches!(
                s.kind,
                EncoderOverlayKind::ModelPicker | EncoderOverlayKind::SubagentPicker
            )
        });
        let entering_search = next_kind == Some(EncoderOverlayKind::SearchConversations);
        self.active = None;
        self.local_hud = None;
        was_popup_overlay && entering_search
    }

    pub fn apply_hold_execution_outcome(
        &mut self,
        adapter: impl Into<String>,
        kind: Option<EncoderOverlayKind>,
        succeeded: bool,
        now: Instant,
    ) -> OverlayTransition {
        if succeeded {
            if let Some(kind) = kind {
                self.enter_active_session(adapter, kind, now);
                return OverlayTransition::Entered(kind);
            }
            OverlayTransition::None
        } else {
            self.cancel();
            OverlayTransition::Cancelled
        }
    }

    pub fn apply_confirm_execution_outcome(
        &mut self,
        succeeded: bool,
        detail: &str,
    ) -> ConfirmExecutionDisposition {
        self.cancel();
        if succeeded && already_closed(detail) {
            ConfirmExecutionDisposition::FallbackToShortPress
        } else {
            ConfirmExecutionDisposition::Completed
        }
    }

    pub fn activate_overlay_after_action(
        &mut self,
        adapter: impl Into<String>,
        action: &ResolvedHostAction,
        now: Instant,
    ) -> OverlayTransition {
        self.activate_overlay_after_action_with_detail(adapter, action, "", now)
    }

    pub fn activate_overlay_after_action_with_detail(
        &mut self,
        adapter: impl Into<String>,
        action: &ResolvedHostAction,
        detail: &str,
        now: Instant,
    ) -> OverlayTransition {
        if matches!(action, ResolvedHostAction::Shortcut { key_code: 0x35, .. })
            || matches!(
                action,
                ResolvedHostAction::AgentCommand { command, .. }
                    if matches!(command.as_str(), "model-picker-cancel" | "subagent-cancel")
            )
        {
            self.cancel();
            return OverlayTransition::Cancelled;
        }
        if detail.ends_with("/subagent-opened-direct") {
            self.cancel();
            return OverlayTransition::None;
        }
        if let Some(kind) = EncoderOverlayKind::from_action(action) {
            self.enter_active_session(adapter, kind, now);
            return OverlayTransition::Entered(kind);
        }
        OverlayTransition::None
    }

    pub fn on_hold_timer(
        &mut self,
        hold_generation: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        now: Instant,
    ) -> EncoderHoldTimerOutcome {
        let target_kind = if has_hold_action && adapter.is_some_and(|a| !a.trim().is_empty()) {
            Some(EncoderOverlayKind::ModelPicker)
        } else {
            None
        };
        self.on_hold_timer_with_picker_mode(
            hold_generation,
            adapter,
            has_hold_action,
            target_kind,
            now,
        )
    }

    pub fn on_hold_timer_with_picker_mode(
        &mut self,
        hold_generation: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        target_kind: Option<EncoderOverlayKind>,
        now: Instant,
    ) -> EncoderHoldTimerOutcome {
        self.expire_any_if_idle(now);
        let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) else {
            return EncoderHoldTimerOutcome::Ignored;
        };
        if hold.hold_generation != hold_generation || !has_hold_action || !hold.due(now) {
            return EncoderHoldTimerOutcome::Ignored;
        }
        hold.hold_fired = true;
        let normalized_adapter = adapter
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned);
        let overlay_kind = if target_kind.is_some() && normalized_adapter.is_some() {
            target_kind
        } else {
            None
        };
        EncoderHoldTimerOutcome::FiredHold {
            adapter: normalized_adapter,
            overlay_kind,
        }
    }

    pub fn on_encoder_turn(&mut self, clockwise: bool, now: Instant) -> EncoderTurnOutcome {
        self.expire_any_if_idle(now);
        if self.local_hud.is_some() {
            if let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) {
                hold.turned_while_pressed = true;
                let _ = self.step_local_effort(clockwise, now);
            } else {
                let _ = self.step_local_model(clockwise, now);
            }
            return EncoderTurnOutcome::LocalHudUpdated;
        }
        if let Some(active) = self.active.as_mut() {
            if let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) {
                hold.turned_while_pressed = true;
            }
            active.session.last_activity_at = now;
            let cmd = match (active.session.kind, clockwise) {
                (EncoderOverlayKind::SearchConversations, true) => ModelPickerCommand::SearchNext,
                (EncoderOverlayKind::SearchConversations, false) => ModelPickerCommand::SearchPrev,
                (EncoderOverlayKind::SubagentPicker, true) => ModelPickerCommand::SubagentNext,
                (EncoderOverlayKind::SubagentPicker, false) => ModelPickerCommand::SubagentPrev,
                (EncoderOverlayKind::ModelPicker, true) => ModelPickerCommand::ModelPickerNext,
                (EncoderOverlayKind::ModelPicker, false) => ModelPickerCommand::ModelPickerPrev,
            };
            return EncoderTurnOutcome::ModelPicker(cmd);
        }
        if let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) {
            if !hold.hold_fired {
                hold.turned_while_pressed = true;
                return EncoderTurnOutcome::FastScroll { clockwise };
            }
        }
        EncoderTurnOutcome::NormalSlot
    }

    pub fn on_encoder_release(
        &mut self,
        session_id: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        now: Instant,
    ) -> EncoderReleaseOutcome {
        let target_kind = if has_hold_action && adapter.is_some_and(|a| !a.trim().is_empty()) {
            Some(EncoderOverlayKind::ModelPicker)
        } else {
            None
        };
        self.on_encoder_release_with_picker_mode(
            session_id,
            adapter,
            has_hold_action,
            target_kind,
            now,
        )
    }

    pub fn on_encoder_release_with_picker_mode(
        &mut self,
        session_id: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        target_kind: Option<EncoderOverlayKind>,
        now: Instant,
    ) -> EncoderReleaseOutcome {
        self.expire_any_if_idle(now);
        let Some(current) = self.hold_state() else {
            return EncoderReleaseOutcome::Consumed;
        };
        if current.session_id != session_id {
            return EncoderReleaseOutcome::Consumed;
        }
        let press = self.hold.take().unwrap();
        let hold = press.state;
        if hold.hold_fired || hold.turned_while_pressed {
            return EncoderReleaseOutcome::Consumed;
        }
        if has_hold_action && hold.due(now) {
            let normalized_adapter = adapter
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned);
            let overlay_kind = if target_kind.is_some() && normalized_adapter.is_some() {
                target_kind
            } else {
                None
            };
            return EncoderReleaseOutcome::FiredHold {
                adapter: normalized_adapter,
                overlay_kind,
            };
        }
        if let Some(hud) = self.local_hud.take() {
            let model_id = hud
                .state
                .selected_model()
                .map(|m| m.id.clone())
                .unwrap_or_default();
            let effort = hud.state.selected_effort().map(str::to_owned);
            return EncoderReleaseOutcome::CommitLocalModel {
                agent: hud.state.agent,
                model_id,
                effort,
                dispatch_mode: hud.state.dispatch_mode,
            };
        }
        if press.opened_during_local_hud {
            return EncoderReleaseOutcome::Consumed;
        }
        if let Some(active) = self.active.take() {
            let command = match active.session.kind {
                EncoderOverlayKind::ModelPicker => ModelPickerCommand::ModelPickerConfirm,
                EncoderOverlayKind::SearchConversations => ModelPickerCommand::SearchConfirm,
                EncoderOverlayKind::SubagentPicker => ModelPickerCommand::SubagentConfirm,
            };
            return EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: active.session.adapter,
                command,
            };
        }
        EncoderReleaseOutcome::ShortPress
    }

    pub fn enter_active_session(
        &mut self,
        adapter: impl Into<String>,
        kind: EncoderOverlayKind,
        now: Instant,
    ) {
        self.local_hud = None;
        self.active = Some(ActiveOverlay {
            session: ActiveModelPickerSession {
                adapter: adapter.into(),
                kind,
                opened_at: now,
                last_activity_at: now,
            },
            route: None,
        });
    }

    pub fn cancel(&mut self) -> Option<ActiveModelPickerSession> {
        self.hold = None;
        self.immediate_press = None;
        self.local_hud = None;
        self.active.take().map(|a| a.session)
    }

    pub fn cancel_all(&mut self) -> bool {
        let had = self.local_hud.is_some()
            || self.active.is_some()
            || self.hold.is_some()
            || self.immediate_press.is_some();
        self.hold = None;
        self.immediate_press = None;
        self.local_hud = None;
        self.active = None;
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route() -> EncoderRoute {
        EncoderRoute {
            profile_id: "profile".into(),
            layer: 2,
            bundle_id: Some("bundle".into()),
        }
    }

    #[test]
    fn timed_and_release_holds_use_the_same_press_context_and_transition() {
        for timed in [true, false] {
            let mut picker = EncoderModelPicker::<u64>::default();
            let start = Instant::now();
            let now = start + ENCODER_HOLD_THRESHOLD;
            picker.enter_active_session("codex", EncoderOverlayKind::ModelPicker, start);
            let search = ResolvedHostAction::AgentCommand {
                adapter: "active-agent".into(),
                command: "search".into(),
            };
            picker.press(7, start, route(), Some(search), Some("codex"), 42);
            assert!(matches!(picker.release(8, now), EncoderStep::Consumed));
            assert_eq!(picker.due_hold(now), Some((7, 1, &42)));
            let step = if timed {
                picker.timer(now)
            } else {
                picker.release(7, now)
            };
            let mut calls = vec![];
            let result = picker.run(step, now, |profile, action| {
                assert_eq!(profile, "profile");
                let receipt = mi_macos::SimulatedHostActionExecutor::new()
                    .execute(profile, "ENC_CLK", action);
                calls.push(receipt.detail.clone());
                Some(receipt)
            });
            assert_eq!(calls, ["codex/model-picker-cancel", "codex/search"]);
            assert!(matches!(
                result,
                EncoderResult::Handled(
                    Some(_),
                    OverlayTransition::Entered(EncoderOverlayKind::SearchConversations)
                )
            ));
            assert_eq!(picker.active_route(), Some(&route()));
            assert!(picker.due_hold(now).is_none());
            assert!(matches!(picker.release(7, now), EncoderStep::Consumed));
        }
    }

    #[test]
    fn immediate_slot_scroll_accelerates_only_until_release_or_cancel() {
        let mut picker = EncoderModelPicker::new();
        let now = Instant::now();
        let scroll = |picker: &mut EncoderModelPicker| {
            let action = ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: "scroll-up".into(),
            };
            picker
                .run_slot(route(), "AG13", action, None, now, |action| {
                    Some(
                        mi_macos::SimulatedHostActionExecutor::new()
                            .execute("profile", "AG13", action),
                    )
                })
                .0
                .unwrap()
                .detail
        };
        for cancel in [false, true] {
            assert!(matches!(
                picker.press(1, now, route(), None, None, ()),
                EncoderStep::Slot
            ));
            assert_eq!(scroll(&mut picker), "host/scroll-up-fast");
            if cancel {
                picker.cancel();
            } else {
                picker.release(1, now);
            }
            assert_eq!(scroll(&mut picker), "host/scroll-up");
        }
    }

    #[test]
    fn failed_closed_confirm_is_reported_without_replaying_short_press() {
        let mut picker = EncoderModelPicker::new();
        let now = Instant::now();
        for marker in [
            "model-picker-already-closed",
            "subagent-picker-already-closed",
        ] {
            picker.enter_active_session("codex", EncoderOverlayKind::SubagentPicker, now);
            picker.press(1, now, route(), None, None, ());
            let step = picker.release(1, now);
            let result = picker.run(step, now, |profile, action| {
                let mut receipt = mi_macos::SimulatedHostActionExecutor::new()
                    .execute(profile, "ENC_CLK", action);
                receipt.outcome = "failed".into();
                receipt.detail = format!("codex/{marker}");
                Some(receipt)
            });
            assert!(matches!(
                result,
                EncoderResult::Handled(Some(_), OverlayTransition::None)
            ));
            assert!(!picker.is_active(now));
        }
    }

    #[test]
    fn hold_timer_fires_while_still_held_and_consumes_subsequent_release_without_short_press() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();
        let gen = picker.on_encoder_press(7, t0);
        assert_eq!(gen, 1);

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(349)
            ),
            EncoderHoldTimerOutcome::Ignored
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(349)));

        assert_eq!(
            picker.on_hold_timer(
                gen + 1,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(350)
            ),
            EncoderHoldTimerOutcome::Ignored
        );

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(350)
            ),
            EncoderHoldTimerOutcome::FiredHold {
                adapter: Some("antigravity".into()),
                overlay_kind: Some(EncoderOverlayKind::ModelPicker),
            }
        );
        picker.apply_hold_execution_outcome(
            "antigravity",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t0 + Duration::from_millis(350),
        );
        assert!(picker.is_active(t0 + Duration::from_millis(350)));
        assert_eq!(
            picker.active_adapter(t0 + Duration::from_millis(350)),
            Some("antigravity")
        );
        assert_eq!(
            picker.active_kind(t0 + Duration::from_millis(350)),
            Some(EncoderOverlayKind::ModelPicker)
        );

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(400)
            ),
            EncoderHoldTimerOutcome::Ignored
        );

        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(420)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext)
        );

        assert_eq!(
            picker.on_encoder_release(
                7,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(600)
            ),
            EncoderReleaseOutcome::Consumed
        );
        assert!(picker.is_active(t0 + Duration::from_millis(600)));
    }

    #[test]
    fn turn_before_hold_threshold_cancels_hold_into_fast_scroll_and_consumes_release() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();
        let gen = picker.on_encoder_press(3, t0);

        assert_eq!(
            picker.on_encoder_turn(false, t0 + Duration::from_millis(120)),
            EncoderTurnOutcome::FastScroll { clockwise: false }
        );
        assert!(picker.turned_while_pressed());

        assert_eq!(
            picker.on_hold_timer(gen, Some("codex"), true, t0 + Duration::from_millis(380)),
            EncoderHoldTimerOutcome::Ignored
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(380)));

        assert_eq!(
            picker.on_encoder_release(3, Some("codex"), true, t0 + Duration::from_millis(500)),
            EncoderReleaseOutcome::Consumed
        );
        assert!(!picker.is_encoder_pressed());
    }

    #[test]
    fn synchronous_release_fallback_and_short_tap_confirm_or_slot_dispatch() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();

        picker.on_encoder_press(1, t0);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t0 + Duration::from_millis(120)),
            EncoderReleaseOutcome::ShortPress
        );

        let t1 = t0 + Duration::from_secs(1);
        picker.on_encoder_press(1, t1);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t1 + Duration::from_millis(360)),
            EncoderReleaseOutcome::FiredHold {
                adapter: Some("codex".into()),
                overlay_kind: Some(EncoderOverlayKind::ModelPicker),
            }
        );
        picker.apply_hold_execution_outcome(
            "codex",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t1 + Duration::from_millis(360),
        );
        assert!(picker.is_active(t1 + Duration::from_millis(360)));

        let t_turn = t1 + Duration::from_secs(8);
        assert_eq!(
            picker.on_encoder_turn(false, t_turn),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerPrev)
        );
        assert_eq!(
            picker.on_encoder_turn(true, t_turn + Duration::from_secs(8)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext)
        );

        let t_tap = t_turn + Duration::from_secs(9);
        picker.on_encoder_press(1, t_tap);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t_tap + Duration::from_millis(90)),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "codex".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        assert!(!picker.is_active(t_tap + Duration::from_millis(90)));

        let t_after = t_tap + Duration::from_secs(1);
        picker.on_encoder_press(1, t_after);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t_after + Duration::from_millis(80)),
            EncoderReleaseOutcome::ShortPress
        );
    }

    #[test]
    fn idle_timeout_and_cancel_behave_deterministically() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();

        let gen = picker.on_encoder_press(5, t0);
        picker.on_hold_timer(
            gen,
            Some("dsh-desktop"),
            true,
            t0 + Duration::from_millis(350),
        );
        picker.apply_hold_execution_outcome(
            "dsh-desktop",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t0 + Duration::from_millis(350),
        );
        picker.on_encoder_release(
            5,
            Some("dsh-desktop"),
            true,
            t0 + Duration::from_millis(400),
        );

        let t_expired =
            t0 + Duration::from_millis(350) + Duration::from_secs(12) + Duration::from_millis(1);
        assert_eq!(
            picker.on_encoder_turn(true, t_expired),
            EncoderTurnOutcome::NormalSlot
        );
        assert!(!picker.is_active(t_expired));

        let gen2 = picker.on_encoder_press(5, t_expired);
        picker.on_hold_timer(
            gen2,
            Some("dsh-desktop"),
            true,
            t_expired + Duration::from_millis(350),
        );
        picker.apply_hold_execution_outcome(
            "dsh-desktop",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t_expired + Duration::from_millis(350),
        );
        assert!(picker.cancel().is_some());
        assert!(!picker.is_active(t_expired + Duration::from_millis(350)));
        assert!(!picker.is_encoder_pressed());
    }

    #[test]
    fn search_conversations_overlay_routes_turns_and_confirm() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();

        picker.enter_active_session("antigravity", EncoderOverlayKind::SearchConversations, t0);
        assert!(picker.is_active(t0));
        assert_eq!(
            picker.active_kind(t0),
            Some(EncoderOverlayKind::SearchConversations)
        );

        assert_eq!(
            picker.on_encoder_turn(false, t0 + Duration::from_millis(50)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchPrev)
        );
        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(60)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchNext)
        );

        picker.on_encoder_press(2, t0 + Duration::from_millis(100));
        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(120)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchNext)
        );
        assert_eq!(
            picker.on_encoder_release(
                2,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(130)
            ),
            EncoderReleaseOutcome::Consumed
        );

        picker.on_encoder_press(3, t0 + Duration::from_millis(140));
        assert_eq!(
            picker.on_encoder_release(
                3,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(150)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::SearchConfirm,
            }
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(150)));
    }

    #[test]
    fn model_picker_to_search_long_hold_transition_signals_escape() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();

        picker.enter_active_session("antigravity", EncoderOverlayKind::ModelPicker, t0);
        assert!(picker.is_active(t0));

        let search_action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        };
        let next_kind = EncoderOverlayKind::from_action(&search_action);
        assert_eq!(next_kind, Some(EncoderOverlayKind::SearchConversations));

        let must_esc = picker.prepare_for_hold_action(next_kind);
        assert!(must_esc);
        assert!(!picker.is_active(t0));

        let transition = picker.apply_hold_execution_outcome(
            "antigravity",
            next_kind,
            true,
            t0 + Duration::from_millis(50),
        );
        assert_eq!(
            transition,
            OverlayTransition::Entered(EncoderOverlayKind::SearchConversations)
        );
        assert!(picker.is_active(t0 + Duration::from_millis(50)));
        assert_eq!(
            picker.active_kind(t0 + Duration::from_millis(50)),
            Some(EncoderOverlayKind::SearchConversations)
        );
    }

    #[test]
    fn idle_turn_actions_activate_model_picker_and_reopened_confirm_restores_session() {
        let mut picker = EncoderModelPicker::new();
        let t0 = Instant::now();

        for cmd in ["model-picker-prev", "model-picker-next"] {
            picker.cancel();
            let action = ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: cmd.into(),
            };
            assert_eq!(
                picker.on_encoder_turn(true, t0),
                EncoderTurnOutcome::NormalSlot
            );
            let transition = picker.activate_overlay_after_action("antigravity", &action, t0);
            assert_eq!(
                transition,
                OverlayTransition::Entered(EncoderOverlayKind::ModelPicker)
            );
            assert!(picker.is_active(t0));
        }

        picker.on_encoder_press(10, t0 + Duration::from_millis(60));
        assert_eq!(
            picker.on_encoder_release(
                10,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(100)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(100)));

        let fallback =
            picker.apply_confirm_execution_outcome(true, "antigravity/model-picker-already-closed");
        assert_eq!(fallback, ConfirmExecutionDisposition::FallbackToShortPress);
        assert!(!picker.is_active(t0 + Duration::from_millis(105)));

        picker.enter_active_session(
            "antigravity",
            EncoderOverlayKind::ModelPicker,
            t0 + Duration::from_millis(120),
        );
        picker.on_encoder_press(11, t0 + Duration::from_millis(150));
        assert_eq!(
            picker.on_encoder_release(
                11,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(190)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        let closed =
            picker.apply_confirm_execution_outcome(true, "antigravity/model-picker-confirm");
        assert_eq!(closed, ConfirmExecutionDisposition::Completed);
        assert!(!picker.is_active(t0 + Duration::from_millis(195)));

        let subagent_action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "subagent".into(),
        };
        assert_eq!(
            picker.activate_overlay_after_action_with_detail(
                "antigravity",
                &subagent_action,
                "antigravity/subagent-opened-direct",
                t0 + Duration::from_millis(200),
            ),
            OverlayTransition::None
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(200)));
        assert_eq!(
            picker.activate_overlay_after_action_with_detail(
                "antigravity",
                &subagent_action,
                "antigravity/subagent-picker-opened",
                t0 + Duration::from_millis(210),
            ),
            OverlayTransition::Entered(EncoderOverlayKind::SubagentPicker)
        );
        assert!(picker.is_active(t0 + Duration::from_millis(210)));
    }
}
