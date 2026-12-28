# Nimbus 4 · Computer Use（Rust · MOSS-Live-1.1）

打字下任务，它看着你的桌面，操作鼠标键盘完成工作。**模型：MOSS-Live-1.1**（模思，`wss://api.moss.cn/v1/realtime`）。不开麦克风、不播放语音。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:MOSS_API_KEY='sk-…'                 # platform.moss.cn
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译。Key 也可以启动后在设置里填（DPAPI 加密保存）。旧版保存的千问、混元 Key 与接口地址不会被沿用。

## 工作方式

```
任务开始 ─► attach_session（开始计费）┐
截屏(DXGI) + 控件树 ────────────────┴► input_image + 文字 ─► response.create ─► 工具调用一到就执行 ─► 回传结果 + 新截图 ─► …
task_done / 停止 / 出错 ─► session.close（停止计费）
```

| MOSS-Live-1.1 能力 | 本程序怎么用 |
|---|---|
| 文字消息 `conversation.item.create` | 手动打字下任务；`mic_state` 从不开启 |
| `input_image`（JPEG base64，每条最多 4 张） | 每步发当前截图（带光标和 0-1000 刻度）；旧截图原位替换成摘要 |
| 自定义工具（最多 128 个） | 鼠标、键盘、应用、PowerShell 等；`act` 一次调用执行一串动作 |
| 输出只有“语音 + 文本” | 语音设为 6 kbps Opus，收到即回执并丢弃 |
| 待机 / 视频流 / 主动播报 / 同传 / 后台委派 | 未使用（不开视频，按语音档计费） |
| 思考强度参数 | **模型没有**。“深度思考”默认每一步都附带复核指令；工具调用参数一写完就执行 |
| 并发 3 条连接 | 主会话 1 条；复核与子任务用短会话，子任务两两并行 |

**会话协商**：工具表被拒时依次尝试精简参数结构、定位出问题的工具并改名（`pc_` 前缀，调用时还原）、压缩说明；服务端完全不接受自定义工具时改为让模型直接输出 JSON 动作。接受的形状存在 `%APPDATA%\Nimbus\session_profile.json`，过程写入 `session.log`。

**连续点击**：移动和按键在同一次注入里完成；支持左右键互换；同一位置的下一次单击会错开几像素或等过双击时限，避免被认成双击；目标是管理员窗口而本程序不是时直接报错（Windows 会丢弃输入）。

**网络**：`线路 = 自动` 时实测 `api.moss.cn`、`api.mosi.cn` × 系统代理、直连，走最快的。TUN / 全局 VPN 在系统层接管流量，请给 `*.moss.cn`、`*.mosi.cn` 设直连。
**首字时间**：开始打字时就完成握手（不 attach、不计费，60 秒无任务即关闭）；任务开始时建会话与截屏并行。状态栏显示每步实测值。
**计费**：从 `session_attached` 到 `session.close`。任务结束立即挂断；确认卡片等待超过 20 秒先挂断，回复后自动重连并重放上下文。

点击精度流水线（UI Automation 语义锁定 → 实时位置与遮挡检查 → 放大复核 → 点击前画面复核 → 像素级落点 → 反应检测）与确认策略保持不变。任务执行时屏幕截图会发送给模型服务商。

## 结构与开发

```
core/   纯逻辑（moss.rs = 实时协议，session.rs = 会话协商）
app/    Windows 程序
ui/ workbench/web/  界面
```

```powershell
cargo test -p nimbus-core
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面，模型由测试模拟）
```

## 已知边界

- 端到端测试用本地模拟的 MOSS 服务验证程序本身，**不代表模型完成任务的成功率**。
- 模型能否理解截图以 `nimbus selftest` 的 Vision 结果为准。
- 模型不保证零失误；点击前复核会在画面变化时拒绝点击，敏感操作仍需你确认。
