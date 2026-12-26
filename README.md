# Nimbus · Computer Use

由阿里云百炼 **Qwen3.8-Flash**（规划与执行决策）+ **Qwen3.8-Omni-Flash-Realtime**（实时感知）驱动的 Windows 电脑操作助手：说出任务，它观看屏幕、读界面结构、操作鼠标键盘完成工作，过程全程流式可见。

## 一键安装并启动（PowerShell 7）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

同一条指令即可更新到最新版本。安装脚本会按最新提交号下载代码。

要连安装脚本本身也绕过缓存（刚提交后推荐）：

```powershell
irm https://api.github.com/repos/bizuming1-ui/111/contents/install.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
```

安装位置 `%LOCALAPPDATA%\Nimbus\app`，并创建桌面快捷方式。首次打开时在设置中填入 [百炼 API Key](https://bailian.console.aliyun.com/) 和同一地域的 **业务空间 ID（WorkspaceId）**。也可用环境变量 `DASHSCOPE_API_KEY`、`DASHSCOPE_WORKSPACE_ID`。

只拉取最新代码（不安装）到当前目录的 `111` 文件夹：

```powershell
git clone --depth 1 https://github.com/bizuming1-ui/111.git
```

### 没有弹出 App？

安装脚本会直接打印失败原因；双击快捷方式启动失败时会弹窗。详情见 `%LOCALAPPDATA%\Nimbus\launch.log`。也可以在前台运行查看报错：

```powershell
pwsh -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Nimbus\app\Start-Nimbus.ps1"
```

需要：Windows 10/11、PowerShell 7（`winget install Microsoft.PowerShell`）、Edge 或 Chrome。无需 Node / Python。

## Qwen4-35B-A3B（统一模态）

设置顶部有三个预设：`Qwen3.8 Flash`、`Qwen4 35B · Model Studio`、`Qwen4 35B · local server`，点选后保存即可。

| 方式 | 做法 |
| --- | --- |
| 百炼云端 | 模型 `qwen4-35b-a3b`，接口与 Key 不变（按量计费） |
| 自建（不消耗百炼额度） | GPU 机器上 `pwsh -File serve/Start-Qwen4Server.ps1`，Nimbus 选 local 预设 |

一条命令安装并以全性能档连接自建服务：

```powershell
$env:NIMBUS_UNLEASHED=1; $env:NIMBUS_LOCAL_URL='http://localhost:8000/v1'; irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

只要全性能档、继续用云端时，去掉 `$env:NIMBUS_LOCAL_URL` 即可。全性能档 = turbo 速度、low 思考、流式抢跑、快速稳定判定、关闭 4K、2 路竞速（2 秒后才追加）。**确认策略不变。**

- **统一模态**：使用 Qwen4 时由它独自看图、决策、复核，不再开 Omni 副驾（可在设置中关闭该开关）
- **视觉预缓存**（自建服务默认开启）：生成动作时，另有 2 路 `max_tokens=1` 请求把“稳定前缀 + 最新画面”提前送进推理服务，最高约 8 fps，忙时丢帧不排队
- **边思考边执行**（实验，默认关闭）：思考流中的 `@do` 行只允许方向键、翻页、Tab、Home/End 与滚动。实测参考视频的同类做法总耗时更长、误操作更多，请谨慎开启
- **语音**：Qwen4 不接收音频；按住说话仍走百炼实时转写，自建接口下不可用
- 生成速度由推理硬件与服务决定，客户端无法保证具体 tok/s；用 `proof/Measure-Speed.ps1` 实测

## 双模型协同（qwen3.8-flash + qwen3.8-omni-flash-realtime）

| 角色 | 模型 | 做什么 |
| --- | --- | --- |
| 大脑 | `qwen3.8-flash` | 读截图与控件树，规划、决策、复核结果 |
| 眼睛 | `qwen3.8-omni-flash-realtime` | WebSocket 长连接接收**视频流**（变化时约 2 fps，静止时 1 fps） |
| 验证门 | Omni + Function Calling `report_screen` | 每批动作后基于动作之后的新画面给出 `screen / outcome / note`；加载中时主循环多等两轮 |
| 快手 | Omni + `omni_execute` | Flash 委托的短小低风险操作由 Omni 自己发起工具调用完成（最多 8 步），走**同一套**停止、接管与确认管线 |
| 兜底 | Omni 视觉 | `wait_for` 在无障碍树读不到文字时（如微信自绘界面）让 Omni 看画面确认 |

- 画面已稳定且控件树可读时，验证与 Flash 请求并行（不阻塞）；画面仍在变化、自绘界面或刚打开应用时最多等 3 秒。设置 → Omni verification timing 可改回“总是等待”
- 连续 3 次拿不到结论时暂停 3 步后自动恢复，日志记录原因；链路失败时回到单模型流程
- Co-pilot 链路常驻预热：启动即连接（不发画面），任务结束换干净会话；被服务端关闭的连接自动重连重试
- 智能等待：画面变化过且静止 2.5 秒即提前结束 wait（Omni 可否决）；设置 → Smart wait 可关闭
- 焦点守护：点击后键盘焦点没落在目标窗口时，在工具结果中提示；输入前若焦点从未移动则自动切回
- 设置 → Omni role：`Co-pilot`（默认）或 `Observe only`（旧版旁路行为，从不阻塞）
- 视频流与验证会持续消耗 Omni 额度；只在百炼官方域名启用，可在设置中关闭
- 协议约束：单帧 JPEG ≤1080p 且 ≤256KB；发图前先发音频；回复生成期间新帧只在本地排队
- **按住说话**：识别结果只填入输入框，按回车才执行

## 单独运行 qwen3.8-omni-flash-realtime

设置里的 **Model** 直接填 `qwen3.8-omni-flash-realtime` 即可。名称含 `realtime` 的模型自动走 WebSocket（`wss://{WorkspaceId}.<地域>.maas.aliyuncs.com/api-ws/v1/realtime`），此前发到 HTTP 接口会报 `Response stream ended early`。必须填业务空间 ID。

- 每一步新建干净会话：任务、控件树与历史写入 `instructions`，画面（最高 1080p、每张 ≤256KB）经图像缓冲区发送。
- 上一步执行动作时预先握好下一条连接，下一步只需一次 `session.update` 往返。
- 此模式下不再开同模型的 Omni 副驾链路（也就没有 `omni_execute` 委托）。

真实账号自检（两轮真实调用，会消耗少量 Token）：

```powershell
pwsh -File "$env:LOCALAPPDATA\Nimbus\app\proof\Test-LiveRealtime.ps1"
```

## 首字延迟与并行子 Agent

- **同一路由自适应对冲**：只有一条路由时，不再同时上传两份相同的画面；超过该路由实测首字延迟 2 倍（1–8 秒，无数据时 2.5 秒）仍无输出才补发。不同 Key / 备用路由仍按“对冲间隔”。恢复旧行为：在 `%APPDATA%\Nimbus\config.json` 设 `"duplicateHedge": "immediate"`
- **Omni 结论迟到**：超时的验证转为并行收取，不再丢弃；之后几步不再干等
- **并行子 Agent**：`delegate` 工具把起草、翻译、总结等互不依赖的文字子任务（最多 4 个）同时发给模型；子 Agent 看不到屏幕、不能操作。设置里可关闭
- 自检：`pwsh -File proof/Test-Latency.ps1`（模型与带宽为本地模拟）
- 想缩短步间耗时：把速度从“慢速演示 (deliberate)”改为 `turbo` 或 `fast`

## 步间耗时

运行日志的每条记录带 `gapMs`（距上一条）与 `taskMs`（距任务开始）；`timing` 记录把每一步的间隔拆成动作、界面稳定、观察、验证四段（毫秒）。设置里速度选“极速”间隔最短。

## 语言

App 界面、状态、动作、工具结果与模型提示词全部为英文；系统提示要求模型只用英文思考与回复（需要输入的中文内容保持原文）。任务仍可用中文下达。

## 能力

- **画面感知**：每一步附全屏截图（带鼠标标记）；“均衡/深度”档另附期间画面发生变化的关键帧；界面内可实时观看、点击全屏
- **双重感知**：UI Automation 无障碍树（按元素编号精准点击）+ 截图
- **原生分辨率视觉**：最高发送 3840×2400 截图并开启 `vl_high_resolution_images`；放大图带全屏坐标刻度
- **纯 GUI 动作**：悬停、ctrl/shift 多选点击、元素间拖拽、长按；控件树不变但画面在变时不误判卡死
- **本地直达**：整句就是一个确定动作时（如“打开记事本”“按 ctrl+s”“显示桌面”“向下滚动”）不经模型直接在本地执行（按键、滚动通常百毫秒内；打开应用还取决于窗口出现速度）；确认策略照常生效，设置里可关闭
- **并行竞速**：超过设定间隔无输出时并行追加请求（最多 4 路），首个输出者胜出、其余取消，只执行胜者的动作；支持多个 API Key 故障切换
- **连接预热**：全进程共用 HTTP/2 连接池，启动时预先完成握手
- **缓存友好**：系统提示逐字节稳定；百炼官方地址默认开启显式缓存（`cache_control`，断点打在系统提示与稳定记忆前缀上），被拒时自动还原普通请求
- **记忆指针**：每次请求只带最新一张截图；更早的观察压成 `【记忆 #M】` 摘要（要点与变化），模型可用 `recall` 按编号或关键字取回全文
- **观察日志**：文字记录保存在 `%APPDATA%\Nimbus\journal`（最近 20 次会话，不含截图，形似 API Key 的内容打码）；重启后说“继续…”可接上。可在设置中关闭落盘
- **实时指标**：底部显示缓存命中率与生成速度（tok/s），均取自接口返回的用量
- **流式执行**：思考、回复、动作实时显示；一次回复并行给出多个动作，减少往返
- **流式抢跑**：某个动作的参数一写完就执行，不等整段回复结束（需要确认的动作仍会停下来等你；设置里可关闭）
- **卡死检测**：重复、来回切换、界面无变化时提示模型换方法，并临时提高一档思考强度
- **精准点击**：按元素编号点击前读取实时位置；坐标点偏几个像素时吸附到紧邻的小按钮；控件过多时优先保留可操作元素；小目标可先放大（`zoom`）
- **工具**：连续观看（`watch`）、放大查看、点击、输入（含中文）、快捷键、滚动、拖拽、启动应用、窗口切换、PowerShell、向你提问
- **自适应等待**：界面稳定立即继续，加载中则多等；`wait_for` 直接等目标文字出现
- **技能与 Agent**：支持开放的 `SKILL.md` 格式，内置与推荐库一键安装，也可从 GitHub 链接或粘贴安装
- **速度档**：闪电 / 极快 / 平衡 / 慢速演示
- **人在回路**：敏感操作需确认；移动鼠标即暂停接管；按住 `Esc` 停止
- **苹果风格深色界面**：任务时自动缩为右下角悬浮窗
- **升级迁移**：旧版保存的默认档位 `low` 首次启动自动升为 `max`；主动选择过的其他档位保留

用户安装的技能与 Agent 保存在 `%APPDATA%\Nimbus\skills` 和 `agents`，更新程序不会丢失。

## 模型

`qwen3.8-flash`，OpenAI 兼容接口 `https://{WorkspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1`（其他地域把 `cn-beijing` 换掉）。

| 界面档位（默认 Max/深度） | 当前截图上限 | 思考（reasoning_effort） | 关键帧 |
| --- | --- | --- | --- |
| 闪电 | 1600×1080 | 关闭 | 0 |
| 快速 | 2560×1600（开启“最高分辨率”时 3840×2400） | low | 0 |
| 均衡 | 2560×1600 | medium | 1 |
| 深度（默认） | 3840×2400 | xhigh | 3 |

分辨率越高，每张图消耗的 Token 越多（约 宽×高÷1024）。旧版保存的 DeepSeek 模型名会自动换成 `qwen3.8-flash`。
从旧版 Qwen 配置升级时，百炼 API Key 与地域自动沿用；自定义代理地址无法换算，需要重新填写。

## 安全与隐私

- 本地服务只监听 `localhost`，每次启动生成一次性令牌，并校验 Host 头
- API Key 用 Windows DPAPI 加密保存在本机，**不要提交到仓库**
- 执行任务时，**整个主屏幕的截图**和界面文字会发送给阿里云百炼（开启实时感知时两个模型都会收到画面）。请关闭无关的敏感窗口（等待你确认或回答时暂停记录关键帧；设置里关闭“发送截图”则不发画面）
- 模型可能出错。涉及金钱、账号、数据删除的任务请保持「智能」或「严格」确认

## 已知限制

- 仅支持主显示器；锁屏或最小化的远程桌面会话无法截图
- 以管理员身份运行的窗口需要同样以管理员身份启动 Nimbus 才能操作
- 游戏等不提供无障碍信息的界面只能依靠截图定位

## 验证（拉取最新提交并自检）

```powershell
irm https://api.github.com/repos/bizuming1-ui/111/contents/Verify-Nimbus.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
```

依次执行：语法检查 → Guard 单元测试 → 端到端测试（有 Python 3 时）→ 编译 Workbench → 握手安全检查，全部通过后启动 Workbench。

- 缺少 Pester 5（Windows 自带的是 3.4）时脚本会自动下载到 `%LOCALAPPDATA%\Nimbus\tools\Pester`，无需手动安装；仍然拿不到时退回内置自检 `Invoke-NimbusGuardSelfTest`
- 缺少 .NET 8 SDK 时会尝试 `winget install Microsoft.DotNet.SDK.8`
- `NIMBUS_VERIFY_NOLAUNCH=1` 只验证不启动；`NIMBUS_VERIFY_NOINSTALL=1` 禁止自动安装任何东西

## 执行日志与删除当前对话

每个对话框（主界面、确认/提问卡片、设置、技能与 Agent、截图与实时画面全屏、日志面板、Workbench）都有两个按钮：

- **执行日志**：模型状态、每步首字延迟、tok/s、缓存命中率、观察与动作耗时；可导出完整 JSON 或 Markdown（不含图片与 Key）
- **删除当前对话**：点两次确认；执行中会先停止任务。删除内存中的对话、本次观察日志文件和本次写入的最近任务

## 无风险模拟器

`pwsh -File proof/Start-Sim.ps1` 后打开 `http://localhost:8765/#t=sim`。服务与 Agent 是真实代码，桌面与模型是虚拟的，不操作鼠标键盘、不截屏。

## 目录

```
install.ps1          一键安装脚本
Verify-Nimbus.ps1    拉取最新提交并自检
Start-Nimbus.ps1     启动器
src/                 Win32 · 桌面层 · 工具 · 技能 · 百炼 Qwen 客户端 · 实时感知与语音 · 实时画面 · Agent · 服务器
skills/  agents/     内置技能与 Agent
catalog/             推荐库（App 内一键安装）
ui/                  App 界面
tests/               Guard 单元测试（Pester 5）
proof/               自证：模拟服务端 · 端到端测试（运行时不需要）
serve/               自建 Qwen4 推理服务启动脚本
workbench/           实时画面 / 标注 / 终端（C#，.NET 8）
```
