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

### 数据通路

```
浏览器模式   getDisplayMedia ─WebRTC(P2P)─▶ 观看者          （默认，低延迟）
                     │ 9 秒内无法直连 / 连接失败 / 手动切换
                     └─ canvas→JPEG(静止检测+AIMD) ─POST /frame─▶ 服务器 ─MJPEG─▶ <img>

代理模式     Python(mss) → C 差分 → Pillow JPEG → POST /frame ─▶ 服务器 ─MJPEG─▶ 观看者
                              ↑ C++ QoS 反馈（发送耗时 / 字节数）
```

没有兼容模式观众时，主持人 / 代理**不会编码也不会推帧**（代理只发心跳）。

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
