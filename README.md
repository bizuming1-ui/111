# Nimbus 3 · Computer Use（Rust）

打字下任务，它看着你的桌面，操作鼠标键盘完成工作。**模型：Qwen3.8-Flash**（阿里云百炼 · 华北2 北京，调用名 `qwen3.8-flash`）。没有语音。单个 exe。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
$env:DASHSCOPE_API_KEY='sk-…'            # 百炼「华北2 北京」Key
$env:DASHSCOPE_WORKSPACE_ID='llm-…'      # 可选：业务空间专属域名（官方推荐，时延更低）
$env:NIMBUS_UNLEASHED='1'; $env:NIMBUS_SELFTEST='1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译。Key 也可以启动后在设置里填（DPAPI 加密保存，桌面快捷方式启动时用的就是它）：https://bailian.console.aliyun.com/cn-beijing/?tab=model#/api-key 。旧版保存的混元 Key、接口地址、模型名不会被沿用。

## 工作方式

```
截屏(DXGI) + 控件树 ──► Qwen3.8-Flash（SSE + 原生工具调用）──► 参数一闭合就执行 ──► 确认策略 ──► 精确点击流水线 ──► 等画面稳定 ──► 下一步
```

| Qwen3.8-Flash 能力 | 本程序怎么用 |
|---|---|
| 图片 / 视频输入 | 每步附最新整屏截图（默认 1280 宽，带光标标记）；zoom / watch 附放大图与关键帧（按多张图片发送，不用视频文件输入） |
| 0–1000 归一化坐标 | 直接作为点击坐标；`x:[…]`、`point_2d`、`bbox_2d` 写法自动归一 |
| 原生工具调用、并行调用、`tool_stream` | 参数边生成边下发，一个调用写完立即执行；参数不完整的永远不执行 |
| 混合思考（默认开启 `xhigh`） | 本程序默认显式关闭；`auto` 在失败、没反应或打转时用 `medium`；`on` 用 `xhigh` |
| `preserve_thinking`（默认开启） | 显式关闭，不回传历史思考 |
| 隐式前缀缓存 | 系统提示与工具表保持逐字一致，命中情况显示在状态栏 |
| 结构化输出、联网搜索、百万上下文 | 本程序未使用 |

**网络**：默认北京站。填业务空间 ID 走专属域名。`网络线路 = 自动` 时每 10 分钟实测系统代理与直连两条线路，走快的；直连出错自动退回代理。TUN / 全局模式的 VPN 在系统层接管流量，程序绕不开，请给 `*.aliyuncs.com` 设直连规则。

它按“看一张图 → 决定 → 执行”循环工作，不接收连续视频流；每步耗时主要取决于网络和模型首字时间。`nimbus selftest` 在配置 Key 后会实测 5 次首字时间，状态栏显示每步实测值。

点击精度流水线（语义锁定 UI Automation → 实时位置与遮挡检查 → 放大复核 → 点击前画面复核 → 像素级落点 → 反应检测）与确认策略保持不变。

任务执行时，屏幕截图会发送给模型服务商。

## 结构与开发

```
core/   纯逻辑（qwen.rs = 模型协议与线路选择）：请求构造、SSE 解析、提示词与工具表、精度、风险判断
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
- 模型不保证零失误；点击前复核会在画面变化时拒绝点击，敏感操作仍需你确认。
