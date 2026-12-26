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
    $sensitive = @{ type = 'boolean'; description = 'true if this sends a message, pays, deletes, submits a form or is irreversible' }
    $xy = @{ type = 'integer'; description = 'Normalized 0-1000 coordinate' }
    $mods = @{ type = 'array'; items = @{ type = 'string'; enum = @('ctrl', 'shift', 'alt', 'win') }; description = 'Modifier keys held during the action, e.g. ctrl multi-select, shift range' }
    return @(
        New-NimbusTool 'observe' 'Take a new screenshot and read the accessibility tree' @{}
        New-NimbusTool 'zoom' 'Zoom a screen region at native resolution; the yellow ruler shows full-screen coordinates. Use before clicking tiny or unreadable targets' @{
            x1 = $xy; y1 = $xy; x2 = $xy; y2 = $xy
        } @('x1', 'y1', 'x2', 'y2')
        New-NimbusTool 'click' 'Click. Prefer element numbers; use x,y only when no suitable element exists.' @{
            element = @{ type = 'integer'; description = 'Element number from the accessibility tree' }; x = $xy; y = $xy
            button = @{ type = 'string'; enum = @('left', 'right', 'middle') }
            count = @{ type = 'integer'; description = '2 = double click, 3 = triple click (select line)' }; modifiers = $mods; sensitive = $sensitive
        }
        New-NimbusTool 'hover' 'Hover to open menus, tooltips or hover-only buttons' @{
            element = $int; x = $xy; y = $xy; ms = @{ type = 'integer'; description = 'Hover ms, default 600, max 5000' }
        }
        New-NimbusTool 'type_text' 'Type text (any language, multi-line). If element is given it is clicked first.' @{
            text = $str; element = $int; x = $xy; y = $xy
            clear = @{ type = 'boolean'; description = 'Select all and clear first' }
            press_enter = $bool; sensitive = $sensitive
        } @('text')
        New-NimbusTool 'press_keys' 'Press keys, e.g. enter, ctrl+s, alt+tab, win, win+r. Multiple combos run in order.' @{
            keys = @{ type = 'array'; items = $str }; sensitive = $sensitive
            hold_ms = @{ type = 'integer'; description = 'Hold ms, max 5000, usually omitted' }
        } @('keys')
        New-NimbusTool 'scroll' 'Scroll at a position' @{
            x = $xy; y = $xy; element = $int
            direction = @{ type = 'string'; enum = @('up', 'down', 'left', 'right') }
            amount = @{ type = 'integer'; description = 'Wheel notches, default 5' }; modifiers = $mods
        } @('direction')
        New-NimbusTool 'drag' 'Drag with left button from start to end (element number or coordinates for each)' @{
            from_element = $int; to_element = $int; from_x = $xy; from_y = $xy; to_x = $xy; to_y = $xy; modifiers = $mods; sensitive = $sensitive
        }
        New-NimbusTool 'open_app' 'Launch an app, URL or file directly (much faster than Start menu). e.g. notepad, calc, mspaint, explorer, msedge, https://…, ms-settings:' @{
            target = $str; arguments = $str
        } @('target')
        New-NimbusTool 'list_windows' 'List open windows' @{}
        New-NimbusTool 'focus_window' 'Focus the window whose title contains the text (or process name matches)' @{ title = $str } @('title')
        New-NimbusTool 'run_powershell' 'Run a PowerShell 7 command and return its output; for files and system info without GUI.' @{
            command = $str
        } @('command')
        New-NimbusTool 'wait' 'Wait for the UI' @{ ms = @{ type = 'integer'; description = 'Milliseconds, max 10000' } } @('ms')
        New-NimbusTool 'watch' 'Watch the screen for a while (video, animation, progress, installs); returns key frames in order and how much changed' @{
            seconds = @{ type = 'integer'; description = 'Seconds, 1-15' }
        } @('seconds')
        New-NimbusTool 'wait_for' 'Wait until an element containing the text appears (use instead of blind waiting)' @{
            text = $str; timeout_ms = @{ type = 'integer'; description = 'Max wait ms, default 5000, max 15000' }
        } @('text')
        New-NimbusTool 'load_skill' 'Load the full guide of a skill listed in the system prompt' @{ name = $str } @('name')
        New-NimbusTool 'recall' 'Retrieve archived observations (history keeps only [Memory #M] digests): id for the full tree, or query to search text' @{
            id = $int; query = $str
        }
        New-NimbusTool 'ask_user' 'Ask the user when key information is missing (recipient, password, verification code)' @{ question = $str } @('question')
        New-NimbusTool 'task_done' 'Call when the task is done or impossible; give a short English summary' @{
            summary = $str; success = $bool
        } @('summary', 'success')
    )
}

function Get-NimbusSubAgentToolSchema {
    return @(
        New-NimbusTool 'delegate' 'Run 2-4 independent text-only subtasks (drafting, translating, summarizing, analyzing text you provide) on parallel sub-agents and get all results at once. They cannot see the screen or act. Do not use it for a single short answer.' @{
            tasks = @{ type = 'array'; items = @{ type = 'string' }; description = '1-4 self-contained subtasks' }
            context = @{ type = 'string'; description = 'Text all subtasks need, e.g. copied source material' }
        } @('tasks')
    )
}

# 仅在 Omni 视频流可用时提供给 Flash（单模型模式下工具列表与从前一致）
function Get-NimbusOmniToolSchema {
    $str = @{ type = 'string' }
    return @(
        New-NimbusTool 'omni_execute' 'Delegate a short, low-risk mechanical GUI sequence to the fast Omni model, which watches the live screen and acts (click, type, keys, scroll, wait). Verify the result afterwards.' @{
            goal = @{ type = 'string'; description = 'Precise goal, including exact text to type' }
            success_criteria = $str
            max_steps = @{ type = 'integer'; description = '1-8, default 5' }
            sensitive = @{ type = 'boolean'; description = 'true if the goal is irreversible' }
        } @('goal', 'success_criteria')
    )
}

$script:DestructivePattern = '(?i)((?<![-\w])(Remove-Item|ri|rm|del|rmdir|rd|erase|format|Format-Volume|Clear-Disk|diskpart|shutdown|Stop-Computer|Restart-Computer|Remove-ItemProperty|Clear-RecycleBin|Remove-Partition|Initialize-Disk|Remove-LocalUser|Set-MpPreference|vssadmin|wbadmin|sdelete|fsutil|wmic|Clear-Content|Invoke-Expression|iex|cipher|takeown|icacls|Set-ExecutionPolicy|Stop-Process|taskkill|kill|spps|clc|Remove-[A-Za-z]+|Stop-Service|Disable-[A-Za-z]+|bcdedit|schtasks|DownloadString|EncodedCommand)(?![-\w])|reg(\.exe)?\s+(delete|add)|net1?(\.exe)?\s+(user|localgroup|stop)|-Verb\s+RunAs|(\.|::)Delete\()'

# 模型常把组合键拆成两项（["ctrl","l"]），逐项按下会变成“单按 Ctrl，再打字母 l”。
# 单独的修饰键并到下一项；win 只在后面是单个字母时合并，保留“按 Win 打开开始菜单再按键”的用法
function Join-NimbusKeyCombos($keys) {
    $list = @($keys | ForEach-Object { "$_".Trim() } | Where-Object { $_ })
    $held = ''
    for ($i = 0; $i -lt $list.Count; $i++) {
        $key = $list[$i]
        $modifier = $key -match '^(ctrl|control|shift|alt)$' -or ($key -eq 'win' -and $i + 1 -lt $list.Count -and $list[$i + 1] -match '^[a-z]$')
        if ($modifier -and $i + 1 -lt $list.Count) { $held += "$key+"; continue }
        "$held$key"
        $held = ''
    }
}

# 返回需要确认的原因；$null 表示可直接执行
function Get-NimbusRisk([string]$name, $arguments, [string]$approval, [string]$windowProcess = '') {
    $passive = 'observe', 'zoom', 'wait', 'task_done', 'ask_user', 'list_windows', 'wait_for', 'load_skill', 'watch', 'recall', 'delegate'
    if ($name -in $passive) { return $null }

    if ($name -eq 'run_powershell') {
        if ("$($arguments.command)" -match $script:DestructivePattern) { return 'This command may delete or modify system data' }
        if ($approval -ne 'auto') { return 'Run PowerShell command' }
        return $null
    }
    if ($name -eq 'press_keys' -and (@(Join-NimbusKeyCombos $arguments.keys) -join ' ') -match '(?i)shift\s*\+\s*del') { return 'Permanent delete' }
    if ($approval -eq 'strict') { return 'Strict mode: every action needs approval' }
    if ($approval -eq 'auto') { return $null }

    if ($arguments.sensitive -eq $true) { return 'The model marked this as sensitive' }
    if ($name -eq 'open_app' -and "$($arguments.target) $($arguments.arguments)" -match '(?i)(powershell|pwsh|\bcmd\b|regedit|\.(ps1|bat|cmd|vbs|reg|msi|scr|js)\b)') { return 'Launching a script or system tool' }
    if ($name -in 'type_text', 'press_keys' -and $windowProcess -match '(?i)^(cmd|powershell|pwsh|WindowsTerminal|conhost|regedit)$') { return 'Typing into a terminal or system tool' }
    return $null
}

function Get-NimbusActionLabel([string]$name, $a) {
    $target = if ($a.element) {
        $el = $script:ElementMap[[int]$a.element]
        if ($el -and $el.Name) { "'$($el.Name)'" } else { "element #$($a.element)" }
    }
    elseif ($null -ne $a.x) { "($($a.x), $($a.y))" } else { '' }
    $mods = if ($a.modifiers) { "$(@($a.modifiers) -join '+')+" } else { '' }
    switch ($name) {
        'omni_execute' { $g = "$($a.goal)"; if ($g.Length -gt 80) { $g = $g.Substring(0, 80) + '…' }; return "Omni: $g" }
        'observe' { return 'Observe screen' }
        'delegate' { return "Run $(@($a.tasks).Count) sub-agent(s) in parallel" }
        'zoom' { return "Zoom ($($a.x1), $($a.y1)) - ($($a.x2), $($a.y2))" }
        'click' {
            $verb = if ($a.button -eq 'right') { 'Right-click' } elseif ($a.count -ge 2) { 'Double-click' } else { 'Click' }
            return "$mods$verb $target"
        }
        'hover' { return "Hover $target" }
        'type_text' { $t = "$($a.text)"; if ($t.Length -gt 60) { $t = $t.Substring(0, 60) + '…' }; return "Type '$t'" }
        'press_keys' { return "Press $(@($a.keys) -join ' → ')$(if ($a.hold_ms) { " (hold $($a.hold_ms) ms)" })" }
        'scroll' { return "$($mods)Scroll $($a.direction)" }
        'drag' {
            $ends = foreach ($side in 'from', 'to') {
                $id = $a."$($side)_element"
                if ($id) {
                    $el = $script:ElementMap[[int]$id]
                    if ($el -and $el.Name) { "'$($el.Name)'" } else { "element #$id" }
                }
                else { "($($a."$($side)_x"), $($a."$($side)_y"))" }
            }
            return "$($mods)Drag $($ends -join ' → ')"
        }
        'open_app' { return "Open $($a.target) $($a.arguments)".Trim() }
        'list_windows' { return 'List windows' }
        'focus_window' { return "Focus $($a.title)" }
        'run_powershell' { return "Run: $($a.command)" }
        'wait' { return "Wait $($a.ms) ms" }
        'wait_for' { return "Wait for '$($a.text)'" }
        'watch' { return "Watch $($a.seconds)s" }
        'load_skill' { return "Load skill $($a.name)" }
        'recall' { return "Recall $(if ($a.id) { "#M$($a.id)" } else { "'$($a.query)'" })" }
        'ask_user' { return 'Ask you' }
        'task_done' { return 'Finish task' }
        default { return $name }
    }
}

# 坐标必须是 0-1000。超出太多说明模型给了像素坐标：静默夹到屏幕边缘会点错（右下角是“显示桌面”），应让它重给
function Assert-NimbusCoordinate($x, $y) {
    foreach ($v in $x, $y) {
        $n = [double]$v
        if ([double]::IsNaN($n) -or $n -lt -5 -or $n -gt 1005) { throw "Coordinates ($x, $y) are outside 0-1000; give normalized 0-1000 values, not pixels" }
    }
}

function Resolve-NimbusPoint($a) {
    if ($a.element) {
        $el = $script:ElementMap[[int]$a.element]
        if (-not $el) { throw "Element $($a.element) is stale; observe first" }
        return Get-NimbusLivePoint $el
    }
    if ($null -ne $a.x -and $null -ne $a.y) {
        Assert-NimbusCoordinate $a.x $a.y
        return ConvertTo-ScreenPoint $a.x $a.y
    }
    throw 'element or x,y required'
}

function Invoke-NimbusShell([string]$command, [int]$timeoutSeconds = 90) {
    $wrapped = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; `$ProgressPreference='SilentlyContinue'; if (`$PSStyle) { `$PSStyle.OutputRendering='PlainText' }; $command"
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
    # 错误流同样按 UTF-8 解码，否则中文 Windows 上的编译 / 命令错误是乱码
    $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($info)
    $out = [Nimbus.PipeDrain]::new($process.StandardOutput, 8000)
    $err = [Nimbus.PipeDrain]::new($process.StandardError, 8000)
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $process.WaitForExit(50)) {
        if ($script:ShouldStop -and (& $script:ShouldStop)) {
            $process.Kill($true)
            return 'Task stopped by user; command terminated'
        }
        if ($watch.Elapsed.TotalSeconds -ge $timeoutSeconds) {
            $process.Kill($true)
            return "Command timed out ($timeoutSeconds s) and was terminated"
        }
    }
    # 命令启动的后台进程可能一直握着输出管道：进程退出后最多再等 0.5 秒
    [void][System.Threading.Tasks.Task]::WaitAll([System.Threading.Tasks.Task[]]@($out.Done, $err.Done), 500)
    return Format-NimbusShellOutput $out.ToString() $err.ToString() $process.ExitCode $out.Truncated
}

# 失败时先给退出码和错误流预留位置，再截断 stdout：错误信息永远可见
function Format-NimbusShellOutput([string]$stdout, [string]$stderr, [int]$exitCode, [bool]$truncated = $false, [int]$limit = 8000) {
    $tail = ''
    if ($exitCode -ne 0) {
        $detail = $stderr.Trim()
        if ($detail.Length -gt 3000) { $detail = $detail.Substring(0, 3000) + '…' }
        $tail = "`n[exit code $exitCode] $detail"
    }
    $room = $limit - $tail.Length
    $text = $stdout
    if ($text.Length -gt $room -or $truncated) { $text = $text.Substring(0, [Math]::Min($room, $text.Length)) + "`n…(output truncated)" }
    $text += $tail
    if (-not $text.Trim()) { $text = '(command succeeded, no output)' }
    return $text.Trim()
}

# PATH 里的浏览器可能是损坏的副本（如“并行配置不正确”）：启动失败时改用注册表与默认安装目录里的那一份
function Find-NimbusAppPaths([string]$target) {
    $exe = switch -Regex ($target) { '^chrome(\.exe)?$' { 'chrome.exe' } '^(msedge|edge)(\.exe)?$' { 'msedge.exe' } default { $null } }
    if (-not $exe) { return @() }
    $relative = if ($exe -eq 'chrome.exe') { 'Google\Chrome\Application\chrome.exe' } else { 'Microsoft\Edge\Application\msedge.exe' }
    $found = @(foreach ($hive in 'HKCU:', 'HKLM:') { (Get-ItemProperty -Path "$hive\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\$exe" -ErrorAction Ignore).'(default)' })
    foreach ($base in $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) { if ($base) { $found += Join-Path $base $relative } }
    return @($found | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -Unique)
}

function Start-NimbusApp([string]$target, [string]$arguments) {
    $start = { param($path) if ($arguments) { Start-Process -FilePath $path -ArgumentList $arguments -ErrorAction Stop } else { Start-Process -FilePath $path -ErrorAction Stop } }
    try { & $start $target }
    catch {
        $failure = $_
        foreach ($path in (Find-NimbusAppPaths $target)) {
            try { & $start $path; return } catch {}
        }
        throw $failure
    }
}

function Invoke-NimbusTool([string]$name, $a, [hashtable]$config) {
    $speed = $config.speed
    switch ($name) {
        'observe' { return 'Re-observed' }
        'zoom' {
            Assert-NimbusCoordinate $a.x1 $a.y1
            Assert-NimbusCoordinate $a.x2 $a.y2
            if (-not $config.vision) { throw 'Screenshots are disabled; cannot zoom' }
            $script:ZoomImage = @{
                label = "Zoom region ($($a.x1),$($a.y1))-($($a.x2),$($a.y2)); clicks still use full-screen 0-1000"
                data  = Get-NimbusZoom $a.x1 $a.y1 $a.x2 $a.y2
            }
            return 'Zoomed; see image below'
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
            $under = if (Get-Command Get-NimbusWindowAt -ErrorAction Ignore) { Get-NimbusWindowAt $p.X $p.Y }
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusClick $p.X $p.Y $button $count $speed }
            $note = if ($under -and $button -eq 'left') { Get-NimbusFocusNote $under }
            return "Clicked$note"
        }
        'hover' {
            $p = Resolve-NimbusPoint $a
            [void](Hide-NimbusIfCovering $p.X $p.Y)
            Move-NimbusCursor $p.X $p.Y $speed
            $ms = if ($a.ms) { [Math]::Max(100, [Math]::Min(5000, [int]$a.ms)) } else { 600 }
            Start-Sleep -Milliseconds $ms
            return 'Hovered'
        }
        'type_text' {
            $note = ''
            $hasX = $null -ne $a.x
            $hasY = $null -ne $a.y
            # 只给了一个坐标时不能退回“打到当前焦点”，否则文字会进错地方
            if (-not $a.element -and $hasX -ne $hasY) { throw 'type_text needs both x and y (or an element number); only one coordinate was given' }
            if ($a.element -or ($hasX -and $hasY)) {
                $p = Resolve-NimbusPoint $a
                [void](Hide-NimbusIfCovering $p.X $p.Y)
                $under = if (Get-Command Get-NimbusWindowAt -ErrorAction Ignore) { Get-NimbusWindowAt $p.X $p.Y }
                Invoke-NimbusClick $p.X $p.Y 'left' 1 $speed
                Start-Sleep -Milliseconds $(switch ($speed) { 'turbo' { 40 } 'fast' { 90 } default { 150 } })
                if ($under) { $note = Get-NimbusFocusNote $under -Repair }
            }
            else { Set-NimbusTargetFocus }
            if ($a.clear) { Send-NimbusKeys 'ctrl+a'; Send-NimbusKeys 'backspace' }
            $note += "$(Send-NimbusText "$($a.text)" $speed)"
            if ($a.press_enter) { Start-Sleep -Milliseconds $(if ($speed -eq 'turbo') { 30 } else { 80 }); Send-NimbusKeys 'enter' }
            return "Typed$note"
        }
        'press_keys' {
            Set-NimbusTargetFocus
            $gap = switch ($speed) { 'turbo' { 50 } 'fast' { 90 } default { 140 } }
            foreach ($combo in @(Join-NimbusKeyCombos $a.keys)) {
                $hold = [int]$a.hold_ms
                # 长按 Esc 会被当成用户按停止键
                if ($hold -gt 0 -and $combo -match '(?i)\besc(ape)?\b') { $hold = 0 }
                Send-NimbusKeys $combo 10 $hold
                Start-Sleep -Milliseconds $gap
            }
            return 'Keys pressed'
        }
        'scroll' {
            $p = if ($a.element -or $null -ne $a.x) { Resolve-NimbusPoint $a } else { ConvertTo-ScreenPoint 500 500 }
            [void](Hide-NimbusIfCovering $p.X $p.Y)
            $amount = if ($a.amount) { [int]$a.amount } else { 5 }
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusScroll $p.X $p.Y $a.direction $amount $speed }
            return 'Scrolled'
        }
        'drag' {
            $from = Resolve-NimbusPoint ([pscustomobject]@{ element = $a.from_element; x = $a.from_x; y = $a.from_y })
            $to = Resolve-NimbusPoint ([pscustomobject]@{ element = $a.to_element; x = $a.to_x; y = $a.to_y })
            [void](Hide-NimbusIfCovering $from.X $from.Y)
            Invoke-NimbusWithModifiers $a.modifiers { Invoke-NimbusDrag $from $to $speed }
            return 'Dragged'
        }
        'open_app' {
            $before = Get-NimbusForegroundHandle
            Start-NimbusApp "$($a.target)" "$($a.arguments)"
            Wait-NimbusForegroundChange $before
            $script:TargetHandle = 0
            return "Launched $($a.target)"
        }
        'list_windows' { return Get-NimbusWindowList }
        'focus_window' { return Set-NimbusWindowFocus $a.title }
        'run_powershell' { return Invoke-NimbusShell "$($a.command)" }
        'wait' {
            $ms = [Math]::Max(100, [Math]::Min(10000, [int]$a.ms))
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            # 智能等待：画面变化过、之后连续静止 2.5 秒就提前结束；Omni 可否决（仍在加载）。画面从未变化则等满
            $reference = $null
            if ($config.smartWait -ne $false -and $ms -ge 3000) { try { $reference = Get-NimbusFrame } catch {} }
            $changedAt = $null
            $asked = 0
            while ($watch.ElapsedMilliseconds -lt $ms) {
                if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
                Start-Sleep -Milliseconds ([Math]::Max(1, [Math]::Min(100, $ms - $watch.ElapsedMilliseconds)))
                if ($null -eq $reference) { continue }
                try {
                    $current = Get-NimbusFrame
                    # 与上次变化时的帧比较（而不是上一帧），缓慢的流式输出也能累积出差异
                    if ([Nimbus.Native]::DiffCount($reference, $current, 10) -gt 0) { $reference = $current; $changedAt = $watch.ElapsedMilliseconds }
                }
                catch { $reference = $null; continue }
                if ($null -eq $changedAt -or $watch.ElapsedMilliseconds - $changedAt -lt 2500 -or $ms - $watch.ElapsedMilliseconds -lt 700) { continue }
                $seen = $null
                if ($asked -lt 2) {
                    $asked++
                    $seen = Get-NimbusOmniLook 'Is anything on screen still loading, generating or typing? Use outcome=pending if yes, succeeded if everything has finished.'
                }
                if ($seen -and ($seen.outcome -eq 'pending' -or $seen.state -in 'loading', 'animating')) { $changedAt = $watch.ElapsedMilliseconds; continue }
                return "Wait finished early after $($watch.ElapsedMilliseconds) ms: the screen changed, then stayed still$(if ($seen) { ' (Omni checked)' })"
            }
            return 'Wait finished'
        }
        'wait_for' { return Wait-NimbusElement "$($a.text)" ([int]$a.timeout_ms) }
        'watch' { return Watch-NimbusScreen ([int]$a.seconds) }
        'recall' { return Find-NimbusMemory $script:Memory $a.id "$($a.query)" }
        'load_skill' { return Get-NimbusSkillBody "$($a.name)" "$($config.root)" @($config.disabledSkills) }
        default { throw "Unknown tool: $name" }
    }
}

# 轮询无障碍树等待文字出现；结束后恢复原元素编号，避免同批后续动作错位
function Wait-NimbusElement([string]$text, [int]$timeoutMs) {
    if (-not $text.Trim()) { throw 'wait_for requires text' }
    if ($timeoutMs -le 0) { $timeoutMs = 5000 }
    $timeoutMs = [Math]::Min(15000, $timeoutMs)
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $map = $script:ElementMap
    $target = $script:TargetHandle
    try {
        while ($true) {
            if ((Get-NimbusUiTree).IndexOf($text, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return "'$text' appeared ($($watch.ElapsedMilliseconds) ms)" }
            if ($watch.ElapsedMilliseconds -ge $timeoutMs) {
                # 自绘界面（如微信）读不到文字：让 Omni 看画面确认
                $seen = Get-NimbusOmniLook "Is the text or element '$text' visible on screen? Use outcome=succeeded if it is, failed if not."
                if ($seen -and $seen.outcome -eq 'succeeded') { return "'$text' is not in the accessibility tree, but Omni vision sees it: $($seen.note)" }
                return "Timed out: '$text' did not appear within $timeoutMs ms$(if ($seen) { ". Omni sees: $($seen.note)" })"
            }
            if ($script:ShouldStop -and (& $script:ShouldStop)) { return 'Task stopped by user' }
            Start-Sleep -Milliseconds 150
        }
    }
    finally {
        $script:ElementMap = $map
        $script:TargetHandle = $target
    }
}

# Omni 视频流可用时就当前画面提问；不可用、忙碌或超时返回 $null
function Get-NimbusOmniLook([string]$question) {
    if (-not $script:OmniLink -or -not (Get-Command Start-NimbusOmniVerify -ErrorAction Ignore)) { return $null }
    try {
        $job = Start-NimbusOmniVerify $script:OmniLink '' $question -Question
        return ConvertFrom-NimbusOmniVerdict (Wait-NimbusOmniJob $job 4000 $script:ShouldStop)
    }
    catch { return $null }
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
        if ([Nimbus.Native]::DiffCount($previous, $current, 24) -gt 2) { $moving++; $changed = $true }
        $previous = $current
        if ($changed -and $shotClock.ElapsedMilliseconds -ge 1000) {
            $frames.Add((Get-NimbusScreenshot 1600).Full)
            if ($frames.Count -gt 4) { $frames.RemoveAt(0) }
            $shotClock.Restart()
            $changed = $false
        }
    }
    $script:WatchFrames = $frames.ToArray()
    $seen = Get-NimbusOmniLook "You watched the screen for $seconds s. Describe the current progress; use state=loading if still changing."
    $ratio = if ($samples) { [int](100 * $moving / $samples) } else { 0 }
    return "Watched $([Math]::Round($watch.Elapsed.TotalSeconds, 1))s; the screen changed $ratio% of the time; $(if ($ratio -eq 0) { 'screen is static' } else { 'judge progress from the attached frames' })$(if ($seen) { ". Omni: $($seen.note)" })"
}
