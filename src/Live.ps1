# Nimbus · 全屏实时画面：独立运行空间持续截屏，一路推给模型，一路供界面观看

function New-NimbusLive {
    return [hashtable]::Synchronized(@{
            Session = $null; Active = $false; Paused = $false; Quit = $false; Width = 1600
            ViewedAt = [DateTime]::MinValue; Latest = $null; Seq = 0
        })
}

# 模型侧节奏：接口建议每秒 1 帧。前 6 帧按秒发送，之后只在画面变化时发送，最多 16 帧
function Test-NimbusFrameDue([int]$pending, [int]$sinceMs, [double]$change) {
    if ($sinceMs -lt 1000 -or $pending -ge 16) { return $false }
    return ($pending -lt 6 -or $change -ge 0.004)
}

function Invoke-NimbusLiveLoop([hashtable]$Live) {
    $previous = $null
    $shotClock = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $Live.Quit) {
        $viewing = ([DateTime]::UtcNow - $Live.ViewedAt).TotalSeconds -lt 3
        $session = $Live.Session
        $feeding = $Live.Active -and -not $Live.Paused -and $session
        # 没人看、也没有任务时完全不截屏
        if (-not $viewing -and -not $feeding) { $previous = $null; Start-Sleep -Milliseconds 150; continue }
        try {
            # 96x54 缩略帧用于变化检测，开销远小于完整截图
            $current = Get-NimbusFrame
            $change = if ($previous) { [Nimbus.Native]::DiffCount($previous, $current, 24) / [double]$current.Length } else { 1.0 }
            $previous = $current
            if ($feeding) { $session.Change = [Math]::Min(1.0, $session.Change + $change) }
            $due = $feeding -and (Test-NimbusFrameDue $session.PendingFrames ([int]$session.FrameClock.ElapsedMilliseconds) $change)
            if ($due -or ($viewing -and ($change -gt 0 -or $shotClock.ElapsedMilliseconds -ge 1000))) {
                $shot = Get-NimbusScreenshot $Live.Width
                $shotClock.Restart()
                $Live.Seq++
                $Live.Latest = @{ seq = $Live.Seq; full = $shot.Full; thumb = $shot.Thumb; change = [Math]::Round($change * 100, 1); at = [DateTime]::UtcNow }
                # 提交进行中时拿不到锁就跳过本帧，绝不阻塞
                if ($due -and [System.Threading.Monitor]::TryEnter($session.SendLock)) {
                    try { if ($Live.Active -and -not $Live.Paused) { Send-NimbusFrame $session $shot.Full } }
                    finally { [System.Threading.Monitor]::Exit($session.SendLock) }
                }
            }
        }
        catch {
            # 锁屏、会话断开等：稍后重试，任务线程负责重连
            Start-Sleep -Milliseconds 800
        }
        Start-Sleep -Milliseconds 200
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
            foreach ($file in 'Native', 'Desktop', 'Qwen', 'Live') { . (Join-Path $Root "src/$file.ps1") }
            Initialize-NimbusDesktop
            Invoke-NimbusLiveLoop $Live
        }.ToString()).AddArgument($Root).AddArgument($Live)
    [void]$shell.BeginInvoke()
}
