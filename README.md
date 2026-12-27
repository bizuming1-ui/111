# Nimbus 2.6 · Computer Use（Rust）

说出任务，它看屏幕（实时视频片段 + 原图）、读界面结构、操作鼠标键盘完成工作。由百炼 `qwen3.8-flash` + `qwen3.8-omni-flash-realtime` 驱动。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译（缺工具会用 winget 安装）。
安装到 `%LOCALAPPDATA%\Nimbus\rust`。设置、API Key（DPAPI）、历史、技能与旧版通用。

Workbench（实时画面 / 屏幕标注 / 终端）：

```powershell
& "$env:LOCALAPPDATA\Nimbus\rust\nimbus.exe" workbench            # 加 --terminal 启用终端
```

## 2.6：按住空格说话（MOSS-Live-1.1）

设置里填 MOSS API Key（或设环境变量 `MOSS_API_KEY`），之后在任何窗口**按住空格**说话，松开即可。短按仍然是普通空格。

| 项目 | 做法 |
|---|---|
| 执行 | MOSS 听懂后调用 `run_task`，走原有执行器与点击精度流水线；确认卡片照旧需要你点击 |
| 画面 | 屏幕以 H.264 视频流上行（最高 10 帧/秒），服务端每 200 ms 抽一帧（官方下限，即模型最多看 5 帧/秒） |
| 验证 | 语音任务由 MOSS 实时画面做动作后验证；打字任务仍用 Omni，且不产生 MOSS 费用 |
| 省积分 | 不说话不连接；松开且任务结束 5 秒后关画面；闲置 8 秒挂断（不用待机）；等待确认时关画面；每日上限默认 300 |
| 标价 | 视听 8 积分/分钟，语音 5 积分/分钟，以控制台账单为准 |

注意：空格在松开时才打出（按住超过 0.35 秒算说话）。游戏里需要长按空格时，在设置里把说话键改为 Off 或 Ctrl+Space（中文输入法默认用 Ctrl+Space 切换中英文，可能冲突）。

## 2.5 的变化

| 项目 | 做法 |
|---|---|
| DXGI 首帧 | 只接受真正呈现过的桌面图像（空白纹理丢弃，静止桌面请求重绘）；与 GDI 对照最多 3 次，阈值仍为 25%；失败时两张图存到 `%LOCALAPPDATA%\Nimbus\dxgi-diag` |
| DXGI 恢复 | 锁屏 / UAC 等造成的建立失败改为退避重试（2–60 秒），不再永久退回 GDI |
| 看变化 | DXGI 呈现即处理（约 30 Hz），画面不变时零开销；勾选框级别的小变化也会送给翻译官（阈值 0.2% → 0.006%） |
| 长思考 | 缓冲上限 6 → 10 帧，越满越稀，2 fps 时可连续覆盖约 11 秒（原约 3 秒） |
| 内存 | 帧像素共享，复核 / 录像 / 送帧不再各复制一份整屏 |
| 交接 | 翻译官建议的控件文字能唯一对上时，直接给执行官控件编号 |
| 可见性 | 翻译官开不起来（如未填 Workspace ID）时在界面上说明原因 |

`--unleashed` 的 `omniFps` 由 2 改为 4（官方推荐 1；想省 Token 可在设置里调低）。

## 2.4 的变化

两个模型分工：`qwen3.8-omni-flash-realtime` 是**翻译官**（看实时画面，把变化讲给执行官），`qwen3.8-flash` 是**执行官**（决定并执行每一次操作）。

| 项目 | 做法 |
|---|---|
| 翻译官链路 | 事件驱动状态机（`core/src/translator.rs`）：回复生成中画面照常送入；结论参数一到就交出；新提问取消过期回复；提问 8 次或单次超过 3 秒后热切换到新会话 |
| 帧率 | 本地 10 Hz 盯画面，变化时按 `omniFps`（默认 2，可设 1–8；官方推荐 1）送 720p 帧 |
| 分工模式 | `omniMode`：`translate`（默认）/ `full`（另允许 `omni_execute` 委托）/ `observe` |
| 抓图 | 录像、实时画面、翻译官送帧共用同一帧，避免重复整屏复制 |
| 点击 | 控件改名或读不到实时位置时先做画面复核，不再盲点旧坐标；去掉一处重复等待 |

`--unleashed` 会把 `omniMode` 设为 `translate`、`omniFps` 设为 2、并开启双模型。

## 2.1 的变化

| 项目 | 做法 |
|---|---|
| 桌面视频流 | 任务期间持续录制变化帧，每步按真实时间间隔抽 4–8 帧，以 `{"type":"video","fps":…}` 发给 `qwen3.8-flash`，最后附原图定位。接口拒绝时自动改为只发截图 |
| 边想边做 | 新工具 `act`：一次给出多步，**每写完一步立刻执行**，任一步被拒/失败则后续取消；每步仍走原有的确认与复核 |
| 截屏 | DXGI 桌面复制；首帧与 GDI 对照，异常、旋转屏、设备丢失自动回退 GDI |
| 接管 | 你亲手点击、滚轮、按键（不只是移动鼠标）会暂停并询问；Esc 由钩子捕获，快速点按不漏 |
| 修复 | UI Automation 报错时原来直接放弃控件读取，现在回退到 Win32 子控件枚举 |
| Rust 化 | C# Workbench 与 Python e2e 改写为 Rust |

设置（`%APPDATA%\Nimbus\config.json`）：`videoStream` auto/off、`videoFrames` 4–24、`batch`、`capture` auto/gdi、`userPause`、`precision` auto/max/off。

## 点击精度流水线

1. **语义锁定**：模型给出 `target`，匹配同名控件（UI Automation，缺失或出错时枚举 Win32 子控件）
2. **实时位置与遮挡检查**：可点击点 + 命中测试
3. **放大复核**：坐标处没有任何控件时裁出局部让模型再指认一次
4. **点击前画面复核**：目标没变就点；整体移动了就跟过去；内容换了就不点
5. **像素级落点**：修正绝对坐标取整误差，点后核对光标
6. **反应检测**：点击处毫无变化时告知模型并附放大图

## 结构与开发

```
core/   纯逻辑：精度、决策、批量动作解析、视频抽帧、WebSocket（浏览器模拟器编译的也是它）
app/    Windows 程序：输入、截图、UIA、模型、Omni、代理、本地服务、Workbench
sim/    WASM 导出层
ui/ workbench/web/  浏览器界面（HTML/JS，浏览器只能运行它们），编译进 exe
```

```powershell
cargo test -p nimbus-core -p nimbus
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面）
```

`serve/`（在自有 GPU 服务器上启动本地模型的脚本）未改动。
