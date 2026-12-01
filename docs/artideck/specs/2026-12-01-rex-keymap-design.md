# Rex 键位方案

用 Paseo Micro 的物理分区为 Rex（`com.superlogical.rex`）设计会话导航、待处理队列、终端滚动和轮盘控制，并在打开工作台时原位迁移未改动的旧版 `Herdr` 与 `Grok Bot` 默认方案，同时保留用户自定义的 `Herdr` 与 `Grok Bot` 方案。

## 传输与安全边界

- **本地控制通道**：[Unix WebSocket 传输](../../../crates/mi-ipc/src/ws.rs) 校验 `~/Library/Application Support/rex/server.sock`（或 `REX_SERVER`）为当前用户属主、非组/全局可写且 `getpeereid` 匹配本机 UID 后，通过 RFC 6455 WebSocket（子协议 `rex.control.v1`，`api_revision: 24`）执行 JSON 请求。
- **窗口与浮层守卫**：[Rex 适配器](../../../crates/mi-macos/src/rex.rs) 结合服务端 `client.list`、`session.view`、`com.superlogical.terminal.program_status` / `process` 与针对 Rex 进程的轻量只读 Accessibility 焦点窗口检查。检测到命令面板、Sheet、弹窗或设置窗口时，草稿、发送与停止直接失败关闭；多 Session 无法按标准窗口标题唯一消歧时返回明确提示。
- **Remote Control 门禁**：窗口级控制（历史前后、Session/Tab 切换、新建会话、终端滚动与跨 Session 选择）通过 `client.perform` 派发，不降级为盲发全局键盘快捷键。若 Rex 未开启 Remote Control，返回引导文案提示在「设置 → General」中开启。

## 物理键位映射（18 槽位）

预设标识：`name = "Rex"`，`bundle_id = "com.superlogical.rex"`，`monogram = "RX"`，`adapter = "rex"`，摇杆默认 `logical_sectors`（4 扇区）。

| 区域 | 物理位置 | 槽位 | 命令（`adapter: "rex"`） | 行为 |
| --- | --- | --- | --- | --- |
| 第 1 行 | `AG00` | 0 | `history-back` | 会话历史后退（`client.navigate.back`），清空待发送草稿 |
| 第 1 行 | `AG01` | 1 | `history-forward` | 会话历史前进（`client.navigate.forward`），清空待发送草稿 |
| 第 2 行 | `AG02` | 2 | `session-prev` | 上一个 Session（`session.previous`），清空待发送草稿 |
| 第 2 行 | `AG03` | 3 | `tab-prev` | 上一个 Tab（`client.tab.previous`），清空待发送草稿 |
| 第 2 行 | `AG04` | 4 | `tab-next` | 下一个 Tab（`client.tab.next`），清空待发送草稿 |
| 第 2 行 | `AG05` | 5 | `session-next` | 下一个 Session（`session.next`），清空待发送草稿 |
| 第 3 行 | `AG06` | 6 | `next-attention` | 按时间最早优先轮转 `blocked` / `error` 与未读 `done` 的 OSC 7501 终端块并回读焦点 |
| 第 3 行 | `AG07` | 7 | `approve-reserved` | 预留不可用；提示在 Rex 权限提示中处理 |
| 第 3 行 | `AG08` | 8 | `deny-reserved` | 预留不可用；提示在 Rex 权限提示中处理 |
| 第 3 行 | `AG09` | 9 | `new-agent` | 若检测到自定义 Lua 动作 `new_agent` 则调用，否则执行 `client.tab.new` |
| 第 4 行 | `AG10` / `AG11` | 10（拆分未绑）/ 11（合并 2U） | `dictation-reserved` | 预留不可用；待接入受控听写 |
| 第 4 行 | `AG12` | 12 | `submit` | 仅当当前焦点块与 Micro Input 插入的待发送草稿完全一致、无浮层且仍为 `idle` 时发送 `enter`（单次消耗） |
| 旋钮 | `AG13` / `ENC_CC` | 13 | `scroll-up` | 向上滚动终端 3 行（`client.scroll.lines`） |
| 旋钮 | `AG14` / `ENC_CW` | 14 | `scroll-down` | 向下滚动终端 3 行（`client.scroll.lines`） |
| 旋钮按压 | `ENC_CLK` | 15 | `scroll-to-bottom` | 跳到终端底部（`client.scroll.bottom`） |
| 摇杆上 | `AG15` | 16 | `history-back` | 同 `AG00` |
| 摇杆下 | `AG17` | 18 | `history-forward` | 同 `AG01` |
| 摇杆右 | `AG18` | 19 | `prompt:Continue` | 向已确认 `idle` 终端块粘贴不含换行的 `Continue` 草稿并登记待发送身份 |

## 轮盘菜单与迁移策略

- **轮盘菜单**：开启轮盘菜单时若焦点终端块正处于 `working` 且无浮层，捕获目标块身份供左向「停止」使用；确认停止时复核身份后发送 `Ctrl+C` 并轮询状态/前台进程直至确认离开 `working` 或报告未确认。
- **原位迁移**：[预设迁移](../../../crates/mi-model/src/preset.rs) 保留用户自定义 `Herdr` 与 `Grok Bot` 方案并在旁新增内置 `Rex`；未改动的内置 `Herdr`（v1/v2）及未改动的 `Grok Bot` 原位重命名并迁移为 `Rex`，保持原 Profile UUID、图层 UUID 与偏好引用不变。
