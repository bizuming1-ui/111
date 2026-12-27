# Nimbus 3 · Computer Use（Rust）

打字下任务，它实时看着你的桌面，操作鼠标键盘完成工作。**唯一模型：`moss-vl-realtime-1.0`**。没有语音输入，也没有语音播报。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译。启动后在设置里填 MOSS API Key（platform.moss.cn）。

## 工作方式

```
DXGI 桌面帧 ──► JPEG ──► 一条常驻 WebSocket ──► MOSS-VL-Realtime
打字任务 + 控件树 ─────► 同一会话 ──► 每行一个 JSON 动作 ──► 确认策略 ──► 精确点击流水线
```

| 模型能力（官方文档） | 本程序怎么用 |
|---|---|
| 持续接收带时间戳的 JPEG/PNG/WebP 帧 | 默认按 `streamFps`（10）帧/秒固定节拍推流，独立线程抓屏编码，画面没变复用同一张 JPEG；关闭 `steadyStream` 后回到“有变化才推、静止每秒 1 帧” |
| 随时提问、可打断、流式文字回答 | 动作一写完整就执行；下一步只发新增内容 |
| 主动沉默 | 8 秒无文字会催一次，超过 `turnTimeoutSec` 报错 |
| 上下文 131072 | 超过 90000 Token 自动换新会话并重发历史 |
| 账号 1 路会话、按时长计费（¥0.04/分钟） | 点击复核、子任务复用同一会话；闲置 `idleSec` 秒挂断 |
| 不支持工具调用、不支持视频编码流、不支持音频 | 动作用 JSON 行解析；视频 = 连续帧推送 |

点击精度流水线（语义锁定 UI Automation → 实时位置与遮挡检查 → 放大复核 → 点击前画面复核 → 像素级落点 → 反应检测）与确认策略保持不变。

注意：在输入框打字时就会预热会话，屏幕画面随即发给 MOSS 并开始计费；闲置 `idleSec` 秒后挂断（`--unleashed` 为 300）。

## 10 帧/秒的前提

官方协议要求每帧 `input.frame → ready → 二进制 → accepted`，即两次往返加一次图片上传，且同时只能有一帧在途。
这三段之和不超过 100 ms 才能达到 10 帧/秒；例如往返 80 ms 时上限约 6 帧/秒。界面状态条显示实测帧率与往返时间，达不到时可把帧宽度调到 960。

## 结构与开发

```
core/   纯逻辑：MOSS 协议状态机、动作解析、精度、风险判断
app/    Windows 程序
sim/    把 core 编成 WASM，供浏览器模拟器使用
ui/ workbench/web/  界面
```

```powershell
cargo test -p nimbus-core
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面，模型由测试模拟）
& "$env:LOCALAPPDATA\Nimbus\rust\nimbus.exe" workbench
```

## 已知边界

- 端到端测试用模拟的 MOSS 服务端验证程序本身，**不代表模型完成任务的成功率**。
- MOSS-VL 是 11B 视觉模型，没有原生工具调用；复杂长任务可能出错，敏感操作仍需你确认。
- 子任务改为依次执行（账号只有 1 路会话）。
