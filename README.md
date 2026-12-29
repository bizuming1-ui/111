# Nimbus 6.1 · Computer Use（Rust · qwen3.8-flash）

打字或开口下任务，它看着你的桌面，操作鼠标键盘完成工作。模型走 **阿里云百炼 OpenAI 兼容接口**（`qwen3.8-flash`，默认华北2 北京地域）。单个 exe，支持 Windows 10 / 11。

## 安装 / 更新 / 启动（PowerShell 7，一条命令）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

第一次运行会提示粘贴一次百炼 API Key（[创建，地域选华北2 北京](https://bailian.console.aliyun.com/model/settings/api-key)），用 DPAPI 加密保存在本机。
可选：`$env:NIMBUS_SELFTEST='1'`（真机点击自检）、`$env:NIMBUS_UNLEASHED='1'`（全性能档）、`$env:NIMBUS_BUILD='1'`（本地编译）。

## 6.1 变更

- 模型由 `gui-plus-2026-02-26` 换为 `qwen3.8-flash`，使用接口原生 Function Calling（`tools` + `parallel_tool_calls`），历史按原生 `tool_calls` / `role: tool` 回传。
- 动作参数一收全就执行；同时兼容文本 JSON 和千问 XML 参数格式的调用，被截断的内容永远不执行。
- 思考强度用 `reasoning_effort`：默认“智能”档首步 xhigh 规划、之后 low、出错升 medium、连续出错升 xhigh；可设每步超级深度。
- 视觉分块按 32 px 对齐，上传像素预算约 410 万（2560×1600 原样发送）。
- 默认值：输出上限 4096、带截图历史 3 步、控件列表 3500 字、画质 80。旧默认值自动升级，手动改过的保留。
- 百炼 Key、接口地址、记忆、技能、安全策略沿用原样，不用重新配置。

## 工作方式

```
打字 / 开口时预热连接 ─► 截屏(DXGI，14px 对齐，上次点击画红十字) + 控件树
     ─► POST dashscope.aliyuncs.com/compatible-mode/v1/chat/completions (SSE, 原生 tools)
     ─► 工具调用参数一收全就执行 ─► 画面静止即截屏 ─► 下一步
```

| 目标 | 做法 |
|---|---|
| 快速响应 | 常规步 low 思考；HTTP/2 热连接；系统代理 / 直连实测择优；只带最近几步截图；无需回传思考内容 |
| 深度思考 | 智能档：首步 xhigh，常规 low，出错 medium / xhigh；也可设为每步 medium / xhigh，或极速档 |
| 语音 | Edge 内置语音识别：说任务即执行；执行中说话即纠偏；说“停”立即停止 |
| 中途纠偏 | 执行中直接输入（或说话）：未执行的动作立即冻结，按新要求重新规划 |
| 引导模式 | 只在屏幕上画框 / 圆 / 箭头 / 文字，不操作；标注不进入截图 |
| 零 Token 直达 | 打开应用、常用快捷键、“再往下滚一下”、`输入：文字`、`记住：事项` |
| 长期记忆 | “记住……”写入 `%APPDATA%\Nimbus\memory.md`，之后任务自动带上 |

## 安全（本地 Rust 内核，模型无法放宽）

- 直接拒绝：格式化 / 递归删除盘符与系统目录、删除卷影备份、读取凭据与密钥、自动操作密码管理器。
- 需要确认：发送 / 支付 / 删除类按钮（即使模型没标 sensitive）、PowerShell、终端输入。
- 同一回复里重复的关闭 / 删除组合键只执行一次；无反应的落点原样再点会先拦一次。
- 按住 Esc 停止；动一下鼠标即接管。

任务执行时屏幕截图会发送给阿里云百炼；语音识别由浏览器提供（音频发给浏览器厂商的识别服务）。
价格（华北2，每百万 Token）：输入 ¥0.8、缓存命中 ¥0.1、输出 ¥2.7（思考内容按输出计费）。以百炼控制台账单为准。

## 结构与开发

```
core/   纯逻辑：qwen.rs 协议与解析 · safety.rs 安全内核 · prompt.rs 提示词
app/    Windows 程序
ui/ workbench/web/  界面
```

```powershell
cargo test -p nimbus-core
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面，模型由测试模拟）
```

## 已知边界

- 端到端测试用本地模拟的百炼接口验证程序本身，**不代表模型完成任务的成功率**。
- 首字时间取决于百炼服务与你的线路，状态栏显示每步实测值。
- 语音输入需要 Edge / Chrome 且能访问其语音识别服务。
- 屏幕标注“不进入截图”需要 Windows 10 2004 及以上。
- 模型不保证零失误。
