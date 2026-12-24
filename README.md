# Nimbus · Computer Use

由 **DeepSeek V4.1 Flash（1214）** 驱动的 Windows 电脑操作助手：说出任务，它看屏幕、读界面结构、操作鼠标键盘完成工作，过程全程流式可见。

## 一键安装并启动（PowerShell 7）

```powershell
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
```

同一条指令即可更新到最新版本。安装脚本会按最新提交号下载代码。

要连安装脚本本身也绕过缓存（刚提交后推荐）：

```powershell
irm https://api.github.com/repos/bizuming1-ui/111/contents/install.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
```

安装位置 `%LOCALAPPDATA%\Nimbus\app`，并创建桌面快捷方式。首次打开时在设置中填入 [DeepSeek API Key](https://platform.deepseek.com/api_keys)。

需要：Windows 10/11、PowerShell 7（`winget install Microsoft.PowerShell`）、Edge 或 Chrome。无需 Node / Python。

## 能力

- **双重感知**：UI Automation 无障碍树（按元素编号精准点击）+ 屏幕截图（视觉）
- **本地直达**：整句就是一个确定动作时（如“打开记事本”“按 ctrl+s”“显示桌面”“向下滚动”）不经模型直接在本地执行（按键、滚动通常百毫秒内；打开应用还取决于窗口出现速度）；确认策略照常生效，设置里可关闭
- **并行竞速**：同一请求最多 4 路对冲，首个出字者胜出、其余取消，只执行胜者的动作；支持多个 API Key 轮换与故障切换（DeepSeek 并发按账户计算，多 Key 不提高并发上限；竞速会多消耗 token）
- **常驻预热**：工作运行空间与 HTTPS 连接跨任务复用
- **流式执行**：思考、回复、动作实时显示；一次回复批量执行多个动作，减少往返
- **精准点击**：按元素编号点击前读取实时位置；控件过多时优先保留可操作元素；小目标可先放大（`zoom`）
- **工具**：放大查看、点击、输入（含中文）、快捷键、滚动、拖拽、启动应用、窗口切换、PowerShell、向你提问
- **流式抢跑**：某个动作的参数一传完就执行，不等整段回复结束（需要确认的动作仍会停下来等你；设置里可关闭）
- **自适应等待**：界面稳定立即继续，加载中则多等；`wait_for` 直接等目标文字出现
- **技能与 Agent**：支持开放的 `SKILL.md` 格式，内置与推荐库一键安装，也可从 GitHub 链接或粘贴安装
- **速度档**：闪电 / 极快 / 平衡 / 慢速演示
- **人在回路**：敏感操作需确认；移动鼠标即暂停接管；按住 `Esc` 停止
- **苹果风格深色界面**：任务时自动缩为右下角悬浮窗

用户安装的技能与 Agent 保存在 `%APPDATA%\Nimbus\skills` 和 `agents`，更新程序不会丢失。

## 模型

API 模型名 `deepseek-flash`（DeepSeek 文档：当前由 DeepSeek-V4.1-Flash-1214 提供服务），支持思考模式、工具调用与图片输入。推理强度：闪电(none) / 快速(low) / 均衡(high) / 深度(max)。

## 安全与隐私

- 本地服务只监听 `localhost`，每次启动生成一次性令牌，并校验 Host 头
- API Key 用 Windows DPAPI 加密保存在本机，**不要提交到仓库**
- 执行任务时，窗口内容（截图与界面文字）会发送给 DeepSeek API。请关闭无关的敏感窗口
- 模型可能出错。涉及金钱、账号、数据删除的任务请保持「智能」或「严格」确认

## 已知限制

- 仅支持主显示器；锁屏或最小化的远程桌面会话无法截图
- 以管理员身份运行的窗口需要同样以管理员身份启动 Nimbus 才能操作
- 游戏等不提供无障碍信息的界面只能依靠截图定位

## 目录

```
install.ps1          一键安装脚本
Start-Nimbus.ps1     启动器
src/                 Win32 · 桌面层 · 工具 · 技能 · DeepSeek 流式 · Agent · 服务器
skills/  agents/     内置技能与 Agent
catalog/             推荐库（App 内一键安装）
ui/                  App 界面
```
