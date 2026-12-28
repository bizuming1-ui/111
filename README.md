# Nimbus 5 · Computer Use（Rust · 千问 gui-plus-2026-02-26）

打字下任务，它看着你的桌面，操作鼠标键盘完成工作。**模型：gui-plus-2026-02-26**（阿里云百炼，仅华北 2·北京）。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:DASHSCOPE_API_KEY='sk-…'              # 必须是北京地域的 Key
$env:DASHSCOPE_WORKSPACE_ID=''             # 可选：业务空间 ID，走北京专属域名
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译。Key 也可以启动后在设置里填（DPAPI 加密保存）。旧版保存的 MOSS Key 与接口地址不会发给阿里云。

## 工作方式

```
打字时预热连接 ─► 截屏(DXGI) + 控件树 ─► POST chat/completions (SSE)
     ─► <tool_call> 的 JSON 一闭合就执行（连点 12–30 ms）─► 画面静止即截屏 ─► 下一步
```

| GUI-Plus 能力 | 本程序怎么用 |
|---|---|
| 官方 `computer_use` 提示词与 `<tool_call>` 输出 | 左/右/中/双/三击、移动、拖动、输入、组合键、滚动、等待、回答、求助、结束 |
| 1000×1000 归一化坐标 | 换算到实际像素；再用控件树吸附到真实控件 |
| 一次回复多个 `<tool_call>` | 一张截图下发一串动作；另支持 `coordinates` 一条指令点多个点 |
| 流式输出 | 边生成边执行，不等回复结束 |
| `enable_thinking` | 默认仅在失败/没反应/打转时开启（首字最快），可改为每步开启 |
| `vl_high_resolution_images` | 默认关闭（省 Token、更快），看小字时可开启；`zoom` 可局部放大 |
| `presence_penalty` | 固定为 0（接口默认 1.5 会把连续点击的坐标写错） |
| 上下文缓存 / 会话 Header | 系统提示词固定不变；同一任务带同一个 `x-dashscope-gui-session-id` |

**省 Token**：只带最近 2 张截图，更早步骤压成一行摘要；控件列表只随最新一步发送且限长；成功的动作结果只计数。

**连点安全**：同一回复里的后续点击检查落点处的窗口和目标周围的小块画面（同一处的重复点击除外）；任一对不上就退回完整复核流水线。带回车的输入、打开应用等动作之后重新完整复核。敏感操作、双击、带修饰键、放大图坐标不走快速通道。

**精度与安全**：语义锁定 → 实时位置与遮挡检查 → 放大复核 → 点击前画面复核 → 反应检测；支付、发送、删除、终端命令等仍需你确认；按住 Esc 停止。

任务执行时屏幕截图会发送给阿里云百炼。按 Token 计费（标价：输入 1.5、输出 4.5 元/百万 Token），界面与日志显示每步用量。

## 结构与开发

```
core/   纯逻辑（qwen.rs = 协议与动作解析，prompt.rs = 提示词）
app/    Windows 程序
ui/ workbench/web/  界面
```

```powershell
cargo test -p nimbus-core
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面，模型由测试模拟）
```

## 已知边界

- 端到端测试用本地模拟的百炼服务验证程序本身，**不代表模型完成任务的成功率**。
- 模型能否理解截图以 `nimbus selftest` 的 Vision 结果为准。
- 模型与网络的首字时间取决于阿里云服务与你的线路，状态栏显示每步实测值。
- 模型不保证零失误。连点快速通道只比对目标周围的小块，只适合目标已经可见且不会移动的场景（键盘、计算器、表单）。
