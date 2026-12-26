# Nimbus 2 · Computer Use（Rust）

说出任务，它看屏幕、读界面结构、操作鼠标键盘完成工作。由百炼 `qwen3.8-flash` + `qwen3.8-omni-flash-realtime` 驱动。单个 exe，界面与 1.x 相同。

## 安装 / 更新 / 启动（PowerShell 7）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

优先下载 GitHub Actions 编译好的 exe（校验 SHA-256）；没有时在本机用 MSVC 编译（缺工具会用 winget 安装）。
安装到 `%LOCALAPPDATA%\Nimbus\rust`。设置、API Key（DPAPI）、历史、技能与 1.x 通用，无需重填。

真机精度自检：`irm https://raw.githubusercontent.com/bizuming1-ui/111/main/Verify-Nimbus.ps1 | iex`

## 点击精度流水线

1. **语义锁定**：模型给出 `target`，匹配同名控件（UI Automation，缺失时枚举 Win32 子控件）
2. **实时位置与遮挡检查**：可点击点 + 命中测试
3. **放大复核**：坐标处没有任何控件时（自绘界面），裁出局部让模型再指认一次
4. **点击前画面复核**：目标没变就点；整体移动了就跟过去；内容换了就不点
5. **像素级落点**：修正绝对坐标取整误差，点后核对光标
6. **反应检测**：点击处毫无变化时告知模型并附放大图

设置项 `precision`（`%APPDATA%\Nimbus\config.json`）：`auto`（默认）/ `max` / `off`。

## 结构

```
core/   精度与决策引擎（纯逻辑；浏览器模拟器编译的也是它）
app/    Windows 程序：输入、截图、UIA、模型、Omni、代理、本地服务
sim/    WASM 导出层
ui/ skills/ agents/ catalog/   与 1.x 相同，编译进 exe
tools/e2e.py                   端到端自检（模型接口为本地模拟）
```

开发：`cargo test -p nimbus-core`，`cargo build --release -p nimbus`。

## 与 1.x 的差异

- `workbench/`（C# 实时画面/终端）与 `serve/` 未改动，仍可单独使用
- 路由排序按首字延迟与冷却时间（1.x 还参考 tok/s）
- 启动时不预热 Omni 链路；单独使用实时模型时每步新建连接（1.x 预先握手）
- 1.x 的 PowerShell 测试（`tests/`、`proof/`）由 `cargo test`、`tools/e2e.py`、`nimbus selftest` 取代，覆盖面更窄
