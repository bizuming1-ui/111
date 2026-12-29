# Nimbus 7.0 · Computer Use（Rust · DeepSeek-V4.1-Flash-1214）

打字或开口下任务，它看着你的桌面，操作鼠标键盘完成工作。模型走 **DeepSeek 官方 OpenAI 兼容接口**（模型名 `deepseek-flash`，当前由 DeepSeek-V4.1-Flash-1214 提供）。单个 exe，支持 Windows 10 / 11。

## 安装 / 更新 / 启动（PowerShell 7，一条命令）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

第一次运行会提示粘贴一次 DeepSeek API Key（[创建](https://platform.deepseek.com/api_keys)），用 DPAPI 加密保存在本机。百炼的旧 Key 不会被读取或发送。
可选：`$env:NIMBUS_SELFTEST='1'`（真机点击自检）、`$env:NIMBUS_UNLEASHED='1'`（全性能档）、`$env:NIMBUS_BUILD='1'`（本地编译）。

## 网络稳定性与首字时间优化

- 首次线路实测：有线路答复后最多再等 350 ms 就发请求，不通的线路在后台测完，不再卡住首个请求；探测的建连超时 4 秒（原 10 秒）。
- 首字节看门狗：45 秒（跟随“单步最长等待”，至少 30 秒）收不到任何数据就丢弃该连接池并重发，不再干等 150–300 秒。
- 瞬时故障（网络 / 断流 / 429 / 5xx）且还没有任何动作时最多重发 2 次；已执行的动作绝不重放。
- 回复在动作中途断流时告知模型只补发剩下的动作。
- 删除三个从未被调用的函数。

## 7.0 变更

- 模型换为 DeepSeek-V4.1-Flash-1214，全部走原生 `tools`（完整 JSON Schema）与原生 `tool_calls`；一次回复可并行给出多个调用，按顺序执行，参数一收全就执行。
- 思考模式下按接口要求回传历史 `reasoning_content`。
- 思考强度：默认“智能”首步与出错步 `max`，常规步 `high`；设置里可改为每步 `max`。
- 截图缩到 DeepSeek 的识别尺寸（约 1300×1300 总像素），上传更小；需要小字时模型用 zoom。
- 修复：0-1000 坐标下 `view=zoom` 点击忽略标尺留白导致偏移；zoom 内点击绕过“删除/支付”按钮名确认。
- 默认值：输出上限 8192、带截图历史 4 步、画质 85。旧默认值自动升级，手动改过的保留。
- 移除：千问专有的 XML 参数格式解析与 `enable_thinking` 等参数。记忆、技能、安全策略沿用原样。

## 工作方式

```
打字 / 开口时预热连接 ─► 截屏(DXGI，缩到约 1.69 MP，上次点击画红十字) + 控件树
     ─► POST api.deepseek.com/chat/completions (SSE, 原生 tools + thinking)
     ─► 工具调用参数一收全就执行 ─► 画面静止即截屏 ─► 下一步
```

| 目标 | 做法 |
|---|---|
| 快速响应 | 一次回复多个调用连续执行；HTTP/2 热连接；系统代理 / 直连实测择优；只带最近几步截图；上下文缓存命中 |
| 深度思考 | 智能档：首步与出错 max，常规 high；也可设为每步 max / high、快速连点或极速档 |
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
价格（美元，每百万 Token，高峰 / 平时）：输入 $0.30 / $0.15、缓存命中 $0.006 / $0.003、输出 $1.20 / $0.60（思考内容按输出计费）。界面按高峰价估算上限。以 DeepSeek 控制台账单为准。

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

## RIL 紧凑动作与 Token 节省

- **RIL 动作程序**（移植自 [FlashCUA](https://github.com/Pranjal2041/flashcua)，实现见 `core/src/ril.rs`）：`click!320,410,"Name">type!"Ann">key!tab`。事件一闭合就执行，不等整条回复；断流时半截事件绝不执行；安全确认与拦截规则和 `computer_use` 完全相同。设置里可关闭。
- **历史不重发**：同一份动作结果只发送一次。
- **缓存**：历史窗口步长 4、默认保留 3 张截图（单次请求最多仍是 6 张）。想要更长的画面记忆可在设置里调回 4 或 5。

