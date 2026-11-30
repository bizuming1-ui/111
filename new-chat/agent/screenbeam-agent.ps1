param(
    [Parameter(Mandatory)][string]$Server,
    [Parameter(Mandatory)][string]$Code,
    [Parameter(Mandatory)][string]$Token,
    [switch]$Yes,        # 跳过启动确认（仅限你自己信任的会话）
    [switch]$NoScreen,   # 不推送屏幕画面
    [int]$Fps = 4        # 屏幕推送最大帧率
)
# ======================================================================================
# ScreenBeam 本机控制代理 (PowerShell 7 / Windows)
#   • 只向外连接你的 ScreenBeam 站点（HTTP 长轮询），不监听任何端口
#   • 只执行网页端已放行的动作；危险动作需要你在网页上点「允许」，毁盘级命令服务端直接拒绝
#   • 每个动作都会打印在本窗口；Ctrl+C 随时终止；网页端「紧急停止」会中止正在运行的动作
#   • 能力：运行 PowerShell / 窗口与控件(UI Automation) / 鼠标键盘(SendInput) / 浏览器(Chrome DevTools) / 屏幕推流
# ======================================================================================
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if ($PSVersionTable.PSVersion.Major -lt 7) { Write-Host '需要 PowerShell 7+（请运行 pwsh，而不是 powershell.exe）' -ForegroundColor Red; return }
if (-not $IsWindows) { Write-Host '该代理目前仅支持 Windows；其他系统请使用 agent/control.py' -ForegroundColor Red; return }

$Server = $Server.TrimEnd('/')
$Api = "$Server/api/control/$Code"
$Hdr = @{ 'x-agent-token' = $Token }

Write-Host ''
Write-Host '  ScreenBeam 本机控制代理' -ForegroundColor Cyan
Write-Host "  站点  $Server"
Write-Host "  会话  $Code"
Write-Host '  该会话的网页端将能够：运行命令、操作窗口 / 鼠标 / 键盘、控制浏览器' -ForegroundColor Yellow
Write-Host '  危险动作会在网页上等你确认；Ctrl+C 随时终止。' -ForegroundColor Yellow
if (-not $Yes) {
    $ans = Read-Host '  只有这是你自己刚刚在网页上创建的会话才输入 YES 继续'
    if ($ans -cne 'YES') { Write-Host '  已取消。' -ForegroundColor DarkGray; return }
}

# ---------------------------------- 原生能力 (C# P/Invoke) ----------------------------------
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace SB {
    public static class Win {
        [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
        [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
        [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr extra; }
        [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
        [StructLayout(LayoutKind.Explicit)] struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
        [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public INPUTUNION u; }
        delegate bool EnumProc(IntPtr h, IntPtr l);

        [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] i, int size);
        [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
        [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
        [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
        [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
        [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
        [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
        [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr h);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
        [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
        [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScan(char c);
        [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool f);
        [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();

        public static int[] Screen() { return new int[] { GetSystemMetrics(0), GetSystemMetrics(1) }; }
        public static int[] Cursor() { POINT p; GetCursorPos(out p); return new int[] { p.X, p.Y }; }
        public static long Foreground() { return GetForegroundWindow().ToInt64(); }
        public static ushort Vk(char c) { return (ushort)(VkKeyScan(c) & 0xff); }

        static void Send(INPUT[] a) { SendInput((uint)a.Length, a, Marshal.SizeOf(typeof(INPUT))); }
        static INPUT M(uint flags, uint data) { INPUT i = new INPUT(); i.type = 0; i.u.mi.dwFlags = flags; i.u.mi.mouseData = data; return i; }
        static INPUT K(ushort vk, ushort scan, uint flags) { INPUT i = new INPUT(); i.type = 1; i.u.ki.vk = vk; i.u.ki.scan = scan; i.u.ki.flags = flags; return i; }
        static bool Ext(ushort v) { return (v >= 0x21 && v <= 0x28) || v == 0x2D || v == 0x2E || v == 0x5B || v == 0x5C; }

        public static void Move(int x, int y) { SetCursorPos(x, y); }

        // button: 0 左键 1 右键 2 中键
        public static void Click(int x, int y, int button, int count) {
            SetCursorPos(x, y); Thread.Sleep(40);
            uint down = button == 1 ? 0x0008u : (button == 2 ? 0x0020u : 0x0002u);
            uint up = button == 1 ? 0x0010u : (button == 2 ? 0x0040u : 0x0004u);
            for (int n = 0; n < count; n++) {
                Send(new INPUT[] { M(down, 0) }); Thread.Sleep(25);
                Send(new INPUT[] { M(up, 0) }); Thread.Sleep(70);
            }
        }

        public static void Drag(int x1, int y1, int x2, int y2) {
            SetCursorPos(x1, y1); Thread.Sleep(60);
            Send(new INPUT[] { M(0x0002, 0) });
            for (int s = 1; s <= 24; s++) { SetCursorPos(x1 + (x2 - x1) * s / 24, y1 + (y2 - y1) * s / 24); Thread.Sleep(14); }
            Thread.Sleep(40);
            Send(new INPUT[] { M(0x0004, 0) });
        }

        public static void Wheel(int notches) { Send(new INPUT[] { M(0x0800, unchecked((uint)(notches * 120))) }); }

        public static void Key(ushort vk, bool down) { Send(new INPUT[] { K(vk, 0, (down ? 0u : 2u) | (Ext(vk) ? 1u : 0u)) }); }

        // 以 Unicode 方式键入，支持中文 / 符号；换行用回车键
        public static void Text(string s, int delay) {
            foreach (char c in s) {
                if (c == '\r') continue;
                if (c == '\n') { Key(0x0D, true); Key(0x0D, false); }
                else Send(new INPUT[] { K(0, c, 0x0004), K(0, c, 0x0006) });
                if (delay > 0) Thread.Sleep(delay);
            }
        }

        public static string Title(long hwnd) {
            IntPtr h = new IntPtr(hwnd);
            int n = GetWindowTextLength(h);
            if (n <= 0) return "";
            StringBuilder sb = new StringBuilder(n + 1);
            GetWindowText(h, sb, n + 1);
            return sb.ToString();
        }

        // 每行：hwnd \t pid \t x,y,w,h \t 状态 \t 标题
        public static string[] Windows() {
            List<string> l = new List<string>();
            EnumWindows(delegate (IntPtr h, IntPtr p) {
                if (!IsWindowVisible(h)) return true;
                string t = Title(h.ToInt64());
                if (t.Length == 0) return true;
                RECT r; GetWindowRect(h, out r);
                uint pid; GetWindowThreadProcessId(h, out pid);
                l.Add(h.ToInt64() + "\t" + pid + "\t" + r.L + "," + r.T + "," + (r.R - r.L) + "," + (r.B - r.T) + "\t" + (IsIconic(h) ? "最小化" : "") + "\t" + t);
                return true;
            }, IntPtr.Zero);
            return l.ToArray();
        }

        public static bool Focus(long hwnd) {
            IntPtr h = new IntPtr(hwnd);
            if (IsIconic(h)) ShowWindow(h, 9);
            uint pid;
            uint fgThread = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
            uint me = GetCurrentThreadId();
            AttachThreadInput(me, fgThread, true);
            BringWindowToTop(h);
            bool ok = SetForegroundWindow(h);
            AttachThreadInput(me, fgThread, false);
            return ok;
        }
    }
}
'@
[void][SB.Win]::SetProcessDPIAware()   # 使用物理像素坐标，与 UI Automation / 截图一致

# 屏幕抓取 + JPEG 编码（System.Drawing）；失败只影响推流，不影响控制
$HasCap = $false
try {
    Add-Type -AssemblyName System.Drawing
    Add-Type -ReferencedAssemblies @([System.Drawing.Bitmap].Assembly.Location, [System.Drawing.Size].Assembly.Location) -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;

namespace SB {
    public static class Cap {
        [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)] struct PT { public int X, Y; }
        [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool GetCursorPos(out PT p);
        [System.Runtime.InteropServices.DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
        public static byte[] Jpeg(int maxW, long quality) {
            int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
            using (Bitmap bmp = new Bitmap(w, h)) {
                using (Graphics g = Graphics.FromImage(bmp)) {
                    g.CopyFromScreen(0, 0, 0, 0, new Size(w, h));
                    PT c; GetCursorPos(out c);   // 用红点标出光标，方便观看 AI 在点哪里
                    g.FillEllipse(Brushes.Red, c.X - 6, c.Y - 6, 12, 12);
                    g.DrawEllipse(Pens.White, c.X - 6, c.Y - 6, 12, 12);
                }
                Bitmap src = bmp;
                Bitmap scaled = null;
                if (w > maxW) {
                    int nh = h * maxW / w;
                    scaled = new Bitmap(maxW, nh);
                    using (Graphics g2 = Graphics.FromImage(scaled)) {
                        g2.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBilinear;
                        g2.DrawImage(bmp, 0, 0, maxW, nh);
                    }
                    src = scaled;
                }
                try {
                    ImageCodecInfo enc = null;
                    foreach (ImageCodecInfo e in ImageCodecInfo.GetImageEncoders()) if (e.MimeType == "image/jpeg") enc = e;
                    EncoderParameters ep = new EncoderParameters(1);
                    ep.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, quality);
                    using (MemoryStream ms = new MemoryStream()) { src.Save(ms, enc, ep); return ms.ToArray(); }
                } finally { if (scaled != null) scaled.Dispose(); }
            }
        }
    }
}
'@
    $HasCap = $true
} catch { Write-Host "  屏幕推流不可用：$($_.Exception.Message)" -ForegroundColor DarkYellow }

$UIA = $false
try { Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes; $UIA = $true } catch { Write-Host '  UI Automation 不可用（将只能用坐标点击）' -ForegroundColor DarkYellow }

# ------------------------------------------- 通信 -------------------------------------------
function Invoke-Api([string]$Method, [string]$Path, $Body = $null, [int]$Timeout = 30) {
    $p = @{ Method = $Method; Uri = "$Api/$Path"; Headers = $Hdr; TimeoutSec = $Timeout; ErrorAction = 'Stop' }
    if ($null -ne $Body) { $p.Body = ($Body | ConvertTo-Json -Depth 8 -Compress); $p.ContentType = 'application/json; charset=utf-8' }
    Invoke-RestMethod @p
}

function Test-Abort([int]$Base) {
    try { $r = Invoke-Api GET 'ping' $null 5; return (($r.abort -gt $Base) -or [bool]$r.end) } catch { return $false }
}

function Get-Arg($x, [string]$n, $d = $null) { $v = $x.$n; if ($null -eq $v) { return $d } else { return $v } }

# ------------------------------------------- 动作实现 -------------------------------------------
$VK = @{
    'ctrl' = 0x11; 'control' = 0x11; 'shift' = 0x10; 'alt' = 0x12; 'win' = 0x5B; 'windows' = 0x5B; 'cmd' = 0x5B
    'enter' = 0x0D; 'return' = 0x0D; 'tab' = 0x09; 'esc' = 0x1B; 'escape' = 0x1B; 'space' = 0x20; 'backspace' = 0x08
    'delete' = 0x2E; 'del' = 0x2E; 'insert' = 0x2D; 'home' = 0x24; 'end' = 0x23; 'pageup' = 0x21; 'pagedown' = 0x22
    'up' = 0x26; 'down' = 0x28; 'left' = 0x25; 'right' = 0x27; 'capslock' = 0x14; 'printscreen' = 0x2C; 'apps' = 0x5D
    'plus' = 0xBB; 'minus' = 0xBD
}

function Get-Vk([string]$n) {
    $k = $n.Trim().ToLowerInvariant()
    if ($VK.ContainsKey($k)) { return [int]$VK[$k] }
    if ($k -match '^f(\d{1,2})$' -and [int]$Matches[1] -ge 1 -and [int]$Matches[1] -le 24) { return (0x70 + [int]$Matches[1] - 1) }
    if ($k.Length -eq 1) { return [int][SB.Win]::Vk($k[0]) }
    throw "未知按键：$n"
}

function Send-Keys([string]$keys) {
    foreach ($chord in ($keys.Trim() -split '\s+')) {
        $parts = @($chord -split '\+' | Where-Object { $_ -ne '' })
        if ($parts.Count -eq 0) { continue }
        $vks = @($parts | ForEach-Object { Get-Vk $_ })
        $last = [uint16]$vks[-1]
        $mods = @(); if ($vks.Count -gt 1) { $mods = @($vks[0..($vks.Count - 2)]) }
        foreach ($m in $mods) { [SB.Win]::Key([uint16]$m, $true) }
        [SB.Win]::Key($last, $true); [SB.Win]::Key($last, $false)
        [array]::Reverse($mods)
        foreach ($m in $mods) { [SB.Win]::Key([uint16]$m, $false) }
        Start-Sleep -Milliseconds 50
    }
}

function Resolve-Win($x) {
    if ($x.hwnd) { return [long]$x.hwnd }
    if ($x.title) {
        $m = @([SB.Win]::Windows() | Where-Object { ($_ -split "`t", 5)[4] -like "*$($x.title)*" }) | Select-Object -First 1
        if (-not $m) { throw "找不到标题包含 '$($x.title)' 的窗口" }
        return [long](($m -split "`t")[0])
    }
    return [SB.Win]::Foreground()
}

function Get-Windows {
    $out = foreach ($l in [SB.Win]::Windows()) {
        $f = $l -split "`t", 5
        $pn = (Get-Process -Id ([int]$f[1]) -ErrorAction SilentlyContinue).ProcessName
        "hwnd=$($f[0]) | $pn($($f[1])) | $($f[2]) | $($f[3]) | $($f[4])"
    }
    return ($out -join "`n")
}

function Invoke-Script([string]$src, [int]$timeoutSec, [int]$abortBase) {
    $ps = [powershell]::Create()
    try {
        [void]$ps.AddScript("& {`n$src`n} *>&1 | Out-String -Width 200")
        $h = $ps.BeginInvoke()
        $t0 = [DateTime]::UtcNow; $last = $t0
        while (-not $h.AsyncWaitHandle.WaitOne(200)) {
            $now = [DateTime]::UtcNow
            if (($now - $t0).TotalSeconds -gt $timeoutSec) { $ps.Stop(); throw "运行超过 ${timeoutSec} 秒，已终止" }
            if (($now - $last).TotalSeconds -ge 2) { $last = $now; if (Test-Abort $abortBase) { $ps.Stop(); throw '已被网页端紧急停止' } }
        }
        return (($ps.EndInvoke($h) -join '').TrimEnd())
    } finally { $ps.Dispose() }
}

function Get-UiRoot($x) { [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr](Resolve-Win $x)) }

function Get-UiTree($x) {
    if (-not $UIA) { throw 'UI Automation 不可用' }
    $depth = [int](Get-Arg $x 'depth' 4); $max = [int](Get-Arg $x 'max' 200)
    $root = Get-UiRoot $x
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $lines = [System.Collections.Generic.List[string]]::new()
    $stack = [System.Collections.Generic.Stack[object]]::new()
    $stack.Push(@($root, 0))
    while ($stack.Count -gt 0 -and $lines.Count -lt $max) {
        $it = $stack.Pop(); $el = $it[0]; $d = [int]$it[1]
        $c = $el.Current
        if ($c.IsOffscreen -and $d -gt 0) { continue }
        $type = $c.ControlType.ProgrammaticName -replace '^ControlType\.', ''
        $r = $c.BoundingRectangle
        $pos = if ($r.IsEmpty) { '' } else { " @$([int]$r.X),$([int]$r.Y),$([int]$r.Width)x$([int]$r.Height)" }
        $name = "$($c.Name)"; if ($name.Length -gt 80) { $name = $name.Substring(0, 80) + '…' }
        $aid = if ($c.AutomationId) { " id=$($c.AutomationId)" } else { '' }
        $en = if ($c.IsEnabled) { '' } else { ' (禁用)' }
        $lines.Add(('  ' * $d) + "$type `"$name`"$aid$pos$en")
        if ($d -lt $depth) {
            $kids = [System.Collections.Generic.List[object]]::new()
            $k = $walker.GetFirstChild($el)
            while ($null -ne $k -and $kids.Count -lt 120) { $kids.Add($k); $k = $walker.GetNextSibling($k) }
            for ($i = $kids.Count - 1; $i -ge 0; $i--) { $stack.Push(@($kids[$i], ($d + 1))) }
        }
    }
    return ($lines -join "`n")
}

function Find-Ui($x) {
    $AE = [System.Windows.Automation.AutomationElement]
    $root = Get-UiRoot $x
    $conds = @()
    if ($x.name) { $conds += [System.Windows.Automation.PropertyCondition]::new($AE::NameProperty, [string]$x.name) }
    if ($x.automationId) { $conds += [System.Windows.Automation.PropertyCondition]::new($AE::AutomationIdProperty, [string]$x.automationId) }
    if ($x.controlType) { $conds += [System.Windows.Automation.PropertyCondition]::new($AE::ControlTypeProperty, [System.Windows.Automation.ControlType]::($x.controlType)) }
    if ($conds.Count -eq 0) { throw '需要 name / automationId / controlType 之一' }
    $cond = if ($conds.Count -eq 1) { $conds[0] } else { [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]$conds) }
    $found = @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond))
    if ($found.Count -eq 0 -and $x.name) {   # 精确匹配不到时退化为「名称包含」
        $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $found = @($all | Where-Object { $_.Current.Name -like "*$($x.name)*" } | Select-Object -First 20)
    }
    if ($found.Count -eq 0) { throw "未找到控件：$($x.name)$($x.automationId)" }
    $i = [int](Get-Arg $x 'index' 0)
    if ($i -ge $found.Count) { throw "只找到 $($found.Count) 个匹配控件，index=$i 越界" }
    return $found[$i]
}

function Invoke-Ui($x) {
    if (-not $UIA) { throw 'UI Automation 不可用' }
    $el = Find-Ui $x
    $op = "$(Get-Arg $x 'op' 'click')".ToLowerInvariant()
    $pat = $null
    $clickCenter = { $r = $el.Current.BoundingRectangle; [SB.Win]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2), 0, 1) }
    switch ($op) {
        'click' {
            if ($el.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) { $pat.Invoke() } else { & $clickCenter }
        }
        'focus' { $el.SetFocus() }
        'set_text' {
            if ($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pat) -and -not $pat.Current.IsReadOnly) { $pat.SetValue([string]$x.text) }
            else { & $clickCenter; Start-Sleep -Milliseconds 150; Send-Keys 'ctrl+a'; [SB.Win]::Text([string]$x.text, 5) }
        }
        'toggle' { if ($el.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pat)) { $pat.Toggle() } else { & $clickCenter } }
        'select' { if ($el.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$pat)) { $pat.Select() } else { & $clickCenter } }
        'expand' { if ($el.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$pat)) { $pat.Expand() } else { & $clickCenter } }
        default { throw "未知 op：$op" }
    }
    return "已对控件执行 ${op}：$($el.Current.ControlType.ProgrammaticName -replace '^ControlType\.', '') `"$($el.Current.Name)`""
}

# ------------------------------- 浏览器 (Chrome DevTools 协议) -------------------------------
$CdpPort = 9222

function Get-BrowserExe {
    $c = @("$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe", "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe",
        "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe")
    foreach ($p in $c) { if ($p -and (Test-Path $p)) { return $p } }
    return $null
}

function Get-CdpTabs { try { return Invoke-RestMethod "http://127.0.0.1:$CdpPort/json/list" -TimeoutSec 2 } catch { return $null } }

# 返回 $true 表示这次新启动了浏览器（url 已作为首个标签页打开）
function Start-ControlBrowser([string]$url) {
    if ($null -ne (Get-CdpTabs)) { return $false }
    $exe = Get-BrowserExe
    if (-not $exe) { throw '未找到 Chrome / Edge' }
    # Chrome 136+ 不允许在默认用户目录上开调试端口，所以使用专用目录；在里面登录一次即可长期保留
    $prof = Join-Path $env:LOCALAPPDATA 'ScreenBeam\browser-profile'
    $first = if ($url) { $url } else { 'about:blank' }
    Start-Process -FilePath $exe -ArgumentList @("--remote-debugging-port=$CdpPort", "--user-data-dir=$prof", '--no-first-run', '--no-default-browser-check', $first)
    for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 400; if ($null -ne (Get-CdpTabs)) { return $true } }
    throw '浏览器已启动但调试端口没有响应（请先关闭已打开的、使用同一专用目录的窗口）'
}

function Get-Tab($x) {
    $tabs = @(Get-CdpTabs | Where-Object { $_.type -eq 'page' })
    if ($tabs.Count -eq 0) { throw '没有打开的标签页（先 browser open）' }
    $t = $x.tab
    if ($t) {
        $m = $tabs | Where-Object { $_.id -eq $t -or $_.url -like "*$t*" -or $_.title -like "*$t*" } | Select-Object -First 1
        if (-not $m) { throw "找不到标签页：$t" }
        return $m
    }
    return $tabs[0]
}

function Invoke-Cdp([string]$wsUrl, [string]$method, $cdpParams = @{}) {
    $ws = [System.Net.WebSockets.ClientWebSocket]::new()
    $cts = [System.Threading.CancellationTokenSource]::new(25000)
    try {
        $ws.ConnectAsync([Uri]$wsUrl, $cts.Token).GetAwaiter().GetResult()
        $msg = @{ id = 1; method = $method; params = $cdpParams } | ConvertTo-Json -Depth 10 -Compress
        $bytes = [Text.Encoding]::UTF8.GetBytes($msg)
        $ws.SendAsync([ArraySegment[byte]]::new($bytes), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $cts.Token).GetAwaiter().GetResult()
        $buf = [byte[]]::new(65536)
        while ($true) {
            $ms = [System.IO.MemoryStream]::new()
            do {
                $r = $ws.ReceiveAsync([ArraySegment[byte]]::new($buf), $cts.Token).GetAwaiter().GetResult()
                $ms.Write($buf, 0, $r.Count)
            } until ($r.EndOfMessage)
            $j = [Text.Encoding]::UTF8.GetString($ms.ToArray()) | ConvertFrom-Json -Depth 30
            if ($j.id -eq 1) {
                if ($j.error) { throw "CDP 错误：$($j.error.message)" }
                return $j.result
            }
        }
    } finally { $ws.Dispose(); $cts.Dispose() }
}

function Invoke-Eval($tab, [string]$js) {
    $r = Invoke-Cdp $tab.webSocketDebuggerUrl 'Runtime.evaluate' @{ expression = $js; returnByValue = $true; awaitPromise = $true }
    if ($r.exceptionDetails) { throw "页面脚本异常：$($r.exceptionDetails.exception.description)" }
    return $r.result.value
}

function ConvertTo-JsStr($s) { return ([string]$s | ConvertTo-Json -Compress) }

# 生成「定位元素」的 JS 表达式：index（来自 dom）/ selector / text
function Get-ElJs($x) {
    if ($null -ne $x.index) { return "document.querySelector('[data-sb=`"$([int]$x.index)`"]')" }
    if ($x.selector) { return "document.querySelector($(ConvertTo-JsStr $x.selector))" }
    if ($x.text) {
        $q = ConvertTo-JsStr $x.text
        return "[...document.querySelectorAll('a,button,[role=button],[role=link],[role=tab],[role=menuitem],input[type=submit],input[type=button],summary,label')].find(e => ((e.innerText||e.value||e.getAttribute('aria-label')||'') + '').trim().includes($q))"
    }
    throw '需要 index / selector / text 之一'
}

$DomJs = @'
(() => {
  const q = 'a[href],button,input,textarea,select,[role=button],[role=link],[role=tab],[role=menuitem],[contenteditable=true],summary';
  const out = []; let i = 0;
  for (const el of document.querySelectorAll(q)) {
    const r = el.getBoundingClientRect(); if (r.width < 2 || r.height < 2) continue;
    const cs = getComputedStyle(el); if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    el.setAttribute('data-sb', String(i));
    const t = (el.innerText || el.value || el.placeholder || el.getAttribute('aria-label') || el.title || '').trim().replace(/\s+/g, ' ').slice(0, 60);
    out.push('[' + i + '] <' + el.tagName.toLowerCase() + (el.type ? ' type=' + el.type : '') + (el.name ? ' name=' + el.name : '') + (el.id ? ' id=' + el.id : '') + '> "' + t + '"' + (el.href ? ' -> ' + String(el.href).slice(0, 80) : ''));
    if (++i >= 150) break;
  }
  return location.href + '\n' + document.title + '\n' + out.join('\n');
})()
'@

$CdpKeys = @{
    'Enter' = @(13, 'Enter', "`r"); 'Tab' = @(9, 'Tab', ''); 'Escape' = @(27, 'Escape', ''); 'Backspace' = @(8, 'Backspace', ''); 'Delete' = @(46, 'Delete', '')
    'ArrowDown' = @(40, 'ArrowDown', ''); 'ArrowUp' = @(38, 'ArrowUp', ''); 'ArrowLeft' = @(37, 'ArrowLeft', ''); 'ArrowRight' = @(39, 'ArrowRight', '')
    'Home' = @(36, 'Home', ''); 'End' = @(35, 'End', ''); 'PageDown' = @(34, 'PageDown', ''); 'PageUp' = @(33, 'PageUp', '')
}

function Send-CdpKey($tab, [string]$key) {
    if (-not $CdpKeys.ContainsKey($key)) { throw "不支持的按键：$key（可用：$($CdpKeys.Keys -join ', ')）" }
    $k = $CdpKeys[$key]
    $down = @{ type = 'keyDown'; key = $key; code = $k[1]; windowsVirtualKeyCode = $k[0] }
    if ($k[2]) { $down.text = $k[2] }
    [void](Invoke-Cdp $tab.webSocketDebuggerUrl 'Input.dispatchKeyEvent' $down)
    [void](Invoke-Cdp $tab.webSocketDebuggerUrl 'Input.dispatchKeyEvent' @{ type = 'keyUp'; key = $key; code = $k[1]; windowsVirtualKeyCode = $k[0] })
}

function Invoke-Browser($x) {
    $op = "$(Get-Arg $x 'op' '')".ToLowerInvariant()
    switch ($op) {
        'open' {
            $url = [string]$x.url
            if ($url -notmatch '^(https?://|about:|file:)') { $url = "https://$url" }
            if (Start-ControlBrowser $url) { Start-Sleep -Milliseconds 800 }
            else { [void](Invoke-RestMethod -Method Put -Uri "http://127.0.0.1:$CdpPort/json/new?$([uri]::EscapeDataString($url))" -TimeoutSec 5) }
            Start-Sleep -Milliseconds 600
            return "已打开 $url`n" + ((@(Get-CdpTabs | Where-Object { $_.type -eq 'page' }) | ForEach-Object { "$($_.id) | $($_.title) | $($_.url)" }) -join "`n")
        }
        'tabs' {
            if ($null -eq (Get-CdpTabs)) { return '调试浏览器未运行（先 browser open）' }
            return ((@(Get-CdpTabs | Where-Object { $_.type -eq 'page' }) | ForEach-Object { "$($_.id) | $($_.title) | $($_.url)" }) -join "`n")
        }
        'goto' {
            [void](Start-ControlBrowser $null)
            $tab = Get-Tab $x
            $url = [string]$x.url
            if ($url -notmatch '^(https?://|about:|file:)') { $url = "https://$url" }
            [void](Invoke-Cdp $tab.webSocketDebuggerUrl 'Page.navigate' @{ url = $url })
            for ($i = 0; $i -lt 25; $i++) { Start-Sleep -Milliseconds 400; try { if ((Invoke-Eval $tab 'document.readyState') -eq 'complete') { break } } catch { } }
            return "已导航到 $url：$(Invoke-Eval $tab 'document.title')"
        }
        'dom' { return (Invoke-Eval (Get-Tab $x) $DomJs) }
        'text' {
            $t = [string](Invoke-Eval (Get-Tab $x) 'document.title + "\n" + location.href + "\n\n" + document.body.innerText')
            if ($t.Length -gt 12000) { $t = $t.Substring(0, 12000) + '…' }
            return $t
        }
        'click' {
            $tab = Get-Tab $x; $el = Get-ElJs $x
            $pos = Invoke-Eval $tab "(()=>{const el=$el; if(!el) return null; el.scrollIntoView({block:'center',inline:'center'}); const r=el.getBoundingClientRect(); return [r.x+r.width/2, r.y+r.height/2];})()"
            if ($null -eq $pos) { throw '找不到元素（先用 dom 刷新序号）' }
            $u = $tab.webSocketDebuggerUrl
            [void](Invoke-Cdp $u 'Input.dispatchMouseEvent' @{ type = 'mouseMoved'; x = $pos[0]; y = $pos[1] })
            [void](Invoke-Cdp $u 'Input.dispatchMouseEvent' @{ type = 'mousePressed'; x = $pos[0]; y = $pos[1]; button = 'left'; clickCount = 1 })
            [void](Invoke-Cdp $u 'Input.dispatchMouseEvent' @{ type = 'mouseReleased'; x = $pos[0]; y = $pos[1]; button = 'left'; clickCount = 1 })
            Start-Sleep -Milliseconds 400
            return '已点击'
        }
        'type' {
            $tab = Get-Tab $x; $el = Get-ElJs $x
            $clear = if ($x.clear) { 'true' } else { 'false' }
            $ok = Invoke-Eval $tab "(()=>{const el=$el; if(!el) return false; el.scrollIntoView({block:'center'}); el.focus(); if($clear){ if(el.select) el.select(); else document.execCommand('selectAll'); } return true;})()"
            if (-not $ok) { throw '找不到元素（先用 dom 刷新序号）' }
            [void](Invoke-Cdp $tab.webSocketDebuggerUrl 'Input.insertText' @{ text = [string]$x.text })
            if ($x.submit) { Start-Sleep -Milliseconds 150; Send-CdpKey $tab 'Enter' }
            return '已输入'
        }
        'press' { Send-CdpKey (Get-Tab $x) ([string]$x.key); return "已按下 $($x.key)" }
        'eval' {
            $v = Invoke-Eval (Get-Tab $x) ([string]$x.js)
            $s = if ($v -is [string]) { $v } else { $v | ConvertTo-Json -Depth 6 -Compress }
            if ($s.Length -gt 12000) { $s = $s.Substring(0, 12000) + '…' }
            return $s
        }
        'close' { $tab = Get-Tab $x; [void](Invoke-RestMethod "http://127.0.0.1:$CdpPort/json/close/$($tab.id)" -TimeoutSec 5); return '已关闭标签页' }
        default { throw "未知 browser op：$op" }
    }
}

# ------------------------------------------- 分发 -------------------------------------------
function Invoke-Action($a, [int]$abortBase) {
    $x = $a.args
    switch ($a.type) {
        'powershell' { return (Invoke-Script ([string]$x.code) ([Math]::Min(600, [Math]::Max(1, [int](Get-Arg $x 'timeoutSec' 60)))) $abortBase) }
        'windows' { return (Get-Windows) }
        'focus_window' { $h = Resolve-Win $x; $ok = [SB.Win]::Focus($h); Start-Sleep -Milliseconds 250; return "激活 hwnd=$h `"$([SB.Win]::Title($h))`" → $ok；当前前台：`"$([SB.Win]::Title([SB.Win]::Foreground()))`"" }
        'ui_tree' { return (Get-UiTree $x) }
        'ui_invoke' { return (Invoke-Ui $x) }
        'click' {
            $b = switch ("$(Get-Arg $x 'button' 'left')".ToLowerInvariant()) { 'right' { 1 } 'middle' { 2 } default { 0 } }
            [SB.Win]::Click([int]$x.x, [int]$x.y, $b, $(if ($x.double) { 2 } else { 1 })); return "已点击 ($([int]$x.x), $([int]$x.y))"
        }
        'move' { [SB.Win]::Move([int]$x.x, [int]$x.y); return "光标已移到 ($([int]$x.x), $([int]$x.y))" }
        'drag' { [SB.Win]::Drag([int]$x.x1, [int]$x.y1, [int]$x.x2, [int]$x.y2); return '已拖动' }
        'scroll' { if ($null -ne $x.x -and $null -ne $x.y) { [SB.Win]::Move([int]$x.x, [int]$x.y) }; [SB.Win]::Wheel([int]$x.dy); return "已滚动 $([int]$x.dy)" }
        'type' { $t = [string]$x.text; [SB.Win]::Text($t, [int](Get-Arg $x 'delayMs' 5)); return "已键入 $($t.Length) 个字符" }
        'key' { Send-Keys ([string]$x.keys); return "已按键 $($x.keys)" }
        'open' { Start-Process -FilePath ([string]$x.target); return "已打开 $($x.target)" }
        'clipboard' { if ("$($x.op)" -eq 'set') { Set-Clipboard -Value ([string]$x.text); return '已写入剪贴板' } else { return [string](Get-Clipboard -Raw) } }
        'screen_info' {
            $s = [SB.Win]::Screen(); $c = [SB.Win]::Cursor(); $fg = [SB.Win]::Foreground()
            return "屏幕 $($s[0])x$($s[1])；光标 $($c[0]),$($c[1])；前台窗口 hwnd=$fg `"$([SB.Win]::Title($fg))`""
        }
        'wait' {
            $ms = [Math]::Min(30000, [Math]::Max(0, [int]$x.ms)); $t0 = [DateTime]::UtcNow
            while (([DateTime]::UtcNow - $t0).TotalMilliseconds -lt $ms) { Start-Sleep -Milliseconds ([Math]::Min(250, $ms)) }
            return "已等待 $ms ms"
        }
        'browser' { return (Invoke-Browser $x) }
        default { throw "代理不支持的动作类型：$($a.type)" }
    }
}

# ------------------------------------------ 屏幕推流 ------------------------------------------
$streamJob = $null
if ($HasCap -and -not $NoScreen) {
    try {
        $streamJob = Start-ThreadJob -ArgumentList $Server, $Code, $Token, $Fps -ScriptBlock {
            param($srv, $code, $token, $fps)
            $http = [System.Net.Http.HttpClient]::new(); $http.Timeout = [TimeSpan]::FromSeconds(8)
            $url = "$srv/api/rooms/$code/frame?token=$token"
            $relay = 1; $lastHash = ''; $lastSent = [DateTime]::MinValue
            $delay = [int](1000 / [Math]::Max(1, $fps))
            while ($true) {
                try {
                    $body = [byte[]]::new(0)
                    if ($relay -gt 0) {
                        $jpeg = [SB.Cap]::Jpeg(1600, 60)
                        $hash = [Convert]::ToHexString([System.Security.Cryptography.MD5]::HashData($jpeg))
                        if ($hash -ne $lastHash -or ([DateTime]::UtcNow - $lastSent).TotalSeconds -gt 1.5) { $body = $jpeg; $lastHash = $hash; $lastSent = [DateTime]::UtcNow }
                    }
                    $bc = [System.Net.Http.ByteArrayContent]::new($body)
                    if ($body.Length -gt 0) { $bc.Headers.ContentType = [System.Net.Http.Headers.MediaTypeHeaderValue]::new('image/jpeg') }
                    $resp = $http.PostAsync($url, $bc).GetAwaiter().GetResult()
                    $relay = [int]((($resp.Content.ReadAsStringAsync().GetAwaiter().GetResult()) | ConvertFrom-Json).relay)
                    Start-Sleep -Milliseconds $(if ($relay -gt 0) { $delay } else { 600 })
                } catch { Start-Sleep -Milliseconds 1500 }
            }
        }
    } catch { Write-Host "  屏幕推流未启动：$($_.Exception.Message)" -ForegroundColor DarkYellow }
}

# ------------------------------------------- 主循环 -------------------------------------------
$scr = [SB.Win]::Screen()
$bx = Get-BrowserExe
$hello = @{
    host = $env:COMPUTERNAME; user = $env:USERNAME; os = [Environment]::OSVersion.VersionString; ps = $PSVersionTable.PSVersion.ToString()
    screen = "$($scr[0])x$($scr[1])"; browser = $(if ($bx) { Split-Path $bx -Leaf } else { '' }); uia = $UIA; kind = 'pwsh'
}
$fails = 0
try {
    $h = Invoke-Api POST 'hello' $hello
    Write-Host "  已连接。网页端现在可以下发动作；本窗口会显示每一个动作。Ctrl+C 终止。`n" -ForegroundColor Green
    while ($true) {
        try {
            $r = Invoke-Api GET 'next' $null 40
            $fails = 0
            if ($r.end) { Write-Host '  会话已被网页端结束。' -ForegroundColor Yellow; break }
            foreach ($a in @($r.actions)) {
                $argText = ($a.args | ConvertTo-Json -Compress -Depth 4); if ($argText.Length -gt 240) { $argText = $argText.Substring(0, 240) + '…' }
                Write-Host ("  [{0}] {1} {2}" -f $a.id, $a.type, $argText) -ForegroundColor DarkCyan
                $sw = [Diagnostics.Stopwatch]::StartNew(); $ok = $true
                try { $out = [string](Invoke-Action $a ([int]$r.abort)) }
                catch { $ok = $false; $out = if ($_.Exception.InnerException) { $_.Exception.InnerException.Message } else { $_.Exception.Message } }
                Write-Host ("      {0} {1} ms" -f $(if ($ok) { '✓' } else { '✗ ' + $out }), $sw.ElapsedMilliseconds) -ForegroundColor $(if ($ok) { 'DarkGreen' } else { 'Red' })
                [void](Invoke-Api POST 'result' @{ id = $a.id; ok = $ok; output = $out; ms = $sw.ElapsedMilliseconds })
            }
        } catch {
            $st = 0; try { $st = [int]$_.Exception.Response.StatusCode } catch { }
            if ($st -eq 403 -or $st -eq 410) { Write-Host '  会话已失效（已结束或令牌无效），代理退出。' -ForegroundColor Yellow; break }
            $fails++
            if ($fails -ge 40) { Write-Host "  连续失败 $fails 次，代理退出：$($_.Exception.Message)" -ForegroundColor Red; break }
            if ($fails -eq 1 -or $fails % 5 -eq 0) { Write-Host "  连接异常（第 $fails 次），重试中：$($_.Exception.Message)" -ForegroundColor DarkYellow }
            Start-Sleep -Seconds ([Math]::Min(15, [Math]::Pow(2, [Math]::Min($fails, 4))))
        }
    }
} finally {
    if ($streamJob) { Stop-Job $streamJob -ErrorAction SilentlyContinue; Remove-Job $streamJob -Force -ErrorAction SilentlyContinue }
    Write-Host '  代理已停止。' -ForegroundColor DarkGray
}
