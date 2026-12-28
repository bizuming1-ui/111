# Nimbus 3 · Computer Use（Rust）

打字下任务，它看着你的桌面，操作鼠标键盘完成工作。**模型：混元 Hy4.1 flash**（腾讯云 TokenHub 调用名 `hy4-flash`）。没有语音。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译。启动后在设置里填 TokenHub API Key（console.cloud.tencent.com/tokenhub，需开通 hy4-flash）。

## 工作方式

```
截屏(DXGI) + 控件树 ──► Hy4.1 flash（SSE + 原生工具调用）──► 参数一闭合就执行 ──► 确认策略 ──► 精确点击流水线 ──► 等画面稳定 ──► 下一步
```

| 模型能力 | 本程序怎么用 |
|---|---|
| 图片输入 | 每步附最新整屏截图（默认 1280 宽，带光标标记）；zoom / watch 附放大图与关键帧 |
| 原生工具调用、多工具 | 一次回复可给出多个动作，边收边执行；参数不完整的调用永远不执行 |
| 深度思考可开关 | 默认 `auto`：平时关闭（快），失败、没反应或打转时开启 |
| 前缀缓存 | 同一会话固定 `prompt_cache_key` |
| 并发请求 | 文字子任务并行 |

它按“看一张图 → 决定 → 执行”循环工作，不接收连续视频流；每步耗时主要取决于网络和模型首字时间，界面状态条显示实测值。

点击精度流水线（语义锁定 UI Automation → 实时位置与遮挡检查 → 放大复核 → 点击前画面复核 → 像素级落点 → 反应检测）与确认策略保持不变。

任务执行时，屏幕截图会发送给模型服务商。

## 结构与开发

```
core/   纯逻辑：请求构造、SSE 解析、提示词与工具表、精度、风险判断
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

- 端到端测试用模拟的模型服务验证程序本身，**不代表模型完成任务的成功率**。
- 腾讯公布 Hy4.1 flash 在 OSWorld 2.1 上成功率 74.9%（自测数据），不是零失误；敏感操作仍需你确认。
