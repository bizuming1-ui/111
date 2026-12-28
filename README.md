# Nimbus 5.4 · Computer Use（Rust · DeepSeek-V4.1-Flash-1214）

打字或开口下任务，它看着你的桌面，操作鼠标键盘完成工作。模型走 **DeepSeek 官方 API**（模型名 `deepseek-flash`，当前版本 DeepSeek-V4.1-Flash-1214）。单个 exe，支持 Windows 10 / 11。

## 安装 / 更新 / 启动（PowerShell 7，一条命令）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

第一次运行会提示粘贴一次 DeepSeek API Key（[创建](https://platform.deepseek.com/api_keys)，账户需有余额），用 DPAPI 加密保存在本机。
可选：`$env:NIMBUS_SELFTEST='1'`（真机点击自检）、`$env:NIMBUS_UNLEASHED='1'`（全性能档）、`$env:NIMBUS_BUILD='1'`（本地编译）。

## 5.4 变更

- 连点批次的“有没有反应”改为看本批最后一下：修复按键盘/计算器时误报没反应、强制深度思考、拒绝下一次点击。
- 名称模糊匹配不再把落在另一个控件里的点抢走；OCR 纠正只接受很近的唯一匹配。
- 宽控件移动或滚动后，落点跟随实时位置。
- 工具调用容错：`scroll` 的 `direction`、字符串数字、单数 `key`、`type` 缺文字、`terminate` 的 `failed` 状态、直接用函数名调用。
- 字符串形式的坐标、`keys`、`modifiers` 归一化：此前会绕过按钮名确认与危险组合键检查，或丢掉修饰键。
- 线路实测过期后在后台重测，任务中途的请求不再被阻塞。
- 深度思考的输出上限提高到 16384 / 65536，避免思考中途截断。

## 5.3 变更（依据真实运行日志）

- 修复模型把参数套了两层 `arguments`、写成 `action:"click"+x/y`、坐标是字符串或少一个 `]` 时整步作废的问题。
- 修复历史里回写本地动作名（`click`）导致模型越学越错。
- 读不懂的调用不再静默丢弃：原文进日志并反馈给模型。
- 坐标默认改为 0-1000（服务端会缩图，原图像素坐标对不上）；旧设置自动升级一次。
- `auto` 精度档只在点击无反应后才请求二次指认；`deliberate` 速度自动升级为 `fast` 一次。
- 坏调用不再弹出 “Mouse movement detected” 暂停；上传图片按服务端缩图上限压缩。

## 5.2 变更

- 修复安装日志里的 `FAIL ... no terminate action was parsed`：DeepSeek 在正文里输出原生 `<｜｜DSML｜｜ invoke>` 标记时现在能正确解析执行（单/双竖线都支持），界面和历史里不再出现原生标记。
- 坐标系可选原图像素 W×H 或 0-1000（5.3 起默认 0-1000）；安装时用你的 Key 发一张测试图实测点击误差，不达标会自动切换并提示。
- 控件读不到时先用系统自带 OCR 按标签校准落点（移植自 AirCue 的 ClickAlignment）。

## 工作方式

```
打字 / 开口时预热连接 ─► 截屏(DXGI，14px 对齐，上次点击画红十字) + 控件树
     ─► POST api.deepseek.com/chat/completions (SSE, thinking: disabled)
     ─► <tool_call> 的 JSON 一闭合就执行 ─► 画面静止即截屏 ─► 下一步
```

| 目标 | 做法 |
|---|---|
| 最短首字时间 | 默认 `thinking: disabled`（DeepSeek 默认是开启的）；HTTP/2 热连接；系统代理 / 直连实测择优；历史窗口分段前移命中上下文缓存；不带 `tools` 参数，无需回传思考内容 |
| 深度思考 | 自动：失败、没反应或打转时 `high`，连续出问题 `max`；也可设为每步 `high` / `max` |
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

任务执行时屏幕截图会发送给 DeepSeek；语音识别由浏览器提供（音频发给浏览器厂商的识别服务）。
价格（每百万 Token，高峰时段）：输入 $0.30、缓存命中 $0.006、输出 $1.20；非高峰减半。

## 结构与开发

```
core/   纯逻辑：deepseek.rs 协议与解析 · safety.rs 安全内核 · prompt.rs 提示词
app/    Windows 程序
ui/ workbench/web/  界面
```

```powershell
cargo test -p nimbus-core
cargo build --release -p nimbus
cargo test --release -p nimbus --test e2e -- --ignored --nocapture   # 端到端（会操作桌面，模型由测试模拟）
```

## 已知边界

- 端到端测试用本地模拟的 DeepSeek 接口验证程序本身，**不代表模型完成任务的成功率**。
- 首字时间取决于 DeepSeek 服务与你的线路，状态栏显示每步实测值。
- 语音输入需要 Edge / Chrome 且能访问其语音识别服务。
- 屏幕标注“不进入截图”需要 Windows 10 2004 及以上。
- 模型不保证零失误。
