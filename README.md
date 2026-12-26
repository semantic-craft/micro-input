# Micro Input

[简体中文](#简体中文) · [English](#english) · [下载 v0.15.4](https://github.com/semantic-craft/micro-input/releases/download/v0.15.4/Micro-Input-v0.15.4-macos-arm64.zip) · [发行说明](docs/releases/v0.15.4.md) · [24 秒演示短片](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-landing-zh.mp4) · 仓库发布说明

[![Micro Input v0.12.0 演示短片](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-readme-preview.webp)](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-landing-zh.mp4)

## 简体中文

面向 macOS 开发者的独立 AI Coding 工作台与 **Work Louder Creator Micro 2** 原生配置器。哪怕手头没有 Creator Micro 2，仓库里已经跑通的本机 **Antigravity** 状态解析与低延迟辅助功能控制链依然与硬件协议完全解耦，可以直接帮你为自己桌面上的 QMK 或 VIA 键盘、Stream Deck、Loupedeck、多键鼠标、语音脚踏板或 DIY 控制器开发 Antigravity 联动功能，同时也能不接硬件直接运行软件查看与直达会话；而接上 Creator Micro 2 后，它则一站取代官方 `Input.app` 与固定插件，覆盖通用键位映射、安全固件升级、Antigravity 深度控制与可自定义 Codex 交互。

Micro Input 采用纯 Rust 内核、极简 C-ABI 边界与原生 SwiftUI 和 AppKit 薄壳架构，已通过 Apple 公证的安装版完整包体为 23 MB（发布压缩包 9.9 MB），遵循 [Semantic Craft No-Claude License 1.0（禁止 Claude / Anthropic）](LICENSE)。它不依赖 Electron，不在未确认硬件状态时静默改写设备 Flash，也不在文档中隐瞒尚未验证的固件能力。

### 安装与更新

安装包适用于 Apple 芯片 Mac，要求 macOS 14 或更新版本。解压后将 Micro Input 拖入「应用程序」。已安装的用户可在 Micro Input 菜单中选择「检查更新…」。

### 谁能用上 Micro Input

- **想给自己现有外设开发 Antigravity 联动的玩家与开发者。** 你不需要购买 Creator Micro 2。市面上大多数桌面外设、宏键盘、LCD 按键盒、旋钮控制台或脚踏板只缺一个可靠的 Antigravity 本地状态与窗口定位入口；本仓已具备经实测收敛的 `GetAllCascadeTrajectories` 摘要轮询、主会话过滤规则、`/c/<id>` 零弹窗直达与辅助功能极速聚焦方案，可直接用作你开发自有外设插件、灯效同步或驱动桥的参考与底层基石。
- **不插任何小键盘、纯在 macOS 上使用的 AI 编码用户。** 不连接 USB 外设也能打开工作台与菜单栏面板，通过本地解析直接观察 Antigravity 与 Codex 会话的待审批琥珀金提示、未读报错珊瑚红提示与未读完成海洋蓝点，点击面板槽位直达对应对话窗口，并用「试运行此动作」触发快捷粘贴与桌面自动化命令。
- **需要替代 `Input.app` 与重塑 Codex 的 Creator Micro 2 使用者。** 插上 `303A:8298` 设备即可在 macOS 脱离跨平台客户端完成 281 项硬件键码映射、更新官方最新固件 `0.7.0-rc.16`、启用 Antigravity 物理工作流并打破原厂 Codex 插件的固定动作限制。

### 不插键盘也能用于自有外设开发的本机 Antigravity 解析方案

本仓虽然只内置 Creator Micro 2 的 USB HID 设备通信实现，但本机对 Antigravity 的状态抓取、会话识别与辅助功能执行全部收敛在纯 Rust 模块中，与键盘硬件层完全解耦。即使没有 Creator Micro 2，你也可以直接移植或参考以下四段实机验证过的逻辑，为你手头任何外设的按键、按键屏幕、RGB 指示灯、旋钮或脚踏板开发专属的 Antigravity 控制链路。

- **本机 Daemon 发现与 `Connect` 接口摘要读取，适合驱动外设屏幕与状态灯。** [antigravity_daemon.rs](crates/mi-core/src/store/antigravity_daemon.rs) 中的 `find_freshest_antigravity_hub` 扫描 `~/.gemini/antigravity/daemon` 下最新修改的 `hub_*.json`，读取 `httpPort`、`httpsPort` 与 `csrfToken`，随后在 `poll_antigravity_daemon_candidates_with_frontmost` 向本地 `127.0.0.1` 端点 `POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories` 携带 `Connect-Protocol-Version: 1` 与 `x-codeium-csrf-token` 拉取 `trajectorySummaries`，全程零读取 `transcriptPath` 对话正文或用户凭据，外部设备软件可直接借此点亮键盘 RGB 或更新 LCD 键帽标题。
- **精确剔除噪音条目的主会话分类与子代理待审批冒泡，避免外设灯光误报。** `classify_antigravity_trajectory_summaries` 对齐前端会话列表口径，自动排除 `archived`、`antigravity.isSubagent`、`parentConversationId`、`subagentSpec`、`isBattleModeFork`、`nestingDepth` 大于 0、`hideFromConversationList` 以及 `SIDE_QUESTION` 和 `COMMIT_MESSAGE_GENERATION` 任务，同时将活跃子代理的 `waitingSteps` 向上归集到顶层主会话，使待审批提示稳定落在可直达的主会话槽位。
- **基于 `AXDocument` 与侧栏 `AXLink` 的零弹窗直达，适合映射外设单键切换会话。** [session_navigation.rs](crates/mi-macos/src/session_navigation.rs) 解析窗口文档地址 `https://127.0.0.1` 下 `/c/<id>` 与 `project` 查询参数以确认前台当前打开的会话并消除未读提示；[native_ax.rs](crates/mi-macos/src/native_ax.rs) 通过 `ObservationPurpose::Sessions` 匹配侧栏 `AXLink` 并原地展开折叠项目组完成跳转，避免脚本常见「先弹搜索框再关闭」造成的画面闪烁。
- **有界辅助功能树校验与语音控件直触，降低自定义快捷键和脚踏板延迟。** `validate_control_membership` 以 `MAX_NODES = 16384` 与 `MAX_DEPTH = 48` 限制遍历边界并用定向 `AXChildren` 路径复验取代多轮全树扫描，配合 [native_ax.rs](crates/mi-macos/src/native_ax.rs) 中的属性批读与路径校验优化把聚焦耗时降低 39.7%；Gemini Live 语音则直接对 Start 与 End Voice 按钮发送 `AXPress`，方便外部宏键或语音脚踏稳定开关语音。

### 对 Creator Micro 2 使用者的意义

Creator Micro 2 配备 13 个机械开关、1 个旋钮与 1 个摇杆共 20 个物理控制位，但官方 `Input.app` 作为通用跨平台客户端体积偏高，切换方案容易触发硬件写入，也缺乏面向并行编码的工具链集成；许多使用者的桌面小键盘因此长期闲置成几颗静态复制粘贴键。

Micro Input 一方面在 macOS 上完整接管日常配置、通用快捷键映射与官方固件升级，另一方面把这块左手边的小键盘改造成可按工作流定制的**独立物理控制台**。

- **接管日常按键配置与最新固件更新，不必再依赖 Electron 版官方软件。** 支持 281 项设备硬件键码、系统快捷键与苹果专属 `Fn` 语音键录制、本地宏、文本指令安全粘贴、桌面鼠标控制及直连键盘原生 `lights.preview` 的两区实时灯效预览，并可直接下载、校验并安全刷入含 `0.7.0-rc.16` 在内的官方最新固件，解锁板载硬件鼠标与无写 Flash 切层。
- **从盲按快捷键变成只报待办、不造噪音的余光收件箱。** 顶部机械键按「运行静默、待办亮灯」原则指示后台会话，进行中的推理默认保持熄灯零干扰，已完成未读仅点亮对应单键常亮海洋蓝，仅当主会话或子代理卡在待审批输入或出现未读报错时才呼吸琥珀金或珊瑚红并联动底部氛围光（`sa: true`），单键直达或前台检视即刻核销熄灯。
- **突破原生插件限制，按个人习惯重塑 Codex 与多 Agent 手感。** 针对 **Antigravity** 打磨全套物理键位与零弹窗直达链路，同时接管并扩展固定死的官方 **Codex** 插件，允许自由重绑所有 20 个控制位，并与 **Deepseek Harness**、**Rex** 及「其他软件」共用同一套稳健路由。

#### 专为 Antigravity 优化的物理工作流

- **开箱即用的 Antigravity 全键位映射。** 顶部 6 键（`AG00–AG05`）对应按行动优先级排序的会话槽位与响应驱动逐键状态灯；下排 7 键（`AG06–AG12`）预置为 Gemini Live 实时语音、复制当前会话 ID、受控 AX 直达内置浏览器（自动展开侧栏、清理旧搜索词并剪除访客 `WebContentsView` 噪音节点）、打开 Side Question、在项目中新建会话、按住说话与先停听写再发送消息；右上角摇杆采用四向扇区（上划侧栏按状态分组、下划侧栏按项目分组、左划打开右边栏、右划关闭右边栏）。
- **物理键帽按待响应优先级点亮真实状态。** 顶部状态键按行动优先级排序主会话（待回应与异常优先于未读完成与运行中），默认保持进行中会话安静熄灯，将未读完成会话点亮为沉稳常亮海洋蓝（`solid`），并在会话或子代理需要审批输入、后台日志检出自动重试/超 60 秒无进展、接口报错（如 `429` 配额受限）或守护进程断连时以琥珀金或珊瑚红呼吸灯同步点亮环境底光（`sa: true`）；界面槽位与键帽悬浮提示会展示具体原因，前台打开对应 `/c/<cid>` 会话后自动核销熄灯。
- **围绕语音与选模型重构的硬件操控。** 直接旋转旋钮即可在 Antigravity 内原位展开并切换模型与推理档位，按下或长按旋钮直接搜索会话（`Cmd+K`），无需先聚焦输入框或抬手点选菜单。底行中键合并为 2U 宽键后适合连续口述代码需求，并由底层防抖确保松开最后一侧微动才停录，也可随时拆回两颗 1U 按键分别承担新建会话与按住说话。
- **跟手且零侵入的辅助功能执行。** 所有 Antigravity 集成均基于可观测界面与辅助功能实现，不向宿主应用打 `.patch` 补丁，并在 Antigravity 2.31.0 下把 release 构建聚焦输入框中位耗时压至 284.3 ms，让单键切换窗口和输入几乎感受不到等待。

#### 超越内置插件的可自定义 Codex 交互

- **解放官方插件写死的 20 个控制位，与 Antigravity 双层独立亮灯共存。** 出厂固件内置 Codex 布局将顶部 `KV_OAI_AG00` 至 `AG05`、底部 `KV_OAI_ACT06` 至 `ACT12` 与旋钮摇杆绑定为原厂插件固定动作，日常缺少高频编码与模型操控入口，且多窗口并存时难以稳定命中焦点。Micro Input 独占 USB Vendor 接口并用可编辑本机方案 `Codex · Micro Input` 接管全部 20 个控制位；顶部 6 键（六层第 1 层 `AG00–AG05`）开箱独立呈现 Codex 待审批、未读报错与未读完成会话并支持一键直达，自动识别多项目窗口侧栏审批徽标与子代理状态上卷，与第 2 层 Antigravity（`AG06–AG11`）实时共存且互不抢占槽位。
- **补齐原厂插件缺少的实用编码动作。** 默认下排七键直接提供实时语音、复制当前会话链接（Deeplink）、打开 Side Chat（`Option+Cmd+S`）、切换内置浏览器与工作区布局 `Cmd+Shift+B`、在当前项目新建对话 `Cmd+N`、点击听写以及停听写提交；所有多窗口场景自动锁定当前焦点 Codex 窗口，避免误操作切到背景项目。
- **模型、推理力度、滚动与短语指令随心组合。** 右上角摇杆默认采用与 Antigravity 一致的四向扇区（上划切换侧栏活动视图、下划切回侧栏项目视图、左划打开右边栏、右划关闭右边栏）；此外还可在工作台为 Codex 单独绑定推理档位递增与递减、切换 Fast 与 Standard 速度模式、不抢窗口焦点的对话上下滚动与一键跳到底部、直接旋转旋钮原位切模型与按下旋钮搜会话，或是将「点击听写」改回「按住说话」、把单键映射成不破坏原剪贴板的 `Continue`、`Test`、`Review`、`Commit`、`Summary` 与自定义工程短语粘贴或显式提交，也能混搭通用 Mac 快捷键与跨应用审批和停止按键。

#### 在 macOS 覆盖通用按键配置与最新固件升级

- **一站式覆盖 macOS 日常键位与多媒体控制需求。** 工作台动作库开放 281 项硬件原生 `DEVICE_KEY_TOKENS`，包括标准键盘、修饰键、功能键、`KI_CS_*` 速查触发器与 19 项硬件鼠标令牌，搭配内联快捷键录制、Apple 专属 `Fn` 口述触发、本地宏按下松开与延时序列、应用与网址打开、两区背光和底光预览控制，以及支持 `Continue` 等快捷指令与 15 项 CoreGraphics 宿主指针和四向滚轮的「其他软件」通用方案。面向 macOS 的日常键位配置不再需要再切回跨平台客户端，同时如实把 BLE 与其他未实测设备留在 `crates/mi-proto/`。
- **内置官方最新固件下载与实机可验证更新流程。** 直接对接 Work Louder 官方 [cm-v2-fw-releases](https://github.com/worklouder/cm-v2-fw-releases/releases) 仓库的稳定版与预发布版通道，在 Creator Micro 2 实机上已验证 `0.6.3` 同版本重刷与向 `0.7.0-rc.16` 跨版本升级。更新后自动枚举原生 HID 鼠标与滚轮接口并完整保留 `nvs` 与 `fs` 分区中的六层板载配置，同时在工作台解锁硬件鼠标预设与不写 Flash 切层能力。

### 为什么重新做一套客户端

除了补足通用键位工具在多 Agent 场景上的短板，项目从一开始确立了三条工程边界。

- **原生链路与最小接口。** 协议分帧、配置模型、本地文档、设备会话与 macOS 宿主执行全部收拢在 Rust 内核。本地 Unix socket 服务端与客户端传输统一由 `mi-ipc` 管理。`crates/mi-ffi` 通过 11 个 `extern "C"` 导出函数驱动原生长驻 SwiftUI 和 AppKit 界面，并通过同包内置的 `Contents/Helpers/mi` 提供统一 CLI 与 4 工具 stdio MCP 接口。
- **把未知和边界写到台面上。** 未穷尽的固件行为和待实机验证项全部登记在 `crates/mi-proto/`。`scripts/check-boundaries.py` 在每次检查时强制核验洁净室与路径卫生检查、crate 隔离、11 符号 `ffi_guard` C-ABI 边界、无生产 TCP 监听、无 `lsappinfo` 子进程派生、无 `< 1s` 高频 Swift `Timer` 与集中式 `AccessibilityID` 等静态架构门禁，同时合成 QA 证据显式标注硬件项 `NOT_RUN`，绝不冒充实体按键通过。
- **宁可拒绝写入，绝不静默毁坏配置。** 设备读取、本地草稿、基线快照与真实写入严格分离。本地私有配置与恢复备份经 `private_fs` 以 `O_NOFOLLOW` 文件描述符核验属主与 `0700`/`0600` 权限，配置应用和固件刷写前必须保存完整原字节备份与 `fsync` 操作记录，写入后逐字节读回核对一致才标记完成。

### 结合同类项目的工程取舍

Micro Input 针对每个关键子系统吸收了同类开源项目的成熟结构，同时补齐它们在桌面小键盘与 AI 工具控制场景下的缺口。

| 参考项目 | 吸收的设计 | Micro Input 的实现与改进 |
| --- | --- | --- |
| [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) | 纯 Rust 跨平台内核加薄 C-ABI 与原生宿主壳 | 退役早期桥接层与重型界面方案，业务逻辑留在 Rust，Swift 只负责单色界面投影与菜单栏生命周期 |
| [Red Badger Crux](https://github.com/redbadger/crux) | 状态变更、外部副作用与界面投影分离 | SwiftUI `CoreStore` 使用 `@Observable` 与 12 个按相等性比对的细粒度域属性；`mi_core_dispatch_json` 在 `projection_generation` 不变时直接返回空指针，避免冗余 JSON 序列化与全树刷新 |
| [Karabiner-Elements](https://karabiner-elements.pqrs.org/) | 事件拦截与活动动作所有者解耦 | 通过 `to.send_user_command` 与独立接收器接管受管层输入；按下触发的听写或按键即使在切层或规则退役后，仍沿原目标身份完成释放与清理 |
| [Kanata `keyberon`](https://github.com/jtroo/kanata) | 显式单调时间推进与有界事件队列 | 由消费边界传入 `Instant`，为硬件输入设置容量预算与 `InputStreamGap` 缺口隔离；队列积压不阻塞断连信号，丢包区间不猜测松键 |
| [Paseo `mattt/paseo-creator-micro`](https://github.com/mattt/paseo-creator-micro) | 输入消费、状态轮询与灯光刷新各自独立 | 保留独立执行线程，但拒绝盲发全局快捷键；每次 Agent 操作都绑定精确的窗口与辅助功能控件身份 |
| [Hammerspoon AX](https://www.hammerspoon.org/docs/hs.axuielement.html) 与 [`agent-desktop`](https://github.com/vercel-labs/agent-desktop) | 按需批读辅助功能属性与写后回读 | 批读 `AXLink.AXURL`、`AXButton.AXExpanded` 与 `AXStaticText.AXValue`，并用定向 `AXChildren` 路径复验取代 4 轮重复全树扫描，在 Antigravity 2.31.0 中将 `focus_agent_input` 中位耗时从 483.7 ms 降至 291.7 ms，release 构建从 486.9 ms 降至 284.3 ms，降幅 39.7%（实现见 `crates/mi-macos/src/native_ax.rs`） |
| [Lagrange](https://github.com/varungupta3009/Lagrange) | 工作区与会话摘要交叉索引 | 对照工作区 URI 与项目 ID 过滤会话列表，全程零读取用户对话正文与认证凭据 |
| [`openai/apps-sdk-ui`](https://github.com/openai/apps-sdk-ui) 与 [`shadcn/ui`](https://github.com/shadcn-ui/ui) | 单色中性视觉层级 | 通过 `app/MicroInput/Sources/MicroInputUI/UITheme.swift` 的单色设计令牌收敛控件样式，避免系统亮蓝按钮与杂乱迷你控件，色彩仅用于真实设备状态、会话进度点与背光预览 |

### 发挥 Work Louder Creator Micro 2 的硬件性能

很多桌面配置工具把小键盘简化成一排普通快捷键。Micro Input 通过 macOS 独占 Vendor HID 接口连接 `303A:8298` 设备，使用 64 字节编号报告 `0x06` 与通道 `0x02` 配合 Karabiner 去重，把机械轴、旋钮、摇杆、底排微动与状态灯的物理特性发挥到实用状态。

- **旋钮的多手势与模型选择器。** 除常规按键映射外，`encoder_model_picker.rs` 实现了完整的多阶段手势状态机。在桌面 Agent 方案下，直接左右旋转旋钮即可不抢输入框焦点原位展开模型列表并切换模型，随后水平轻扫鼠标或左右拨动摇杆调节推理力度，短按旋钮确认选择；无活跃弹层时无论短按或长按旋钮均统一打开会话搜索（`Cmd+K`）并进入旋钮选会话；按住旋钮同时旋转触发快速滚动，闲置 12 秒自动退出。工作台内建 6 套旋钮与摇杆组合预设，覆盖模型选择、Working 与未读会话轮询、双滚轮、对话滚动、推理档位和硬件鼠标模式。
- **摇杆按层混合运行。** 在软件模式中，摇杆驱动不抢焦点的 8 向极坐标「轮盘菜单」，必须先回中再拨动选区，支持旋钮按下确认或摇杆回弹确认，慢速回中则取消。升级至官方 `0.7.0-rc.16` 预发布固件后，六层方案按层分配硬件摇杆模式：`Codex`（第 1 层）与 `Deepseek Harness`（第 3 层）默认采用原生高响应 `MOUSE` 模式（支持 `Precise`、`Slow`、`Standard`、`Fast` 四档预设、13 项 `mouse.config` 曲线参数、默认 `0.15` 防漂移死区调校与脱机 `MS_*` 鼠标键码），而 `Antigravity`（第 2 层）默认保持四向 `RADIAL` 扇区用于切换左侧栏分组（按状态/按项目）与右边栏开关。
- **底排双微动自由切换 1U+1U 与 2U 宽键。** 针对底行左中两个微动开关 `AG10` 与 `AG11`，主机偏好支持随时在拆成两个 1U 按键与合并为 2U 宽键之间切换。合并模式下，`encoder_dispatch.rs` 的 `PressedSwitches` 位掩码与 `mi-session/src/input.rs` 中 `PressState.wide_switches` 集合分别对双微动去重，直到最后一个微动松开才结束按住手势，避免并排开关触发微差导致的误松手。
- **六层双源共存、响应驱动逐键状态灯与实时硬件灯光预览。** 第 1 层（`AG00–AG05` Codex）与第 2 层（`AG06–AG11` Antigravity）在 `v.oai.thstatus`（`AG00–AG17`）总线上独立展示可行动会话槽位，第 3 层非会话键位保持熄灯；默认不打扰进行中的会话，未读完成以常亮海洋蓝（`solid`）提示，仅在会话或子代理待审批输入与执行异常时点亮琥珀金或珊瑚红呼吸灯并同步环境底光（单路 `sa: true`），经真实总线 ACK 核验并在 900 次请求边界前自动预轮转。双区 RGB 弹窗中的「在键盘上预览」通过 `LightingPreviewState` 状态机与 RAII `VendorBridgePreviewLease` 接入原生 `Preview::begin_native`（支持 `0.6.3` 与 `0.7.0*`），预览期间抑制后台状态灯、排队 v0.7.0 命令与会话轮转同时保持物理按键畅通，关闭、切换上下文、断连、休眠或 30 秒到期时自动排空停止且不写入 Flash。
- **无写 Flash 实时切层、电源读取与安全刷机机制。** 在 `0.7.0-rc.16` 及以上固件通过 `kb.pl.set` 实现不磨损 Flash 的即时切层，保持 `keymap.json` SHA-1 不变，并通过 `device.status`、`pm.config` 与 `pm.state` 读取电池电量和随主机休眠配置。ESP32-S3 串口更新器在写入前校验官方 SHA-256 摘要，先保存完整 16 MB Flash 备份并解析 `0x8000` 分区表，确认保留 `nvs` 与 `fs` 用户分区后再写入与重连读回核对，不做整片擦除与盲目重试。

### 面向每日编码的实用细节

- **开箱即用的 5+1 应用预设。** 为 **Antigravity**、**Codex**、**DeepSeek Harness**、**Cursor Agents Window** 和 **Rex** 提供可定制方案。「其他软件」方案默认用底部中键触发 Apple `Fn` 听写，支持在工作台内联录制快捷键。
- **Cursor Agents Window。** 可显式应用到 Creator Micro 2 的第 4 层。六个侧栏槽位可直达会话，归档后可切到相邻会话。支持按住听写、发送、模型选择和搜索结果导航。
- **Rex。** 在菜单栏选择或锁定方案后，经本机 `rex.control.v1` Unix Socket WebSocket 切换 Session、Tab 和会话历史，用旋钮滚动终端，并跳到下一条待处理终端。摇杆右推填写 `Continue` 草稿，发送键只提交由 Micro Input 在同一终端填入的草稿。轮盘停止会复核目标和运行状态。窗口级动作需在 Rex 设置中开启 Remote Control；审批与听写键位目前为预留。
- **不打断肌肉记忆的路由规则。** 项目主动退役了容易误触发的「跟随前台应用自动切方案」，改由六层板载路由、菜单栏手动选择和「锁定当前方案」决定当前生效目标，浏览和编辑本地草稿都不会更改运行中的键位归属。
- **状态可核验且防漂移锁死的语音听写。** 区分「按住说话，松开停止」与 Codex「点击听写」两种手势。`DictationLeaseRegistry` 按窗口容器身份（`bundle_id + pid + window_id + scope_id`）追踪听写租约，在 Antigravity 切换对话导致窗口标题变化后，若只读核验已回落 `Idle` 即零按压自动核销，且旋钮选模型、内置浏览器、侧栏与 Subagent 选择等非听写控件完全与听写护栏解耦。按住模式具备 120 秒安全上限与原目标锁，点击听写等待转写完成后提交；若宿主清理无法确认，菜单栏常驻图标与弹层立即展示本地化警示卡并提供一键「重试清理」。
- **多窗口焦点隔离与 50 步往返导航。** 在 Antigravity 零弹窗跳转之外，Codex 等多窗口桌面应用也会锁定当前焦点窗口执行命令，防止误发给背景项目；工作台同时维护最多 50 条跨 Agent 打开历史栈，可用导航前进与后退动作快速回到上一个处理中的窗口或会话。
- **三态常驻菜单栏、防误触开关与双语工作台。** 菜单栏图标按 `.caution`、`.paused`、`.active` 三态呈现，暂停映射时以半透明键体配双竖线暂停徽标与双语悬浮提示即时提醒；主工作台与菜单栏弹层中的全局「按键映射」开关通过 `allowsKeyboardFocus: false` 脱离默认键盘焦点链，杜绝窗口切到前台后按空格误关整盘映射。点击菜单栏图标可展开 2×2 快捷切档与 4×4 键位速查弹层；关闭主窗口保留菜单栏运行，支持 macOS `SMAppService` 静默开机驻留、简体中文与英文即时切换、基于 Ed25519 签名的 Sparkle 自动更新、离线结构差异与撤销，以及统一的 `mi` CLI 与 4 工具 stdio MCP 自动化入口。

### Agent 自动化：统一 `mi` CLI、4 工具 MCP 与原生 AX 契约

Micro Input 将面向本地 AI Agent 与脚本的控制面收敛为应用内置可执行文件 `Contents/Helpers/mi`，通过私有本机 Unix socket（`<doc_dir>/agent.sock`，`0600` 权限位于 `0700` 目录并经 `getpeereid` 校验同 UID，不监听任何 TCP 端口）与运行中的应用通信。

- **安装 `$PATH` 符号链接。** 使用 `scripts/install-app` 安装 `/Applications/Micro Input.app` 时会自动在 `~/.local/bin/mi` 创建指向 `/Applications/Micro Input.app/Contents/Helpers/mi` 的符号链接，并支持 `--cli-link-dir <dir>` 自定义目录或 `--no-cli-link` 跳过链接；也可直接执行包内 `Contents/Helpers/mi`。
- **统一 CLI 子命令、离线只读回退与确定性退出码。** 所有 `v2` 命令支持 `--json`（统一 `api_version: 2` 封装）与 `--doc-dir <path>`（默认 `$MI_DOCUMENT_DIR` 或 `~/Library/Application Support/MicroInput`）：
  - `mi status` / `mi snapshot [--sections status,profiles,board,sessions,lighting,device,capabilities]` / `mi query <profile|layer|slot|actions|sessions|device|diagnostics_summary|capabilities>`：应用运行时返回 `mode: "live"`，应用未运行时自动回退为只读 `mode: "offline"` 且不创建任何 `.lock` 文件。
  - `mi act <intent> [--args-json <json>] [--dry-run] [--confirm-token <token>] [--expected-revision <u64>]`：在运行中的应用上执行高层意图，离线时直接以退出码 `3`（`app_not_running`）拒绝。
  - `mi doctor` / `mi manifest` / `mi mcp` / `mi draft <read|validate|patch>`：分别用于诊断 `instance.lock`、`agent.sock`、`~/.local/bin/mi` 链接与冲突的 `com.worklouder.input` 进程，输出机器可读能力清单，启动 stdio MCP 服务，以及兼容旧版 `api_version: 1` stdin JSON 草稿提案。
  - 确定性退出码：`0` 成功；`2` 请求或参数无效 / 不支持的版本；`3` 应用未运行或 `agent.sock` 不可用；`4` 安全策略拒绝 / 需二步确认 / 确认令牌无效；`5` 冲突 / `stale_revision` / 队列繁忙；`6` 未找到目标 / 运行时或硬件错误。
- **4 工具 stdio MCP 服务与三档安全门禁。** 运行 `mi mcp` 启动符合 JSON-RPC 2.0 的 stdio MCP 服务，仅暴露 4 个工具（`mi_snapshot`、`mi_query`、`mi_act`、`mi_doctor`），完整 `tools/list` schema 小于 6 KB。Agent Gateway 按三档策略执行门禁：
  - **Safe**：可逆或只读配置变更（如 `switch_profile`、`create_profile`、绑定安全动作、`set_lighting`、`undo`/`redo`、`export_diagnostics`）直接执行并支持 `--dry-run` 与 `--expected-revision`。
  - **ConfirmRequired**：删除或重置类意图（`delete_profile`、`delete_layer`、`delete_macro`、`delete_multi`、`reset_board_layer_plan`、`restore_default_layout`、`reset_layer_lighting`、`confirm_staged_preset_import`）强制二步确认，须先经 `--dry-run` 获取 60 秒单次有效且绑定文档版本与当前方案的 `cfm-*` `confirm_token`，复用或状态变化即失效。
  - **Denied（硬拒绝 `policy_denied`，退出码 `4`）**：禁止任何固件操作（`firmware_*`）、启用或执行 Shell 命令（`enable_shell_execution`、`set_command_execution_enabled`、`raw_shell_command`，以及经 `bind_slot_action` 将 `shell_command` / `text` / `open_url` 或提示词粘贴动作绑定到键位）、原始按键/粘贴/提示词注入（`paste_text`、`assign_custom_text`、`simulate_key_press`、`send_agent_prompt`）以及持久化硬件或预设写入（`v070_write_config`、`v070_rename_device`、`v070_set_deadzone`、`v070_set_pm`、`v070_set_joystick_mode`、`v070_apply_mouse_config`、`v070_apply_mouse_preset`、`v070_apply_sa_rgb`、`provision_board_layers`、`restore_board_layers`、`take_prepared_candidate`、`import_preset`、`stage_preset_import`）。
  - **提示词注入净化与脱敏**：来自外部窗口标题、会话详情或设备信息的非可信文本统一剥离 ANSI/控制字符、截断至 120 字符、将宿主家目录脱敏为 `~` 并标注 `untrusted_external_text: true`；Shell、文本与网址类动作正文不回传明文（`has_redacted_body: true`）。
- **集中式 `AccessibilityID` 注册表与原生 AX 语义。** 所有可交互 SwiftUI / AppKit 控件统一引用 `app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift` 中的 `AccessibilityID`（`mi.*` 命名空间），补充语义化 `.accessibilityValue(...)` 状态，并以原生 `Slider`（`AXSlider`）驱动 `NeutralTrackSlider`，便于 `cua-driver`、`Peekaboo` 等 macOS AX 工具稳定定位；`scripts/check-boundaries.py` 通过 `find_raw_accessibility_identifier` 静态禁止在注册表外硬编码原始 `.accessibilityIdentifier("...")` 字面量。

### 工程架构与仓库索引

```text
Work Louder Creator Micro 2 (USB 303A:8298, HID Report 0x06)
        │
        ├──► mi-transport / mi-proto / mi-session  HID 独占读写、分帧、队列与固件刷写
        ├──► mi-model                              v2 本地文档、六层编译、备份与提案校验
        ├──► mi-macos                              AX 定点核验、会话观察与宿主执行
        ├──► mi-ipc / mi-cli (Contents/Helpers/mi) 私有 agent.sock、统一 CLI 与 4 工具 stdio MCP
        └──► mi-core                               WorkbenchStore 状态机、Agent Gateway、轮盘与域投影
                   │
                   ▼  crates/mi-ffi (11 个 extern "C" 函数静态库，generation 短路门禁与唤醒回调)
        app/MicroInput (SwiftUI + AppKit 单色薄壳、AccessibilityID 注册表与被动浮层)
```

更多设计与验证记录留在仓库内供独立查阅。

- 高层架构地图、crate 边界、实时数据流、架构不变量与强制静态门禁见 [ARCHITECTURE.md](ARCHITECTURE.md)。
- 当前开发进度、历史验收记录与原始调研入口见仓库发布说明。
- 产品规格与未决项见 `crates/` 与 `crates/mi-proto/`。
- 视觉规范、静态门禁与设备契约见 `scripts/check-boundaries.py`、`app/MicroInput/Sources/MicroInputUI/UITheme.swift`、`app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift`、`crates/mi-macos/`、`crates/mi-session/src/firmware_flash.rs` 与 `crates/mi-proto/src/v070_capabilities.rs`。

### 本地构建与离线验证

构建需要 macOS 14+、Rust stable 与 Swift 工具链。

```sh
scripts/check           # 静态与边界门禁（含无原始 AX ID 检查）、Rust 与 Swift 单测、C-ABI 静态库与开发包构建
scripts/verify-offline  # 全量检查加 7 个隔离合成 QA 场景（含 agent-gateway）及自动清理核对，不连接真实设备
scripts/run             # 启动当前 checkout 构建的 target/MicroInput.app，带单实例排他锁
```

本地默认脚本不连接或修改实体键盘，实机备份、写入与硬件验收入口见 `scripts/`（如 `scripts/prepare-hardware-acceptance`、`scripts/hardware-acceptance`、`scripts/verify-hardware` 与 `scripts/observe-input`）。


---

## English

A standalone macOS AI coding workbench and native **Work Louder Creator Micro 2** configurator. Even without owning a Creator Micro 2 keypad, the local **Antigravity** session parser and low-latency macOS Accessibility control chain in this repository stay completely decoupled from hardware HID code, so you can reuse them to build Antigravity integrations for the QMK or VIA keyboard, Stream Deck, Loupedeck, multi-button mouse, voice foot pedal, or DIY controller already on your desk, or run the app offline to inspect and jump directly to active coding sessions. With a Creator Micro 2 connected, Micro Input replaces Electron-based `Input.app` workflows and fixed vendor plugins for daily key remapping, safe official firmware upgrades, Antigravity ergonomics, and customizable Codex controls.

Micro Input uses a pure Rust core, a minimal C-ABI static boundary, and a native SwiftUI and AppKit shell weighing 23 MB in its Apple-notarized installed app bundle (9.9 MB zipped release archive) under the [Semantic Craft No-Claude License 1.0 (Claude / Anthropic Prohibited)](LICENSE). Latest release: [v0.15.4](docs/releases/v0.15.4.md) ([24s Demo Video](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-landing-en.mp4)). It drops Electron, refuses silent Flash writes on unverified hardware states, and tracks unverified firmware behaviors openly in repository documentation.

[![Micro Input v0.12.0 Demo Video](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-readme-preview-en.webp)](https://github.com/semantic-craft/micro-input/releases/download/v0.12.0/micro-input-landing-en.mp4)

### Install or Update

[Download Micro Input v0.15.4](https://github.com/semantic-craft/micro-input/releases/download/v0.15.4/Micro-Input-v0.15.4-macos-arm64.zip) for Apple silicon Macs running macOS 14 or later. Unzip the archive and drag Micro Input into Applications. To upgrade an existing installation, choose **Check for Updates…** from the Micro Input menu.

### Who Micro Input Is For

- **Developers and makers building Antigravity support onto their own peripherals.** You do not need a Creator Micro 2. Most macro pads, LCD key decks, rotary consoles, side-button mice, and foot pedals already send shortcuts, yet lack an official Antigravity status and navigation interface. This repository already provides verified local `GetAllCascadeTrajectories` polling, main-conversation filtering, flicker-free `/c/<id>` sidebar navigation, and fast Accessibility composer focusing so you can power key lights, screen tiles, dials, or pedals on your own hardware.
- **macOS AI coding users running software-only without an external keypad.** Without plugging in any USB device, you can open the workbench and the menu-bar popover to monitor amber approval prompts, coral-red unread errors, and ocean-blue unread completions across Antigravity and Codex, click session slots to jump directly to target conversations, and test shortcuts, safe clipboard-preserving prompt pastes, and host actions through the built-in action runner.
- **Creator Micro 2 owners replacing `Input.app` and customizing Codex.** Plug in USB device `303A:8298` on macOS to map all 281 board key tokens, flash verified official `0.7.0-rc.16` firmware updates, use purpose-built Antigravity hardware layouts, and override the rigid built-in Codex firmware plugin.

### Standalone Local Antigravity Parsing for Any Peripheral

Micro Input bundles USB HID device transport strictly for Creator Micro 2, while local Antigravity discovery, session filtering, window inspection, and Accessibility execution live in pure Rust modules decoupled from keyboard transport. Without a Creator Micro 2, you can port or reference these four verified blocks for any desk peripheral.

- **Local daemon discovery and `Connect` summary polling for peripheral screens and LEDs.** `find_freshest_antigravity_hub` in [antigravity_daemon.rs](crates/mi-core/src/store/antigravity_daemon.rs) scans `~/.gemini/antigravity/daemon` for the latest `hub_*.json` file, reads `httpPort`, `httpsPort`, and `csrfToken`, and queries local `127.0.0.1` via `POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories` with `Connect-Protocol-Version: 1` and `x-codeium-csrf-token` in `poll_antigravity_daemon_candidates_with_frontmost`. It reads `trajectorySummaries` with zero reads of `transcriptPath` files or credentials.
- **Accurate main-session filtering and subagent attention rollup to prevent false key lighting.** `classify_antigravity_trajectory_summaries` excludes `archived`, `antigravity.isSubagent`, `parentConversationId`, `subagentSpec`, `isBattleModeFork`, `nestingDepth` above zero, `hideFromConversationList`, `SIDE_QUESTION`, and `COMMIT_MESSAGE_GENERATION`, while rolling active subagent `waitingSteps` up to their parent conversation so approval prompts stay pinned to jumpable main sessions.
- **Zero-flicker `/c/<id>` session jumping via `AXDocument` and sidebar `AXLink`.** [session_navigation.rs](crates/mi-macos/src/session_navigation.rs) inspects window `AXDocument` URLs under `https://127.0.0.1` for `/c/<id>` and `project` parameters to acknowledge when a conversation is opened frontmost. [native_ax.rs](crates/mi-macos/src/native_ax.rs) matches sidebar `AXLink` nodes through `ObservationPurpose::Sessions` and expands collapsed project groups in place instead of flashing search popups.
- **Bounded AX verification and direct Gemini Live controls for macro keys and pedals.** `validate_control_membership` in [native_ax.rs](crates/mi-macos/src/native_ax.rs) bounds tree walks with `MAX_NODES = 16384` and `MAX_DEPTH = 48` and replaces repeated full-tree scans with batched attributes and directional `AXChildren` path re-verification, cutting median `focus_agent_input` latency by 39.7%. Gemini Live presses Start Voice and End Voice buttons directly via `AXPress` rather than fragile keystrokes.

### What This Means for Creator Micro 2 Owners

Creator Micro 2 ships 13 mechanical switches, 1 rotary encoder, and 1 joystick for 20 physical inputs. With generic cross-platform utilities, simple profile clicks can trigger Flash writes while leaving the keypad unaware of background agent progress, so many owners leave it idle as a handful of static copy-and-paste keys.

Micro Input handles daily macOS key configuration and official firmware updates while turning the left-hand keypad into a status-aware physical controller next to your main keyboard.

- **Replaces daily macOS `Input.app` setup and handles official firmware upgrades.** Supports 281 onboard `DEVICE_KEY_TOKENS`, inline shortcut recording with Apple `Fn` voice triggers, local macros, clipboard-safe prompt snippets, CoreGraphics pointer control, live two-zone native `lights.preview` editing on connected hardware, and downloading, verifying, and flashing official `0.7.0-rc.16` firmware with pre-write Flash backups.
- **Turns top mechanical switches into response-driven status monitors.** Top switches keep running tasks dark by default, hold steady ocean-blue (`solid`) on unread completed sessions, and pulse amber or coral-red with synchronized underglow when an agent or subagent needs approval, input, or attention.
- **Removes fixed plugin limits across Antigravity and Codex.** Combines a dedicated Antigravity physical layout with an editable `Codex · Micro Input` profile across all 20 controls alongside **Deepseek Harness**, **Rex**, and **Other Apps**.

#### Dedicated Physical Workflows for Antigravity

- **Antigravity keymap ready out of the box.** Top six slots (`AG00–AG05`) show live session status and trigger direct jumps; bottom seven keys (`AG06–AG12`) cover Gemini Live voice toggle, copy active conversation ID, direct managed Accessibility built-in browser opening (expanding the Side Panel, clearing stale search text, and pruning guest `WebContentsView` noise), Side Question, new conversation in project, hold-to-talk, and submit after confirmed dictation stop; the top-right joystick uses 4-sector `RADIAL` controls (Up group sidebar by status, Down group sidebar by project, Left open right side panel, Right close right side panel).
- **Hardware keycaps prioritize actionable sessions and track real unread watermarks.** Top slots rank sessions needing attention and errors ahead of unread completions and running work, keep running sessions dark unless opted in, light unread completions in steady ocean-blue (`solid`) until viewed frontmost at `/c/<cid>`, pulse amber or coral-red with underglow on approvals, background-log retries, 60-second stalls, API errors such as `429`, or daemon disconnects with hover reason tooltips in the workbench, and switch sessions directly through sidebar links.
- **Voice and model controls tuned to hardware cadence.** Rotating the encoder directly opens Antigravity's model picker in place without stealing composer focus and adjusts reasoning effort, pressing or holding the encoder searches conversations, and bottom `AG10` and `AG11` switches merge into a debounced 2U wide dictation key or split back into dual 1U keys for new conversation and hold-to-talk.
- **Responsive, zero-patch Accessibility execution.** Integrates cleanly through macOS Accessibility and observable endpoints without patching the target app, reducing Antigravity 2.31.0 release composer focus median time to 284.3 ms.

#### Customizable Codex Controls Beyond the Stock Plugin

- **Frees all 20 controls locked by the factory Codex plugin and coexists live with Antigravity.** Firmware 0.6.3 hardcodes top slots `KV_OAI_AG00` through `AG05`, bottom actions `KV_OAI_ACT06` through `ACT12`, and stock encoder bindings, missing common editor controls and failing to track active multi-window focus reliably. Micro Input claims exclusive USB Vendor access and exposes an editable `Codex · Micro Input` profile across every control while preserving factory device originals untouched. Top six slots on Layer 1 (`AG00–AG05`) independently track Codex approvals, unread errors, and unread completions alongside Antigravity on Layer 2 (`AG06–AG11`), including multi-window sidebar badge scanning and child subagent status rollup.
- **Adds everyday coding shortcuts missing from the vendor plugin.** The upgraded bottom seven keys map real-time voice, active thread deeplink copy, Side Chat (`Option+Cmd+S`), browser and workspace layout toggle `Cmd+Shift+B`, new chat in project `Cmd+N`, click dictation, and submit after confirmed dictation completion, anchored to the currently focused Codex window across multiple projects.
- **Freely remix models, effort, scroll, voice modes, and prompts.** Out of the box, the top-right joystick matches Antigravity's 4-sector layout (Up switch sidebar to Activity view, Down return to Project view, Left open right side panel, Right close right side panel); you can also remap controls in the workbench to dedicated `effort-up` and `effort-down` adjustments, Fast and Standard mode switching, non-focus-stealing chat scrolling and scroll-to-bottom, direct-turn encoder model picking and press-to-search, switching between click dictation and `push-to-talk`, clipboard-safe `Continue`, `Test`, `Review`, `Commit`, and `Summary` prompt actions, or generic macOS shortcuts and cross-app approval keys.

#### Full General-Key Mapping and Official Firmware Updates on macOS

- **Covers daily macOS key remapping and pointer needs in one app.** The searchable library provides 281 `DEVICE_KEY_TOKENS` covering standard keys, modifiers, function keys, `KI_CS_*` cheatsheet triggers, and 19 `MS_*` hardware mouse tokens, plus inline shortcut recording, Apple `Fn` speech triggers, `Press`, `Release`, and `Delay` macros, app and URL openers, two-zone `backlight` and `underglow` preview editing, and 15 CoreGraphics host mouse and scroll actions under the `Other Apps` profile. Untested hardware such as BLE and non-Creator-Micro-2 boards remain transparently documented in `crates/mi-proto/`.
- **Verified official firmware downloads and Flash-safe upgrades.** Connects directly to Work Louder's [cm-v2-fw-releases](https://github.com/worklouder/cm-v2-fw-releases/releases) stable and pre-release channels, with real USB Creator Micro 2 verification covering both `0.6.3` baseline reflashing and `0.6.3` to `0.7.0-rc.16` upgrades. Upgrades preserve `nvs` and `fs` six-layer onboard data partitions, verify native HID Mouse enumeration, and enable firmware mouse presets and live layer switching.

### Why Rebuild the Client

Micro Input enforces three engineering boundaries from the ground up.

- **Pure Rust core behind a thin C-ABI shell.** Framing, document models, local drafts, device sessions, agent bridges, and macOS execution live in the Rust core. The `mi-ipc` crate manages local Unix socket server and client transport. Eleven `extern "C"` functions in `crates/mi-ffi` drive the SwiftUI and AppKit shell, while the bundled `Contents/Helpers/mi` helper exposes the unified CLI and 4-tool stdio MCP server.
- **Explicit unknowns and static gates.** Unverified firmware edges stay logged in `crates/mi-proto/`. `scripts/check-boundaries.py` enforces clean-room and path hygiene, crate isolation, the 11-symbol `ffi_guard` C-ABI surface, zero production TCP listeners or `lsappinfo` spawns, no sub-second repeating Swift timers, and centralized `AccessibilityID` usage on every run, while synthetic QA runs explicitly mark hardware checks `NOT_RUN` so they never impersonate physical hardware sign-off.
- **Refuse writes before risking device state.** Device snapshots, local drafts, and baselines remain strictly isolated. Private local files and recovery backups are verified via `private_fs` `O_NOFOLLOW` descriptor ownership and `0700`/`0600` checks, with full pre-write backups, `fsync` operation logs, and byte-for-byte readback checks required before marking any apply or Flash operation complete.

### Engineering Tradeoffs from Peer Projects

Micro Input borrows proven designs across subsystems while closing gaps specific to physical AI-coding macropads.

| Reference Project | Adopted Pattern | Micro Input Implementation and Gain |
| --- | --- | --- |
| [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) | Pure Rust core plus thin C-ABI and native UI shell | Retired early FFI codegen and heavy UI experiments; all logic stays in Rust while Swift renders views and status-item lifecycle |
| [Red Badger Crux](https://github.com/redbadger/crux) | Clean separation of state updates, effects, and UI projection | SwiftUI `CoreStore` uses `@Observable` with 12 equatable domain slices; `mi_core_dispatch_json` returns null when `projection_generation` is unchanged to skip serialization and view invalidation |
| [Karabiner-Elements](https://karabiner-elements.pqrs.org/) | Decoupling physical interception from active owner lifetime | Consumes managed layer inputs over `to.send_user_command`; held dictation or key presses still release cleanly against their original target after layer changes |
| [Kanata `keyberon`](https://github.com/jtroo/kanata) | Explicit monotonic timestamps and bounded event queues | Injects `Instant` at consumption boundaries and isolates overflows with `InputStreamGap` so dropped packets never block disconnects or guess key releases |
| [Paseo `mattt/paseo-creator-micro`](https://github.com/mattt/paseo-creator-micro) | Separate threads for input consumption, polling, and LEDs | Keeps dedicated worker threads while replacing blind global shortcuts with verified window and control identities |
| [Hammerspoon AX](https://www.hammerspoon.org/docs/hs.axuielement.html) and [`agent-desktop`](https://github.com/vercel-labs/agent-desktop) | Batched Accessibility reads and post-write verification | Batches `AXLink.AXURL`, `AXButton.AXExpanded`, and `AXStaticText.AXValue` and uses directional `AXChildren` checks instead of 4 full-tree scans, cutting `focus_agent_input` median time from 483.7 ms to 291.7 ms debug and 486.9 ms to 284.3 ms release in Antigravity 2.31.0 (implemented in `crates/mi-macos/src/native_ax.rs`) |
| [Lagrange](https://github.com/varungupta3009/Lagrange) | Workspace and summary cross-indexing | Filters session lists by workspace URI and project ID without touching conversation transcripts or auth secrets |
| [`openai/apps-sdk-ui`](https://github.com/openai/apps-sdk-ui) and [`shadcn/ui`](https://github.com/shadcn-ui/ui) | Monochrome neutral interface hierarchy | `app/MicroInput/Sources/MicroInputUI/UITheme.swift` defines monochrome neutral design tokens instead of bright accent controls and cluttering mini widgets, reserving color for real device, session, and backlight state |

### Full Use of Creator Micro 2 Hardware

Micro Input opens an exclusive macOS Vendor HID link to `303A:8298` over 64-byte numbered report `0x06` and channel `0x02` paired with Karabiner deduplication to turn every switch, dial, and LED on the board into predictable daily hardware.

- **Multi-stage rotary encoder picker and presets.** `encoder_model_picker.rs` opens the target Agent's model picker directly on idle left or right turns without stealing input focus, adjusts reasoning effort via horizontal mouse flick or joystick tilt, unifies short presses and 350 ms holds on conversation search when idle, preserves press-and-turn fast scrolling, and exits automatically after 12 seconds idle. Six built-in knob and joystick presets cover model picking, Working and unread cycling, dual scroll, chat scrolling, effort levels, and hardware mouse mode.
- **Per-layer hybrid joystick operation.** In software mode, the joystick drives an 8-direction polar wheel menu that avoids stealing window focus, requiring neutral return before selection and supporting encoder click or spring-back confirmation. On `0.7.0-rc.16` firmware, the six-layer board assigns hardware joystick modes per layer: `Codex` (Layer 1) and `Deepseek Harness` (Layer 3) default to hardware `MOUSE` mode (`Precise`, `Slow`, `Standard`, and `Fast` presets, 13 `mouse.config` curve parameters, `0.15` factory anti-drift deadzone default, and host-independent `MS_*` mouse keycodes), while `Antigravity` (Layer 2) defaults to 4-sector `RADIAL` for switching sidebar grouping (by status / by project) and toggling the right side panel.
- **Flexible bottom `1U+1U` split or `2U` merged micro-switches.** Bottom switches `AG10` and `AG11` can switch globally between dual 1U keys and a merged 2U bar deduplicated until the final switch releases via the `PressedSwitches` bitmask in `encoder_dispatch.rs` and `PressState.wide_switches` in `mi-session/src/input.rs`.
- **Six-layer dual-source coexistence, response-driven per-key status LEDs, and live hardware lighting preview.** Layer 1 (`AG00–AG05` Codex) and Layer 2 (`AG06–AG11` Antigravity) independently display actionable session slots over `v.oai.thstatus` (`AG00–AG17`) while non-slot Layer 3 keys stay dark, keeping running sessions unlit by default, lighting unread completed sessions in steady ocean-blue (`solid`), and pulsing amber or coral-red with a single synchronized ambient underglow entry (`sa: true`) when a session or subagent needs approval, input, or attention, backed by wire ACK tracking and proactive rotation at 900 requests. In the two-zone RGB modal, clicking live preview drives native `Preview::begin_native` (`0.6.3` / `0.7.0*`) through `LightingPreviewState` and an RAII `VendorBridgePreviewLease` that suppresses background LED flushes, queued v0.7.0 commands, and rotation while keeping physical HID input live, draining cleanly on stop, close, context switch, disconnect, sleep, or 30-second expiry without writing Flash.
- **Flash-free live layer switching, power telemetry, and partitioned firmware recovery.** Uses `kb.pl.set` on `0.7.0-rc.16+` to switch onboard layers without wearing Flash, reads battery and host-sleep config via `device.status`, `pm.config`, and `pm.state`, and verifies official SHA-256 digests, full 16 MB Flash backups, and `0x8000` `nvs` and `fs` partitions before flashing over ESP32-S3 serial.

### Daily Coding Details

- **5+1 ready-to-use profiles.** Customize the profiles for **Antigravity**, **Codex**, **DeepSeek Harness**, **Cursor Agents Window**, and **Rex**. The **Other Apps** profile maps the bottom-middle key to Apple `Fn` dictation by default and supports inline shortcut recording.
- **Cursor Agents Window.** Assign it to layer 4 on Creator Micro 2. Six sidebar slots jump directly to conversations, and archiving can move to the adjacent conversation. The profile supports push-to-talk dictation, send, model selection, and search result navigation.
- **Rex.** Select or lock the profile from the menu bar to switch Sessions and Tabs, revisit history, scroll the terminal, and jump to the next terminal that needs attention over the local `rex.control.v1` Unix socket WebSocket. Push the stick right to draft `Continue`. The send key submits only a draft that Micro Input inserted in the same terminal. The Wheel Menu checks the target and its running state before stopping it. Window-level actions require Remote Control enabled in Rex Settings; approval and dictation bindings are reserved.
- **Muscle-memory-safe routing.** Retired error-prone foreground-app auto-switching in favor of six-layer onboard routing, manual menu-bar selection, and a hard profile lock toggle.
- **Verified, title-drift-resilient dictation state machine.** Separates hold-to-talk with a 120-second limit and original target lock from Codex click-to-dictate with automatic wait-for-transcription submission. `DictationLeaseRegistry` tracks leases by window container identity (`bundle_id + pid + window_id + scope_id`), reconciles `Idle` containers with zero presses when Antigravity conversation switches mutate `AXTitle`, decouples non-dictation controls (knobs, model picker, browser, side panel, subagent picker) from dictation cleanup fences, and surfaces localized menu-bar caution cards with one-click cleanup retry whenever cleanup cannot be confirmed.
- **Multi-window focus locking and 50-step navigation stack.** Pins Codex actions to the currently focused window across multiple open projects and maintains a 50-entry cross-agent back and forward navigation stack.
- **Three-state menu bar, Spacebar-safe mapping switches, and bilingual workbench.** `StatusItemIcon.Presentation` renders distinct `.active`, `.paused` (dimmed keypad with pause bars and bilingual tooltip), and `.caution` icons; global Key Mapping switches opt out of macOS keyboard focus via `allowsKeyboardFocus: false` so Spacebar can never silently disable mapping when a window becomes key. Clicking the menu-bar icon reveals a 2×2 quick switcher and physical 4×4 cheatsheet popover, backed by `SMAppService` silent login launch, live Simplified Chinese and English switching, Ed25519-signed Sparkle updates, offline diff and undo, and the unified `mi` CLI plus 4-tool stdio MCP server.

### Agent Automation: Unified `mi` CLI, 4-Tool MCP, and Native AX Contract

Micro Input bundles its agent and scripting surface as `Contents/Helpers/mi` inside the app bundle, communicating with the running app over an authenticated local Unix domain socket (`<doc_dir>/agent.sock`, mode `0600` in a `0700` directory, peer UID verified via `getpeereid`, zero TCP listeners).

- **`$PATH` symlink installation.** `scripts/install-app` automatically creates or updates `~/.local/bin/mi` pointing to `/Applications/Micro Input.app/Contents/Helpers/mi` (customizable via `--cli-link-dir <dir>` or opt-out via `--no-cli-link`), or you can invoke `Contents/Helpers/mi` directly.
- **Unified CLI subcommands, offline read-only fallback, and deterministic exit codes.** All `v2` subcommands accept `--json` (`api_version: 2` envelope) and `--doc-dir <path>` (defaults to `$MI_DOCUMENT_DIR` or `~/Library/Application Support/MicroInput`):
  - `mi status` / `mi snapshot [--sections status,profiles,board,sessions,lighting,device,capabilities]` / `mi query <profile|layer|slot|actions|sessions|device|diagnostics_summary|capabilities>`: returns `mode: "live"` over `agent.sock` when the app is running, and seamlessly falls back to read-only `mode: "offline"` without creating `.lock` files when the app is closed.
  - `mi act <intent> [--args-json <json>] [--dry-run] [--confirm-token <token>] [--expected-revision <u64>]`: executes high-level intents against the live app; refuses offline with exit code `3` (`app_not_running`).
  - `mi doctor` / `mi manifest` / `mi mcp` / `mi draft <read|validate|patch>`: inspects `instance.lock`, `agent.sock`, `~/.local/bin/mi`, competing `com.worklouder.input` app, and versions; emits the machine-readable CLI/MCP manifest; serves stdio MCP; and preserves legacy `api_version: 1` stdin JSON draft proposals.
  - Deterministic exit codes: `0` ok; `2` `invalid_request` / `unsupported_version` / CLI argument error; `3` `app_not_running` / `socket_unavailable`; `4` `policy_denied` / `confirm_required` / `invalid_confirm_token`; `5` `conflict` / `stale_revision` / `busy`; `6` `not_found` / `runtime_error` / `hardware_error`.
- **4-tool stdio MCP server and 3-tier policy gate.** `mi mcp` runs a newline-delimited JSON-RPC 2.0 stdio MCP server exposing exactly four tools (`mi_snapshot`, `mi_query`, `mi_act`, `mi_doctor`) with a `< 6 KB` serialized `tools/list` schema. The Agent Gateway enforces three policy tiers:
  - **Safe**: reversible or read-only mutations (`switch_profile`, `create_profile`, binding safe actions, `set_lighting`, `undo`/`redo`, `export_diagnostics`, etc.) execute directly and support `--dry-run` and `--expected-revision`.
  - **ConfirmRequired**: destructive or reset intents (`delete_profile`, `delete_layer`, `delete_macro`, `delete_multi`, `reset_board_layer_plan`, `restore_default_layout`, `reset_layer_lighting`, `confirm_staged_preset_import`) require a 2-step flow where `--dry-run` issues a 60-second single-use `cfm-*` `confirm_token` bound to `(intent, target_fingerprint, document_revision, active_profile_id)`; replays or state drift fail with `invalid_confirm_token` or `stale_revision`.
  - **Denied (hard `policy_denied`, exit `4`)**: blocks firmware actions (`firmware_*`), enabling or binding shell/text/URL/prompt-paste execution (`enable_shell_execution`, `set_command_execution_enabled`, `raw_shell_command`, and `bind_slot_action` with `shell_command` / `text` / `open_url` or prompt/paste actions), raw paste/keystroke/prompt injection (`paste_text`, `assign_custom_text`, `simulate_key_press`, `send_agent_prompt`), and persistent hardware or preset writes (`v070_write_config`, `v070_rename_device`, `v070_set_deadzone`, `v070_set_pm`, `v070_set_joystick_mode`, `v070_apply_mouse_config`, `v070_apply_mouse_preset`, `v070_apply_sa_rgb`, `provision_board_layers`, `restore_board_layers`, `take_prepared_candidate`, `import_preset`, `stage_preset_import`).
  - **Prompt-injection sanitization and redaction**: untrusted external strings (window titles, session details, device labels/errors) are stripped of ANSI/control bytes, capped at 120 chars, home-path redacted to `~`, and tagged `untrusted_external_text: true`; shell, text, URL, and prompt action bodies are redacted (`has_redacted_body: true`).
- **Centralized `AccessibilityID` registry and native AX controls.** Interactive SwiftUI and AppKit views use typed `AccessibilityID` (`mi.*`) constants in `app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift` paired with semantic `.accessibilityValue(...)` states and native `Slider` (`AXSlider` inside `NeutralTrackSlider`) for macOS AX automation (`cua-driver`, `Peekaboo`). `scripts/check-boundaries.py` statically enforces `find_raw_accessibility_identifier` to reject inline `.accessibilityIdentifier("...")` literals outside `AccessibilityRegistry.swift`.

### Architecture and Repository Index

```text
Work Louder Creator Micro 2 (USB 303A:8298, HID Report 0x06)
        │
        ├──► mi-transport / mi-proto / mi-session  Exclusive HID I/O, framing, queues, firmware flashing
        ├──► mi-model                              v2 documents, six-layer compiler, backups, proposals
        ├──► mi-macos                              Targeted AX validation, session observation, host execution
        ├──► mi-ipc / mi-cli (Contents/Helpers/mi) Private agent.sock, unified CLI, 4-tool stdio MCP
        └──► mi-core                               WorkbenchStore state machine, Agent Gateway, domain slices
                   │
                   ▼  crates/mi-ffi (11 extern "C" exports, generation short-circuit gate, wake callback)
        app/MicroInput (Monochrome SwiftUI + AppKit shell, AccessibilityID registry, passive overlays)
```

Further design specifications, research logs, and verification ledgers live inside the repository.

- High-level architecture map, crate boundaries, live dataflow, invariants, and static gates live in [ARCHITECTURE.md](ARCHITECTURE.md).
- Development progress, historical verification notes, and original research links live in repository release notes.
- Product specification and unknowns live in `crates/` and `crates/mi-proto/`.
- Design rules, static gates, and protocol contracts live in `scripts/check-boundaries.py`, `app/MicroInput/Sources/MicroInputUI/UITheme.swift`, `app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift`, `crates/mi-macos/`, `crates/mi-session/src/firmware_flash.rs`, and `crates/mi-proto/src/v070_capabilities.rs`.

### Local Build and Offline Verification

Building requires macOS 14+, Rust stable, and the Swift toolchain.

```sh
scripts/check           # Static boundary gates (including raw AX ID check), Rust + Swift tests, C-ABI static lib, and app build
scripts/verify-offline  # Full checks plus 7 isolated synthetic QA scenarios (including agent-gateway) and cleanup checks without real hardware
scripts/run             # Launches target/MicroInput.app from the current checkout under a single-instance lock
```

Default verification scripts never connect to or write physical devices; real-hardware backup and acceptance scripts live under `scripts/` (`scripts/prepare-hardware-acceptance`, `scripts/hardware-acceptance`, `scripts/verify-hardware`, and `scripts/observe-input`).


