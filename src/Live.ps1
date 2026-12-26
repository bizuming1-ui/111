# Nimbus · 全屏实时画面：独立运行空间持续截屏，一路供界面观看，一路为模型保留变化关键帧

function New-NimbusLive {
    return [hashtable]::Synchronized(@{
            Active = $false; Paused = $false; Quit = $false; Width = 1600; History = 0
            ViewedAt = [DateTime]::MinValue; Latest = $null; Seq = 0
            Keyframes = [System.Collections.ArrayList]::Synchronized([System.Collections.ArrayList]::new())
            Change = 0.0; Sent = 0; Realtime = $null; Prewarm = $null; Height = 1600
        })
}

# 实时感知送帧条件：动作之后立即送一张；画面在变时最快每 500 ms 一张（约 2 fps）。
# 静止画面：旁路模式不送；视频流模式按官方建议保持 1 fps
function Test-NimbusRealtimeDue([bool]$needsFrame, [int]$sinceMs, [double]$change, [bool]$stream = $false) {
    return ($needsFrame -or ($sinceMs -ge 500 -and $change -ge 0.002) -or ($stream -and $sinceMs -ge 1000))
}

# 距上一关键帧至少 1 秒且画面确有变化才保留；光标闪烁、时钟跳动不算
function Test-NimbusKeyframeDue([int]$sinceMs, [double]$change) {
    return ($sinceMs -ge 1000 -and $change -ge 0.02)
}

# 只保留最近的 History 张
function Add-NimbusKeyframe([hashtable]$Live, [string]$jpeg) {
    [System.Threading.Monitor]::Enter($Live.Keyframes.SyncRoot)
    try {
        [void]$Live.Keyframes.Add($jpeg)
        while ($Live.Keyframes.Count -gt $Live.History) { $Live.Keyframes.RemoveAt(0) }
    }
    finally { [System.Threading.Monitor]::Exit($Live.Keyframes.SyncRoot) }
}

# 取走并清空关键帧
function Receive-NimbusKeyframes([hashtable]$Live) {
    [System.Threading.Monitor]::Enter($Live.Keyframes.SyncRoot)
    try {
        $frames = @($Live.Keyframes.ToArray())
        $Live.Keyframes.Clear()
        return , $frames
    }
    finally { [System.Threading.Monitor]::Exit($Live.Keyframes.SyncRoot) }
}

function Invoke-NimbusLiveLoop([hashtable]$Live) {
    $previous = $null
    $shotClock = [System.Diagnostics.Stopwatch]::StartNew()
    $keyClock = [System.Diagnostics.Stopwatch]::StartNew()
    $feedClock = [System.Diagnostics.Stopwatch]::StartNew()
    $frameClock = [System.Diagnostics.Stopwatch]::new()
    while (-not $Live.Quit) {
        $viewing = ([DateTime]::UtcNow - $Live.ViewedAt).TotalSeconds -lt 3
        $feeding = $Live.Active -and -not $Live.Paused
        $link = if ($feeding) { $Live.Realtime }
        if ($link -and $link.Dead) { $link = $null }
        $warm = if ($feeding) { $Live.Prewarm }
        $frameClock.Restart()
        # 没人看、也不需要关键帧时完全不截屏
        if (-not $viewing -and -not ($feeding -and $Live.History -gt 0) -and -not $link -and -not $warm) { $previous = $null; Start-Sleep -Milliseconds 150; continue }
        try {
            # 96x54 缩略帧用于变化检测，开销远小于完整截图
            $current = Get-NimbusFrame
            $change = if ($previous) { [Nimbus.Native]::DiffCount($previous, $current, 24) / [Math]::Max(1.0, $current.Length / 4) } else { 1.0 }
            $previous = $current
            if ($feeding) { $Live.Change = [Math]::Min(1.0, $Live.Change + $change) }
            if ($link -and (Test-NimbusRealtimeDue $link.NeedsFrame ([int]$feedClock.ElapsedMilliseconds) $change ([bool]$link.Stream))) {
                $frame = Get-NimbusRealtimeFrame
                # 截图期间可能已转入等待确认：此时不能再上传
                if ($frame -and -not $Live.Paused) { $link.PushFrame($frame); $feedClock.Restart() }
            }
            $due = $feeding -and $Live.History -gt 0 -and (Test-NimbusKeyframeDue ([int]$keyClock.ElapsedMilliseconds) $change)
            if ($due -or ($warm -and ($change -gt 0 -or $shotClock.ElapsedMilliseconds -ge 1000)) -or ($viewing -and ($change -gt 0 -or $shotClock.ElapsedMilliseconds -ge 1000))) {
                # 预缓存画面必须与观察截图逐字节一致，所以用同样的宽高上限
                $shot = Get-NimbusScreenshot $Live.Width $(if ($warm) { $Live.Height } else { 1600 })
                if ($warm -and -not $Live.Paused) { [void]$warm.Offer($shot.Full) }
                $shotClock.Restart()
                $Live.Seq++
                $Live.Latest = @{ seq = $Live.Seq; full = $shot.Full; thumb = $shot.Thumb; change = [Math]::Round($change * 100, 1); at = [DateTime]::UtcNow }
                if ($due -and $Live.Active -and -not $Live.Paused) {
                    Add-NimbusKeyframe $Live $shot.Full
                    $keyClock.Restart()
                }
            }
        }
        catch {
            # 锁屏、会话断开等：稍后重试
            Start-Sleep -Milliseconds 800
        }
        # 按帧周期补齐而不是固定休眠：截图耗时不再叠加到帧间隔上。观看时目标 30 fps
        $period = if ($viewing) { 33 } elseif ($link -or $warm) { 120 } else { 200 }
        Start-Sleep -Milliseconds ([Math]::Max(5, $period - [int]$frameClock.ElapsedMilliseconds))
    }
}

function Start-NimbusLiveFeed([hashtable]$Live, [string]$Root) {
    $runspace = [runspacefactory]::CreateRunspace()
    $runspace.Open()
    $shell = [powershell]::Create()
    $shell.Runspace = $runspace
    [void]$shell.AddScript({
            param($Root, $Live)
            $ErrorActionPreference = 'Stop'
            foreach ($file in 'Native', 'Desktop', 'Live') { . (Join-Path $Root "src/$file.ps1") }
            Initialize-NimbusDesktop
            Invoke-NimbusLiveLoop $Live
        }.ToString()).AddArgument($Root).AddArgument($Live)
    [void]$shell.BeginInvoke()
}
