use crate::antigravity_ax_labels as ag;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManagedAdapter {
    Antigravity,
    Dsh,
    Codex,
    GrokBot,
}

impl ManagedAdapter {
    const ALL: [Self; 4] = [Self::Antigravity, Self::Dsh, Self::Codex, Self::GrokBot];

    pub fn bundle_id(self) -> &'static str {
        match self {
            Self::Antigravity => "com.google.antigravity",
            Self::Dsh => "com.deepseek.dsh",
            Self::Codex => "com.openai.codex",
            Self::GrokBot => "com.anysphere.sand",
        }
    }

    pub fn from_bundle_id(bundle: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|adapter| adapter.bundle_id() == bundle)
    }

    pub(crate) fn matches_dictation_label(self, label: &str) -> bool {
        self.matches_start_label(label)
            || self.matches_stop_label(label)
            || self.matches_finishing_label(label)
    }

    pub fn parse(adapter: &str) -> Option<Self> {
        match adapter.trim().to_ascii_lowercase().as_str() {
            "antigravity" => Some(Self::Antigravity),
            "dsh" | "dsh-desktop" | "deepseek" => Some(Self::Dsh),
            "codex" => Some(Self::Codex),
            "grokbot" | "grok-bot" | "grok_bot" => Some(Self::GrokBot),
            _ => None,
        }
    }

    pub fn matches_start_label(&self, label: &str) -> bool {
        let trimmed = label.trim();
        match self {
            Self::Antigravity => ag::is_dictation_start(trimmed),
            Self::Dsh => matches!(
                trimmed,
                "开始听写" | "Voice Dictation" | "开始录音" | "Start recording"
            ),
            Self::Codex => matches!(trimmed, "Dictate" | "听写"),
            Self::GrokBot => GROKBOT_DICTATION_START.contains(&trimmed),
        }
    }

    pub fn matches_finishing_label(&self, label: &str) -> bool {
        let trimmed = label.trim();
        match self {
            Self::Antigravity => ag::is_dictation_finishing(trimmed),
            Self::Codex => matches!(trimmed, "Finishing dictation" | "正在完成听写"),
            Self::GrokBot => GROKBOT_DICTATION_FINISHING.contains(&trimmed),
            _ => false,
        }
    }

    pub fn matches_stop_label(&self, label: &str) -> bool {
        let trimmed = label.trim();
        match self {
            Self::Antigravity => ag::is_dictation_stop(trimmed),
            Self::Dsh => matches!(
                trimmed,
                "停止听写" | "Stop Dictation" | "停止并识别" | "Stop and transcribe"
            ),
            Self::Codex => matches!(trimmed, "Stop dictation" | "停止听写"),
            Self::GrokBot => GROKBOT_DICTATION_STOP.contains(&trimmed),
        }
    }
}

const GROKBOT_DICTATION_START: [&str; 3] = ["Start voice input", "开始语音输入", "開始語音輸入"];

const GROKBOT_DICTATION_STOP: [&str; 3] = ["Stop dictation", "停止听写", "停止聽寫"];

const GROKBOT_DICTATION_FINISHING: [&str; 6] = [
    "Transcribing voice input…",
    "Transcribing voice input...",
    "正在转写语音输入…",
    "正在转写语音输入...",
    "正在轉錄語音輸入…",
    "正在轉錄語音輸入...",
];

const GROKBOT_VOICE_CHAT_START: [&str; 3] = ["Start voice chat", "发起语音聊天", "發起語音聊天"];

const GROKBOT_VOICE_CHAT_END: [&str; 3] = ["Hang up", "挂断", "掛斷"];

pub(crate) fn is_grokbot_voice_chat_start(label: &str) -> bool {
    GROKBOT_VOICE_CHAT_START.contains(&label.trim())
}

pub(crate) fn is_grokbot_voice_chat_end(label: &str) -> bool {
    GROKBOT_VOICE_CHAT_END.contains(&label.trim())
}

fn is_codex_trigger_excluded(label: &str) -> bool {
    let lower = label.trim().to_lowercase();
    let excluded = [
        "actions",
        "options",
        "menu",
        "switch mode",
        "rate response",
        "more actions",
        "regenerate response",
        "change permissions",
        "attach files",
    ];
    excluded.iter().any(|ex| lower.contains(ex))
}

pub(crate) fn is_codex_explicit_effort_trigger(label: &str) -> bool {
    if is_codex_trigger_excluded(label) {
        return false;
    }
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case("select effort") {
        return true;
    }
    let standalone = ["minimal", "low", "medium", "high", "extra high", "max"];
    if standalone
        .iter()
        .any(|level| trimmed.eq_ignore_ascii_case(level))
    {
        return true;
    }
    let suffixes = [
        " Minimal",
        " Low",
        " Medium",
        " High",
        " Extra High",
        " Max",
    ];
    suffixes.iter().any(|suffix| trimmed.ends_with(suffix))
}

pub(crate) fn is_codex_fallback_reasoning_trigger(label: &str) -> bool {
    if is_codex_trigger_excluded(label) {
        return false;
    }
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case("select model") {
        return true;
    }
    let prefixes = ["GPT-", "o1", "o3", "o4", "codex-"];
    if prefixes.iter().any(|prefix| trimmed.starts_with(prefix)) {
        return true;
    }
    trimmed.ends_with(" Standard")
}

fn is_codex_reasoning_trigger(label: &str) -> bool {
    is_codex_explicit_effort_trigger(label) || is_codex_fallback_reasoning_trigger(label)
}

pub(crate) fn is_codex_popover_menu_item(label: &str) -> bool {
    let trimmed = label.trim();
    let allowed = [
        "select model",
        "enable fast mode",
        "enable standard mode",
        "reset to default",
        "power",
    ];
    allowed
        .iter()
        .any(|target| trimmed.eq_ignore_ascii_case(target))
}

fn is_codex_model_picker_trigger(label: &str) -> bool {
    if is_codex_trigger_excluded(label) {
        return false;
    }
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto approve") {
        return false;
    }
    if is_codex_fallback_reasoning_trigger(label) {
        return true;
    }
    let exact = [
        "model",
        "select model",
        "choose model",
        "switch model",
        "模型",
        "选择模型",
        "切换模型",
    ];
    if exact.iter().any(|item| trimmed.eq_ignore_ascii_case(item)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    let prefixes = [
        "gpt-", "claude", "gemini", "deepseek", "o1", "o3", "o4", "codex-", "auto ",
    ];
    prefixes.iter().any(|prefix| lower.starts_with(prefix))
}

pub(crate) fn is_dsh_model_picker_trigger(label: &str) -> bool {
    if is_codex_trigger_excluded(label) {
        return false;
    }
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    if lower.contains("subagent") || trimmed.contains("子智能体") {
        return false;
    }
    let exact = [
        "model",
        "select model",
        "choose model",
        "switch model",
        "effort",
        "select effort",
        "模型",
        "选择模型",
        "切换模型",
        "深度思考",
        "思考力度",
        "推理力度",
    ];
    if exact.iter().any(|item| trimmed.eq_ignore_ascii_case(item)) {
        return true;
    }
    if lower.starts_with("select model")
        || lower.starts_with("choose model")
        || lower.starts_with("switch model")
        || trimmed.starts_with("选择模型")
        || trimmed.starts_with("切换模型")
    {
        return true;
    }
    let prefixes = [
        "deepseek",
        "claude",
        "gemini",
        "gpt-",
        "qwen",
        "r1",
        "v3",
        "model:",
        "模型:",
        "模型：",
    ];
    prefixes.iter().any(|prefix| lower.starts_with(prefix))
}

pub(crate) fn is_dsh_subagent_picker_trigger(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    let excluded = [
        "stop subagent",
        "cancel subagent",
        "open in sidebar",
        "在侧边栏打开",
    ];
    if excluded.iter().any(|ex| lower.contains(ex)) {
        return false;
    }
    lower.contains("subagent") || trimmed.contains("子智能体")
}

pub(crate) fn is_codex_subagent_picker_trigger(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    let excluded = ["stop subagent", "cancel subagent"];
    if excluded.iter().any(|ex| lower.contains(ex)) {
        return false;
    }
    lower.contains("subagent")
        || lower.contains("switch agent")
        || lower.contains("select agent")
        || trimmed.contains("子智能体")
}

pub fn is_codex_open_sidebar_button(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    let en = ["show sidebar", "open sidebar", "pin sidebar"];
    if en.iter().any(|target| trimmed.eq_ignore_ascii_case(target)) {
        return true;
    }
    matches!(
        trimmed,
        "显示侧边栏" | "顯示側邊欄" | "打开侧边栏" | "開啟側邊欄" | "固定侧边栏" | "釘選側邊欄"
    )
}

pub fn is_codex_hide_sidebar_button(label: &str) -> bool {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return false;
    }
    let en = ["hide sidebar", "close sidebar"];
    if en.iter().any(|target| trimmed.eq_ignore_ascii_case(target)) {
        return true;
    }
    matches!(
        trimmed,
        "隐藏侧边栏" | "隱藏側邊欄" | "关闭侧边栏" | "關閉側邊欄"
    )
}

pub fn is_codex_toggle_sidebar_button(label: &str) -> bool {
    if is_codex_open_sidebar_button(label) || is_codex_hide_sidebar_button(label) {
        return true;
    }
    let trimmed = label.trim();
    trimmed.eq_ignore_ascii_case("toggle sidebar")
        || matches!(
            trimmed,
            "显示/隐藏侧边栏" | "顯示或隱藏側邊欄" | "切换侧边栏"
        )
}

pub fn codex_activity_view_state_from_label(label: &str) -> Option<bool> {
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case("turn off activity view")
        || matches!(trimmed, "关闭活动视图" | "關閉活動檢視")
    {
        return Some(true);
    }
    let inactive_en = ["view activity", "view activity, needs attention"];
    if inactive_en
        .iter()
        .any(|target| trimmed.eq_ignore_ascii_case(target))
        || matches!(
            trimmed,
            "查看活动" | "查看活动，有聊天需要关注" | "查看活動" | "查看活動，有事項需要注意"
        )
    {
        return Some(false);
    }
    None
}

pub fn is_codex_activity_view_toggle(label: &str) -> bool {
    if codex_activity_view_state_from_label(label).is_some() {
        return true;
    }
    let trimmed = label.trim();
    trimmed.eq_ignore_ascii_case("activity view") || matches!(trimmed, "活动视图" | "動態檢視")
}

pub fn is_codex_activity_view_active_marker(label: &str) -> bool {
    let trimmed = label.trim();
    let en = ["activity view options", "clear read chats"];
    if en.iter().any(|target| trimmed.eq_ignore_ascii_case(target)) {
        return true;
    }
    matches!(
        trimmed,
        "活动视图选项" | "活動查看選項" | "清除已读聊天" | "清除已讀對話"
    )
}

pub fn is_codex_full_view_step_button(label: &str) -> bool {
    let trimmed = label.trim();
    let en = ["enter split view", "exit full view"];
    if en.iter().any(|target| trimmed.eq_ignore_ascii_case(target)) {
        return true;
    }
    matches!(
        trimmed,
        "进入分屏视图" | "進入分割檢視" | "退出全屏视图" | "結束全畫面檢視"
    )
}

pub fn codex_side_panel_state_from_label(label: &str) -> Option<bool> {
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case("show tabs") || matches!(trimmed, "显示标签页" | "顯示分頁")
    {
        return Some(false);
    }
    let open_en = ["hide tabs", "close panel"];
    if open_en
        .iter()
        .any(|target| trimmed.eq_ignore_ascii_case(target))
        || matches!(trimmed, "隐藏标签页" | "隱藏分頁" | "关闭面板" | "關閉面板")
        || is_codex_full_view_step_button(trimmed)
    {
        return Some(true);
    }
    None
}

pub fn is_codex_side_panel_toggle(label: &str) -> bool {
    if codex_side_panel_state_from_label(label).is_some() {
        return true;
    }
    let trimmed = label.trim();
    trimmed.eq_ignore_ascii_case("toggle side panel")
        || matches!(trimmed, "显示/隐藏侧边面板" | "顯示或隱藏側邊面板")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxControlClass {
    ModelPicker,
    Reasoning,
    Action,
    Passive,
}

pub(crate) fn classify_ax_control(
    adapter: Option<ManagedAdapter>,
    role: &str,
    label: &str,
    pressable: bool,
    editable: bool,
) -> Option<AxControlClass> {
    use AxControlClass::*;
    use ManagedAdapter::*;

    if pressable && matches!(role, "AXPopUpButton" | "AXButton") {
        let model_picker = match adapter {
            Some(Antigravity) => ag::is_model_picker_trigger(label),
            Some(Codex) => is_codex_model_picker_trigger(label),
            Some(Dsh) => is_dsh_model_picker_trigger(label),
            _ => false,
        };
        if model_picker {
            return Some(ModelPicker);
        }
        if adapter == Some(Codex) && role == "AXPopUpButton" && is_codex_reasoning_trigger(label) {
            return Some(Reasoning);
        }
        let subagent = match adapter {
            Some(Antigravity) if role == "AXPopUpButton" => ag::is_subagent_popup_trigger(label),
            Some(Antigravity) => {
                ag::is_overview_subagents_button(label) || ag::is_open_subagent_button(label)
            }
            Some(Codex) => is_codex_subagent_picker_trigger(label),
            Some(Dsh) => is_dsh_subagent_picker_trigger(label),
            _ => false,
        };
        if subagent {
            return Some(Action);
        }
    }

    let voice_chat = is_grokbot_voice_chat_start(label) || is_grokbot_voice_chat_end(label);
    let keep_button = match (adapter, role) {
        (Some(Codex), "AXMenuItem") => is_codex_popover_menu_item(label),
        (Some(Codex), "AXButton" | "AXCheckBox" | "AXToggleButton" | "AXSwitch") => {
            is_codex_activity_view_toggle(label)
                || is_codex_activity_view_active_marker(label)
                || is_codex_toggle_sidebar_button(label)
                || is_codex_side_panel_toggle(label)
        }
        (Some(Codex), "AXPopUpButton") => is_codex_activity_view_active_marker(label),
        (Some(GrokBot), "AXButton") => voice_chat,
        (Some(Antigravity), "AXButton") => {
            ag::is_side_panel_button(label)
                || ag::is_toggle_sidebar(label)
                || ag::is_open_sidebar(label)
        }
        (Some(Antigravity), "AXPopUpButton") => ag::is_customize_sidebar(label),
        (Some(Antigravity), "AXMenuItem") => {
            ag::is_group_by_menu_item(label)
                || ag::is_group_by_status(label)
                || ag::is_group_by_project(label)
        }
        _ => false,
    };
    if keep_button {
        return Some(if pressable { Action } else { Passive });
    }

    // Voice labels are also observed before a window has a known bundle.
    if pressable
        && (ManagedAdapter::ALL
            .into_iter()
            .any(|a| a.matches_start_label(label) || a.matches_stop_label(label))
            || ag::is_live_voice_start(label)
            || ag::is_live_voice_end(label)
            || voice_chat
            || ag::is_scroll_or_send_button(label))
    {
        return Some(Action);
    }
    let browser_or_chat = adapter == Some(Antigravity)
        && match role {
            "AXHeading" => ag::is_conversation_log_heading(label),
            "AXComboBox" => ag::is_address_bar(label),
            "AXTextField" => ag::is_address_bar(label) || ag::is_search_for_content_to_open(label),
            _ => false,
        };
    (browser_or_chat
        || (editable && role != "AXComboBox")
        || role == "AXScrollArea"
        || Antigravity.matches_dictation_label(label)
        || Codex.matches_dictation_label(label)
        || GrokBot.matches_dictation_label(label))
    .then_some(Passive)
}
