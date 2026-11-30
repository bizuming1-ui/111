/**
 * 动作风险分级（服务端唯一权威，本机代理不重复实现）：
 *   safe     只读观察，直接放行
 *   caution  会改变界面 / 文件，但可恢复；「每步确认」模式下需审批
 *   danger   删除 / 注册表 / 关机 / 下载执行 / 结束进程…；任何模式都必须在网页上人工点「允许」
 *   blocked  毁盘级操作（格式化、清盘、根目录删除…）；直接拒绝，永不下发
 */
export type Risk = "safe" | "caution" | "danger" | "blocked";

export const ACTION_TYPES = [
  "powershell",
  "windows",
  "focus_window",
  "ui_tree",
  "ui_invoke",
  "click",
  "move",
  "drag",
  "scroll",
  "type",
  "key",
  "open",
  "clipboard",
  "screen_info",
  "wait",
  "browser",
] as const;
export type ActionType = (typeof ACTION_TYPES)[number];

export interface ActionInput {
  type: ActionType;
  args: Record<string, unknown>;
}

const BLOCKED: [RegExp, string][] = [
  [/\b(Format-Volume|Clear-Disk|Initialize-Disk|Remove-Partition|Set-Disk|Reset-PhysicalDisk)\b/i, "磁盘格式化 / 清除"],
  [/\bdiskpart\b/i, "diskpart"],
  [/\bformat(\.com)?\s+[a-z]:/i, "format 盘符"],
  [/\bcipher(\.exe)?\s+\/w/i, "cipher /w 擦除"],
  [/\bvssadmin(\.exe)?\s+delete\b/i, "删除卷影副本"],
  [/\bbcdedit(\.exe)?\b[^\n]*\/(delete|deletevalue)/i, "破坏启动项"],
  [/\b(Remove-Item|rm|del|erase|rd|rmdir|ri)\b[^\n;|]*?['"]?[a-z]:\\['"]?(?:\s+-[a-z]+(?::\S+)?)*\s*(\*|$|[;|\r\n)])/i, "删除盘符根目录"],
  [/\b(Remove-Item|rm|del|erase|rd|rmdir|ri)\b[^\n;|]*?['"]?[a-z]:\\(windows|program files(\s\(x86\))?|users|programdata)['"]?\s*(\\?\*)?(?:\s+-[a-z]+(?::\S+)?)*\s*($|[;|\r\n)])/i, "删除系统目录"],
  [/\b(Remove-Item|rm|del|rd|rmdir)\b[^\n;|]*\$env:(SystemRoot|windir|SystemDrive|ProgramFiles|USERPROFILE)['"]?\s*(\\?\*)?(?:\s+-[a-z]+(?::\S+)?)*\s*($|[;|\r\n)])/i, "删除系统环境目录"],
];

const DANGER: [RegExp, string][] = [
  [/\b(Remove-Item|Remove-ItemProperty|Clear-Item|Clear-Content|rm|del|erase|rd|rmdir|ri)\b/i, "删除 / 清空"],
  [/\bRemove-[A-Za-z]+/i, "Remove-* 删除类命令"],
  [/\b(Stop-Computer|Restart-Computer|shutdown(\.exe)?|logoff|Suspend-Computer)\b/i, "关机 / 重启 / 注销"],
  [/\b(Stop-Process|taskkill(\.exe)?|pkill|kill)\b/i, "结束进程"],
  [/\b(reg(\.exe)?\s+(delete|add|import|load|unload|restore)|Set-ItemProperty|New-ItemProperty|Rename-ItemProperty)\b/i, "修改注册表 / 属性"],
  [/\bHK(LM|CU|CR|U|CC):?/i, "访问注册表"],
  [/\b(Set-ExecutionPolicy|Set-MpPreference|Add-MpPreference|Disable-NetAdapter|Set-NetFirewallRule|New-NetFirewallRule|netsh(\.exe)?\s+advfirewall)\b/i, "改系统安全设置"],
  [/\b(Invoke-Expression|iex)\b/i, "动态执行代码"],
  [/-(EncodedCommand|enc|ec)\b/i, "编码命令"],
  [/\b(Invoke-WebRequest|Invoke-RestMethod|iwr|irm|curl(\.exe)?|wget|Start-BitsTransfer|certutil(\.exe)?)\b[^\n]*(-OutFile|-o\b|-urlcache|-Destination)/i, "下载文件"],
  [/\b(New-Service|Set-Service|sc(\.exe)?\s+(create|config|delete)|schtasks(\.exe)?\s+\/create|Register-ScheduledTask|Register-ScheduledJob)\b/i, "创建服务 / 计划任务"],
  [/\b(net(\.exe)?\s+(user|localgroup|accounts)|New-LocalUser|Add-LocalGroupMember|Set-LocalUser)\b/i, "改账户"],
  [/-Verb\s+['"]?RunAs/i, "提权运行"],
  [/\b(Uninstall-[A-Za-z]+|winget(\.exe)?\s+uninstall|msiexec(\.exe)?\s+\/[xu]|wmic(\.exe)?\s+[^\n]*\bdelete)\b/i, "卸载软件"],
  [/\b(Send-MailMessage|Disable-WindowsOptionalFeature|Enable-WindowsOptionalFeature|Disable-ComputerRestore)\b/i, "外发 / 系统功能"],
  [/\b(Move-Item|Copy-Item)\b[^\n]*-Force\b/i, "强制覆盖"],
];

const CAUTION =
  /\b(Set-Content|Add-Content|Out-File|New-Item|Copy-Item|Move-Item|Rename-Item|Start-Process|Invoke-WebRequest|Invoke-RestMethod|iwr|irm|curl|Set-Clipboard|Set-Location|Add-Type|Expand-Archive|Compress-Archive|winget|npm|pip|choco|scoop|Start-Service|Stop-Service|Restart-Service|Set-Date)\b|\[(System\.)?IO\.File\]::(Write|Append|Delete|Move|Copy)|(^|[^>-])>{1,2}\s*[\w$"'.\\/~]/i;

const DANGER_OPEN_EXT = /\.(exe|bat|cmd|com|msi|msix|ps1|psm1|vbs|vbe|js|jse|wsf|hta|scr|lnk|reg|jar|dll|cpl)(['"]?\s*$|\?)/i;
const DANGER_KEYS = /(alt\+f4|ctrl\+alt\+(del|delete)|win\+l\b|ctrl\+shift\+(del|delete)|shift\+delete|win\+x)/i;

export function classify(a: ActionInput): { risk: Risk; reason: string } {
  const x = a.args;
  const s = (k: string) => (typeof x[k] === "string" ? (x[k] as string) : "");
  switch (a.type) {
    case "powershell": {
      const code = s("code");
      for (const [re, why] of BLOCKED) if (re.test(code)) return { risk: "blocked", reason: `已拦截：${why}` };
      for (const [re, why] of DANGER) if (re.test(code)) return { risk: "danger", reason: why };
      if (CAUTION.test(code)) return { risk: "caution", reason: "会写入 / 启动 / 联网" };
      return { risk: "safe", reason: "只读" };
    }
    case "open": {
      const t = s("target");
      if (DANGER_OPEN_EXT.test(t)) return { risk: "danger", reason: "打开可执行文件 / 脚本" };
      return { risk: "caution", reason: "打开应用 / 网址 / 文件" };
    }
    case "key":
      return DANGER_KEYS.test(s("keys")) ? { risk: "danger", reason: "高影响快捷键" } : { risk: "caution", reason: "模拟按键" };
    case "browser": {
      const op = s("op");
      if (["tabs", "dom", "text"].includes(op)) return { risk: "safe", reason: "只读" };
      if (op === "eval" && /\b(fetch|XMLHttpRequest|localStorage|document\.cookie|sessionStorage|indexedDB)\b/.test(s("js"))) return { risk: "danger", reason: "页面脚本读取凭据 / 联网" };
      return { risk: "caution", reason: "操作浏览器" };
    }
    case "clipboard":
      return s("op") === "set" ? { risk: "caution", reason: "写剪贴板" } : { risk: "safe", reason: "读剪贴板" };
    case "windows":
    case "ui_tree":
    case "screen_info":
    case "wait":
      return { risk: "safe", reason: "只读" };
    default:
      return { risk: "caution", reason: "模拟鼠标 / 键盘 / 窗口" };
  }
}

const clip = (t: string, n: number) => (t.length > n ? t.slice(0, n) + "…" : t);

export function summarize(a: ActionInput): string {
  const x = a.args;
  const s = (k: string) => (x[k] == null ? "" : String(x[k]));
  switch (a.type) {
    case "powershell":
      return "运行 PowerShell：" + clip(s("code").trim().split(/\r?\n/).find((l) => l.trim() && !l.trim().startsWith("#")) ?? s("code").trim(), 80);
    case "windows":
      return "列出窗口";
    case "focus_window":
      return `激活窗口 ${s("title") || s("hwnd")}`;
    case "ui_tree":
      return `读取控件树 ${s("title") || s("hwnd") || "(前台窗口)"}`;
    case "ui_invoke":
      return `控件 ${s("op") || "click"}：${s("name") || s("automationId")}${s("text") ? " ← " + clip(s("text"), 30) : ""}`;
    case "click":
      return `${s("double") === "true" ? "双击" : "点击"} (${s("x")}, ${s("y")}) ${s("button") || "left"}`;
    case "move":
      return `移动光标 (${s("x")}, ${s("y")})`;
    case "drag":
      return `拖动 (${s("x1")}, ${s("y1")}) → (${s("x2")}, ${s("y2")})`;
    case "scroll":
      return `滚轮 ${s("dy")}`;
    case "type":
      return `键入：${clip(s("text"), 50)}`;
    case "key":
      return `按键：${s("keys")}`;
    case "open":
      return `打开：${clip(s("target"), 70)}`;
    case "clipboard":
      return s("op") === "set" ? "写入剪贴板" : "读取剪贴板";
    case "screen_info":
      return "读取屏幕信息";
    case "wait":
      return `等待 ${s("ms")} ms`;
    case "browser":
      return `浏览器 ${s("op")}${s("url") ? " " + clip(s("url"), 60) : ""}${s("selector") ? " " + clip(s("selector"), 40) : ""}${s("text") && s("op") !== "eval" ? " “" + clip(s("text"), 30) + "”" : ""}`;
  }
}
