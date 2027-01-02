# Micro Input

- **验证与交付**　改动后跑 `scripts/check`，完整交付跑 `scripts/verify-offline`。7 个隔离合成 QA 场景中的 `agent-gateway` 端到端验证 `Contents/Helpers/mi`、`agent.sock` 与 `mi mcp` 的 4 个工具。离线通过不等于实机或权限已验收。
- **性能与安装**　`scripts/perf-baseline` 测启动与空闲指标，`--enforce-budget` 仅按空闲指标判定成败。验证通过后可用 `scripts/install-app target/MicroInput.app --allow-dev` 更新本机 `/Applications/Micro Input.app` 与 `~/.local/bin/mi` 链接。不加 `--allow-dev` 时仅用 Developer ID 公证包（须通过 `spctl`）。
- **真实硬件与迁移安全**　默认只读/脱敏夹具验证。实体键盘写入须经当轮授权并验证恢复。切勿在原厂 Input 中切换 Profile（可能自动同步设备）。改动默认预设、六层摇杆或更新 `/Applications/Micro Input.app` 后，核对真实 `~/Library/Application Support/MicroInput/` 迁移、`ioreg` 连接方式与设备端 `keymap`/`joystick.deadzone` 读回。
- **洁净室与单仓事实**　私有研究与原始设备件仅留在 `.scratch/` 等 Git 忽略目录，禁止提交厂商代码、原始日志或本机路径。工单与事实只在本仓及 GitHub Issues（`semantic-craft/micro-input`）维护。总览见 [ARCHITECTURE.md](ARCHITECTURE.md)，旧文档与边界冲突时以 `AGENTS.md` 和 `scripts/check-boundaries.py` 为准。
- **纯 AppKit 与无障碍**　`app/MicroInput/` 禁用 `SwiftUI`、`NSHostingView`、`NSHostingController`、`NSViewRepresentable`。生产代码除 `AccessibilityRegistry.swift` 外，`.accessibilityIdentifier`、`.setAccessibilityIdentifier`、`.accessibility(identifier:)` 只接受 `AccessibilityID.*` 表达式，参数中禁用字符串字面量（`find_raw_accessibility_identifier`）。
- **固件与串口隔离**　`espflash`、`serialport` 仅限 `mi-session` 的可选 `firmware-flash` feature，仅由 `mi-cli` 启用（`Contents/Helpers/mi _firmware`）。`mi-core`、`mi-ffi` 与 `MicroInput.app` 主程序禁依赖串口、`CoreBluetooth`、`SMJobBless`、`uniffi` 或已退役的 `mi-bridge`、`mi-gpui`。
- **防空转与数据门禁**　禁止生产代码派生 `lsappinfo`、Swift 硬编码 `< 1s` 周期 `Timer`、对 `WITHOUT ROWID` 表 `active_chat_turns` 查 `rowid`（改按 `observed_at_ms` 排序）。`scripts/check` 与 CI 通过 `scripts/check-boundaries.py` 强制检查上述静态边界。Rust 测试用虚拟时钟推进时间、观测状态，避免用 `sleep` 等待。
