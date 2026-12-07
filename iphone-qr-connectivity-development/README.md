# PairLink · iPhone 扫码对连

一台 iPhone 显示二维码，另一台 iPhone 用**系统相机**扫一扫、点开链接，两台手机立刻建立
**端到端加密的点对点连接**（WebRTC 数据通道），可以聊天、互传文件（≤100 MB，SHA-256 校验）。
无需安装 App、无需蓝牙/AirDrop 权限，iOS Safari 原生支持。

> iOS 网页无法直接使用蓝牙/NFC，所以采用「二维码 = 带密钥的一次性邀请」+ WebRTC 的方案。
> 页面需通过 HTTPS 访问（WebRTC / WebCrypto 要求安全上下文）。

## 连接流程

1. A 打开首页 → 浏览器生成 128 位随机密钥 `k`，向服务器创建一次性会话（PostgreSQL）。
   二维码 = `https://host/j/<会话id>#<k>`，`k` 在 URL 片段中，**浏览器不会发送给服务器**。
2. B 用相机扫码 → Safari 打开链接 → 原子 `UPDATE … WHERE status='waiting'` 认领会话（二维码只能被一台设备使用）。
3. 双方通过服务器交换 SDP/ICE，但全部用 `HKDF(k)` 派生的 AES-GCM 密钥加密——服务器只中转密文。
4. WebRTC 数据通道打开后：HELLO 帧带 ECDH P-256 公钥 + `HMAC(k, 角色‖公钥)`（证明对方真的扫了这个码），
   再 `HKDF(ECDH 共享密钥, salt=k, info=双方公钥)` 得到应用层 AES-256-GCM 密钥。
5. 双方各显示由 Rust 内核计算的 **安全码**（6 位数字 + 4 个图标），核对一致即排除中间人。
6. 此后所有帧：序号严格递增（防重放/乱序）、AAD 绑定（角色‖类型‖序号）、CRC32 帧校验。

## 多语言分工

| 语言 | 位置 | 作用 |
| --- | --- | --- |
| **Rust → WASM** | `native/rust` → `public/pairlink_core.wasm`（25 KB） | 协议内核：帧编解码、CRC32、流式 SHA-256、SAS。在手机浏览器里真实运行 |
| **C** | `native/c/pairlink_ref.c` | 同一协议的独立参考实现，用于差分测试 |
| **Python** | `tools/pairlink_ref.py`、`tools/e2e_api_test.py` | 基于 zlib/hashlib 的第三参考实现；信令 API 并发/鉴权端到端测试 |
| **TypeScript** | `src/` | Next.js 应用、WebRTC、WebCrypto、信令 API；`ts-core.ts` 是 WASM 不可用时的回退内核 |
| **SQL (PostgreSQL/Drizzle)** | `src/db/schema.ts` | 会话与密文信令中转，终态自动清除 |

`node tools/crosscheck.mjs`：Rust/WASM、TypeScript、C、Python 四个实现对数千条随机/畸形用例逐行比对
（含 6 种错误码的校验顺序），必须完全一致。

## 验证

```bash
make verify                                  # Rust 单测 + 重建 wasm + 四语言交叉验证
make test-api BASE=http://127.0.0.1:3000     # Python：16 路并发抢码只有 1 个成功、鉴权、长轮询等
make test-e2e BASE=http://127.0.0.1:3000     # 两个真实 Chromium 模拟两台 iPhone 走完整流程
```

## 网络说明

- 同一 Wi-Fi 下最稳定；跨网络依赖 STUN（`/api/ice`，默认 Google / Cloudflare）。
- 严格的蜂窝/企业 NAT 需要 TURN：设置服务端环境变量 `TURN_URL`（逗号分隔）、`TURN_USERNAME`、`TURN_CREDENTIAL`。
  走中继时内容依然端到端加密。
- 配对期间请保持两台手机屏幕常亮并停留在页面上（已请求 Screen Wake Lock）。
