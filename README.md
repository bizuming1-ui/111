# Nimbus 6.0 · Computer Use（Rust · 千问 GUI-Plus 2026-02-26）

打字或开口下任务，它看着你的桌面，操作鼠标键盘完成工作。模型走 **阿里云百炼 OpenAI 兼容接口**（`gui-plus-2026-02-26`，仅华北2 北京地域）。单个 exe，支持 Windows 10 / 11。

## 安装 / 更新 / 启动（PowerShell 7，一条命令）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

第一次运行会提示粘贴一次百炼 API Key（[创建，地域选华北2 北京](https://bailian.console.aliyun.com/model/settings/api-key)），用 DPAPI 加密保存在本机。
可选：`$env:NIMBUS_SELFTEST='1'`（真机点击自检）、`$env:NIMBUS_UNLEASHED='1'`（全性能档）、`$env:NIMBUS_BUILD='1'`（本地编译）。

## 6.0 变更

- 模型由 DeepSeek 换为千问 `gui-plus-2026-02-26`；系统提示词按阿里云官方推荐结构重写，Nimbus 的本地能力作为扩展保留。
- 开启 `vl_high_resolution_images`；截图按约 210 万像素预算上传（1920×1080 原样发送），按 28 px 视觉分块对齐。
- 深度思考改为 `enable_thinking`；“深度”档限定思考长度 4096，“超级深度”不限；`max_tokens` 不超过接口上限 32768。
- “放大二次指认”改读 0-1000 坐标（千问的坐标约定）。
- 百炼错误码（欠费、内容审核、未开通模型等）给出明确提示；请求带 GUI 会话号。
- 删除 DeepSeek 原生 DSML 解析（`core/src/dsml.rs`）。
- 只读取 `DASHSCOPE_API_KEY` / 新字段保存的百炼 Key；旧的 DeepSeek Key 和接口地址不会发给阿里云。

## 工作方式

```
打字 / 开口时预热连接 ─► 截屏(DXGI，14px 对齐，上次点击画红十字) + 控件树
     ─► POST dashscope.aliyuncs.com/compatible-mode/v1/chat/completions (SSE, enable_thinking: false)
     ─► <tool_call> 的 JSON 一闭合就执行 ─► 画面静止即截屏 ─► 下一步
```

| 目标 | 做法 |
|---|---|
| 最短首字时间 | 默认不思考；HTTP/2 热连接；系统代理 / 直连实测择优；只带最近几步截图；不带 `tools` 参数，无需回传思考内容 |
| 深度思考 | 自动：失败、没反应或打转时开启，连续出问题不限思考长度；也可设为每步开启 |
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
价格（每百万 Token）：输入 ¥1.5、输出 ¥4.5（该模型不支持上下文缓存）。以百炼控制台账单为准。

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
