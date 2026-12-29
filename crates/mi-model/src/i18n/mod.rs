mod locale;
use crate::draft::Action;
pub use locale::{ResolvedLocale, UiLanguagePreference};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionPresentation {
    pub name: String,
    pub short_label: String,
    pub cheat_short: String,
    pub summary: String,
    pub category: String,
}

fn lookup(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, value)| *value)
}

pub fn en_lookup(zh: &str) -> Option<&'static str> {
    lookup(MODEL_EN_TABLE, zh)
}

pub fn tr(zh: &str, locale: ResolvedLocale) -> &str {
    match locale {
        ResolvedLocale::ZhHans => zh,
        ResolvedLocale::En => en_lookup(zh).unwrap_or(zh),
    }
}

pub fn is_all_category_filter(filter: &str) -> bool {
    let trimmed = filter.trim();
    trimmed.is_empty() || trimmed == "全部" || trimmed.eq_ignore_ascii_case("all")
}

pub fn all_category_label(locale: ResolvedLocale) -> &'static str {
    locale.select("全部", "All")
}

const CATEGORIES: &[(&str, &str)] = &[
    ("快捷键", "Shortcuts"),
    ("文本", "Text"),
    ("提交控制", "Submit"),
    ("导航", "Navigation"),
    ("应用", "Apps"),
    ("命令", "Commands"),
    ("普通宏", "Macros"),
    ("设备按键", "Device Keys"),
    ("四应用总控", "Four-App"),
    ("鼠标控制", "Mouse"),
    ("Codex 会话", "Codex Sessions"),
    ("会话", "Sessions"),
];

pub fn localize_category(cat: &str, locale: ResolvedLocale) -> String {
    if is_all_category_filter(cat) {
        return all_category_label(locale).to_owned();
    }
    let key = canonical_category_key(cat);
    match locale {
        ResolvedLocale::ZhHans => key.to_owned(),
        ResolvedLocale::En => lookup(CATEGORIES, key).unwrap_or(key).to_owned(),
    }
}

pub fn canonical_category_key(cat: &str) -> &str {
    let key = cat.trim();
    CATEGORIES
        .iter()
        .find(|(_, en)| *en == key)
        .map_or(key, |(zh, _)| *zh)
}

fn translate_copies(name: &str, translate: impl FnOnce(&str) -> String) -> String {
    let base = name.trim_end_matches(" 副本");
    let copies = (name.len() - base.len()) / " 副本".len();
    let mut translated = translate(base);
    for _ in 0..copies {
        translated.push_str(" Copy");
    }
    translated
}

pub fn localize_profile_name(name: &str, locale: ResolvedLocale) -> String {
    const PROFILES: &[(&str, &str)] = &[
        ("其他软件", "Other Apps"),
        ("Coding 起步", "Coding Starter"),
        ("Codex · 原生", "Codex · Native"),
        ("通用 Coding · 演示", "General Coding · Demo"),
        ("Grok Bot · 示例", "Grok Bot · Sample"),
        ("新建方案", "New Profile"),
        ("自定义方案", "Custom Profile"),
        ("预设方案", "Preset Profile"),
    ];
    match locale {
        ResolvedLocale::ZhHans => name.to_owned(),
        ResolvedLocale::En => translate_copies(name, |base| {
            lookup(PROFILES, base).unwrap_or(base).to_owned()
        }),
    }
}

fn english_layer_name(name: &str) -> String {
    const LAYERS: &[(&str, &str)] = &[
        ("默认层", "Default Layer"),
        ("基础层", "Base Layer"),
        ("辅助层", "Secondary Layer"),
        ("画布层", "Canvas Layer"),
        ("自定义层", "Custom Layer"),
        ("四应用总控", "Four-App Cockpit"),
    ];
    if let Some(translation) = lookup(LAYERS, name) {
        return translation.to_owned();
    }
    if let Some(number) = name
        .strip_prefix('第')
        .and_then(|s| s.strip_suffix('层'))
        .and_then(|s| s.trim().parse::<u32>().ok())
    {
        return format!("Layer {number}");
    }
    name.to_owned()
}

pub fn localize_layer_name(name: &str, locale: ResolvedLocale) -> String {
    match locale {
        ResolvedLocale::ZhHans => name.to_owned(),
        ResolvedLocale::En => translate_copies(name, english_layer_name),
    }
}

pub fn localize_action_label(name: &str, locale: ResolvedLocale) -> String {
    match locale {
        ResolvedLocale::ZhHans => name.to_string(),
        ResolvedLocale::En => {
            let (localized, _, _) = localize_action_name_en(name);
            if localized != name {
                return localized;
            }
            en_lookup(name).unwrap_or(name).to_string()
        }
    }
}

pub fn localize_action(action: &Action, locale: ResolvedLocale) -> ActionPresentation {
    let category = localize_category(&action.category, locale);
    match locale {
        ResolvedLocale::ZhHans => ActionPresentation {
            name: action.name.clone(),
            short_label: compact_zh_label(&action.name),
            cheat_short: compact_zh_cheat(&action.name),
            summary: action.detail.clone(),
            category,
        },
        ResolvedLocale::En => {
            let (name, short_label, cheat_short) = localize_action_name_en(&action.name);
            let summary = localize_action_detail_en(&action.detail);
            ActionPresentation {
                name,
                short_label,
                cheat_short,
                summary,
                category,
            }
        }
    }
}

pub fn cheat_short_for_binding(
    raw_cheat_short: &str,
    binding_id: &str,
    locale: ResolvedLocale,
) -> String {
    if locale == ResolvedLocale::ZhHans {
        return raw_cheat_short.to_string();
    }
    let normalized = binding_id.trim().to_ascii_uppercase();
    if matches!(normalized.as_str(), "AG15" | "AG16" | "AG17" | "AG18") {
        if let Some(quad) = lookup(QUADRANT_OVERRIDES, raw_cheat_short) {
            return quad.to_string();
        }
        return fit_quadrant_budget(raw_cheat_short);
    }
    if matches!(normalized.as_str(), "AG13" | "AG14" | "ENC_CLK") {
        return fit_ascii_budget(raw_cheat_short, 12);
    }
    fit_ascii_budget(raw_cheat_short, 14)
}

fn clean_keycap_text(text: &str) -> String {
    text.replace('…', "").trim().to_owned()
}

fn fit_ascii_budget(text: &str, max_chars: usize) -> String {
    let cleaned = clean_keycap_text(text);
    if cleaned.chars().count() <= max_chars {
        return cleaned;
    }
    fit_words(&cleaned, max_chars, None)
}

fn fit_quadrant_budget(text: &str) -> String {
    fit_words(&clean_keycap_text(text), 12, Some((2, 6)))
}

fn fit_words(text: &str, budget: usize, quadrant: Option<(usize, usize)>) -> String {
    let (word_limit, word_width) = quadrant.unwrap_or((usize::MAX, budget));
    let mut out = String::new();
    let mut remaining = budget;
    for raw in text.split_whitespace().take(word_limit) {
        let word = if quadrant.is_none() {
            raw
        } else {
            let end = raw
                .char_indices()
                .nth(word_width)
                .map_or(raw.len(), |(index, _)| index);
            &raw[..end]
        };
        let cost = word.chars().count() + usize::from(!out.is_empty());
        if cost > remaining {
            break;
        }
        remaining -= cost;
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        text.chars().take(word_width).collect()
    } else {
        out
    }
}

fn compact_zh_label(raw: &str) -> String {
    let base = raw.split(" · ").next().unwrap_or(raw).trim();
    if base.is_empty() {
        "未绑定".to_string()
    } else {
        base.to_string()
    }
}

fn compact_zh_cheat(raw: &str) -> String {
    let base = compact_zh_label(raw);
    match base.as_str() {
        "打开 / 聚焦应用" => "聚焦应用".into(),
        "选项目 / 新建项目" => "选/建项目".into(),
        "项目工作区快切" => "工作区快切".into(),
        "Gemini Live 实时语音" => "实时语音".into(),
        "打开终端面板" => "终端面板".into(),
        "选择 Subagent" => "Subagent".into(),
        "鼠标左键点击" => "左键点击".into(),
        "打开 Side Question" => "Side Q".into(),
        "打开 Side Chat" => "Side Chat".into(),
        "在项目中新建 Agent" => "新建会话".into(),
        "打开右边栏" => "开右边栏".into(),
        "关闭右边栏" => "关右边栏".into(),
        "归档当前会话" => "归档会话".into(),
        "复制当前会话 ID" => "复制 ID".into(),
        "复制当前会话 Deeplink" => "复制链接".into(),
        "插入 Codex 当前会话链接" => "插 Codex 链".into(),
        "侧栏上一会话" => "侧栏上条".into(),
        "侧栏下一会话" => "侧栏下条".into(),
        "侧栏按状态分组" => "按状态".into(),
        "侧栏按项目分组" => "按项目".into(),
        "侧栏活动视图" => "活动视图".into(),
        "侧栏项目视图" => "项目视图".into(),
        "快速向右分栏" => "向右分栏".into(),
        "内置浏览器 · 布局" | "打开内置浏览器" => "内置浏览器".into(),
        "聚焦当前输入框" => "聚焦输入框".into(),
        "按住说话" | "按住说话 · 松开停止" => "按住说话".into(),
        "停止听写并提交" => "停止提交".into(),
        "发送消息（听写后发送）" | "发送消息（先停听写）" => "发送消息".into(),
        "向上滚动对话" | "在项目中向上滚动" => "向上滚动".into(),
        "向下滚动对话" | "在项目中向下滚动" => "向下滚动".into(),
        "跳到底部并聚焦输入" => "跳到底部".into(),
        "显示 / 隐藏侧栏" => "显隐侧栏".into(),
        "新建 Tab / 终端" => "新建 Tab".into(),
        "聚焦上方面板" | "北向分屏焦点" | "向上切分屏焦点" => "上方面板".into(),
        "聚焦左方面板" | "西向分屏焦点" | "向左切分屏焦点" => "左方面板".into(),
        "聚焦下方面板" | "南向分屏焦点" | "向下切分屏焦点" => "下方面板".into(),
        "聚焦右方面板" | "东向分屏焦点" | "向右切分屏焦点" => "右方面板".into(),
        "放大 / 还原面板" => "缩放面板".into(),
        other => {
            if other.chars().count() <= 6 {
                other.to_string()
            } else {
                let prefix: String = other.chars().take(5).collect();
                format!("{prefix}…")
            }
        }
    }
}

const QUADRANT_OVERRIDES: &[(&str, &str)] = &[
    ("Session 1", "Slot 1"),
    ("Session 2", "Slot 2"),
    ("Session 3", "Slot 3"),
    ("Session 4", "Slot 4"),
    ("Session 5", "Slot 5"),
    ("Session 6", "Slot 6"),
    ("Focus Input", "Input"),
    ("Browser", "Browse"),
    ("Terminal", "Term"),
    ("Workspaces", "Spaces"),
    ("Select Model", "Model"),
    ("Pick Model", "Model"),
    ("Projects", "Proj"),
    ("By Project", "By Proj"),
    ("Search Chat", "Search"),
    ("Toggle Side", "Side"),
    ("Sidebar", "Side"),
    ("Jump Bottom", "Jump Down"),
    ("Unbound", "Empty"),
    ("Approve", "Accept"),
    ("Decline", "Reject"),
    ("Interrupt", "Abort"),
    ("Confirm", "Select"),
    ("Dictate", "Voice"),
    ("Fn Dictate", "Fn Mic"),
    ("Commands", "Cmds"),
    ("History", "Hist"),
    ("Explain", "Detail"),
    ("Refactor", "Clean"),
    ("Continue", "Resume"),
    ("Summary", "Recap"),
    ("Shortcut", "Key"),
    ("Command", "Shell"),
];

mod action_details;
mod action_names;
use action_details::localize_action_detail_en;
use action_names::localize_action_name_en;
const MODEL_EN_TABLE: &[(&str, &str)] = &[
    ("通用", "App"),
    ("其他软件", "Other Apps"),
    ("默认层", "Default Layer"),
    ("基础层", "Base Layer"),
    ("自定义层", "Custom Layer"),
    ("未选择方案", "No Profile Selected"),
    ("缺失的方案", "Missing Profile"),
    ("已锁定", "Locked"),
    ("手动选择方案", "Manual Profile"),
    ("已暂停软件按键映射", "Key Mapping Paused"),
    ("前台目标", "Frontmost Target"),
    ("系统剪贴板与前台输入焦点", "System Clipboard & Frontmost Input"),
    ("系统默认浏览器", "System Default Browser"),
    ("目标 Agent 窗口", "Target Agent Window"),
    ("打开会话历史", "Session History"),
    ("本机活跃 Agent 会话槽位", "Active Agent Session Slots"),
    ("系统鼠标与光标位置", "System Cursor Position"),
    ("本机 Shell", "Local Shell"),
    ("当前工作台", "Workbench"),
    ("键盘硬件", "Keyboard Hardware"),
    ("辅助功能权限", "Accessibility Permission"),
    ("剪贴板可读写", "Clipboard Access"),
    ("已打开可编辑输入区", "Editable Input Focused"),
    ("无需辅助功能权限", "No Accessibility Permission Needed"),
    ("已连接并选择可验证的目标应用", "Target App Installed & Reachable"),
    ("存在可切换的上一或下一打开目标", "Previous or Next History Target Available"),
    ("存在运行中或已完成的活跃 Agent 会话", "Active or Completed Agent Session Present"),
    ("命令执行开关已开启", "Shell Command Execution Enabled"),
    ("命令内容已配置", "Command Configured"),
    ("宏步骤为空或含未知按键", "Macro is empty or contains unsupported keys"),
    ("宏已配置且键名受 macOS 支持", "Macro keys supported on macOS"),
    ("固件协议与行为范围未确认", "Firmware protocol scope unverified"),
    ("宿主应用动作尚未实现", "Host app action not implemented"),
    ("设备写入门禁尚未开放", "Device write gate not enabled"),
    ("宿主执行已开启", "Host Execution Enabled"),
    ("仅保存引用，不在宿主执行", "Saved as reference only; not executed on host"),
    ("宿主按键事件已发送，不代表目标软件内部命令一定完成", "Key event posted to macOS; target app handling depends on focus"),
    ("剪贴板会尽力恢复；目标输入区未聚焦时可能粘贴失败", "Clipboard restored best-effort; requires focused text input"),
    ("交由 macOS 打开，不验证网页加载结果", "Handed off to macOS default browser"),
    ("通过 Accessibility 或已验证快捷方式触发目标控件，失败时返回明确原因", "Triggers native control via Accessibility or verified shortcut"),
    ("切换已记录的已安装应用窗口，失败时不污染历史游标", "Switches recorded app windows without corrupting history on failure"),
    ("解析实时会话槽位并切换对应 Agent 会话窗口", "Resolves live session slot and activates target Agent session"),
    ("通过 macOS CGEvent 直接驱动系统鼠标移动、点击或滚轮", "Drives macOS cursor movement, clicks, or scroll wheel via CGEvent"),
    ("按超时上限运行 /bin/sh -c，返回退出状态摘要", "Runs /bin/sh -c with timeout cap and reports exit status"),
    ("当前版本仅保存在本地配置，不在宿主执行", "Stored in local configuration only; not executed on host"),
    ("按顺序发送按键按下、抬起与毫秒等待", "Replays key press, release, and millisecond delays in order"),
    ("四分支本地模型已保存；设备固件能力仍属未知项，不在宿主模拟", "4-branch Multi saved locally; not simulated on host"),
    ("仅保存在本地草稿，不向设备写入", "Saved in local draft only; not written to device"),
    ("需要打开软件按键映射", "Enable Key Mapping first"),
    ("需要在检查器开启命令执行", "Enable shell command execution in Inspector"),
    ("动作参数为空或格式无效", "Action parameters are empty or invalid"),
    ("未绑定有效动作", "No valid action bound"),
    ("内置目录", "Built-in Catalog"),
    ("可分配到本地逻辑槽位；宿主执行基于 0.6.3 物理映射验证", "Assignable to local logical slots; host execution verified on 0.6.3 physical layout"),
    ("需固件 0.7.0-rc.16+ 并应用到 /fs/keymap.json；写入后跨 USB/蓝牙主机脱机直接生效", "Requires firmware 0.7.0-rc.16+ applied to /fs/keymap.json; works standalone across USB/BLE hosts"),
    ("板载硬件鼠标键码需审阅并应用到设备后生效；宿主运行时推荐使用「鼠标控制」动作或摇杆切换", "Onboard hardware mouse tokens require applying to device; prefer Mouse actions or joystick mode on host"),
    ("Creator Micro 2 板载固件动作 (0.7.0-rc.16+)", "Creator Micro 2 Onboard Firmware Action (0.7.0-rc.16+)"),
    ("保存只改变本地草稿；应用到设备后跨主机脱机生效", "Saving updates local draft only; takes effect across hosts once applied to device"),
    ("需固件 0.6.3+ 应用到 /fs/keymap.json 且当前 Mac 保持 Vendor HID 连接", "Requires firmware 0.6.3+ applied to /fs/keymap.json with active macOS Vendor HID link"),
    ("按键按下后由固件经 Vendor 通道发送 kb.cs.* 通知唤醒桌面速查浮窗", "Firmware sends kb.cs.* Vendor notification on press to toggle desktop Cheat Sheet"),
    ("Creator Micro 2 板载速查触发器 (0.6.3+)", "Creator Micro 2 Onboard Cheat Sheet Trigger (0.6.3+)"),
    ("应用到设备后按下触发 Vendor 通知并控制桌面速查浮窗", "Triggers Vendor notification and controls desktop Cheat Sheet once applied to device"),
    ("设备按键需审阅并应用配置后生效；不是 Mac 宿主动作", "Device key tokens require applying to hardware; not executed by macOS host"),
    ("Micro Input 自有离线意图；不是已验证的设备或工具能力", "Micro Input local draft intent; not a verified device or host capability"),
    ("保存只改变本地草稿；没有执行结果", "Saving updates local draft only; no host execution"),
    ("目标应用须支持此快捷键；辅助功能权限由宿主按需调用", "Target app must support this shortcut; Accessibility permission requested by host as needed"),
    ("Mac 宿主动作执行器（CGEvent / NSWorkspace）", "macOS Host Executor (CGEvent / NSWorkspace)"),
    ("宿主激活对应 Profile 时按键可实时触发此动作", "Triggers live on macOS when the owning Profile is active"),
    ("本地 Multi 四分支", "Local 4-Branch Multi"),
    ("Multi 执行未接入；时序、容量和设备格式未知", "Multi execution not wired; firmware timing, capacity, and format unverified"),
    ("序列只能使用已接入的 macOS 键名；辅助功能权限由宿主按需调用", "Sequence must use supported macOS key names; Accessibility permission used on demand"),
    ("本地普通宏序列", "Local Macro Sequence"),
    ("Mac 宿主动作执行器（CGEvent 逐步按下 / 释放）", "macOS Host Executor (stepwise CGEvent press / release)"),
    ("宿主激活对应 Profile 时按键可按顺序执行；Multi 与设备驻留不在本能力内", "Replays in order when owning Profile is active; excludes Multi and onboard residency"),
    ("自有本地序列；按键名称不是固件 token，未知键名只保留为草稿", "Local sequence; key names are not firmware tokens—unsupported keys remain draft-only"),
    ("存在未知键名或无效序列；仅支持已验证的 macOS 键名执行", "Contains unsupported key names or invalid sequence; only verified macOS keys execute"),
    ("需要 Mac 宿主常驻与明确的文本输入目标；桌面 Agent 下自动聚焦输入区并暂存恢复原剪贴板", "Requires running macOS host and focused text input; focuses desktop Agent input and preserves clipboard"),
    ("当前文本输入目标", "Focused Text Input"),
    ("Mac 宿主动作执行器（输入区聚焦 + 剪贴板暂存恢复 + Cmd+V）", "macOS Host Executor (input focus + staged clipboard + Cmd+V)"),
    ("默认仅粘贴不自动回车（no_newline=true）；仅在显式配置或按提交键时停止活跃听写并提交", "Pastes without Enter by default (no_newline=true); stops active dictation and submits only when explicit"),
    ("需要 Mac 宿主常驻与可处理 HTTP / HTTPS 的应用", "Requires running macOS host and an HTTP/HTTPS handler app"),
    ("Mac 宿主动作执行器（NSWorkspace URL 打开）", "macOS Host Executor (NSWorkspace URL open)"),
    ("需要 Mac 宿主常驻；目标应用须已安装", "Requires running macOS host; target app must be installed"),
    ("Mac 宿主动作执行器（NSWorkspace 应用激活）", "macOS Host Executor (NSWorkspace app activation)"),
    ("需要 Mac 宿主常驻及至少一条小键盘打开历史", "Requires running macOS host and at least one keypad navigation history entry"),
    ("Mac 宿主跨 Agent 导航历史栈（最多 50 条）", "macOS Host Cross-Agent Navigation History (up to 50 entries)"),
    ("回放小键盘打开历史中的上一/下一可用目标；后退保留前进栈，新打开截断前进栈", "Replays previous/next target in keypad history; Back preserves forward stack"),
    ("固定使用 /bin/sh -c；工作目录必须是绝对路径", "Runs via /bin/sh -c; working directory must be an absolute path"),
    ("10 秒超时；回执只含退出状态、路径和命令字节数", "10s timeout; receipt logs exit code, path, and byte length only"),
    ("Mac 宿主命令执行器（独立同意开关）", "macOS Host Shell Executor (explicit opt-in)"),
    ("成功或失败表示子进程退出状态；命令文本和输出不进入审计", "Reports subprocess exit status; command text and stdout/stderr are never logged"),
    ("命令执行同意未开启；默认不会路由或启动子进程", "Shell command execution is disabled; no subprocess will spawn by default"),
    ("需要 Mac 宿主常驻及对应桌面应用（Antigravity / DSH）会话桥或辅助功能权限", "Requires running macOS host plus desktop Agent session bridge or Accessibility permission"),
    ("Mac 宿主四应用总控路由器（FourAppSlots / 会话审批 / 停止与冷会话物化）", "macOS Host Four-App Router (slots / approval / stop & cold session materialization)"),
    ("宿主激活对应 Profile 时按键可直达跨应用槽位、审批、停止或新建会话", "Jumps to cross-app slots, approves, stops, or creates sessions when Profile is active"),
    ("需要目标桌面 Agent 运行、辅助功能权限及唯一可访问输入框；活跃听写未确认停止时自动阻断提交", "Requires running desktop Agent, Accessibility permission, and unique input; blocks submit until dictation stops"),
    ("聚焦目标输入区、暂存并恢复原剪贴板后仅粘贴文本（no_newline=true，不自动回车）", "Focuses target input, stages/restores clipboard, and pastes without pressing Enter"),
    ("若听写激活则先停并确认停止，随后聚焦目标输入区（粘贴后）回车提交", "Stops active dictation first if running, focuses target input, and submits"),
    ("Mac 宿主防冲突提交与 Prompt 派发器（AX 输入区聚焦 + 听写清理门禁）", "macOS Host Conflict-Safe Submit & Prompt Dispatcher (AX input focus + dictation gate)"),
    ("需要目标桌面 Agent（Antigravity / Codex / DSH）运行及辅助功能权限；弹层内按键直投目标窗口不重聚焦输入框", "Requires running desktop Agent and Accessibility permission; posts keys directly to picker window"),
    ("Mac 宿主目标应用模型选择与推理力度控制器（AX / 窗口直投按键）", "macOS Host Model Picker & Effort Controller (AX / direct window key post)"),
    ("打开目标 Agent 模型选择页，或在不关闭浮层的前提下切换模型、调整推理力度并确认", "Opens target Agent model picker or cycles models, tunes reasoning effort, and confirms"),
    ("需要 Mac 宿主常驻与辅助功能（CGEvent）权限；无焦点抢占移动指针、点击与四向滚轮", "Requires running macOS host and Accessibility (CGEvent) permission; moves cursor/clicks/scrolls without stealing focus"),
    ("Mac 宿主 CoreGraphics 指针、点击、四向滚轮与三档速度控制器", "macOS Host CoreGraphics Cursor, Click, 4-Way Scroll & 3-Speed Controller"),
    ("按当前宿主速度档位（0/1/2）实时移动光标、发送左/右/中键点击或四向滚轮事件", "Moves cursor, clicks left/right/middle, or scrolls 4 ways at current host speed (0/1/2)"),
    ("需要 Codex 运行、Mac 宿主常驻及辅助功能权限；后台读取当前会话链接并零切窗粘贴（不回车）", "Requires running Codex, macOS host, and Accessibility permission; reads active thread link in background and pastes without switching windows or pressing Enter"),
    ("Mac 宿主 Codex Deeplink 读取与粘贴器（PreserveFocus + 剪贴板暂存恢复 + Cmd+V）", "macOS Host Codex Deeplink Reader & Paster (PreserveFocus + staged clipboard + Cmd+V)"),
    ("后台读取 Codex 当前打开会话的 Deeplink 并直接粘贴到当前光标处，随后恢复原剪贴板", "Reads the active Codex thread deeplink in the background, pastes at cursor, and restores the clipboard"),
    ("需要目标应用、辅助功能权限及唯一可访问控件", "Requires target app, Accessibility permission, and a uniquely addressable control"),
    ("Mac 宿主适配器（CLI / 辅助功能）", "macOS Host Adapter (CLI / Accessibility)"),
    ("工具适配器未验证、未接入；引用仅为本地意图", "Adapter unverified and not wired; stored as local draft intent only"),
    ("缺失具体会话引用；请先填写本地意图", "Session reference missing; fill in target session first"),
    ("工具适配器未验证或缺失具体会话引用；无法确认目标会话", "Adapter unverified or session reference missing; cannot resolve target session"),
    ("缺失具体 Skill 引用；请先填写本地意图", "Skill reference missing; fill in skill name first"),
    ("工具适配器未验证、未接入；无法解析 Skill 引用", "Adapter unverified and not wired; cannot resolve Skill reference"),
    ("未知", "Unknown"),
    ("未知动作或参数；原始值保留，不可执行", "Unknown action or parameters; raw payload preserved, not executable"),
    ("粘贴文本 · Continue", "Paste Text · Continue"),
    ("粘贴文本 · Test", "Paste Text · Test"),
    ("粘贴文本 · Review", "Paste Text · Review"),
    ("粘贴文本 · Commit", "Paste Text · Commit"),
    ("粘贴文本 · Summary", "Paste Text · Summary"),
    ("粘贴文本", "Paste Text"),
    ("打开网址", "Open URL"),
    ("聚焦输入框", "Focus Input"),
    ("搜索会话", "Search Conversations"),
    ("新建会话", "New Session"),
    ("在项目中新建会话", "New Chat in Project"),
    ("选择模型", "Select Model"),
    ("选择 Subagent", "Select Subagent"),
    ("选择上一 Subagent", "Previous Subagent"),
    ("选择下一 Subagent", "Next Subagent"),
    ("确认打开 Subagent", "Open Selected Subagent"),
    ("取消 Subagent 选择", "Cancel Subagent Picker"),
    ("弹出模型选择页", "Open Model Picker"),
    ("选择上一模型 / 档位", "Previous Model / Effort"),
    ("选择下一模型 / 档位", "Next Model / Effort"),
    ("确认所选模型", "Confirm Selected Model"),
    ("降低模型力度（左）", "Lower Model Effort (Left)"),
    ("选择 / 提高模型力度（右）", "Select / Raise Model Effort (Right)"),
    ("取消模型选择", "Cancel Model Picker"),
    ("长按动作", "Hold Action"),
    ("思考力度", "Thinking Effort"),
    ("听写 / 语音输入", "Dictation / Voice Input"),
    ("按住说话", "Hold to Talk"),
    ("Gemini Live 实时语音", "Gemini Live Voice"),
    ("语音聊天", "Voice Chat"),
    ("选项目 / 新建项目", "Select / New Project"),
    ("快速向右分栏", "Split Right"),
    ("打开 Side Question", "Open Side Question"),
    (
        "Antigravity · 打开 Side Question",
        "Antigravity · Open Side Question",
    ),
    ("打开右边栏", "Open Right Panel"),
    ("关闭右边栏", "Close Right Panel"),
    ("Antigravity · 打开右边栏", "Antigravity · Open Right Panel"),
    ("Antigravity · 关闭右边栏", "Antigravity · Close Right Panel"),
    ("归档当前会话", "Archive Current Conversation"),
    ("复制当前会话 ID", "Copy Conversation ID"),
    ("复制当前会话 Deeplink", "Copy Thread Deeplink"),
    ("复制链接", "Copy Link"),
    ("Codex · 聚焦当前输入框", "Codex · Focus Current Input"),
    ("插入 Codex 当前会话链接", "Insert Codex Thread Deeplink"),
    ("插 Codex 链", "Codex Link"),
    ("侧栏上一会话", "Previous Sidebar Conversation"),
    ("侧栏下一会话", "Next Sidebar Conversation"),
    ("侧栏按状态分组", "Group Sidebar by Status"),
    ("侧栏按项目分组", "Group Sidebar by Project"),
    (
        "Antigravity · 侧栏按状态分组",
        "Antigravity · Group Sidebar by Status",
    ),
    (
        "Antigravity · 侧栏按项目分组",
        "Antigravity · Group Sidebar by Project",
    ),
    ("侧栏活动视图", "Sidebar Activity View"),
    ("侧栏项目视图", "Sidebar Project View"),
    ("Codex · 侧栏活动视图", "Codex · Sidebar Activity View"),
    ("Codex · 侧栏项目视图", "Codex · Sidebar Project View"),
    ("Codex · 打开右边栏", "Codex · Open Right Panel"),
    ("Codex · 关闭右边栏", "Codex · Close Right Panel"),
    ("Antigravity 会话", "Antigravity Session"),
    ("上一会话（侧栏轮转）", "Previous Conversation (Cycle)"),
    ("下一会话（侧栏轮转）", "Next Conversation (Cycle)"),
    ("切换语音回复", "Toggle Voice Reply"),
    ("打开内置浏览器", "Open Built-in Browser"),
    ("打开终端面板", "Toggle Terminal Panel"),
    ("向上滚动对话", "Scroll Chat Up"),
    ("向下滚动对话", "Scroll Chat Down"),
    ("快速向上滚动", "Fast Scroll Up"),
    ("快速向下滚动", "Fast Scroll Down"),
    ("跳到底部并聚焦输入", "Jump to Bottom & Focus Input"),
    ("在项目中向上滚动", "Scroll Up in Project"),
    ("在项目中向下滚动", "Scroll Down in Project"),
    ("上一项目", "Previous Project"),
    ("下一项目", "Next Project"),
    ("上一个 Working 会话", "Previous Working Session"),
    ("下一个 Working 会话", "Next Working Session"),
    ("上一个蓝点已完成会话", "Previous Completed Session"),
    ("下一个蓝点已完成会话", "Next Completed Session"),
    ("上一个 Working 或蓝点会话", "Previous Active/Done Session"),
    ("下一个 Working 或蓝点会话", "Next Active/Done Session"),
    ("后退到上一个打开目标", "Back to Previous Target"),
    ("前进到下一个打开目标", "Forward to Next Target"),
    ("下一个需要我", "Next Needing Attention"),
    ("停止听写并提交", "Stop Dictation & Submit"),
    ("会话 1", "Session 1"),
    ("会话 2", "Session 2"),
    ("会话 3", "Session 3"),
    ("会话 4", "Session 4"),
    ("会话 5", "Session 5"),
    ("会话 6", "Session 6"),
    ("新建标签页", "New Tab"),
    ("打开 Side Chat", "Open Side Chat"),
    ("内置浏览器 · 布局", "Built-in Browser · Layout"),
    ("点击听写", "Toggle Dictation"),
    ("降低推理档位", "Lower Reasoning Effort"),
    ("提高推理档位", "Raise Reasoning Effort"),
    ("切换 Fast 模式", "Toggle Fast Mode"),
    ("指针上移", "Cursor Up"),
    ("指针下移", "Cursor Down"),
    ("指针左移", "Cursor Left"),
    ("指针右移", "Cursor Right"),
    ("左键点击", "Left Click"),
    ("右键点击", "Right Click"),
    ("中键点击", "Middle Click"),
    ("滚轮向上", "Wheel Up"),
    ("滚轮向下", "Wheel Down"),
    ("滚轮向左", "Wheel Left"),
    ("滚轮向右", "Wheel Right"),
    ("指针精细档 (0)", "Precision Speed (0)"),
    ("指针标准档 (1)", "Standard Speed (1)"),
    ("指针快速档 (2)", "Fast Speed (2)"),
    ("循环指针速度档", "Cycle Cursor Speed"),
    ("粘贴指令并提交", "Paste Prompt & Submit"),
    ("粘贴工程指令", "Paste Prompt"),
    ("Agent 动作", "Agent Action"),
    ("聚焦会话", "Focus Session"),
    ("不可用 / 未配置", "Unavailable / Unbound"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn contains_cjk(text: &str) -> bool {
        text.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
    }

    fn assert_binding_budgets(action: &Action) {
        let pres = localize_action(action, ResolvedLocale::En);
        assert!(
            !contains_cjk(&pres.name),
            "action '{}' localized name contains CJK: {}",
            action.name,
            pres.name
        );
        assert!(
            !contains_cjk(&pres.short_label),
            "action '{}' localized short_label contains CJK: {}",
            action.name,
            pres.short_label
        );
        assert!(
            !contains_cjk(&pres.cheat_short),
            "action '{}' localized cheat_short contains CJK: {}",
            action.name,
            pres.cheat_short
        );
        assert!(
            !contains_cjk(&pres.summary),
            "action '{}' detail '{}' localized summary contains CJK: {}",
            action.name,
            action.detail,
            pres.summary
        );
        assert!(
            !contains_cjk(&pres.category),
            "action '{}' category '{}' localized category contains CJK: {}",
            action.name,
            action.category,
            pres.category
        );

        for rotary in ["AG13", "AG14", "ENC_CLK"] {
            let label = cheat_short_for_binding(&pres.cheat_short, rotary, ResolvedLocale::En);
            assert!(
                !label.contains('…') && label.chars().count() <= 12,
                "rotary {rotary} budget exceeded for '{}': '{}' ({} chars)",
                action.name,
                label,
                label.chars().count()
            );
        }

        for quadrant in ["AG15", "AG16", "AG17", "AG18"] {
            let label = cheat_short_for_binding(&pres.cheat_short, quadrant, ResolvedLocale::En);
            let words: Vec<&str> = label.split_whitespace().collect();
            assert!(
                !label.contains('…')
                    && label.chars().count() <= 12
                    && words.len() <= 2
                    && words.iter().all(|w| w.chars().count() <= 6),
                "quadrant {quadrant} budget exceeded for '{}': '{}' ({} chars, words={words:?})",
                action.name,
                label,
                label.chars().count()
            );
        }

        for key_1u in ["AG00", "AG06", "AG12"] {
            let label = cheat_short_for_binding(&pres.cheat_short, key_1u, ResolvedLocale::En);
            assert!(
                !label.contains('…') && label.chars().count() <= 14,
                "1U {key_1u} budget exceeded for '{}': '{}' ({} chars)",
                action.name,
                label,
                label.chars().count()
            );
        }
    }

    #[test]
    fn bcp47_resolution_and_preference_override() {
        assert_eq!(
            ResolvedLocale::from_bcp47_tags(&["en-US", "zh-Hans-CN"]),
            ResolvedLocale::En
        );
        assert_eq!(
            ResolvedLocale::from_bcp47_tags(&["zh-Hant-HK", "en"]),
            ResolvedLocale::ZhHans
        );
        assert_eq!(
            ResolvedLocale::from_bcp47_tags(&["ja-JP"]),
            ResolvedLocale::ZhHans
        );
        assert_eq!(
            ResolvedLocale::resolve(UiLanguagePreference::System, ResolvedLocale::En),
            ResolvedLocale::En
        );
        assert_eq!(
            ResolvedLocale::resolve(UiLanguagePreference::ZhHans, ResolvedLocale::En),
            ResolvedLocale::ZhHans
        );
        assert_eq!(
            ResolvedLocale::resolve(UiLanguagePreference::En, ResolvedLocale::ZhHans),
            ResolvedLocale::En
        );
    }

    #[test]
    fn catalog_and_starter_preset_actions_translate_within_spatial_budgets() {
        for action in crate::draft::actions() {
            assert_binding_budgets(&action);
        }

        let catalog_en = crate::action_library::search_localized(
            "",
            "All",
            false,
            &std::collections::BTreeSet::new(),
            true,
            ResolvedLocale::En,
        );
        assert!(!catalog_en.is_empty());
        for entry in &catalog_en {
            assert!(
                !contains_cjk(&entry.capability.target)
                    && !contains_cjk(&entry.capability.unavailable_reason)
                    && !contains_cjk(&entry.capability.source)
                    && !contains_cjk(&entry.capability.result_semantics)
                    && entry
                        .capability
                        .prerequisites
                        .iter()
                        .all(|p| !contains_cjk(p)),
                "catalog capability contains CJK for '{}': {:?}",
                entry.action.id,
                entry.capability
            );
        }

        let mut draft = crate::draft::Draft::default();
        let ids = crate::preset::install_agent_starter_profiles(&mut draft).unwrap();
        assert!(!ids.is_empty());
        assert_binding_budgets(&crate::preset::canonical_encoder_hold_action());
        let first_pid = ids[0].clone();
        crate::preset::install_four_app_cockpit_preset(&mut draft, &first_pid).unwrap();
        for action in draft.document.editable.graph.actions.values() {
            assert_binding_budgets(action);
        }
    }

    #[test]
    fn canonical_names_translate_while_preserving_custom_renames() {
        assert_eq!(
            localize_profile_name("其他软件", ResolvedLocale::En),
            "Other Apps"
        );
        assert_eq!(
            localize_profile_name("其他软件 副本", ResolvedLocale::En),
            "Other Apps Copy"
        );
        assert_eq!(
            localize_profile_name("My Custom Rig", ResolvedLocale::En),
            "My Custom Rig"
        );
        assert_eq!(
            localize_layer_name("默认层", ResolvedLocale::En),
            "Default Layer"
        );
        assert_eq!(
            localize_layer_name("第 3 层", ResolvedLocale::En),
            "Layer 3"
        );
        assert_eq!(
            localize_layer_name("Custom Editing", ResolvedLocale::En),
            "Custom Editing"
        );
    }
}
