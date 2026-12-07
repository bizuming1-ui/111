# PairLink · iPhone 扫码对连（GitHub Pages 版）

一台手机显示二维码，另一台用**系统相机**扫一扫，两台手机立刻建立**端到端加密的点对点连接**（WebRTC），可聊天、互传文件（≤100 MB，SHA-256 校验）。无需安装 App，无需自己的服务器。

**部署后的地址：** `https://bizuming1-ui.github.io/111/`

## 3 分钟上线（详细图文教程在站点的「部署教程」页）

1. 把本项目**全部文件**放到仓库根目录（包括隐藏的 `.github/` 文件夹）。
2. 仓库 → **Settings → Pages → Build and deployment → Source: GitHub Actions**。
3. 推送到 `main`，等 Actions 变绿（约 1–2 分钟）。
4. 手机/电脑打开 `https://bizuming1-ui.github.io/111/`，A 点「生成二维码」，B 用相机扫码。

## 架构

```
手机 A ──(AES-GCM 加密的 SDP/ICE)──▶ ntfy.sh 公共邮箱 ◀──(同左)── 手机 B
   │            密钥 k 只在二维码的 #片段 里，浏览器不会上传                 │
   └──────────────  WebRTC 数据通道（点对点，端到端加密）  ───────────────┘
```

| 语言 | 位置 | 作用 |
| --- | --- | --- |
| Rust → WASM | `native/rust` | 协议内核：成帧、CRC-32、流式 SHA-256、安全码（SAS） |
| C | `native/c` | 独立参考实现（差分测试） |
| Python | `tools/pairlink_ref.py` | 第三参考实现 |
| TypeScript | `src/` | 应用、WebRTC、WebCrypto、协议引擎、模拟器 |
| JavaScript | `tools/*.mjs` | 交叉验证、端到端模拟、WASM 内嵌 |

## 命令

```bash
npm install
npm run dev                  # 本地开发
npm run build                # 产物：dist/index.html（单文件，可直接托管）
node tools/e2e-sim.mjs       # 协议端到端模拟（15 项检查，含 3 种攻击）
make verify                  # Rust 单测 + 重建 wasm + Rust/WASM=TS=C=Python 交叉验证
```
