# Micro Input

- **验证与交付**：改动后跑 `scripts/check`；完整交付跑 `scripts/verify-offline`（含 `agent-gateway` 在内的 7 个隔离合成 QA 场景，端到端验证 `Contents/Helpers/mi`、`agent.sock` 与 4 工具 `mi mcp`），通过后可经 `scripts/install-app` 更新本机 `/Applications/Micro Input.app` 与 `~/.local/bin/mi`。离线通过不等于实机或权限已验收。
- **真实硬件与迁移安全**：默认只读/脱敏夹具验证；实体键盘写入须经当轮授权并验证恢复；切勿在原厂 Input 中切换 Profile（可能自动同步设备）。改动默认预设、六层摇杆或更新 `/Applications/Micro Input.app` 后，核对真实 `~/Library/Application Support/MicroInput/` 迁移、`ioreg` 连接方式与设备端 `keymap`/`joystick.deadzone` 读回。
- **洁净室与单仓事实**：私有研究与原始设备件仅留在 `.scratch/` 等 gitignored 目录，禁止提交厂商代码或原始日志；工单与事实只在本仓及 GitHub Issues（`semantic-craft/micro-input`）维护。
- **防空转与模式门禁**：禁止在生产代码派生 `lsappinfo`、在 Swift 硬编码 `< 1s` 周期 `Timer`、在 `AccessibilityRegistry.swift` 之外硬编码原始 `.accessibilityIdentifier("...")` 字面量（`find_raw_accessibility_identifier`），或对 `WITHOUT ROWID` 表 `active_chat_turns` 查询 `rowid`，由 `scripts/check-boundaries.py` 在 `scripts/check` 与 CI 中强制拦截。
