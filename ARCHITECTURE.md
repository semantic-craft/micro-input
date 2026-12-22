# Micro Input Architecture

> 本文档遵循 `ARCHITECTURE.md`（matklad）原则：只记录高层地图、模块边界、核心数据流、不可妥协不变量与静态门禁。**不列举脆弱的逐文件符号清单或行号**——定位具体定义请直接用编辑器符号搜索或 `rg`。当 crate 边界、数据流或红线变化时再更新本文件。

## 1. 宏观定位（Bird's-Eye Map）

Micro Input 是面向 macOS（Apple Silicon, macOS 14+）的原生 **AI Coding 物理控制台与工作台**，为 **Work Louder Creator Micro 2**（USB `303A:8298`）提供独占硬件控制，同时在无硬件状态下也可作为多 Agent（Antigravity、Codex、DeepSeek Harness、Cursor、Rex）会话状态观察与零弹窗直达工具。

系统采用 **「纯 Rust 状态内核 + 11 符号薄 C-ABI + 原生 SwiftUI/AppKit 薄壳 + 本地 CLI/MCP 助手」** 四段架构：

- **Rust 内核（`crates/`）**：负责全部领域模型、USB Vendor HID 协议、固件会话、macOS AX/SQLite/事件集成、状态编排、灯效仲裁与私有 Unix Socket 网关。
- **SwiftUI / AppKit 薄壳（`app/MicroInput/`）**：负责菜单栏状态项、按需配置工作台窗口、Sparkle 更新与登录项；**不含业务状态机，不直连硬件或宿主机数据库**。
- **Agent 自动化助手（`Contents/Helpers/mi`）**：同一工作区产出的 CLI 与 4 工具 stdio MCP 客户端，经私有 `agent.sock` 与运行中的 App 通信。

## 2. 目录结构与 Crate 边界

```text
app/MicroInput/Sources/
  MicroInput/          # App 入口、Sparkle、ServiceManagement、生命周期
  MicroInputCoreFFI/   # C 头文件桥接与 libmi_ffi 绑定
  MicroInputUI/        # SwiftUI/AppKit 视图、状态投影渲染、ModelPickerHUD 被动浮层、AccessibilityRegistry（禁 import Sparkle/ServiceManagement）

crates/                # 有向无环依赖（自底向上）
  mi-model             # 纯领域模型：六层预设、动作库、持久化文档与恢复迁移（零 OS/IO 依赖）
  mi-proto             # 硬件线协议编解码：64B Report 0x06、v0.7.0 能力与帧结构
  mi-transport         # 底层 USB HID 传输抽象（严禁依赖 mi-model / mi-proto / mi-macos）
  mi-ipc               # 私有 Unix Domain Socket 协议与连接原语（全仓唯一允许非测试 UnixStream::connect）
  mi-session           # 硬件 RPC 会话队列（50ms 节拍）与配置写入；默认构建不含 espflash/serialport（仅经可选 firmware-flash feature 供 mi-cli 按需子进程启用）
  mi-macos             # macOS 宿主原语：受控 AX 观察与聚焦、Codex 只读 SQLite + WAL 监听、HostOsDriver、性能计数器
  mi-core              # 顶层编排：WorkbenchStore、agent_inbox_bus 统一收件箱与意图绑定路由、本地模型/推理档位 HUD 状态机、Antigravity/Codex 状态收集、六层运行态、Karabiner 兼容层、灯效仲裁、agent.sock 服务
  mi-ffi               # 极薄 C-ABI 边界：固定 11 个 extern "C" 导出函数，全部由 ffi_guard 拦截 panic（禁 UniFFI，零 espflash/serialport 依赖）
  mi-cli               # `mi` CLI、4 工具 stdio MCP（mi_snapshot / mi_query / mi_act / mi_doctor）及按需隐藏固件刷写子进程（firmware-flash）
```

**核心分层规则**：
- `mi-transport` 保持纯净传输层，绝不反向依赖 `mi-model`、`mi-proto` 或 `mi-macos`。
- `MicroInputUI` 不得引入 `Sparkle` 或 `ServiceManagement`；所有 SwiftUI/AppKit 辅助功能标识集中登记于 `AccessibilityRegistry.swift` 并通过 `AccessibilityID.*` 引用。
- `mi-core` / `mi-macos` / `mi-ffi` 禁止对外暴露原始 `pub async fn request/rpc/send_report`。

## 3. 核心数据流（Live Dataflow）

```mermaid
flowchart LR
  HW["Creator Micro 2 (303A:8298)"] -->|"Vendor HID 0xFF00 (独占)"| SESS["mi-transport / mi-session"]
  HW -->|"Layers 2-4 按键 (瘦身 Karabiner 兼容)"| CORE["mi-core (WorkbenchStore)"]
  SESS <-->|"50ms 节拍 RPC / 灯效 / RAM 切层"| CORE
  AG["Antigravity Local Daemon (127.0.0.1)"] -->|"HTTP/1.0 gzip + 强类型流式零 DOM"| CORE
  CX["Codex Read-Only SQLite"] -->|"kqueue WAL + rowid 水位"| MAC["mi-macos"]
  MAC <-->|"AX 校验/聚焦 · HostOsDriver"| CORE
  CORE -->|"FfiWakeCallback + HotSlice / EditorSlice"| FFI["mi-ffi (11 符号 C-ABI)"]
  FFI <-->|"CoreCommand / ModelPickerHUD / 投影刷新"| UI["SwiftUI / AppKit 薄壳"]
  CLI["mi CLI / 4-Tool MCP / 按需刷机助手"] <-->|"agent.sock (0600 + getpeereid)"| CORE
```

1. **硬件输入与灯效反馈**：Creator Micro 2 暴露 4 组 HID 接口（Keyboard、Mouse、Consumer、Vendor `0xFF00`）。本应用仅独占 Vendor `0xFF00` 完成双向状态/灯效/RAM 切层，Layers 2–4 借瘦身后的 Karabiner 兼容层转发事件，**绝不抢占标准 Keyboard HID**，确保 Layers 5–6 标准打字与 Secure Input 原生可用。
2. **多 Agent 状态观测与统一收件箱总线**：Antigravity 状态通过本机 `127.0.0.1` 摘要接口（启用 HTTP/1.0 gzip 与强类型流式零 DOM 解析）与子代理待审批上卷收集；Codex 通过长连接只读 SQLite、`kqueue` WAL 监听（过滤父目录无关文件噪波）与 `rowid` 增量水位收集。`agent_inbox_bus` 将跨 Agent 可行动会话汇总至统一收件箱并维护独立于前台焦点的意图绑定路由（`intent_bound_agent`），各数据源独立线程隔离，互不饿死。
3. **受控桌面执行与本地模型浮层**：执行动作经 `mi-macos` 的有界 AX 观察与 `HostOsDriver` 原语完成；`SessionDocuments` 剪除 `AXWebArea` 内部 DOM 子树，输入框聚焦经容器身份复核与歧义拒绝后触发。旋钮切模型采用 `<2 ms` 本地优先状态机与不抢焦点被动浮层 `ModelPickerHUD`（浏览零远程派发、按压一次性原子提交、AX 回退 fail-closed）。
4. **C-ABI、窗口可见性门控与外部自动化**：后台状态变化经 `FfiWakeCallback` 异步唤醒主线程拉取投影（关窗期卸载 `EditorSlice` 与窗口宿主，仅维持轻量 `HotSlice` 与被动浮层零空转）；固件串口刷写经 `mi-cli` 按需子进程隔离，常驻 `mi-ffi` 保持零 `espflash`/`serialport` 依赖；本地 `agent.sock`（`0600` 权限 + `getpeereid` 校验）向 `mi` CLI 与 MCP 客户端暴露只读快照与受三档策略门禁保护的动作接口。

## 4. 六条不可妥协的架构不变量

1. **零错投递（Zero Misdelivery）**：绝不未经校验复用 `AXUIElement` 句柄；任何输入框聚焦或投递前必核 `pid + window_id + /c/<cid> + AXRole`，出现歧义输入框必须 fail-closed 拒绝。
2. **待审批 100% 召回**：任何接口优化或缓存重构均不得丢失主会话或嵌套子代理的 `waitingSteps` 上卷与未读状态核销。
3. **标准打字与 Secure Input 零退化**：严禁对标准 Keyboard HID 调用 `IOHIDDeviceOpen(..., kIOHIDOptionsTypeSeizeDevice)`；在 1Password、`sudo` Secure Input、跨键盘 `Cmd` 组合或主进程崩退时，Layers 5–6 标准键盘输入必须保持完全可用。
4. **确定性取消 `≤ 50 ms`**：禁止在听写/旋钮等待循环中使用固定周期自旋（如 5 ms 忙等）；须采用精确 deadline 与显式唤醒信号，确保断连、停用或切层时立即停录。
5. **单写者 Epoch 与 FFI 世代自愈**：设备 RPC 与灯效仲裁须严格去重与单写者串行化，避免并发重复下发；FFI 投影通过世代递增防脏读。
6. **洁净室与静态边界零回退**：仓库内严禁出现厂商反编译产物、原始设备日志或开发者本机路径（`/Users/<name>`），私有研究仅存于 gitignored `.scratch/`。

## 5. 验证体系与强制静态门禁

- **日常开发门禁（`scripts/check`）**：顺序执行 7 步——Python 启动器单测、`cargo fmt --check`、`mi-ffi` 测试、全工作区 `--all-features` 测试、`scripts/build`、`swift test`、`scripts/check-boundaries.py`。
- **完整离线交付验收（`scripts/verify-offline`）**：在隔离临时目录运行 7 个合成 QA 场景（含 `agent-gateway` 端到端验证 `mi` CLI、`agent.sock` 与 4 工具 MCP），并自动校验临时目录清理。**离线通过绝不代表实体键盘按键、视觉 RGB 或系统 TCC 权限已实机签收。**
- **静态架构边界（`scripts/check-boundaries.py`）**：CI 与本地强制拦截以下回归——
  - `mi-ffi` 必须且仅能导出固定 11 个 C-ABI 符号，全部包裹 `ffi_guard(`，禁止引入 UniFFI；
  - 生产 Rust 代码禁止派生 `lsappinfo`、禁止 `TcpListener::bind`、禁止对 `WITHOUT ROWID` 表 `active_chat_turns` 查询 `rowid`；非测试 `UnixStream::connect(` 仅限 `mi-ipc`；
  - Swift 代码禁止 `< 1s` 周期性 `Timer`、禁止在 `AccessibilityRegistry.swift` 之外硬编码 `.accessibilityIdentifier("...")` 字面量、禁止 App 声明禁用能力（`CoreBluetooth`、`SMJobBless`、在 Swift 层直引 `espflash`/`serialport`/`IOSerial`）；
  - 全仓已跟踪与未跟踪文件强制扫描洁净室泄漏与本机用户路径。

## 6. 跨端与文档演进约定

- **单仓事实源**：工单与设计事实仅在本仓与 GitHub Issues（`semantic-craft/micro-input`）维护；本地工具软链元数据（如 `.artideck/`）不入版本控制。
- **反漂移文档策略**：不在各子目录复制维护合同型 `README.md`，保持根 `README.md`（用户向）+ 本文档 `ARCHITECTURE.md`（开发者向）双文档最小集合。
