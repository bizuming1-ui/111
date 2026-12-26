#Requires -Version 7.0
# 延迟与子 Agent 自证：真实的模型客户端与 Agent 主循环；桌面层、模型、网络带宽是模拟的。
# 用法: pwsh -File proof/Test-Latency.ps1 [-Root <另一份代码，用于前后对比>] [-Export <轨迹.json>]
param([string]$Root, [string]$Export)
$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path $PSScriptRoot }

Add-Type -TypeDefinition @'
namespace Nimbus {
    public static class Native {
        public static short GetAsyncKeyState(int vk) { return 0; }
        public static int DiffCount(byte[] a, byte[] b, int t) { return 0; }
    }
}
'@
foreach ($file in 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $Root "src/$file.ps1") }
. (Join-Path $Root 'proof/virtual-desktop.ps1')

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}
function Metric([string]$name, $value) { Write-Host "METRIC $name $value" }
function Median($values) { $s = @($values | Sort-Object); $s[[int][Math]::Floor($s.Count / 2)] }

$ports = foreach ($i in 1, 2) {
    $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $probe.Start(); $probe.LocalEndpoint.Port; $probe.Stop()
}
$port, $proxy = $ports
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-latency-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_latency.py')`"", "$port", "$proxy", "`"$log`"" -PassThru -NoNewWindow
$oldHome = $env:NIMBUS_HOME
$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-latency-home-$PID"

function Requests { if (Test-Path $log) { @(Get-Content $log | ForEach-Object { $_ | ConvertFrom-Json }) } else { @() } }

try {
    for ($i = 0; $i -lt 50; $i++) { try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 } }

    # ── 1. 只有一条路由时的“立即对冲” ──
    # 300 KB 的画面经 10 Mbit/s 上行：同时发两份相同请求，两份各分一半带宽
    [Nimbus.Router]::Reset()
    $image = 'A' * 300000
    $config = @{ baseUrl = "http://127.0.0.1:$proxy/v1"; model = 'qwen3.8-flash'; effort = 'none'; apiKey = 'turn'; race = 2; hedgeMs = 0; workspaceId = '' }
    $messages = @(@{ role = 'system'; content = 'S' }, (New-NimbusUserMessage 'task' @($image)))
    Remove-Item $log -ErrorAction Ignore
    $ttft = foreach ($i in 1..6) {
        (Invoke-NimbusModelTurn -Config $config -Messages $messages -Tools @(Get-NimbusToolSchema) -OnDelta { } -ShouldStop { $false }).ttft
        Start-Sleep -Milliseconds 700
    }
    $sent = Requests
    $perTurn = [Math]::Round($sent.Count / 6, 2)
    $median = Median ($ttft | Select-Object -Skip 1)
    Metric 'hedge.requests_per_turn' $perTurn
    Metric 'hedge.ttft_median_ms' $median
    Assert '单一路由不再同时上传两份相同的画面' ($perTurn -le 1.2)

    # 同一路由明显变慢时仍会补发（保留尾部延迟保护）
    [Nimbus.Router]::Reset()
    $route = (Get-NimbusRoutes $config)[0]
    [Nimbus.Router]::Report($route.id, 100, 100)
    $config.baseUrl = "http://127.0.0.1:$port/v1"
    $route = (Get-NimbusRoutes $config)[0]
    [Nimbus.Router]::Report($route.id, 100, 100)
    $slowConfig = $config.Clone(); $slowConfig.apiKey = 'agent'
    [Nimbus.Router]::Report((Get-NimbusRoutes $slowConfig)[0].id, 100, 100)
    $r = Invoke-NimbusModelTurn -Config $slowConfig -Messages $messages -Tools @(Get-NimbusToolSchema) -OnDelta { } -ShouldStop { $false }
    Metric 'hedge.lanes_when_slow' $r.lanes
    Assert '同一路由超过自适应阈值仍会补发第二路' ($r.lanes -eq 2)

    # ── 2. 路由首字延迟统计不应包含流式期间执行动作的时间 ──
    [Nimbus.Router]::Reset()
    $config.race = 1
    [void](Invoke-NimbusModelTurn -Config $config -Messages $messages -Tools @(Get-NimbusToolSchema) -OnDelta { } -ShouldStop { $false } -OnToolCall { Start-Sleep -Milliseconds 900 })
    $stat = [int][Nimbus.Router]::Get((Get-NimbusRoutes $config)[0].id).Ttft
    Metric 'router.recorded_ttft_ms' $stat
    Assert '记录的首字延迟不含动作执行时间' ($stat -lt 700)

    # ── 3. Omni 结论时快时慢（日志里的 1.7–3.8 s）时的阻塞 ──
    $latencies = 3500, 1700, 3500, 1700, 3500, 1700, 3500, 1700
    $script:omniCall = 0
    $link = [pscustomobject]@{ Stream = $true; Dead = $false; Busy = $false; Latest = $null; Reports = 0 }
    foreach ($method in 'Bump', 'Refresh', 'Dispose') { $link | Add-Member -MemberType ScriptMethod -Name $method -Value { } }
    function Get-NimbusOmniLink { return $link }
    function Start-NimbusOmniVerify {
        $job = [pscustomobject]@{ Watch = [System.Diagnostics.Stopwatch]::StartNew(); Delay = $latencies[$script:omniCall++ % $latencies.Count]; Error = ''; Text = ''; LatencyMs = 0
            Calls = @(, @('v', 'report_screen', '{"state":"ready","outcome":"succeeded","note":"ok"}')) }
        $job.LatencyMs = $job.Delay
        $job | Add-Member -MemberType ScriptProperty -Name Done -Value { $this.Watch.ElapsedMilliseconds -ge $this.Delay }
        return $job
    }
    function Get-NimbusPerceptionNote { '' }
    [Nimbus.Router]::Reset()
    $state = New-NimbusState
    $c = Get-NimbusConfig
    $c.baseUrl = "http://127.0.0.1:$port/v1"; $c.apiKey = 'agent'; $c.hud = 'keep'; $c.instant = $false; $c.journal = $false; $c.root = $Root; $c.race = 1; $c.approval = 'auto'
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    Add-NimbusEvent $state 'user' @{ text = 'click six times' }
    Invoke-NimbusAgent -Task 'click six times' -State $state -Config $c
    $total = [int]$watch.ElapsedMilliseconds
    $blocked = ($state.Events | Where-Object { $_.type -eq 'timing' } | Measure-Object verifyMs -Sum).Sum
    $verdicts = @($state.Events | Where-Object { $_.type -eq 'omni' -and $_.outcome -eq 'succeeded' }).Count
    Metric 'omni.blocked_ms' ([int]$blocked)
    Metric 'omni.task_ms' $total
    Metric 'omni.verdicts_received' $verdicts
    Assert '任务完成且执行了 6 次点击' (@($state.Events | Where-Object { $_.type -eq 'tool' -and $_.name -eq 'click' }).Count -eq 6 -and @($state.Events | Where-Object { $_.type -eq 'done' })[-1].success)
    Assert '超时一次后不再反复干等' ($blocked -lt 3500)
    Assert '超时的结论仍被收回而不是丢弃' (@($state.Events | Where-Object { $_.type -eq 'omni' -and $_.parallel -and $_.latency -eq 3500 }).Count -ge 1)

    # ── 4. 并行子 Agent ──
    if (-not (Get-Command Invoke-NimbusSubAgents -ErrorAction Ignore)) { Metric 'subagents.available' 0; Assert '存在并行子 Agent' $false }
    else {
        function Get-NimbusOmniLink { return $null }
        [Nimbus.Router]::Reset()
        Remove-Item $log -ErrorAction Ignore
        $state = New-NimbusState
        $c.apiKey = 'delegate'; $c.approval = 'strict'
        Add-NimbusEvent $state 'user' @{ text = 'write two emails and a summary' }
        Invoke-NimbusAgent -Task 'write two emails and a summary' -State $state -Config $c
        $run = @($state.Events | Where-Object { $_.type -eq 'subagent' })[-1]
        $done = @($state.Events | Where-Object { $_.type -eq 'done' })[-1]
        Metric 'subagents.count' $run.count
        Metric 'subagents.wall_ms' $run.ms
        Assert '3 个子 Agent 并行完成（远小于串行的 2400 ms）' ($run.count -eq 3 -and $run.ms -lt 1700)
        Assert '三份结果按顺序回到主 Agent（含中文）' ($done.success -and $done.summary -match '(?s)\[1\].*English email.*\[2\].*晚安.*\[3\].*notes')
        Assert '子 Agent 请求不带任何工具' (@(Requests | Where-Object sub).Count -eq 3)
        Assert '只读委托在严格模式下不弹确认' (-not ($state.Events | Where-Object { $_.type -eq 'confirm' }))
        Assert '子 Agent 用量计入任务 Token' ($done.tokens -ge 500)
        if ($Export) { ConvertTo-Json -InputObject @($state.Events) -Depth 8 | Set-Content $Export -Encoding utf8 }

        $partial = Invoke-NimbusSubAgents ([pscustomobject]@{ tasks = @('good one', 'FAIL-ME') }) $c (New-NimbusState) { $false }
        Assert '单个子 Agent 失败不影响其他结果' ($partial.text -match 'done: good one' -and $partial.text -match '\[2\] failed: HTTP 400')
        $stopWatch = [System.Diagnostics.Stopwatch]::StartNew()
        $stopped = Invoke-NimbusSubAgents ([pscustomobject]@{ tasks = @('a', 'b') }) $c (New-NimbusState) { $stopWatch.ElapsedMilliseconds -gt 100 }
        Assert '停止键立即取消子 Agent' ($stopWatch.ElapsedMilliseconds -lt 600 -and $stopped.text -match 'stopped')
        $message = try { [void](Invoke-NimbusSubAgents ([pscustomobject]@{ tasks = @('1', '2', '3', '4', '5') }) $c (New-NimbusState) { $false }) } catch { "$_" }
        Assert '最多 4 个子 Agent' ($message -match '1-4')
    }
}
finally {
    if ($server -and -not $server.HasExited) { $server.Kill() }
    $env:NIMBUS_HOME = $oldHome
    Remove-Item $log -ErrorAction Ignore
}
Write-Host "Latency: $($script:passed) passed, $($script:failed) failed"
if ($script:failed) { exit 1 }
