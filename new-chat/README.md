# ScreenBeam —— 共享屏幕 + PowerShell 7.7.0 浏览器模拟器

打开站点 → **开始共享屏幕** → 得到网址 `https://你的站点/v/xxxxxxxxxx` → 发给任何人，对方打开即可实时观看。

## 分享网址为什么现在谁都能打开（本次核心修复）

**根因**：旧版直接用请求的 `Host` 拼分享网址，在沙箱里得到 `3000-xxx.e2b.app/v/xxxx`。该域名要求 `e2b-traffic-access-token` 请求头，除沙箱主人外任何人打开都是 `403 MISSING TRAFFIC ACCESS TOKEN`。

**修复**（`src/lib/tunnel.ts` + `src/instrumentation.ts`）：
1. 服务启动时自动建立公网 HTTPS 隧道：`cloudflared`（首选，缺失时自动下载）→ 失败自动切到 `localhost.run`（ssh 反向隧道）。
2. 解析公网网址后，经公网回环请求 `/api/health` 自检；进程退出自动重连，运行期连续 3 次探测失败自动重建。
3. 分享网址一律用公网域名；`lib/hosts.ts` 识别 `*.e2b.app` / localhost / 内网 IP 为「私有地址」，**绝不当作分享网址输出**；隧道未就绪时界面显示“正在建立”而不是给出打不开的链接。
4. 首页 / 共享页顶部有「公网通道状态条」，可复制公网地址、一键换地址；`GET /api/tunnel` 可查询状态。
5. 实时通道由 SSE / MJPEG 改为 **HTTP 长轮询**（`/events`、`/frame?after=`），穿过任何 CDN / 隧道都不会被缓冲；WebRTC 6 秒连不上自动走中转。

环境变量：`PUBLIC_BASE_URL=https://你的域名`（已有公网域名时直接使用，跳过隧道）、`TUNNEL=off`、`CLOUDFLARED_PATH`。
注意：免费隧道域名在服务重启后会变化，页面会自动显示新地址。

## 多语言协同架构

| 语言 | 位置 | 作用 |
|---|---|---|
| TypeScript / Next.js | `src/` | 主持人控制台、观看页、WebRTC 信令（SSE + POST）、长轮询帧中转、PostgreSQL（Drizzle）、PowerShell 解释器 |
| **C** | `native/framediff.c` | 32×32 瓦片 64 位哈希差分：返回变化瓦片数 + 脏矩形（1080p ≈ 2 ms/帧），静止画面直接跳帧 |
| **C++** | `native/qos.cpp` | AIMD 自适应控制器（EWMA 延迟 → JPEG 质量 / 帧率 / 缩放），`extern "C"` 导出 |
| **Python** | `agent/agent.py` `agent/native.py` | 原生桌面采集代理（mss + Pillow），ctypes 调用 C / C++ 库，生成房间网址并推流 |
| **Rust** | `probe/` | 零依赖 MJPEG 探针：首帧延迟 / FPS / 吞吐 / 最大帧间隔（解码 chunked 传输） |
| **PowerShell 7 + C#** | agent/screenbeam-agent.ps1 | 粘贴即用的本机控制代理：SendInput 鼠标键盘 / UI Automation 控件 / Chrome DevTools 浏览器 / 屏幕推流（C# P/Invoke 经 Add-Type 编译） |
| **C（输入注入）** | native/inputsim.c · agent/control.py | Windows SendInput / 窗口枚举；Python 备用代理通过 ctypes 调用（PowerShell 受限语言模式下可用） |

### 数据通路

```
浏览器模式   getDisplayMedia ─WebRTC(P2P)─▶ 观看者          （默认，低延迟）
                     │ 9 秒内无法直连 / 连接失败 / 手动切换
                     └─ canvas→JPEG(静止检测+AIMD) ─POST /frame─▶ 服务器 ─MJPEG─▶ <img>

代理模式     Python(mss) → C 差分 → Pillow JPEG → POST /frame ─▶ 服务器 ─MJPEG─▶ 观看者
                              ↑ C++ QoS 反馈（发送耗时 / 字节数）
```

没有兼容模式观众时，主持人 / 代理**不会编码也不会推帧**（代理只发心跳）。

## AI 控制电脑（DeepSeek · `/control`）

说一句话，DeepSeek 规划动作 → 你在网页上放行 → 你电脑上的 PowerShell 7 代理执行 → 输出回传 → DeepSeek 继续（ReAct 循环，最多 25 步 / 次）。

```
浏览器 /control ──plan──▶ DeepSeek API（Key 在你浏览器里，随请求转发，服务器不落盘）
     │  exec（服务端先做风险分级：safe / caution / danger / blocked）
     ▼
 ScreenBeam 服务器（动作队列 + 审批 + PostgreSQL 审计）
     ▲  GET next（长轮询，仅出站连接）   POST result
     │
 你电脑上的 pwsh 7 代理  ── 运行 PowerShell · 窗口/UIA 控件 · SendInput 鼠标键盘 · Chrome DevTools · 屏幕推流
```

### 三步使用

1. 打开 `/control`，填入 DeepSeek API Key（模型默认 `deepseek-flash`，可改 `deepseek-v4-pro`，可开「深度思考」）。
2. 选「连接本机」→ **创建控制会话** → 点 **📋 复制 PowerShell 7 代码（完整）** → 在你电脑的 **pwsh 7** 里右键粘贴、回车、输入 `YES`。（也可复制「一行命令」或「Python 备用命令」）
3. 描述任务，例如「打开 bing 搜索今日新闻并读出前 5 条标题」。左侧可实时看到你的屏幕（红点 = 光标）。

不想连接？选 **仅生成代码**：DeepSeek 写好脚本，点 **复制 PowerShell 7 代码** 自己粘贴运行。`/powershell` 模拟器里同样有 **📋 复制 PowerShell 7 代码**、**AI 生成**、**复制为一行命令（-EncodedCommand）**，可先在模拟器里试跑再复制。

> 站点地址必须是**你的电脑能访问到的**：本机运行用 `http://localhost:3000`；部署在沙箱 / 服务器上则用公网地址（首页状态条变绿后在「应用」处更新）。

### 动作集

`powershell` · `windows` · `focus_window` · `ui_tree` · `ui_invoke`（UI Automation：click / set_text / toggle / select / expand）· `click` / `move` / `drag` / `scroll` / `type` / `key` · `open` · `clipboard` · `screen_info` · `wait` · `browser`（open / tabs / goto / dom / text / click / type / press / eval / close）。
DeepSeek 没有视觉输入，所以靠 `windows` / `ui_tree` / `browser dom` / `powershell` 这些**文字观察**来「看」界面，比盲点坐标更可靠。

浏览器控制使用专用调试浏览器（`%LOCALAPPDATA%\ScreenBeam\browser-profile`，调试端口 127.0.0.1:9222）：Chrome 136+ 不允许在默认用户目录开调试端口，所以在这个专用窗口里登录一次即可长期保留，不会碰你日常的浏览器资料。

### 安全设计

| 层 | 措施 |
| --- | --- |
| 连接 | 代理只**出站**连接站点，不监听端口；控制令牌（网页）与代理令牌（本机）分离，均为 192 位随机数，仅存哈希；控制令牌不能冒充代理 |
| 启动 | 代理启动必须手动输入 `YES`；每个动作都打印在你的 pwsh 窗口；`Ctrl+C` 随时终止 |
| 审批 | `danger`（删除 / 注册表 / 关机 / 结束进程 / 下载并执行 / 改安全设置 / 提权 / 卸载 / 高影响快捷键…）**任何模式都要你点「允许」**；可选「每一步都确认」 |
| 拦截 | `blocked`（格式化 / 清盘 / diskpart / 删盘符根目录与系统目录 / 删卷影副本…）服务端直接拒绝，永不下发（规则见 `src/lib/control/risk.ts`，自检：`npx tsx scripts/risk-check.ts`） |
| 紧急停止 | 网页「⛔ 紧急停止」撤销所有待办并中止正在运行的动作；「断开并结束会话」让代理退出 |
| 审计 | 每个动作的类型 / 风险 / 审批结果 / 输出摘要写入 PostgreSQL `control_actions` |
| 额度 | DeepSeek Key 由浏览器携带；服务器环境变量 `DEEPSEEK_API_KEY` 只在请求**直连本机**时才使用（防止公网隧道被刷额度；`ALLOW_ENV_KEY_REMOTE=1` 可放开）；会话 / 规划 / 动作均有限流 |

注意：Windows UIPI 限制——普通权限的代理无法向「以管理员运行」的窗口注入输入；如确需，请自行用管理员 pwsh 运行代理。屏幕观看页 `/v/<会话号>` 知道网址的人都能看，请勿外发。

### Python + C 备用代理

```bash
make -C native                       # MinGW/MSYS2 下生成 inputsim.dll；Linux/macOS 仅生成占位桩
pip install -r agent/requirements.txt
python agent/control.py --server http://localhost:3000 --code <会话号> --token <代理令牌>
python agent/tests/test_control.py   # 离线单元测试
```

支持 `powershell` / `windows` / `focus_window` / `click` / `move` / `drag` / `scroll` / `type` / `key` / `open` / `clipboard` / `screen_info` / `wait`；`ui_tree` / `ui_invoke` / `browser` 请用 PowerShell 代理。

### 新增环境变量

`DEEPSEEK_API_KEY`（可选，仅本机直连时生效）· `DEEPSEEK_MODEL`（默认 `deepseek-flash`）· `DEEPSEEK_BASE_URL`（默认 `https://api.deepseek.com`）· `ALLOW_ENV_KEY_REMOTE=1`

### 接口（均为 HTTP 长轮询，穿过任何隧道都不会被缓冲）

`POST /api/control/sessions` 创建 · `GET /api/control/<code>/state?after=` 状态 · `POST …/plan` DeepSeek 规划 · `POST …/exec` 下发 · `POST …/approve` 审批 · `POST …/stop` 紧急停止 · `GET …/script` 重新生成代理代码 · `POST /api/control/generate` 仅生成脚本；代理侧：`GET …/next` · `POST …/result` · `POST …/hello` · `GET …/ping` · `GET …/agent.ps1`。

## 运行

```bash
npm install && npx drizzle-kit push && npm run build && npm start   # http://localhost:3000
```

浏览器共享需要 **HTTPS 或 localhost**（`getDisplayMedia` 的浏览器要求）。

### 共享整台电脑桌面（原生代理）

```bash
make -C native                       # 编译 C / C++ 扩展（缺失时 agent 也会自动 gcc/g++ 编译）
pip install -r agent/requirements.txt
python agent/agent.py --server https://你的站点            # 打印观看网址
python agent/agent.py --server http://localhost:3000 --synthetic   # 无显示器的自测画面
python agent/tests/test_native.py    # C / C++ 单元测试
```

### Rust 探针

```bash
cd probe && cargo build --release
./target/release/screenbeam-probe http://localhost:3000/v/<房间号> 10
```

## PowerShell 7.7.0 浏览器模拟器（`/powershell`）

`src/lib/ps/` 是 TypeScript 实现的 PowerShell 解释器，运行在 Web Worker 里（死循环可随时“停止”）：

- 解析器：命令模式 / 表达式模式、here-string、`$()` 插值、反引号续行、`&&` `||`、三元 / `??`、`param` / `[CmdletBinding()]`、`:label` 循环
- 语句：`if/elseif/else`、`for/foreach/while/do`、`switch -Regex/-Wildcard`、`try/catch[Type]/finally`、`throw`、函数（含 `begin/process/end`、ValidateSet、splatting）、`class` / `enum` / 继承 / `static`
- 运算符：`-eq -like -match -replace -split -join -f -is -as -in -contains -band …`（含 `-c` 前缀）、范围、数组 / 哈希表
- 约 150 个 cmdlet：`Get/Set/Add-Content`、`Get-ChildItem`、`Select/Where/ForEach/Sort/Group/Measure-Object`、`Format-Table/List`、`ConvertTo/From-Json/Csv`、`Select-String`、`Get-Date`、`Invoke-Expression`、`Start-Job`…
- .NET：`[math]` `[string]` `[datetime]` `[regex]` `[convert]` `[environment]` `[IO.Path]` `ArrayList/List/Queue/Stack/HashSet`、`StringBuilder`、`Stopwatch` …
- `$PSVersionTable.PSVersion` 为 **7.7.0**；`C:\` 是内存虚拟盘；`Get-Process` / `Get-Service` 为模拟数据

**边界说明**：这是兼容解释器，不是微软的原版运行时；无法调用真实 Windows API / COM / 注册表 / 外部 exe。`Read-Host` 从页面“标准输入”框取值。
