# Nimbus · 工具定义、风险评估与执行

# 后台边读边丢：只保留前 cap 个字符，海量输出不占内存；读取任务与进程退出分开等待
if (-not ('Nimbus.PipeDrain' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
using System.Threading.Tasks;

namespace Nimbus
{
    public sealed class PipeDrain
    {
        readonly StringBuilder text = new StringBuilder();
        readonly int cap;
        bool truncated;
        public Task Done { get; private set; }
        public bool Truncated { get { lock (text) return truncated; } }

        public PipeDrain(TextReader reader, int cap)
        {
            this.cap = cap;
            Done = Task.Run(() => Pump(reader));
        }

        async Task Pump(TextReader reader)
        {
            var buffer = new char[4096];
            try
            {
                int n;
                while ((n = await reader.ReadAsync(buffer, 0, buffer.Length)) > 0)
                    lock (text)
                    {
                        int room = cap - text.Length;
                        if (room > 0) text.Append(buffer, 0, Math.Min(n, room));
                        if (n > room) truncated = true;
                    }
            }
            catch (IOException) { }
            catch (ObjectDisposedException) { }
        }

        public override string ToString() { lock (text) return text.ToString(); }
    }
}
'@
}

function New-NimbusTool([string]$name, [string]$description, [hashtable]$properties, [string[]]$required = @()) {
    return @{
        type     = 'function'
        function = @{
            name        = $name
            description = $description
            parameters  = @{ type = 'object'; properties = $properties; required = @($required) }
        }
    }
}

function Get-NimbusToolSchema {
    $int = @{ type = 'integer' }
    $str = @{ type = 'string' }
    $bool = @{ type = 'boolean' }
    $sensitive = @{ type = 'boolean'; description = '该动作会发送消息、付款、删除、提交表单或产生不可撤销后果时设为 true' }
    $xy = @{ type = 'integer'; description = '归一化坐标 0-1000' }
    $mods = @{ type = 'array'; items = @{ type = 'string'; enum = @('ctrl', 'shift', 'alt', 'win') }; description = '动作期间按住的修饰键，如 ctrl 多选、shift 连选' }
    return @(
        New-NimbusTool 'observe' '重新截图并读取当前窗口的无障碍树' @{}
        New-NimbusTool 'zoom' '按原始分辨率放大屏幕的一块区域，图边的黄色刻度是全屏坐标。目标很小、很密或文字看不清时，先放大确认再点击' @{
            x1 = $xy; y1 = $xy; x2 = $xy; y2 = $xy
        } @('x1', 'y1', 'x2', 'y2')
        New-NimbusTool 'click' '点击元素。优先使用 element 编号（更精准），没有合适编号时才用 x,y。' @{
            element = @{ type = 'integer'; description = '无障碍树中的元素编号' }; x = $xy; y = $xy
            button = @{ type = 'string'; enum = @('left', 'right', 'middle') }
            count = @{ type = 'integer'; description = '2 双击，3 三击（选中整行）' }; modifiers = $mods; sensitive = $sensitive
        }
        New-NimbusTool 'hover' '把鼠标停在元素或坐标上，用来展开悬停菜单、显示提示气泡或悬停才出现的按钮' @{
            element = $int; x = $xy; y = $xy; ms = @{ type = 'integer'; description = '停留毫秒，默认 600，最大 5000' }
        }
        New-NimbusTool 'type_text' '输入文字（支持中文与多行）。给出 element 时会先点击它。' @{
            text = $str; element = $int; x = $xy; y = $xy
            clear = @{ type = 'boolean'; description = '输入前全选清空' }
            press_enter = $bool; sensitive = $sensitive
        } @('text')
        New-NimbusTool 'press_keys' '按快捷键，如 enter、ctrl+s、alt+tab、win、win+r。可传多个依次执行。' @{
            keys = @{ type = 'array'; items = $str }; sensitive = $sensitive
            hold_ms = @{ type = 'integer'; description = '长按毫秒，最大 5000，一般不用填' }
        } @('keys')
        New-NimbusTool 'scroll' '在指定位置滚动' @{
            x = $xy; y = $xy; element = $int
            direction = @{ type = 'string'; enum = @('up', 'down', 'left', 'right') }
            amount = @{ type = 'integer'; description = '滚轮格数，默认 5' }; modifiers = $mods
        } @('direction')
        New-NimbusTool 'drag' '按住左键从起点拖到终点（起点、终点各给元素编号或坐标）' @{
            from_element = $int; to_element = $int; from_x = $xy; from_y = $xy; to_x = $xy; to_y = $xy; modifiers = $mods; sensitive = $sensitive
        }
        New-NimbusTool 'open_app' '直接启动应用、打开网址或文件（比点开始菜单快得多）。例: notepad、calc、mspaint、explorer、msedge、https://…、ms-settings:' @{
            target = $str; arguments = $str
        } @('target')
        New-NimbusTool 'list_windows' '列出所有打开的窗口' @{}
        New-NimbusTool 'focus_window' '切换到标题包含指定文字（或进程名匹配）的窗口' @{ title = $str } @('title')
        New-NimbusTool 'run_powershell' '运行 PowerShell 7 命令并返回输出。适合文件、系统信息等无需界面的工作。' @{
            command = $str
        } @('command')
        New-NimbusTool 'wait' '等待界面加载' @{ ms = @{ type = 'integer'; description = '毫秒，最大 10000' } } @('ms')
        New-NimbusTool 'watch' '持续观看画面一段时间（视频、动画、进度条、安装过程等动态内容），结束后把期间的关键画面按时间顺序连同当前截图一起给你，并返回画面变化情况' @{
            seconds = @{ type = 'integer'; description = '观看秒数，1-15' }
        } @('seconds')
        New-NimbusTool 'wait_for' '等到当前窗口出现包含指定文字的元素（页面加载、对话框弹出时用它代替盲等）' @{
            text = $str; timeout_ms = @{ type = 'integer'; description = '最长等待毫秒，默认 5000，最大 15000' }
        } @('text')
        New-NimbusTool 'load_skill' '读取一个技能的完整操作指南（系统提示里列出了可用技能）' @{ name = $str } @('name')
        New-NimbusTool 'recall' '取回归档的旧观察（历史里只保留【记忆 #M】摘要）。给 id 取该次完整控件树，或给 query 在全部观察里查找文字' @{
            id = $int; query = $str
        }
        New-NimbusTool 'ask_user' '缺少关键信息（如收件人、密码、验证码需要人工）时向用户提问' @{ question = $str } @('question')
        New-NimbusTool 'task_done' '任务完成（或确认无法完成）时调用，给出简短总结' @{
            summary = $str; success = $bool
        } @('summary', 'success')
    )
}

$script:DestructivePattern = '(?i)((?<![-\w])(Remove-Item|ri|rm|del|rmdir|rd|erase|format|Format-Volume|Clear-Disk|diskpart|shutdown|Stop-Computer|Restart-Computer|Remove-ItemProperty|Clear-RecycleBin|Remove-Partition|Initialize-Disk|Remove-LocalUser|Set-MpPreference|vssadmin|wbadmin|sdelete|fsutil|wmic|Clear-Content|Invoke-Expression|iex|cipher|takeown|icacls|Set-ExecutionPolicy|Stop-Process|taskkill|kill|spps|clc|Remove-[A-Za-z]+|Stop-Service|Disable-[A-Za-z]+|bcdedit|schtasks|DownloadString|EncodedCommand)(?![-\w])|reg(\.exe)?\s+(delete|add)|net1?(\.exe)?\s+(user|localgroup|stop)|-Verb\s+RunAs|(\.|::)Delete\()'

# 返回需要确认的原因；$null 表示可直接执行
function Get-NimbusRisk([string]$name, $arguments, [string]$approval, [string]$windowProcess = '') {
    $passive = 'observe', 'zoom', 'wait', 'task_done', 'ask_user', 'list_windows', 'wait_for', 'load_skill', 'watch', 'recall'
    if ($name -in $passive) { return $null }

    if ($name -eq 'run_powershell') {
        if ("$($arguments.command)" -match $script:DestructivePattern) { return '该命令可能删除或修改系统数据' }
        if ($approval -ne 'auto') { return '执行 PowerShell 命令' }
        return $null
    }
    if ($name -eq 'press_keys' -and (@($arguments.keys) -join ' ') -match '(?i)shift\s*\+\s*del') { return '永久删除' }
    if ($approval -eq 'strict') { return '严格模式：每个动作都需确认' }
    if ($approval -eq 'auto') { return $null }

    if ($arguments.sensitive -eq $true) { return '模型判断这是敏感操作' }
    if ($name -eq 'open_app' -and "$($arguments.target) $($arguments.arguments)" -match '(?i)(powershell|pwsh|\bcmd\b|regedit|\.(ps1|bat|cmd|vbs|reg|msi|scr|js)\b)') { return '启动脚本或系统工具' }
    if ($name -in 'type_text', 'press_keys' -and $windowProcess -match '(?i)^(cmd|powershell|pwsh|WindowsTerminal|conhost|regedit)$') { return '向终端/系统工具输入' }
    return $null
}

function Get-NimbusActionLabel([string]$name, $a) {
    $target = if ($a.element) {
        $el = $script:ElementMap[[int]$a.element]
        if ($el -and $el.Name) { "「$($el.Name)」" } else { "元素 #$($a.element)" }
    }
    elseif ($null -ne $a.x) { "($($a.x), $($a.y))" } else { '' }
    $mods = if ($a.modifiers) { "$(@($a.modifiers) -join '+')+" } else { '' }
    switch ($name) {
        'observe' { return '观察屏幕' }
        'zoom' { return "放大查看 ($($a.x1), $($a.y1)) - ($($a.x2), $($a.y2))" }
        'click' {
            $verb = if ($a.button -eq 'right') { '右键点击' } elseif ($a.count -ge 2) { '双击' } else { '点击' }
            return "$mods$verb $target"
        }
        'hover' { return "悬停 $target" }
        'type_text' { $t = "$($a.text)"; if ($t.Length -gt 60) { $t = $t.Substring(0, 60) + '…' }; return "输入 「$t」" }
        'press_keys' { return "按键 $(@($a.keys) -join ' → ')$(if ($a.hold_ms) { "（长按 $($a.hold_ms) ms）" })" }
        'scroll' { return "$($mods)向 $($a.direction) 滚动" }
        'drag' {
            $ends = foreach ($side in 'from', 'to') {
                $id = $a."$($side)_element"
                if ($id) {
                    $el = $script:ElementMap[[int]$id]
                    if ($el -and $el.Name) { "「$($el.Name)」" } else { "元素 #$id" }
                }
                else { "($($a."$($side)_x"), $($a."$($side)_y"))" }
            }
            return "$($mods)拖动 $($ends -join ' → ')"
        }
        'open_app' { return "打开 $($a.target) $($a.arguments)".Trim() }
        'list_windows' { return '查看打开的窗口' }
        'focus_window' { return "切换到 $($a.title)" }
        'run_powershell' { return "运行命令: $($a.command)" }
        'wait' { return "等待 $($a.ms) ms" }
        'wait_for' { return "等待出现「$($a.text)」" }
        'watch' { return "观看画面 $($a.seconds) 秒" }
        'load_skill' { return "加载技能 $($a.name)" }
        'recall' { return "回看记忆 $(if ($a.id) { "#M$($a.id)" } else { "「$($a.query)」" })" }
        'ask_user' { return '向你提问' }
        'task_done' { return '完成任务' }
        default { return $name }
    }
}

# 坐标必须是 0-1000。超出太多说明模型给了像素坐标：静默夹到屏幕边缘会点错（右下角是“显示桌面”），应让它重给
function Assert-NimbusCoordinate($x, $y) {
    foreach ($v in $x, $y) {
        $n = [double]$v
        if ([double]::IsNaN($n) -or $n -lt -5 -or $n -gt 1005) { throw "坐标 ($x, $y) 超出 0-1000 归一化范围，请按 0-1000 重新给出" }
    }
}

function Resolve-NimbusPoint($a) {
    if ($a.element) {
        $el = $script:ElementMap[[int]$a.element]
        if (-not $el) { throw "元素编号 $($a.element) 已失效，请先 observe" }
        return Get-NimbusLivePoint $el
    }
    if ($null -ne $a.x -and $null -ne $a.y) {
        Assert-NimbusCoordinate $a.x $a.y
        return ConvertTo-ScreenPoint $a.x $a.y
    }
    throw '需要提供 element 或 x,y'
}

function Invoke-NimbusShell([string]$command, [int]$timeoutSeconds = 90) {
    $wrapped = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; `$ProgressPreference='SilentlyContinue'; $command"
    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = (Get-Process -Id $PID).Path
    # -OutputFormat Text：否则 -EncodedCommand 的错误流是一大段 CLIXML
    foreach ($arg in '-NoProfile', '-NonInteractive', '-OutputFormat', 'Text', '-EncodedCommand', [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($wrapped))) {
        $info.ArgumentList.Add($arg)
    }
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($info)
    $out = [Nimbus.PipeDrain]::new($process.StandardOutput, 8000)
    $err = [Nimbus.PipeDrain]::new($process.StandardError, 8000)
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $process.WaitForExit(50)) {
        if ($script:ShouldStop -and (& $script:ShouldStop)) {
            $process.Kill($true)
            return '用户停止了任务，命令已终止'
        }
        if ($watch.Elapsed.TotalSeconds -ge $timeoutSeconds) {
            $process.Kill($true)
            return "命令超时（$timeoutSeconds 秒），已终止"
        }
    }
    # 命令启动的后台进程可能一直握着输出管道：进程退出后最多再等 0.5 秒
    [void][System.Threading.Tasks.Task]::WaitAll([System.Threading.Tasks.Task[]]@($out.Done, $err.Done), 500)
    $text = $out.ToString()
    if ($process.ExitCode -ne 0) { $text += "`n[退出码 $($process.ExitCode)] $($err.ToString())" }
    if ($text.Length -gt 8000 -or $out.Truncated) { $text = $text.Substring(0, [Math]::Min(8000, $text.Length)) + "`n…(输出已截断)" }
    if (-not $text.Trim()) { $text = '(命令执行成功，无输出)' }
    return $text.Trim()
}

function Invoke-NimbusTool([string]$name, $a, [hashtable]$config) {
    $speed = $config.speed
    switch ($name) {
        'observe' { return '已重新观察' }
        'zoom' {
            Assert-NimbusCoordinate $a.x1 $a.y1
            Assert-NimbusCoordinate $a.x2 $a.y2
            if (-not $config.vision) { throw '已关闭截图（视觉），无法放大' }
            $script:ZoomImage = @{
                label = "放大区域 ($($a.x1),$($a.y1))-($($a.x2),$($a.y2))；点击坐标仍以全屏 0-1000 为准"
                data  = Get-NimbusZoom $a.x1 $a.y1 $a.x2 $a.y2
            }
            return '已放大，见下方图片'
        }
        'click' {
            $p = Resolve-NimbusPoint $a
            if (-not $a.element -and $a.button -in $null, '', 'left' -and $script:TargetHandle -and [long](Get-NimbusForegroundHandle) -eq $script:TargetHandle) {
                $near = Find-NimbusSnapElement $p.X $p.Y
                if ($near) { $p = Get-NimbusLivePoint $near }
            }
            [void](Hide-NimbusIfCovering $p.X $p.Y)
            $count = if ($a.count) { [int]$a.count } else { 1 }
            $button = if ($a.button) { $a.button } else { 'left' }
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusClick $p.X $p.Y $button $count $speed }
            return '已点击'
        }
        'hover' {
            $p = Resolve-NimbusPoint $a
            [void](Hide-NimbusIfCovering $p.X $p.Y)
            Move-NimbusCursor $p.X $p.Y $speed
            $ms = if ($a.ms) { [Math]::Max(100, [Math]::Min(5000, [int]$a.ms)) } else { 600 }
            Start-Sleep -Milliseconds $ms
            return '已悬停'
        }
        'type_text' {
            if ($a.element -or $null -ne $a.x) {
                $p = Resolve-NimbusPoint $a
                [void](Hide-NimbusIfCovering $p.X $p.Y)
                Invoke-NimbusClick $p.X $p.Y 'left' 1 $speed
                Start-Sleep -Milliseconds $(switch ($speed) { 'turbo' { 40 } 'fast' { 90 } default { 150 } })
            }
            else { Set-NimbusTargetFocus }
            if ($a.clear) { Send-NimbusKeys 'ctrl+a'; Send-NimbusKeys 'backspace' }
            Send-NimbusText "$($a.text)" $speed
            if ($a.press_enter) { Start-Sleep -Milliseconds $(if ($speed -eq 'turbo') { 30 } else { 80 }); Send-NimbusKeys 'enter' }
            return '已输入'
        }
        'press_keys' {
            Set-NimbusTargetFocus
            $gap = switch ($speed) { 'turbo' { 50 } 'fast' { 90 } default { 140 } }
            foreach ($combo in @($a.keys)) {
                $hold = [int]$a.hold_ms
                # 长按 Esc 会被当成用户按停止键
                if ($hold -gt 0 -and $combo -match '(?i)\besc(ape)?\b') { $hold = 0 }
                Send-NimbusKeys $combo 10 $hold
                Start-Sleep -Milliseconds $gap
            }
            return '已按键'
        }
        'scroll' {
            $p = if ($a.element -or $null -ne $a.x) { Resolve-NimbusPoint $a } else { ConvertTo-ScreenPoint 500 500 }
            [void](Hide-NimbusIfCovering $p.X $p.Y)
            $amount = if ($a.amount) { [int]$a.amount } else { 5 }
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusScroll $p.X $p.Y $a.direction $amount $speed }
            return '已滚动'
        }
        'drag' {
            $from = Resolve-NimbusPoint ([pscustomobject]@{ element = $a.from_element; x = $a.from_x; y = $a.from_y })
            $to = Resolve-NimbusPoint ([pscustomobject]@{ element = $a.to_element; x = $a.to_x; y = $a.to_y })
            [void](Hide-NimbusIfCovering $from.X $from.Y)
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusDrag $from $to $speed }
            return '已拖动'
        }
        'open_app' {
            $before = Get-NimbusForegroundHandle
            if ($a.arguments) { Start-Process -FilePath $a.target -ArgumentList $a.arguments }
            else { Start-Process -FilePath $a.target }
            Wait-NimbusForegroundChange $before
            $script:TargetHandle = 0
            return "已启动 $($a.target)"
        }
        'list_windows' { return Get-NimbusWindowList }
        'focus_window' { return Set-NimbusWindowFocus $a.title }
        'run_powershell' { return Invoke-NimbusShell "$($a.command)" }
        'wait' {
            $ms = [Math]::Max(100, [Math]::Min(10000, [int]$a.ms))
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            while ($watch.ElapsedMilliseconds -lt $ms) {
                if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
                Start-Sleep -Milliseconds ([Math]::Max(1, [Math]::Min(100, $ms - $watch.ElapsedMilliseconds)))
            }
            return '等待结束'
        }
        'wait_for' { return Wait-NimbusElement "$($a.text)" ([int]$a.timeout_ms) }
        'watch' { return Watch-NimbusScreen ([int]$a.seconds) }
        'recall' { return Find-NimbusMemory $script:Memory $a.id "$($a.query)" }
        'load_skill' { return Get-NimbusSkillBody "$($a.name)" "$($config.root)" @($config.disabledSkills) }
        default { throw "未知工具: $name" }
    }
}

# 轮询无障碍树等待文字出现；结束后恢复原元素编号，避免同批后续动作错位
function Wait-NimbusElement([string]$text, [int]$timeoutMs) {
    if (-not $text.Trim()) { throw 'wait_for 需要 text' }
    if ($timeoutMs -le 0) { $timeoutMs = 5000 }
    $timeoutMs = [Math]::Min(15000, $timeoutMs)
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $map = $script:ElementMap
    $target = $script:TargetHandle
    try {
        while ($true) {
            if ((Get-NimbusUiTree).IndexOf($text, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return "已出现「$text」（$($watch.ElapsedMilliseconds) ms）" }
            if ($watch.ElapsedMilliseconds -ge $timeoutMs) { return "等待超时：$timeoutMs ms 内没有出现「$text」" }
            if ($script:ShouldStop -and (& $script:ShouldStop)) { return '用户停止了任务' }
            Start-Sleep -Milliseconds 150
        }
    }
    finally {
        $script:ElementMap = $map
        $script:TargetHandle = $target
    }
}

# 同一批里前面的动作可能已经切换了窗口，此时旧编号的坐标会点错地方
function Test-NimbusElementStale($a) {
    if (-not ($a.element -or $a.from_element -or $a.to_element) -or -not $script:TargetHandle) { return $false }
    $window = Get-NimbusTargetWindow
    return [bool]($window -and $window.Handle -ne $script:TargetHandle)
}

# 观看期间画面线程持续把帧推给模型；这里统计变化，并可被停止打断
function Watch-NimbusScreen([int]$seconds) {
    $seconds = [Math]::Max(1, [Math]::Min(15, $seconds))
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $previous = Get-NimbusFrame
    $moving = 0
    $samples = 0
    # 观看期间每约 1 秒留一张有变化的画面，最多保留最近 4 张
    $frames = [System.Collections.Generic.List[string]]::new()
    $shotClock = [System.Diagnostics.Stopwatch]::StartNew()
    $changed = $false
    while ($watch.ElapsedMilliseconds -lt $seconds * 1000) {
        if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
        Start-Sleep -Milliseconds 250
        $current = Get-NimbusFrame
        $samples++
        if ([Nimbus.Native]::DiffCount($previous, $current, 24) -gt 6) { $moving++; $changed = $true }
        $previous = $current
        if ($changed -and $shotClock.ElapsedMilliseconds -ge 1000) {
            $frames.Add((Get-NimbusScreenshot 1600).Full)
            if ($frames.Count -gt 4) { $frames.RemoveAt(0) }
            $shotClock.Restart()
            $changed = $false
        }
    }
    $script:WatchFrames = $frames.ToArray()
    $ratio = if ($samples) { [int](100 * $moving / $samples) } else { 0 }
    return "观看了 $([Math]::Round($watch.Elapsed.TotalSeconds, 1)) 秒，其中 $ratio% 的时间画面在变化；$(if ($ratio -eq 0) { '画面静止' } else { '请结合附带的画面判断进展' })"
}
