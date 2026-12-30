# Nimbus 8 · Computer Use（Rust · Qwen3.8-Flash）

打字或开口下任务，它看着桌面、操作鼠标键盘完成工作。模型为阿里云百炼 **qwen3.8-flash**（OpenAI 兼容接口，原生工具调用）。同一套 Rust 代码有两个原生后端。

## 启动（WSL2 / Linux 一条命令，不需要 PowerShell）

```bash
# 原生 Linux 版：Agent 在 Linux 里运行，XTEST 操控 Linux 桌面（WSL2 下是一个独立的 Xephyr 桌面窗口）
curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash

# Windows 版：在 WSL2 里交叉编译并启动，操控 Windows 桌面（UIA 控件树、DXGI、系统 OCR 等原有能力全部保留）
curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash -s -- windows
```

同一命令即更新：拉取最新代码、按 `MANIFEST.sha256` 校验每个文件、编译、启动。
首次运行提示粘贴一次百炼 API Key（[百炼控制台](https://bailian.console.aliyun.com/)，北京与新加坡的 Key 均可，自动识别地域）。
启动默认是满血档（`--unleashed`：turbo 速度等，不改确认策略；`NIMBUS_KEEP_SETTINGS=1` 保留原设置）。
其他子命令：`... | bash -s -- bench`（性能实测）、`selftest`（点击精度自检）、`probe`（真实模型连通与坐标校准）、`check`（校验 + 单元测试）。

> WSL2 里的 Linux 进程无法向 Windows 桌面注入输入（系统隔离），所以操控 Windows 时运行的是 Windows 版可执行文件；
> 它通过 `run_shell` 工具在 WSL2 里执行原生 Linux 命令。

## 从 pwsh7 启动（操控本机 Windows）

```
wsl
curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash -s -- windows
```

性能实测：同一命令后加 `windows bench`。

## qwen3.8-flash 用法

| 能力 | 用法 |
|---|---|
| 混合思考 | `enable_thinking` + `reasoning_effort`：low（4K）/ medium（16K）/ xhigh（256K 预算）。智能档首步与出错步 xhigh，常规步 medium |
| 原生工具 | `tools` + `parallel_tool_calls` + `tool_stream`；参数一收全立即执行 |
| 思考连续性 | `preserve_thinking`，历史里原样回传 `reasoning_content` |
| 视觉 | 1920×1080 原生发送（上限 2,621,440 像素）；高清模式 `vl_high_resolution_images`，最高 4K |
| 坐标 | 0–1000 归一化 |
| 上下文缓存 | 官方接入点打显式 `cache_control` 断点（系统提示词 + 工具；最新一步稳定部分） |
| 输出 | `max_completion_tokens`，最高 131072 |

## 首字时间与稳定性

启动和打字时预热连接；北京 / 新加坡接入点 × 系统代理 / 直连实测，走最快且认可 Key 的那条；HTTP/2 长连接保活；
首字节看门狗、瞬时故障自动重发（已执行的动作绝不重放）、接入点不认识的可选参数自动去掉重发。
首字时间最终取决于百炼服务与你的网络，状态栏显示每步实测值。

## Linux 版说明

- 鼠标键盘：X11 XTEST 原生协议（不启动外部进程），中文等任意字符直接输入。
- 安全：没有无障碍控件树，用本地 tesseract 识别按钮文字，“删除 / 支付 / 发送”类按钮仍需确认。
- 差异：没有控件编号（模型按截图坐标点击）；`workbench` 只在 Windows 版。
- 按 Esc 停止、动鼠标接管，同 Windows 版（XInput2，只认真实设备）。

## 性能与验证（Linux 版）

- 截屏走 MIT-SHM 共享内存（不支持时自动回退 `GetImage`；`NIMBUS_NO_SHM=1` 强制回退）。
- XTEST 事件合并为一次往返；点击节奏由设置里的连点间隔决定。
- 连点时只抓目标周围一小块做复核，并紧贴着按下前做：间隔期间冒出的弹窗、变样的按钮会被拦下，不会照点。
- `selftest` 除原始输入精度外，还实测 Agent 的连点流水线（命中数、每次耗时、目标变化拦截）。
- 中文等字符映射到空闲键码后保留（始终给其他程序留 4 个空位），不再“打完即撤销”。
- OCR 按横带多核并行，像素没变的横带直接复用上次结果。
- 热路径是 C++：`app/native/x11.cpp`（XCB 截屏 + XTEST 输入）、`core/native/pixels.cpp`（缩放与变化检测，运行时选 AVX-512 / AVX2 / SSE2）、`app/native/jpeg.cpp`（libjpeg-turbo）。
- GPU：`app/native/gpu.cpp`（OpenGL ES 3.1 计算着色器，WSL2 经 Mesa D3D12）。只有本机实测结果逐字节一致且比 CPU 快时才启用；`... | bash -s -- bench` 查看实测结论。
- Windows 版的输入与截屏仍是 Rust（UIA / DXGI），共享 C++ 像素内核；大图缩放可走 Direct3D 11 计算着色器（`app/native/d3d11.cpp`），同样只有实测一致且更快才启用。

## 本地热路径与待机

- JPEG 多核编码（`core/src/pjpeg.rs`）：条带并行 + 重启标记拼接，解码像素与单线程一致。
- 画面逐字节未变时不重复上传截图。
- 空闲时每 25 秒保温一次到模型服务的连接（不消耗 Token；`NIMBUS_STANDBY=off` 关闭）。

```bash
# 真实 X 服务上的端到端检查（需要 xterm、tesseract、窗口管理器）
DISPLAY=:7 cargo test --release -p nimbus -- --ignored --test-threads=1
```

## 8.1 本地热路径改进

- **增量截屏（Windows）**：只拷贝 DXGI 报告的变化矩形（`core/src/damage.rs`）。开头 30 帧、之后每 2 秒核对一次整屏，发现漏报即自动退回整屏拷贝；`NIMBUS_CAPTURE=full` 手动关闭。`selftest` 会打印状态与次数。
- **动画感知稳定判定**：视频、转圈持续变化时，其余画面静止即放行（至少过了原上限的一半）。
- **`wait_for` 本地 OCR**：控件树读不到的网页 / 微信文字，直接在目标窗口画面里识别（设置 `localOcr`）。
- **JPEG 条带缓存**：没变的条带不重编，输出与整张重编逐字节相同。
- **连点光标连续滑动**：停在复核区域之外再落点，每下最多多花 24 ms（设置 `fluidCursor` 可关）。
- **启动 / 待机预热截屏管线**；修复模型把 `keys` 写成字符串数组时报 `Unknown key`。

## 8.2 本地热路径改进

- **OCR 常驻引擎（Linux，`app/native/ocr.cpp`）**：libtesseract 加载一次常驻，不再每条横带启动一个进程；识别结果与命令行逐词逐框一致。放大与二值化改为 C++ 多线程，输出逐字节不变。`NIMBUS_OCR=cli` 可切回旧方式。代价：常驻引擎多占一部分内存。
- **请求体少一次整份复制**：消息历史（含 Base64 截图）直接移交给请求体。
- **连点光标不刹停**：飞到复核区域边缘时保持速度，不再减速到零。

## 安全（本地 Rust 内核，模型无法放宽）

- 直接拒绝：格式化 / 递归删除根与系统目录、覆写磁盘、读取凭据与密钥、自动操作密码管理器。
- 需要确认：发送 / 支付 / 删除类按钮、PowerShell、Linux 命令、终端输入。
- 同一回复里重复的关闭 / 删除组合键只执行一次；无反应的落点原样再点会先拦一次。

任务执行时屏幕截图会发送给百炼；语音识别由浏览器提供。模型不保证零失误。

## 结构与开发

```
core/   纯逻辑（native/ 为 C++ 像素内核）：qwen.rs 协议与解析 · safety.rs 安全内核 · prompt.rs 提示词
app/    主循环、工具、网络、界面服务；app/src/linux/ 为 Linux 后端，其余系统文件为 Windows 后端
ui/ workbench/web/  界面
run.sh  一键拉取 / 校验 / 编译 / 启动
```

```bash
cargo test -p nimbus-core
cargo build --release -p nimbus                                   # Linux 版
cargo build --release -p nimbus --target x86_64-pc-windows-gnu    # Windows 版
```
