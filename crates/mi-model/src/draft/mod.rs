mod control_settings;
mod lighting;
pub use crate::schema::{
    actions::{Action, ActionKind},
    legacy::{binding_key, LegacyDocumentV1},
    tokens::*,
};
use crate::DeviceConfig;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
pub fn actions() -> Vec<Action> {
    static CATALOG: std::sync::OnceLock<Vec<Action>> = std::sync::OnceLock::new();
    CATALOG
        .get_or_init(|| {
            use serde_json::json;
            [
                ("search", "搜索文件", "快捷键", "需要前台编辑器 · 仅草稿", json!({"type":"shortcut","key":"p","modifiers":["command"],"target":"frontmost-editor"})),
                ("save", "保存文件", "快捷键", "需要前台编辑器 · 仅草稿", json!({"type":"shortcut","key":"s","modifiers":["command"],"target":"frontmost-editor"})),
                ("apple-fn-key", "苹果 Fn 键（语音输入）", "快捷键", "合成 Apple Magic Keyboard 专属 🌐 Fn (0x3F flagsChanged) · 支持点按与长按语音输入", json!({"type":"shortcut","key":"fn","modifiers":[],"target":"frontmost-editor"})),
                ("review", "插入审查提示", "文本", "仅保存文本，不执行", json!({"type":"text","text":"请检查当前变更，优先报告可复现的问题。"})),
                ("prompt-continue", "工程指令 · Continue", "文本", "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板", json!({"type":"text","text":"Continue"})),
                ("prompt-test", "工程指令 · Test", "文本", "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板", json!({"type":"text","text":"Run the tests and fix any failures"})),
                ("prompt-review", "工程指令 · Review", "文本", "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板", json!({"type":"text","text":"Review your diff for bugs"})),
                ("prompt-commit", "工程指令 · Commit", "文本", "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板", json!({"type":"text","text":"Commit this work"})),
                ("prompt-summary", "工程指令 · Summary", "文本", "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板", json!({"type":"text","text":"Summarize where things stand and what's left"})),
                ("agent-submit", "停止听写并提交", "提交控制", "若听写激活则先停并确认停止，再聚焦目标输入区回车提交", json!({"type":"agent_command","adapter":"host","command":"submit"})),
                ("agent-prompt-submit", "粘贴指令并提交（显式回车）", "提交控制", "显式配置下先停听写、聚焦目标输入区、暂存剪贴板粘贴后再回车", json!({"type":"agent_command","adapter":"host","command":"submit-prompt:Continue"})),
                ("agent-search", "搜索会话", "Agent", "打开当前目标 Agent 的会话搜索面板（Cmd+K）并进入旋钮上下选择会话", json!({"type":"agent_command","adapter":"host","command":"search"})),
                ("agent-subagent", "选择 Subagent", "Agent", "打开当前目标 Agent 的子智能体（Subagent）选择弹层，支持旋钮上下选择并短按打开", json!({"type":"agent_command","adapter":"host","command":"subagent"})),
                ("agent-model-picker-open", "弹出模型选择页", "Agent", "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话", json!({"type":"agent_command","adapter":"host","command":"model-picker-open"})),
                ("agent-model-picker-prev", "选择上一模型 / 档位", "Agent", "若模型选择弹层未开则直接原位展开，并向上移动高亮项（不抢占输入框焦点）", json!({"type":"agent_command","adapter":"host","command":"model-picker-prev"})),
                ("agent-model-picker-next", "选择下一模型 / 档位", "Agent", "若模型选择弹层未开则直接原位展开，并向下移动高亮项（不抢占输入框焦点）", json!({"type":"agent_command","adapter":"host","command":"model-picker-next"})),
                ("agent-model-picker-confirm", "确认所选模型", "Agent", "在已打开的模型选择弹层中回车确认当前高亮项（直接向窗口投递按键，不重聚焦输入框）", json!({"type":"agent_command","adapter":"host","command":"model-picker-confirm"})),
                ("agent-model-picker-effort-right", "展开 / 调高模型力度", "Agent", "在已打开的模型选择弹层中向右展开子菜单或调高模型推理力度档位", json!({"type":"agent_command","adapter":"host","command":"model-picker-effort-right"})),
                ("agent-model-picker-effort-left", "返回模型列表 / 调低模型力度", "Agent", "在已打开的模型选择弹层中向左返回模型列表或调低模型推理力度档位", json!({"type":"agent_command","adapter":"host","command":"model-picker-effort-left"})),
                ("url", "打开网址", "URL", "仅保存网址，不打开", json!({"type":"open_url","url":"https://example.com"})),
                ("grokbot-live-voice", "Grok Bot · 语音聊天", "Agent", "发起或挂断 Grok Bot 语音聊天（原生控件）", json!({"type":"agent_command","adapter":"grokbot","command":"live-voice"})),
                ("grokbot-dictation", "Grok Bot · 点击听写", "Agent", "按一次开始语音输入，再按一次停止听写", json!({"type":"agent_command","adapter":"grokbot","command":"toggle-dictation"})),
                ("grokbot-submit", "Grok Bot · 发送消息（听写后发送）", "提交控制", "听写激活时直触发送（自动停录并转写后提交），空闲时提交当前输入", json!({"type":"agent_command","adapter":"grokbot","command":"submit"})),
                ("navigate-back", "后退到上一个打开目标", "导航", "跨 Agent 键盘打开历史后退（保留前进栈）", json!({"type":"agent_command","adapter":"navigation","command":"back"})),
                ("navigate-forward", "前进到下一个打开目标", "导航", "跨 Agent 键盘打开历史前进", json!({"type":"agent_command","adapter":"navigation","command":"forward"})),
                ("session", "切换会话", "DSH", "适配器未验证 · 不执行", json!({"type":"focus_session","adapter":"dsh","session":"unselected"})),
                ("skill", "Skill 引用", "Skill", "适配器未验证 · 不执行", json!({"type":"skill_reference","adapter":"unverified","skill":"unselected"})),
                ("app", "打开应用", "应用", "本地应用意图 · 宿主执行未接入", json!({"type":"open_app","bundle_id":"com.apple.TextEdit"})),
                ("shell-command", "命令动作", "命令", "默认关闭 · /bin/sh · 10 秒上限", json!({"type":"shell_command","command":"printf command-marker","working_directory":"/tmp"})),
                ("local-multi", "Multi 动作", "Multi", "本地四分支 · 不执行 · 固件范围未知", json!({"type":"local_multi","multi":{"format_version":1,"term_ms":250,"tap":null,"double_tap":null,"hold":null,"tap_hold":null}})),
                ("local-macro", "普通宏", "普通宏", "自有本地序列 · 已验证键名可宿主执行", json!({"type":"local_macro","macro_sequence":{"format_version":1,"events":[{"type":"press","key":"a"},{"type":"release","key":"a"}]}})),
                ("device-key", "设备普通按键", "设备按键", "来源明确的普通键意图 · 尚未应用", json!({"type":"device_key","token":"KC_B"})),
                ("slot-open-0", "四应用槽位 1 · AG00", "四应用总控", "直跳或长按绑定第 1 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:0"})),
                ("slot-open-1", "四应用槽位 2 · AG01", "四应用总控", "直跳或长按绑定第 2 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:1"})),
                ("slot-open-2", "四应用槽位 3 · AG02", "四应用总控", "直跳或长按绑定第 3 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:2"})),
                ("slot-open-3", "四应用槽位 4 · AG03", "四应用总控", "直跳或长按绑定第 4 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:3"})),
                ("slot-open-4", "四应用槽位 5 · AG04", "四应用总控", "直跳或长按绑定第 5 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:4"})),
                ("slot-open-5", "四应用槽位 6 · AG05", "四应用总控", "直跳或长按绑定第 6 个跨应用活跃会话槽位", json!({"type":"agent_command","adapter":"four-app","command":"slot-open:5"})),
                ("four-app-attention", "四应用全局待办跳转", "四应用总控", "一键切到 Antigravity / DSH 中最高优先级待关注会话", json!({"type":"agent_command","adapter":"four-app","command":"four-app-attention"})),
                ("agent-approve", "审批通过 · Approve", "四应用总控", "批准当前或最高优先级待决交互请求", json!({"type":"agent_command","adapter":"host","command":"approve"})),
                ("agent-deny", "审批拒绝 · Deny", "四应用总控", "拒绝当前或最高优先级待决交互请求", json!({"type":"agent_command","adapter":"host","command":"deny"})),
                ("agent-new-or-stop", "新建或停止会话 · New/Stop", "四应用总控", "运行中则停止当前生成，空闲或冷启动则新建会话", json!({"type":"agent_command","adapter":"host","command":"new-or-stop"})),
                ("agent-stop", "停止当前生成 · Stop", "四应用总控", "立即中止当前会话生成流", json!({"type":"agent_command","adapter":"host","command":"stop"})),
                ("next-workspace", "下一工作区 · Next Workspace", "四应用总控", "切换到下一个活跃工作区会话", json!({"type":"agent_command","adapter":"four-app","command":"next-workspace"})),
                ("previous-workspace", "上一工作区 · Previous Workspace", "四应用总控", "切换到上一个活跃工作区会话", json!({"type":"agent_command","adapter":"four-app","command":"previous-workspace"})),
                ("ag-live-voice", "Antigravity · Gemini Live 实时语音", "Agent", "启动或结束 Antigravity Live 实时语音对话并确认状态", json!({"type":"agent_command","adapter":"antigravity","command":"live-voice"})),
                ("ag-prev-conversation", "Antigravity · 上一会话（侧栏轮转）", "Agent", "在左侧栏会话列表中向上切换一条会话（Alt+Up）", json!({"type":"agent_command","adapter":"antigravity","command":"prev-conversation"})),
                ("ag-next-conversation", "Antigravity · 下一会话（侧栏轮转）", "Agent", "在左侧栏会话列表中向下切换一条会话（Alt+Down）", json!({"type":"agent_command","adapter":"antigravity","command":"next-conversation"})),
                ("ag-project", "Antigravity · 选项目 / 新建项目", "Agent", "切换侧栏项目或打开新项目目录（Cmd+;）", json!({"type":"agent_command","adapter":"antigravity","command":"project"})),
                ("ag-sidebar-scroll-up", "侧栏上一会话", "Agent", "在 Antigravity 左侧对话导航栏向上切换并滚动对话", json!({"type":"agent_command","adapter":"antigravity","command":"sidebar-scroll-up"})),
                ("ag-sidebar-scroll-down", "侧栏下一会话", "Agent", "在 Antigravity 左侧对话导航栏向下切换并滚动对话", json!({"type":"agent_command","adapter":"antigravity","command":"sidebar-scroll-down"})),
                ("ag-prev-project", "切换到上一项目", "Agent", "在左侧项目列表中向上切换一个项目", json!({"type":"agent_command","adapter":"antigravity","command":"prev-project"})),
                ("ag-next-project", "切换到下一项目", "Agent", "在左侧项目列表中向下切换一个项目", json!({"type":"agent_command","adapter":"antigravity","command":"next-project"})),
                ("ag-cycle-working-prev", "上一个 Working 会话", "Agent", "轮询切换到上一个 Working 运行中的会话（::）", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-working-prev"})),
                ("ag-cycle-working-next", "下一个 Working 会话", "Agent", "轮询切换到下一个 Working 运行中的会话（::）", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-working-next"})),
                ("ag-cycle-completed-prev", "上一个蓝点已完成会话", "Agent", "轮询切换到上一个蓝点已完事待看的会话（🔵）", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-completed-prev"})),
                ("ag-cycle-completed-next", "下一个蓝点已完成会话", "Agent", "轮询切换到下一个蓝点已完事待看的会话（🔵）", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-completed-next"})),
                ("ag-cycle-attention-prev", "上一个 Working 或蓝点会话", "Agent", "轮询切换到上一个 Working 运行中或蓝点已完成的会话", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-attention-prev"})),
                ("ag-cycle-attention-next", "下一个 Working 或蓝点会话", "Agent", "轮询切换到下一个 Working 运行中或蓝点已完成的会话", json!({"type":"agent_command","adapter":"antigravity","command":"cycle-attention-next"})),
                ("ag-new-conversation-in-project", "在项目中新建会话", "Agent", "在当前或最近项目中新建会话（New Conversation in Project）", json!({"type":"agent_command","adapter":"antigravity","command":"new-conversation-in-project"})),
                ("ag-focus-input", "聚焦当前输入框", "Agent", "激活 Antigravity 并聚焦当前对话输入框（Cmd+L）", json!({"type":"agent_command","adapter":"antigravity","command":"focus-input"})),
                ("ag-browser", "Antigravity · 打开内置浏览器", "Agent", "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）", json!({"type":"agent_command","adapter":"antigravity","command":"browser"})),
                ("ag-split-right", "Antigravity · 快速向右分栏", "Agent", "将当前会话向右分栏（Cmd+D）", json!({"type":"agent_command","adapter":"antigravity","command":"split-right"})),
                ("ag-side-question", "Antigravity · 打开 Side Question", "Agent", "打开 Antigravity Side Question 侧栏提问并聚焦输入框", json!({"type":"agent_command","adapter":"antigravity","command":"side-question"})),
                ("ag-open-side-panel", "Antigravity · 打开右边栏", "Agent", "展开 Antigravity 右侧边栏（若已展开则保持不变）", json!({"type":"agent_command","adapter":"antigravity","command":"open-side-panel"})),
                ("ag-close-side-panel", "Antigravity · 关闭右边栏", "Agent", "收起 Antigravity 右侧边栏（若已收起则保持不变）", json!({"type":"agent_command","adapter":"antigravity","command":"close-side-panel"})),
                ("ag-sidebar-group-by-status", "Antigravity · 侧栏按状态分组", "Agent", "将 Antigravity 左侧会话栏切换为按状态分组（Group By → Status）", json!({"type":"agent_command","adapter":"antigravity","command":"sidebar-group-by-status"})),
                ("ag-sidebar-group-by-project", "Antigravity · 侧栏按项目分组", "Agent", "将 Antigravity 左侧会话栏切换为按项目分组（Group By → Project）", json!({"type":"agent_command","adapter":"antigravity","command":"sidebar-group-by-project"})),
                ("ag-archive-conversation", "归档当前会话", "Agent", "归档 Antigravity 当前打开的会话", json!({"type":"agent_command","adapter":"antigravity","command":"archive-conversation"})),
                ("ag-copy-conversation-id", "复制当前会话 ID", "Agent", "复制 Antigravity 当前打开会话的 ID 到剪贴板", json!({"type":"agent_command","adapter":"antigravity","command":"copy-conversation-id"})),
                ("codex-scroll-up", "Codex · 向上滚动对话", "Agent", "向上滚动 Codex 当前对话内容（不抢占窗口焦点）", json!({"type":"agent_command","adapter":"codex","command":"scroll-up"})),
                ("codex-scroll-down", "Codex · 向下滚动对话", "Agent", "向下滚动 Codex 当前对话内容（不抢占窗口焦点）", json!({"type":"agent_command","adapter":"codex","command":"scroll-down"})),
                ("codex-scroll-to-bottom", "Codex · 跳到底部并聚焦输入", "Agent", "跳回 Codex 对话底部（存在 Scroll to bottom 按钮时优先点击，否则发送向下滚动）", json!({"type":"agent_command","adapter":"codex","command":"scroll-to-bottom"})),
                ("codex-effort-down", "Codex · 降低推理档位", "Agent", "后台打开 Codex 推理档位浮层并向左降低一档，停手约 1.5 秒自动收起", json!({"type":"agent_command","adapter":"codex","command":"effort-down"})),
                ("codex-effort-up", "Codex · 提高推理档位", "Agent", "后台打开 Codex 推理档位浮层并向右提高一档，停手约 1.5 秒自动收起", json!({"type":"agent_command","adapter":"codex","command":"effort-up"})),
                ("codex-toggle-fast-mode", "Codex · 切换 Fast 模式", "Agent", "后台打开 Codex 推理浮层并切换 Fast / Standard 响应速度", json!({"type":"agent_command","adapter":"codex","command":"toggle-fast-mode"})),
                ("codex-side-chat", "Codex · 打开 Side Chat", "Agent", "打开 Codex Side Chat 侧栏（Option+Cmd+S）", json!({"type":"agent_command","adapter":"codex","command":"side-chat"})),
                ("codex-new-tab", "Codex · 新建标签页", "Agent", "在当前窗口新建标签页（Cmd+T）", json!({"type":"agent_command","adapter":"codex","command":"new-tab"})),
                ("codex-copy-deeplink", "复制当前会话 Deeplink", "Agent", "复制 Codex 当前打开会话的 Deeplink 到剪贴板（不抢焦点）", json!({"type":"agent_command","adapter":"codex","command":"copy-deeplink"})),
                ("codex-focus-input", "Codex · 聚焦当前输入框", "Agent", "激活 Codex 并聚焦当前对话输入框", json!({"type":"agent_command","adapter":"codex","command":"focus-input"})),
                ("host-insert-codex-deeplink", "插入 Codex 当前会话链接", "Agent", "后台读取 Codex 当前会话 Deeplink 并直接粘贴到当前光标处（不切窗口、不回车）", json!({"type":"agent_command","adapter":"host","command":"insert-codex-deeplink"})),
                ("codex-sidebar-activity-view", "Codex · 侧栏活动视图", "Agent", "将 Codex 左侧会话栏切换为活动视图，筛选运行中、未读与待回复会话（Option+Cmd+U）", json!({"type":"agent_command","adapter":"codex","command":"sidebar-activity-view"})),
                ("codex-sidebar-project-view", "Codex · 侧栏项目视图", "Agent", "退出 Codex 活动视图并回到按项目组织的常规侧栏（若已在项目视图则保持不变）", json!({"type":"agent_command","adapter":"codex","command":"sidebar-project-view"})),
                ("codex-open-side-panel", "Codex · 打开右边栏", "Agent", "展开 Codex 右侧面板或标签页分屏（若已展开则保持不变）", json!({"type":"agent_command","adapter":"codex","command":"open-side-panel"})),
                ("codex-close-side-panel", "Codex · 关闭右边栏", "Agent", "收起 Codex 右侧面板或标签页分屏（若已收起则保持不变）", json!({"type":"agent_command","adapter":"codex","command":"close-side-panel"})),
                ("host-mouse-move-up", "鼠标指针上移", "鼠标控制", "按当前速度档位向上移动系统鼠标指针（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-move:up"})),
                ("host-mouse-move-down", "鼠标指针下移", "鼠标控制", "按当前速度档位向下移动系统鼠标指针（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-move:down"})),
                ("host-mouse-move-left", "鼠标指针左移", "鼠标控制", "按当前速度档位向左移动系统鼠标指针（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-move:left"})),
                ("host-mouse-move-right", "鼠标指针右移", "鼠标控制", "按当前速度档位向右移动系统鼠标指针（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-move:right"})),
                ("host-mouse-click-left", "鼠标左键点击", "鼠标控制", "在当前光标位置发送左键按下与抬起（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-click:left"})),
                ("host-mouse-click-right", "鼠标右键点击", "鼠标控制", "在当前光标位置发送右键按下与抬起（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-click:right"})),
                ("host-mouse-click-middle", "鼠标中键点击", "鼠标控制", "在当前光标位置发送中键按下与抬起（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-click:middle"})),
                ("host-mouse-scroll-up", "鼠标滚轮向上", "鼠标控制", "在当前光标处垂直向上滚动（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-scroll:up"})),
                ("host-mouse-scroll-down", "鼠标滚轮向下", "鼠标控制", "在当前光标处垂直向下滚动（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-scroll:down"})),
                ("host-mouse-scroll-left", "鼠标滚轮向左", "鼠标控制", "在当前光标处水平向左滚动（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-scroll:left"})),
                ("host-mouse-scroll-right", "鼠标滚轮向右", "鼠标控制", "在当前光标处水平向右滚动（CGEvent）", json!({"type":"agent_command","adapter":"host","command":"mouse-scroll:right"})),
                ("host-mouse-speed-0", "鼠标速度档位 0 · 精细", "鼠标控制", "切换鼠标移动与滚轮精细低速档（8px / 2行）", json!({"type":"agent_command","adapter":"host","command":"mouse-speed:0"})),
                ("host-mouse-speed-1", "鼠标速度档位 1 · 标准", "鼠标控制", "切换鼠标移动与滚轮标准中速档（22px / 4行）", json!({"type":"agent_command","adapter":"host","command":"mouse-speed:1"})),
                ("host-mouse-speed-2", "鼠标速度档位 2 · 快速", "鼠标控制", "切换鼠标移动与滚轮快速高速档（52px / 9行）", json!({"type":"agent_command","adapter":"host","command":"mouse-speed:2"})),
                ("host-mouse-speed-cycle", "循环切换鼠标速度档位", "鼠标控制", "在精细(0)、标准(1)、快速(2) 之间循环切换鼠标速度档位", json!({"type":"agent_command","adapter":"host","command":"mouse-speed:cycle"})),
                ("device-ms-btn1", "板载鼠标左键 · MS_BTN1", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标左键硬件令牌", json!({"type":"device_key","token":"MS_BTN1"})),
                ("device-ms-btn2", "板载鼠标右键 · MS_BTN2", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标右键硬件令牌", json!({"type":"device_key","token":"MS_BTN2"})),
                ("device-ms-btn3", "板载鼠标中键 · MS_BTN3", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标中键硬件令牌", json!({"type":"device_key","token":"MS_BTN3"})),
                ("device-ms-btn4", "板载鼠标按键 4 · MS_BTN4", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标后退侧键硬件令牌", json!({"type":"device_key","token":"MS_BTN4"})),
                ("device-ms-btn5", "板载鼠标按键 5 · MS_BTN5", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标前进侧键硬件令牌", json!({"type":"device_key","token":"MS_BTN5"})),
                ("device-ms-btn6", "板载鼠标按键 6 · MS_BTN6", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 6 硬件令牌", json!({"type":"device_key","token":"MS_BTN6"})),
                ("device-ms-btn7", "板载鼠标按键 7 · MS_BTN7", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 7 硬件令牌", json!({"type":"device_key","token":"MS_BTN7"})),
                ("device-ms-btn8", "板载鼠标按键 8 · MS_BTN8", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 8 硬件令牌", json!({"type":"device_key","token":"MS_BTN8"})),
                ("device-ms-up", "板载鼠标上移 · MS_UP", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标指针上移硬件令牌", json!({"type":"device_key","token":"MS_UP"})),
                ("device-ms-down", "板载鼠标下移 · MS_DOWN", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标指针下移硬件令牌", json!({"type":"device_key","token":"MS_DOWN"})),
                ("device-ms-left", "板载鼠标左移 · MS_LEFT", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标指针左移硬件令牌", json!({"type":"device_key","token":"MS_LEFT"})),
                ("device-ms-rght", "板载鼠标右移 · MS_RGHT", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标指针右移硬件令牌", json!({"type":"device_key","token":"MS_RGHT"})),
                ("device-ms-whlu", "板载滚轮向上 · MS_WHLU", "设备按键", "固件 0.7.0-rc.16+ 原生板载垂直滚轮向上硬件令牌", json!({"type":"device_key","token":"MS_WHLU"})),
                ("device-ms-whld", "板载滚轮向下 · MS_WHLD", "设备按键", "固件 0.7.0-rc.16+ 原生板载垂直滚轮向下硬件令牌", json!({"type":"device_key","token":"MS_WHLD"})),
                ("device-ms-whll", "板载滚轮向左 · MS_WHLL", "设备按键", "固件 0.7.0-rc.16+ 原生板载水平滚轮向左硬件令牌", json!({"type":"device_key","token":"MS_WHLL"})),
                ("device-ms-whlr", "板载滚轮向右 · MS_WHLR", "设备按键", "固件 0.7.0-rc.16+ 原生板载水平滚轮向右硬件令牌", json!({"type":"device_key","token":"MS_WHLR"})),
                ("device-ms-acl0", "板载鼠标速度档 0 · MS_ACL0", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标低速加速档硬件令牌", json!({"type":"device_key","token":"MS_ACL0"})),
                ("device-ms-acl1", "板载鼠标速度档 1 · MS_ACL1", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标中速加速档硬件令牌", json!({"type":"device_key","token":"MS_ACL1"})),
                ("device-ms-acl2", "板载鼠标速度档 2 · MS_ACL2", "设备按键", "固件 0.7.0-rc.16+ 原生板载鼠标高速加速档硬件令牌", json!({"type":"device_key","token":"MS_ACL2"})),
                ("device-cs-toggle", "板载速查切换 · KI_CS_TOGGLE", "设备按键", "固件 0.6.3+ 原生板载按键速查切换触发器（经 Vendor 通知唤醒）", json!({"type":"device_key","token":"KI_CS_TOGGLE"})),
                ("device-cs-show-tmp", "板载速查按住显示 · KI_CS_SHOW_TMP", "设备按键", "固件 0.6.3+ 原生按住显示 / 松开隐藏按键速查浮窗触发器", json!({"type":"device_key","token":"KI_CS_SHOW_TMP"})),
                ("device-cs-show", "板载速查显示 · KI_CS_SHOW", "设备按键", "固件 0.6.3+ 原生显式打开桌面按键速查浮窗触发器", json!({"type":"device_key","token":"KI_CS_SHOW"})),
                ("device-cs-hide", "板载速查隐藏 · KI_CS_HIDE", "设备按键", "固件 0.6.3+ 原生显式隐藏桌面按键速查浮窗触发器", json!({"type":"device_key","token":"KI_CS_HIDE"})),
            ]
            .into_iter()
            .map(|(id, name, category, detail, payload)| Action {
                id: id.into(),
                name: name.into(),
                category: category.into(),
                detail: detail.into(),
                payload,
            })
            .collect()
        })
        .clone()
}

#[derive(Clone, Serialize)]
pub struct Draft {
    pub config: DeviceConfig,
    pub edits: BTreeMap<String, Action>,
    pub revision: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub read_only: bool,
    pub loaded_format: u32,
    pub document_id: String,
    pub structure_changes: Vec<String>,
    #[serde(skip)]
    pub document: crate::document::LocalDocumentV2,
    #[serde(skip)]
    undo: Vec<crate::document::EditableState>,
    #[serde(skip)]
    redo: Vec<crate::document::EditableState>,
}
impl Default for Draft {
    fn default() -> Self {
        Self::new(crate::demo().expect("valid fixture")).unwrap()
    }
}
impl Draft {
    /// Apply a multi-step edit with one undo entry. Discard the staged draft on error.
    pub(crate) fn edit_as_one<T>(
        &mut self,
        edit: impl FnOnce(&mut Self, &Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut staged = self.clone();
        let result = edit(&mut staged, self)?;
        self.mutate(|doc| {
            doc.editable = staged.document.editable;
            Ok(result)
        })
    }

    pub fn profile(&self, id: &str) -> Option<&crate::document::ProfileNode> {
        self.document.editable.graph.profiles.get(id)
    }

    pub fn ordered_profiles(
        &self,
    ) -> impl Iterator<Item = (&String, &crate::document::ProfileNode)> {
        self.document
            .editable
            .graph
            .profile_order
            .iter()
            .filter_map(|id| self.profile(id).map(|profile| (id, profile)))
    }

    pub fn layer(&self, id: &str) -> Option<&crate::document::LayerNode> {
        self.document.editable.graph.layers.get(id)
    }

    pub fn is_protected_layer(&self, id: &str) -> bool {
        self.document.is_protected_oai_layer(id)
    }

    pub(crate) fn action(&self, id: &str) -> Option<&Action> {
        self.document.editable.graph.actions.get(id)
    }

    pub(crate) fn document_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(&self.document).map_err(|e| e.to_string())
    }

    pub(crate) fn block_edits(&mut self) {
        self.read_only = true;
    }

    pub(crate) fn into_saved_v2(mut self) -> Self {
        self.loaded_format = 2;
        self
    }

    pub fn new(config: DeviceConfig) -> Result<Self, String> {
        let doc = crate::document::LocalDocumentV2::from_config(&config, None, "synthetic-local")?;
        Self::from_document(doc, 2, false)
    }
    pub fn from_document(
        document: crate::document::LocalDocumentV2,
        loaded_format: u32,
        read_only: bool,
    ) -> Result<Self, String> {
        let (config, edits) = document.view()?;
        Ok(Self {
            structure_changes: document.structure_changes(),
            revision: document.revision,
            document_id: document.document_id.clone(),
            config,
            edits,
            can_undo: false,
            can_redo: false,
            read_only,
            loaded_format,
            document,
            undo: vec![],
            redo: vec![],
        })
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        use sha2::{Digest, Sha256};
        if bytes.len() > crate::schema::LIMIT {
            return Err("本地文档超过大小上限；原文件保留".into());
        }
        let raw: Value = serde_json::from_slice(bytes).map_err(|_| "本地文档损坏；原文件保留")?;
        match raw["schema_version"].as_u64() {
            Some(1) => {
                let legacy = LegacyDocumentV1::from_bytes(bytes)?;
                let doc = crate::document::LocalDocumentV2::from_legacy(
                    &legacy,
                    Some(format!("{:x}", Sha256::digest(bytes))),
                )?;
                Self::from_document(doc, 1, legacy.read_only)
            }
            Some(2) => {
                let doc: crate::document::LocalDocumentV2 = serde_json::from_value(raw.clone())
                    .map_err(|_| "本地文档结构不合法；原文件保留")?;
                doc.validate()?;
                let read_only = serde_json::to_value(&doc).map_err(|e| e.to_string())? != raw
                    || !doc.actions_known();
                Self::from_document(doc, 2, read_only)
            }
            _ => Err("本地文档版本不支持；原文件保留".into()),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.document.validate()
    }
    pub fn mutate<T>(
        &mut self,
        edit: impl FnOnce(&mut crate::document::LocalDocumentV2) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.read_only {
            return Err("文档含未知动作或字段，仅可浏览；原文件保留".into());
        }
        let mut next = self.document.clone();
        let result = edit(&mut next)?;
        next.validate()?;
        if next.editable == self.document.editable {
            return Ok(result);
        }
        next.revision = self.revision.checked_add(1).ok_or("文档修订号已达上限")?;
        let (config, edits) = next.view()?;
        self.undo.push(self.document.editable.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.document = next;
        self.config = config;
        self.edits = edits;
        self.refresh();
        Ok(result)
    }
    fn refresh(&mut self) {
        self.structure_changes = self.document.structure_changes();
        self.revision = self.document.revision;
        self.can_undo = !self.undo.is_empty();
        self.can_redo = !self.redo.is_empty();
    }
    pub fn create_profile(&mut self, name: &str) -> Result<String, String> {
        self.mutate(|d| d.create_profile(name))
    }
    pub fn create_layer(&mut self, pid: &str, name: &str) -> Result<String, String> {
        self.mutate(|d| d.create_layer(pid, name))
    }
    pub fn create_protected_oai_layer(&mut self, pid: &str, name: &str) -> Result<String, String> {
        self.mutate(|d| d.create_protected_oai_layer(pid, name))
    }
    pub fn merge_keys_across_layers(
        &mut self,
        pid: &str,
        primary_slot: u32,
        secondary_slot: u32,
        action: Option<Action>,
    ) -> Result<Vec<String>, String> {
        self.mutate(|d| d.merge_keys_across_layers(pid, primary_slot, secondary_slot, action))
    }
    pub fn duplicate_profile(&mut self, pid: &str, name: &str) -> Result<String, String> {
        self.mutate(|d| d.duplicate_profile(pid, name))
    }
    pub fn duplicate_layer(&mut self, pid: &str, lid: &str, name: &str) -> Result<String, String> {
        self.mutate(|d| d.duplicate_layer(pid, lid, name))
    }
    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<(), String> {
        self.mutate(|d| d.rename_profile(id, name))
    }
    pub fn rename_layer(&mut self, id: &str, name: &str) -> Result<(), String> {
        self.mutate(|d| d.rename_layer(id, name))
    }
    pub fn move_profile(&mut self, id: &str, index: usize) -> Result<(), String> {
        self.mutate(|d| d.move_profile(id, index))
    }
    pub fn move_layer(&mut self, pid: &str, id: &str, index: usize) -> Result<(), String> {
        self.mutate(|d| d.move_layer(pid, id, index))
    }
    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        self.mutate(|d| d.delete_profile(id))
    }
    pub fn delete_layer(&mut self, pid: &str, id: &str) -> Result<(), String> {
        self.mutate(|d| d.delete_layer(pid, id))
    }
    pub fn assign(
        &mut self,
        profile: &Value,
        layer: &Value,
        slot: u32,
        action: Action,
    ) -> Result<(), String> {
        action.validate()?;
        let pid = profile.as_str().ok_or("配置必须是本地 UUID")?;
        let lid = layer.as_str().ok_or("层必须是本地 UUID")?;
        self.mutate(|d| {
            let p = d.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
            if !p.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if d.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
            }
            let l = d.editable.graph.layers.get_mut(lid).ok_or("层不存在")?;
            let binding = l
                .controls
                .values_mut()
                .find(|b| b.logical_control == format!("logical-{slot}"))
                .ok_or("控件不存在")?;
            if binding
                .action_id
                .as_ref()
                .and_then(|id| d.editable.graph.actions.get(id))
                == Some(&action)
            {
                return Ok(());
            }
            let old = binding.action_id.replace(crate::document::new_id());
            d.editable
                .graph
                .actions
                .insert(binding.action_id.clone().unwrap(), action);
            if let Some(old) = old {
                if !d.editable.graph.actions.get(&old).is_some_and(|a| {
                    crate::schema::actions::is_local_macro(a)
                        || crate::schema::actions::is_local_multi(a)
                }) && crate::document::parent_references(d, &old).is_empty()
                    && !d.layer_references_action(&old)
                {
                    d.editable.graph.actions.remove(&old);
                    d.editable.source_refs.remove(&old);
                }
            }
            Ok(())
        })
    }
    pub fn unassign(&mut self, profile: &Value, layer: &Value, slot: u32) -> Result<(), String> {
        let pid = profile.as_str().ok_or("配置必须是本地 UUID")?;
        let lid = layer.as_str().ok_or("层必须是本地 UUID")?;
        self.mutate(|d| {
            let p = d.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
            if !p.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if d.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
            }
            let l = d.editable.graph.layers.get_mut(lid).ok_or("层不存在")?;
            let binding = l
                .controls
                .values_mut()
                .find(|b| b.logical_control == format!("logical-{slot}"))
                .ok_or("控件不存在")?;
            binding.original = serde_json::json!("Empty");
            if let Some(old) = binding.action_id.take() {
                if !d.editable.graph.actions.get(&old).is_some_and(|a| {
                    crate::schema::actions::is_local_macro(a)
                        || crate::schema::actions::is_local_multi(a)
                }) && crate::document::parent_references(d, &old).is_empty()
                    && !d.layer_references_action(&old)
                {
                    d.editable.graph.actions.remove(&old);
                    d.editable.source_refs.remove(&old);
                }
            }
            Ok(())
        })
    }
    pub fn assign_encoder_hold(
        &mut self,
        profile: &Value,
        layer: &Value,
        action: Action,
    ) -> Result<(), String> {
        action.validate()?;
        let pid = profile.as_str().ok_or("配置必须是本地 UUID")?;
        let lid = layer.as_str().ok_or("层必须是本地 UUID")?;
        self.mutate(|d| {
            let p = d.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
            if !p.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if d.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
            }
            let current_hold_matches = d
                .editable
                .graph
                .layers
                .get(lid)
                .ok_or("层不存在")?
                .control_settings
                .as_ref()
                .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                .and_then(|id| d.editable.graph.actions.get(id))
                == Some(&action);
            if current_hold_matches {
                return Ok(());
            }
            let new_aid = crate::document::new_id();
            d.editable.graph.actions.insert(new_aid.clone(), action);
            let l = d.editable.graph.layers.get_mut(lid).ok_or("层不存在")?;
            let old = if let Some(cs) = &mut l.control_settings {
                cs.encoder_hold_action_id.replace(new_aid)
            } else {
                let sector_count = l
                    .controls
                    .values()
                    .filter(|b| {
                        b.logical_control
                            .strip_prefix("logical-")
                            .and_then(|s| s.parse::<u32>().ok())
                            .is_some_and(|n| n >= 16)
                    })
                    .count() as u32;
                l.control_settings = Some(crate::control_settings::ControlSettings {
                    joystick_mode: "source".into(),
                    active_sectors: sector_count.min(crate::control_settings::LOCAL_SECTOR_LIMIT),
                    encoder_hold_action_id: Some(new_aid),
                });
                None
            };
            if let Some(old) = old {
                if !d.editable.graph.actions.get(&old).is_some_and(|a| {
                    crate::schema::actions::is_local_macro(a)
                        || crate::schema::actions::is_local_multi(a)
                }) && crate::document::parent_references(d, &old).is_empty()
                    && !d.layer_references_action(&old)
                {
                    d.editable.graph.actions.remove(&old);
                    d.editable.source_refs.remove(&old);
                }
            }
            Ok(())
        })
    }
    pub fn unassign_encoder_hold(&mut self, profile: &Value, layer: &Value) -> Result<(), String> {
        let pid = profile.as_str().ok_or("配置必须是本地 UUID")?;
        let lid = layer.as_str().ok_or("层必须是本地 UUID")?;
        self.mutate(|d| {
            let p = d.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
            if !p.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if d.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
            }
            let l = d.editable.graph.layers.get_mut(lid).ok_or("层不存在")?;
            let old = l
                .control_settings
                .as_mut()
                .and_then(|cs| cs.encoder_hold_action_id.take());
            if let Some(old) = old {
                if !d.editable.graph.actions.get(&old).is_some_and(|a| {
                    crate::schema::actions::is_local_macro(a)
                        || crate::schema::actions::is_local_multi(a)
                }) && crate::document::parent_references(d, &old).is_empty()
                    && !d.layer_references_action(&old)
                {
                    d.editable.graph.actions.remove(&old);
                    d.editable.source_refs.remove(&old);
                }
            }
            Ok(())
        })
    }
    pub fn bind_existing_encoder_hold_action(
        &mut self,
        profile_id: &str,
        layer_id: &str,
        action_id: Option<&str>,
    ) -> Result<(), String> {
        self.mutate(|d| {
            if !d
                .editable
                .graph
                .profiles
                .get(profile_id)
                .is_some_and(|p| p.layer_order.iter().any(|id| id == layer_id))
            {
                return Err("层不属于配置".into());
            }
            if d.is_protected_oai_layer(layer_id) {
                return Err("受保护宿主层（原生 OAI）不支持绑定动作".into());
            }
            if let Some(id) = action_id {
                d.editable
                    .graph
                    .actions
                    .get(id)
                    .ok_or("动作引用不存在")?
                    .validate()?;
            }
            let l = d
                .editable
                .graph
                .layers
                .get_mut(layer_id)
                .ok_or("层不存在")?;
            let old = if let Some(cs) = &mut l.control_settings {
                std::mem::replace(&mut cs.encoder_hold_action_id, action_id.map(str::to_owned))
            } else if let Some(id) = action_id {
                let sector_count = l
                    .controls
                    .values()
                    .filter(|b| {
                        b.logical_control
                            .strip_prefix("logical-")
                            .and_then(|s| s.parse::<u32>().ok())
                            .is_some_and(|n| n >= 16)
                    })
                    .count() as u32;
                l.control_settings = Some(crate::control_settings::ControlSettings {
                    joystick_mode: "source".into(),
                    active_sectors: sector_count.min(crate::control_settings::LOCAL_SECTOR_LIMIT),
                    encoder_hold_action_id: Some(id.to_owned()),
                });
                None
            } else {
                None
            };
            if let Some(old) = old {
                if !d.editable.graph.actions.get(&old).is_some_and(|a| {
                    crate::schema::actions::is_local_macro(a)
                        || crate::schema::actions::is_local_multi(a)
                }) && crate::document::parent_references(d, &old).is_empty()
                    && !d.layer_references_action(&old)
                {
                    d.editable.graph.actions.remove(&old);
                    d.editable.source_refs.remove(&old);
                }
            }
            Ok(())
        })
    }
    pub fn bind_existing_action(
        &mut self,
        profile_id: &str,
        layer_id: &str,
        binding_id: &str,
        action_id: Option<&str>,
    ) -> Result<(), String> {
        self.mutate(|d| {
            if !d
                .editable
                .graph
                .profiles
                .get(profile_id)
                .is_some_and(|p| p.layer_order.iter().any(|id| id == layer_id))
            {
                return Err("层不属于配置".into());
            }
            if d.is_protected_oai_layer(layer_id) {
                return Err("受保护宿主层（原生 OAI）不支持绑定动作".into());
            }
            let graph = &mut d.editable.graph;
            if let Some(id) = action_id {
                graph.actions.get(id).ok_or("动作引用不存在")?.validate()?;
            }
            let binding = graph
                .layers
                .get_mut(layer_id)
                .ok_or("层不存在")?
                .controls
                .get_mut(binding_id)
                .ok_or("控件不属于层")?;
            binding.action_id = action_id.map(str::to_owned);
            Ok(())
        })
    }
    pub fn undo(&mut self, redo: bool) -> Result<(), String> {
        if self.read_only {
            return Err("文档仅可浏览".into());
        }
        let stack = if redo { &self.redo } else { &self.undo };
        let Some(state) = stack.last().cloned() else {
            return Ok(());
        };
        let mut next = self.document.clone();
        next.editable = state;
        next.revision = self.revision.checked_add(1).ok_or("文档修订号已达上限")?;
        next.validate()?;
        let (config, edits) = next.view()?;
        if redo {
            self.redo.pop();
            self.undo.push(self.document.editable.clone());
        } else {
            self.undo.pop();
            self.redo.push(self.document.editable.clone());
        }
        self.document = next;
        self.config = config;
        self.edits = edits;
        self.refresh();
        Ok(())
    }
}
