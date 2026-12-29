pub(super) fn localize_action_detail_en(zh_detail: &str) -> String {
    if let Some(en) = super::lookup(ACTION_DETAIL_EN_TABLE, zh_detail) {
        return en.to_string();
    }
    if let Some(target) = zh_detail.strip_prefix("自定义录制快捷键 · 目标 ") {
        return format!("Custom recorded shortcut · Target {target}");
    }
    zh_detail.to_string()
}

const ACTION_DETAIL_EN_TABLE: &[(&str, &str)] = &[
    (
        "需要前台编辑器 · 仅草稿",
        "Requires frontmost editor · Draft only",
    ),
    (
        "默认仅粘贴不回车（no_newline） · 自动暂存恢复剪贴板",
        "Pastes without Enter (no_newline) · Preserves clipboard",
    ),
    (
        "显式配置下先停听写、聚焦目标输入区、暂存剪贴板粘贴后再回车",
        "Stops dictation first, focuses input, pastes via staged clipboard, then submits",
    ),
    (
        "先停活跃听写再聚焦输入区回车提交",
        "Stops active dictation first, focuses input, then presses Enter",
    ),
    (
        "若听写激活则先停并确认停止，再聚焦目标输入区回车提交",
        "Stops active dictation if running, focuses target input, then submits",
    ),
    (
        "若听写激活则先停并确认停止，再聚焦输入区回车提交",
        "Stops active dictation if running, focuses input, then presses Enter",
    ),
    (
        "若听写激活则先停并确认停止，再聚焦输入区按 Cmd+Enter 提交",
        "Stops active dictation if running, focuses input, then presses Cmd+Enter",
    ),
    (
        "若听写激活则先停并确认停止，再聚焦输入区提交",
        "Stops active dictation if running, focuses input, then submits",
    ),
    (
        "合成 Apple Magic Keyboard 专属 🌐 Fn (0x3F flagsChanged) · 支持点按与长按语音输入",
        "Synthesizes Apple 🌐 Fn (0x3F flagsChanged) · Tap or hold for dictation",
    ),
    (
        "2U 宽键按住说话，松开自动停止听写",
        "Hold 2U wide key to talk, release to stop dictation",
    ),
    (
        "2U 宽键按住启动听写（Record Audio / Ctrl+M），松开自动停止",
        "Hold 2U wide key to dictate (Record Audio / Ctrl+M), release to stop",
    ),
    (
        "按住启动听写（Record Audio / Ctrl+M），松开自动停止",
        "Hold to start dictation (Record Audio / Ctrl+M), release to stop",
    ),
    (
        "按一次开始听写，再按一次停止",
        "Press once to start dictation, press again to stop",
    ),
    (
        "按一次开始语音输入，再按一次停止听写",
        "Press once to start voice input, press again to stop dictation",
    ),
    (
        "发起或挂断 Grok Bot 语音聊天（原生控件）",
        "Starts or hangs up Grok Bot voice chat (native control)",
    ),
    (
        "听写激活时直触发送（自动停录并转写后提交），空闲时提交当前输入",
        "Presses Send directly while dictating (stops, transcribes, and submits), or submits current input when idle",
    ),
    (
        "启动或结束 Antigravity Live 实时语音对话并确认状态",
        "Starts or stops Antigravity Gemini Live voice and verifies state",
    ),
    (
        "启动语音聊天（Ctrl+Shift+V），需应用提供语音功能",
        "Starts voice chat (Ctrl+Shift+V) when supported by target app",
    ),
    (
        "目标应用的原生控件；未提供时明确提示",
        "Uses target app native control; reports clearly when unavailable",
    ),
    (
        "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
        "Scrolls chat and focuses input natively without stealing unrelated window focus",
    ),
    (
        "跨 Agent 键盘打开历史后退（保留前进栈）",
        "Navigates back in cross-agent history (preserving forward stack)",
    ),
    (
        "跨 Agent 键盘打开历史前进",
        "Navigates forward in cross-agent history",
    ),
    (
        "自有本地序列 · 已验证键名可宿主执行",
        "Local macro sequence · Verified keys execute on macOS host",
    ),
    (
        "本地四分支 · 不执行 · 固件范围未知",
        "Local 4-branch Multi · Draft only · Firmware scope unverified",
    ),
    (
        "来源明确的普通键意图 · 尚未应用",
        "Onboard key token intent · Pending device apply",
    ),
    (
        "默认关闭 · /bin/sh · 10 秒上限",
        "Disabled by default · /bin/sh · 10s timeout",
    ),
    (
        "本地应用意图 · 宿主执行未接入",
        "Local app intent · Host execution not wired",
    ),
    ("适配器未验证 · 不执行", "Unverified adapter · Not executed"),
    (
        "仅保存文本，不执行",
        "Saves reference text only; not executed",
    ),
    ("仅保存网址，不打开", "Saves URL only; does not open"),
    (
        "激活 Antigravity 并聚焦当前对话输入框（Cmd+L）",
        "Activates Antigravity and focuses chat input (Cmd+L)",
    ),
    (
        "打开当前目标 Agent 的子智能体（Subagent）选择弹层，支持旋钮上下选择并短按打开",
        "Opens target agent Subagent picker; turn dial to select and tap to open",
    ),
    (
        "展开 Antigravity 右侧边栏（若已展开则保持不变）",
        "Opens the Antigravity right side panel (no-op if already open)",
    ),
    (
        "收起 Antigravity 右侧边栏（若已收起则保持不变）",
        "Closes the Antigravity right side panel (no-op if already closed)",
    ),
    (
        "切换并回读对应状态的 Antigravity 会话",
        "Switches to and verifies the Antigravity session in this status slot",
    ),
    (
        "在当前项目中新建对话（Cmd+N）",
        "Creates a new conversation in current project (Cmd+N)",
    ),
    ("打开侧栏对应会话", "Opens the corresponding session in the sidebar"),
    ("确认后归档当前会话并切换相邻会话", "Archives the session after confirmation and selects an adjacent session"),
    ("打开或聚焦 Cursor 内置浏览器", "Opens or focuses the Cursor browser"),
    ("在当前 Agent 下打开 Side Chat", "Opens a side chat for the current agent"),
    ("在当前项目打开新会话输入框", "Opens a new agent composer in the current project"),
    ("按住启动听写，松手转写", "Hold to record, release to transcribe"),
    ("确认转写完成后发送当前输入", "Sends the current input after transcription completes"),
    ("在模型选择器中向上移动", "Moves up in the model picker"),
    ("在模型选择器中向下移动", "Moves down in the model picker"),
    ("打开 Agents Window 会话搜索", "Opens the Agents Window session search"),
    ("切换并滚动至侧栏上一会话", "Selects and reveals the previous sidebar session"),
    ("切换并滚动至侧栏下一会话", "Selects and reveals the next sidebar session"),
    ("展开右侧 Apps 面板", "Opens the right Apps panel"),
    ("收起右侧 Apps 面板", "Closes the right Apps panel"),
    (
        "在当前或最近项目中新建会话（New Conversation in Project）",
        "Creates a new conversation in current or recent project",
    ),
    (
        "在当前窗口新建标签页（Cmd+T）",
        "Opens a new tab in current window (Cmd+T)",
    ),
    (
        "打开 Codex Side Chat 侧栏（Option+Cmd+S）",
        "Opens Codex Side Chat pane (Option+Cmd+S)",
    ),
    ("新建聊天（Cmd+N）", "Starts a new chat (Cmd+N)"),
    (
        "切换侧栏项目或打开新项目目录（Cmd+;）",
        "Switches project or opens project folder (Cmd+;)",
    ),
    (
        "打开模型与思考档位选择器（Cmd+/ 或原生控件）",
        "Opens model and thinking effort picker (Cmd+/ or native control)",
    ),
    (
        "打开当前目标 Agent 的会话搜索面板（Cmd+K）并进入旋钮上下选择会话",
        "Opens target Agent search panel (Cmd+K) for dial conversation selection",
    ),
    (
        "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话",
        "Opens target Agent model picker for dial selection and effort tuning",
    ),
    (
        "在已打开的模型选择弹层中向上移动高亮项（直接向窗口投递按键，不重聚焦输入框）",
        "Moves selection up in open model picker without refocusing input",
    ),
    (
        "在已打开的模型选择弹层中向下移动高亮项（直接向窗口投递按键，不重聚焦输入框）",
        "Moves selection down in open model picker without refocusing input",
    ),
    (
        "若模型选择弹层未开则直接原位展开，并向上移动高亮项（不抢占输入框焦点）",
        "Opens model picker in place if closed and moves selection up without stealing input focus",
    ),
    (
        "若模型选择弹层未开则直接原位展开，并向下移动高亮项（不抢占输入框焦点）",
        "Opens model picker in place if closed and moves selection down without stealing input focus",
    ),
    (
        "在已打开的模型选择弹层中向左返回模型列表或调低模型推理力度档位",
        "Returns to model list or lowers reasoning effort in model picker",
    ),
    (
        "在已打开的模型选择弹层中向右展开子菜单或调高模型推理力度档位",
        "Expands submenu or raises reasoning effort in model picker",
    ),
    (
        "在已打开的模型选择弹层中回车确认当前高亮项（直接向窗口投递按键，不重聚焦输入框）",
        "Confirms highlighted item in open model picker",
    ),
    (
        "切换底部终端面板（Cmd+J 或原生控件）",
        "Toggles bottom terminal panel (Cmd+J or native control)",
    ),
    (
        "显示或隐藏终端（Ctrl+`）",
        "Shows or hides terminal (Ctrl+`)",
    ),
    (
        "将当前会话向右分栏（Cmd+D）",
        "Splits current session to the right (Cmd+D)",
    ),
    (
        "打开 Antigravity Side Question 侧栏提问并聚焦输入框",
        "Open Antigravity Side Question and focus its composer",
    ),
    (
        "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）",
        "Toggles built-in browser and preview panel (Cmd+Shift+B or native)",
    ),
    (
        "切换内置浏览器与工作区布局（Cmd+Shift+B）",
        "Cycles built-in browser and workspace layout (Cmd+Shift+B)",
    ),
    (
        "轮换完整视图、分屏与隐藏标签页（Cmd+Shift+B）",
        "Cycles full view, split view, and hidden tabs (Cmd+Shift+B)",
    ),
    (
        "打开会话搜索面板（Search Conversations / Cmd+K）",
        "Opens conversation search (Cmd+K)",
    ),
    (
        "平滑向上滚动当前对话消息区",
        "Smoothly scrolls current conversation up",
    ),
    (
        "平滑向下滚动当前对话消息区",
        "Smoothly scrolls current conversation down",
    ),
    (
        "一键跳回当前对话流最底部",
        "Jumps to the bottom of the current conversation",
    ),
    (
        "向上滚动 Codex 当前对话内容（不抢占窗口焦点）",
        "Scrolls Codex conversation up without stealing window focus",
    ),
    (
        "向下滚动 Codex 当前对话内容（不抢占窗口焦点）",
        "Scrolls Codex conversation down without stealing window focus",
    ),
    (
        "跳回 Codex 对话底部（存在 Scroll to bottom 按钮时优先点击，否则发送向下滚动）",
        "Jumps to bottom of Codex chat",
    ),
    (
        "后台打开 Codex 推理档位浮层并向左降低一档，停手约 1.5 秒自动收起",
        "Lowers Codex reasoning effort by one step",
    ),
    (
        "后台打开 Codex 推理档位浮层并向右提高一档，停手约 1.5 秒自动收起",
        "Raises Codex reasoning effort by one step",
    ),
    (
        "后台打开 Codex 推理浮层并切换 Fast / Standard 响应速度",
        "Toggles Codex Fast / Standard response mode",
    ),
    (
        "切换并回读对应状态的 Codex 会话",
        "Switches to matching Codex session",
    ),
    (
        "轮询切换到上一个蓝点已完事待看的会话（🔵）",
        "Cycles to previous unread completed session (🔵)",
    ),
    (
        "轮询切换到下一个蓝点已完事待看的会话（🔵）",
        "Cycles to next unread completed session (🔵)",
    ),
    (
        "轮询切换到上一个 Working 运行中的会话（::）",
        "Cycles to previous working session (::)",
    ),
    (
        "轮询切换到下一个 Working 运行中的会话（::）",
        "Cycles to next working session (::)",
    ),
    (
        "轮询切换到上一个 Working 运行中或蓝点已完成的会话",
        "Cycles to previous working or unread completed session",
    ),
    (
        "轮询切换到下一个 Working 运行中或蓝点已完成的会话",
        "Cycles to next working or unread completed session",
    ),
    (
        "在左侧栏会话列表中向上切换一条会话（Alt+Up）",
        "Selects previous conversation in sidebar (Alt+Up)",
    ),
    (
        "在左侧栏会话列表中向下切换一条会话（Alt+Down）",
        "Selects next conversation in sidebar (Alt+Down)",
    ),
    (
        "在左侧项目列表中向上切换一个项目",
        "Switches to previous project in sidebar",
    ),
    (
        "在左侧项目列表中向下切换一个项目",
        "Switches to next project in sidebar",
    ),
    (
        "在左侧项目与会话栏向上滚动并切换项目",
        "Scrolls up in project and session sidebar",
    ),
    (
        "在左侧项目与会话栏向下滚动并切换项目",
        "Scrolls down in project and session sidebar",
    ),
    (
        "归档 Antigravity 当前打开的会话",
        "Archives the active Antigravity conversation",
    ),
    (
        "复制 Antigravity 当前打开会话的 ID 到剪贴板",
        "Copies the active Antigravity conversation ID to the clipboard",
    ),
    (
        "复制 Codex 当前打开会话的 Deeplink 到剪贴板（不抢焦点）",
        "Copies the active Codex thread deeplink to the clipboard without stealing focus",
    ),
    (
        "激活 Codex 并聚焦当前对话输入框",
        "Activates Codex and focuses the active chat composer",
    ),
    (
        "后台读取 Codex 当前会话 Deeplink 并直接粘贴到当前光标处（不切窗口、不回车）",
        "Reads the active Codex thread deeplink in the background and pastes it at the cursor without switching windows or pressing Enter",
    ),
    (
        "在 Antigravity 左侧对话导航栏向上切换并滚动对话",
        "Steps to and scrolls to the previous conversation in the Antigravity left sidebar",
    ),
    (
        "在 Antigravity 左侧对话导航栏向下切换并滚动对话",
        "Steps to and scrolls to the next conversation in the Antigravity left sidebar",
    ),
    (
        "将 Antigravity 左侧会话栏切换为按状态分组（Group By → Status）",
        "Switches the Antigravity left sidebar to Group By → Status",
    ),
    (
        "将 Antigravity 左侧会话栏切换为按项目分组（Group By → Project）",
        "Switches the Antigravity left sidebar to Group By → Project",
    ),
    (
        "将 Codex 左侧会话栏切换为活动视图，筛选运行中、未读与待回复会话（Option+Cmd+U）",
        "Switches the Codex left sidebar to Activity view for active, unread, and awaiting-response chats (Option+Cmd+U)",
    ),
    (
        "退出 Codex 活动视图并回到按项目组织的常规侧栏（若已在项目视图则保持不变）",
        "Turns off Codex Activity view and returns to the project sidebar (no-op if already in project view)",
    ),
    (
        "展开 Codex 右侧面板或标签页分屏（若已展开则保持不变）",
        "Expands the Codex right panel or split tabs (no-op if already open)",
    ),
    (
        "收起 Codex 右侧面板或标签页分屏（若已收起则保持不变）",
        "Collapses the Codex right panel or split tabs (no-op if already closed)",
    ),
    (
        "切换到上一个活跃工作区会话",
        "Switches to previous active workspace",
    ),
    (
        "切换到下一个活跃工作区会话",
        "Switches to next active workspace",
    ),
    (
        "一键切到最高优先级待关注会话",
        "Jumps to highest-priority session needing attention",
    ),
    (
        "一键切到 Antigravity / DSH 中最高优先级待关注会话",
        "Jumps to highest-priority session needing attention",
    ),
    (
        "直跳或长按绑定第 1 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 1",
    ),
    (
        "直跳或长按绑定第 2 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 2",
    ),
    (
        "直跳或长按绑定第 3 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 3",
    ),
    (
        "直跳或长按绑定第 4 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 4",
    ),
    (
        "直跳或长按绑定第 5 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 5",
    ),
    (
        "直跳或长按绑定第 6 个跨应用活跃会话槽位",
        "Jumps to or pins cross-app session slot 6",
    ),
    ("同意执行当前工具调用", "Approves current tool execution"),
    (
        "批准当前或最高优先级待决交互请求",
        "Approves current or top-priority pending request",
    ),
    (
        "拒绝当前或最高优先级待决交互请求",
        "Declines current or top-priority pending request",
    ),
    (
        "立即中止当前会话生成流",
        "Immediately stops active generation",
    ),
    (
        "运行中则停止当前生成，空闲或冷启动则新建会话",
        "Stops generation if running, or starts a new session when idle",
    ),
    (
        "按当前速度档位向上移动系统鼠标指针（CGEvent）",
        "Moves macOS cursor up at current speed preset (CGEvent)",
    ),
    (
        "按当前速度档位向下移动系统鼠标指针（CGEvent）",
        "Moves macOS cursor down at current speed preset (CGEvent)",
    ),
    (
        "按当前速度档位向左移动系统鼠标指针（CGEvent）",
        "Moves macOS cursor left at current speed preset (CGEvent)",
    ),
    (
        "按当前速度档位向右移动系统鼠标指针（CGEvent）",
        "Moves macOS cursor right at current speed preset (CGEvent)",
    ),
    (
        "在当前光标位置发送左键按下与抬起（CGEvent）",
        "Clicks left mouse button at cursor (CGEvent)",
    ),
    (
        "在当前光标位置发送右键按下与抬起（CGEvent）",
        "Clicks right mouse button at cursor (CGEvent)",
    ),
    (
        "在当前光标位置发送中键按下与抬起（CGEvent）",
        "Clicks middle mouse button at cursor (CGEvent)",
    ),
    (
        "在当前光标处垂直向上滚动（CGEvent）",
        "Scrolls vertically up at cursor (CGEvent)",
    ),
    (
        "在当前光标处垂直向下滚动（CGEvent）",
        "Scrolls vertically down at cursor (CGEvent)",
    ),
    (
        "在当前光标处水平向左滚动（CGEvent）",
        "Scrolls horizontally left at cursor (CGEvent)",
    ),
    (
        "在当前光标处水平向右滚动（CGEvent）",
        "Scrolls horizontally right at cursor (CGEvent)",
    ),
    (
        "切换鼠标移动与滚轮精细低速档（8px / 2行）",
        "Switches host mouse/wheel to Precision speed (8px / 2 lines)",
    ),
    (
        "切换鼠标移动与滚轮标准中速档（22px / 4行）",
        "Switches host mouse/wheel to Standard speed (22px / 4 lines)",
    ),
    (
        "切换鼠标移动与滚轮快速高速档（52px / 9行）",
        "Switches host mouse/wheel to Fast speed (52px / 9 lines)",
    ),
    (
        "在精细(0)、标准(1)、快速(2) 之间循环切换鼠标速度档位",
        "Cycles host mouse speed between Precision (0), Standard (1), and Fast (2)",
    ),
    (
        "固件 0.6.3+ 原生板载按键速查切换触发器（经 Vendor 通知唤醒）",
        "Firmware 0.6.3+ onboard Cheat Sheet toggle token",
    ),
    (
        "固件 0.6.3+ 原生按住显示 / 松开隐藏按键速查浮窗触发器",
        "Firmware 0.6.3+ onboard hold-to-show Cheat Sheet token",
    ),
    (
        "固件 0.6.3+ 原生显式打开桌面按键速查浮窗触发器",
        "Firmware 0.6.3+ onboard show Cheat Sheet token",
    ),
    (
        "固件 0.6.3+ 原生显式隐藏桌面按键速查浮窗触发器",
        "Firmware 0.6.3+ onboard hide Cheat Sheet token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标指针上移硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse cursor up token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标指针下移硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse cursor down token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标指针左移硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse cursor left token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标指针右移硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse cursor right token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标左键硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard left mouse button token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标右键硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard right mouse button token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标中键硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard middle mouse button token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标后退侧键硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse button 4 (Back) token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标前进侧键硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse button 5 (Forward) token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 6 硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse button 6 token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 7 硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse button 7 token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标扩展键 8 硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard mouse button 8 token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载垂直滚轮向上硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard vertical wheel up token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载垂直滚轮向下硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard vertical wheel down token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载水平滚轮向左硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard horizontal wheel left token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载水平滚轮向右硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard horizontal wheel right token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标低速加速档硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard low mouse acceleration token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标中速加速档硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard medium mouse acceleration token",
    ),
    (
        "固件 0.7.0-rc.16+ 原生板载鼠标高速加速档硬件令牌",
        "Firmware 0.7.0-rc.16+ onboard high mouse acceleration token",
    ),
    (
        "请检查边界条件与回归测试",
        "Check boundary conditions and regression tests",
    ),
    (
        "请先给出分阶段实施与验证计划",
        "Provide a phased implementation and verification plan",
    ),
    (
        "请运行 check 并验证当前改动",
        "Run check and verify current changes",
    ),
    (
        "请在不改变外部行为的前提下简化当前实现",
        "Simplify current implementation without changing external behavior",
    ),
    (
        "请保持公共接口不变并重构此模块",
        "Refactor this module while preserving its public interface",
    ),
    (
        "请定位根因并给出最小修复方案",
        "Identify the root cause and propose a minimal fix",
    ),
    (
        "请补充覆盖异常分支的单元测试",
        "Add unit tests covering error branches",
    ),
    (
        "请说明这段代码的状态流转与边界条件",
        "Explain state transitions and boundary conditions of this code",
    ),
    (
        "请检查当前变更，优先报告可复现的问题。",
        "Review current changes and prioritize reproducible issues.",
    ),
];
