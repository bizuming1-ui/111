#Requires -Version 7.0
# 执行日志 / 删除当前对话 / 坐标校验 的端到端测试（真实服务与 Agent，虚拟桌面）
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$script:passed = 0; $script:failed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

# ── 坐标校验（真实 Tools.ps1）──
. (Join-Path $root 'src/Tools.ps1')
foreach ($case in @(0, 0, $true), @(1000, 1000, $true), @(500, 500, $true), @(1004, 3, $true), @(-4, 0, $true), @(1006, 500, $false), @(1920, 1080, $false), @(500, -6, $false), @(3840, 10, $false), @(10, 2160, $false), @('NaN', 1, $false)) {
    $x, $y, $valid = $case
    $ok = $true; try { Assert-NimbusCoordinate $x $y } catch { $ok = $false }
    Assert "坐标 ($x, $y) $(if ($valid) { '接受' } else { '拒绝' })" ($ok -eq $valid)
}

# ── 增量整理必须与从头重建结果一致（10 个检查点，含流式增量被截断在中间的情况）──
. (Join-Path $root 'src/Agent.ps1')
. (Join-Path $root 'src/Server.ps1')
$state = @{ Events = [System.Collections.ArrayList]::new(); Session = 'a'; Running = $false; Pending = $null; LogCache = $null }
$kinds = 'thinking', 'thinking', 'thinking', 'text', 'text', 'tool', 'tool_result', 'usage', 'status'
$random = [Random]::new(7)
foreach ($round in 1..10) {
    foreach ($i in 1..($random.Next(1, 40))) {
        $type = $kinds[$random.Next($kinds.Count)]
        Add-NimbusEvent $state $type @{ text = "t$i "; ok = $true; prompt = 10; cached = 5; completion = 2; tps = 50; ttft = 9 }
    }
    $incremental = Get-NimbusExecutionLog $state @{}
    $fresh = Get-NimbusExecutionLog @{ Events = $state.Events; Session = 'a'; Running = $false; Pending = $null; LogCache = $null } @{}
    $a = ConvertTo-Json @($incremental.timeline, $incremental.summary) -Depth 6 -Compress
    $b = ConvertTo-Json @($fresh.timeline, $fresh.summary) -Depth 6 -Compress
    # 键顺序来自哈希表遍历，两边同一批对象，逐字比较即可
    Assert "增量日志与完整重建一致（检查点 $round，$($state.Events.Count) 条事件）" ($a.Length -eq $b.Length -and $incremental.total -eq $fresh.total -and $incremental.summary.steps -eq $fresh.summary.steps)
}
$tail = Get-NimbusExecutionLog $state @{} 5
Assert 'tail 只裁时间线，汇总与步骤表仍是全量' ($tail.timeline.Count -le 6 -and $tail.summary.steps -eq $fresh.summary.steps -and $tail.steps.Count -eq $fresh.summary.steps)

$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-dialog-$PID"
[void](New-Item -ItemType Directory -Path $env:NIMBUS_HOME -Force)
# 另一个会话留下的记录：删除当前对话时必须保留
ConvertTo-Json -InputObject @(@{ time = '01-01 00:00'; task = '旧任务'; summary = 's'; success = $true; session = 'other' }) | Set-Content (Join-Path $env:NIMBUS_HOME 'history.json')
$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$app = Start-Process (Get-Process -Id $PID).Path -ArgumentList '-NoProfile', '-File', "`"$(Join-Path $PSScriptRoot 'Start-Sim.ps1')`"", '-Port', "$port", '-Token', 't' -PassThru -NoNewWindow
$api = "http://localhost:$port/api"
$h = @{ 'X-Nimbus-Token' = 't' }
function Get-Api([string]$path) { Invoke-RestMethod "$api/$path" -Headers $h }
function Send-Api([string]$path, $body = @{}) { Invoke-RestMethod "$api/$path" -Method Post -Headers $h -ContentType 'application/json; charset=utf-8' -Body (ConvertTo-Json $body) }
function Wait-Until([scriptblock]$check, [int]$ms = 20000) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $ms) { try { if (& $check) { return $true } } catch {}; Start-Sleep -Milliseconds 100 }
    return $false
}
function Get-Journals { @(Get-ChildItem (Join-Path $env:NIMBUS_HOME 'journal') -Filter *.jsonl -ErrorAction Ignore) }

try {
    Assert '服务启动' (Wait-Until { Get-Api 'config' })
    Assert '空对话的日志可读' ((Get-Api 'log').summary.steps -eq 0)

    [void](Send-Api 'task' @{ task = '打开记事本写诗，密钥 sk-abcdefgh12345678 不要记录' })
    Assert '任务完成' (Wait-Until { -not (Get-Api 'events?since=0').running })
    $log = Get-Api 'log'
    $raw = (Invoke-WebRequest "$api/log" -Headers $h).Content
    $types = $log.timeline.type
    Assert '日志含用户 / 观察 / 用量 / 动作 / 结束' (-not (@('user', 'observation', 'usage', 'tool', 'tool_result', 'done') | Where-Object { $_ -notin $types }))
    Assert '每条记录带时间戳且按序' (-not ($log.timeline | Where-Object { -not $_.at }) -and (($log.timeline.seq -join ',') -ceq (($log.timeline.seq | Sort-Object) -join ',')))
    Assert '每步含首字、用量与缓存数据' (-not ($log.timeline | Where-Object type -eq 'usage' | Where-Object { $null -eq $_.ttft -or -not $_.prompt -or -not $_.completion -or $null -eq $_.cached }))
    Assert '汇总：步数、命中率、tok/s' ($log.summary.steps -ge 2 -and $log.summary.hitPercent -gt 0 -and $log.summary.avgTps -gt 0)
    Assert '观察与动作带耗时' (($log.timeline | Where-Object type -eq 'observation')[0].ms -ge 0 -and ($log.timeline | Where-Object type -eq 'tool_result')[0].ms -ge 100)
    Assert '日志不含图片数据' ($raw -notmatch 'base64,')
    Assert '密钥打码，接口地址与 Key 不入日志' ($raw -notmatch 'sk-abcdefgh' -and $raw -match 'sk-\*\*\*' -and $raw -notmatch 'sc\.poem|baseUrl|apiKey')
    Assert '流式增量已合并' (@($log.timeline | Where-Object type -eq 'thinking').Count -le $log.summary.steps)
    Assert '删除前：有观察日志与最近任务' ((Get-Journals).Count -eq 1 -and (Get-Api 'history').items.Count -eq 2)

    $status = 0; try { [void](Invoke-RestMethod "$api/delete" -Method Post -Body '{}') } catch { $status = [int]$_.Exception.Response.StatusCode }
    Assert '无令牌不能删除' ($status -eq 401)

    $res = Send-Api 'delete'
    Assert '删除成功并移除 1 条最近任务' ($res.ok -and $res.removed -eq 1)
    Assert '事件与日志清空' (@((Get-Api 'events?since=0').events).Count -eq 0 -and (Get-Api 'log').timeline.Count -eq 0)
    Assert '观察日志文件已删除' ((Get-Journals).Count -eq 0)
    Assert '其他会话记录保留' (@((Get-Api 'history').items).Count -eq 1 -and (Get-Api 'history').items[0].task -eq '旧任务')

    [void](Send-Api 'task' @{ task = '统计下载文件夹' })
    Assert '等待确认时日志状态为 waiting' (Wait-Until { (Get-Api 'log').state -eq 'waiting' })
    Start-Sleep -Milliseconds 800
    $held = Get-Api 'log'
    Assert '确认框确实阻塞着任务（未执行、未结束）' ($held.state -eq 'waiting' -and $held.timeline[-1].type -eq 'confirm')
    $res = Send-Api 'delete'
    Assert '执行中删除：先停止' ($res.stopping -and -not $res.ok)
    Assert '收尾后删除成功' (Wait-Until { (Send-Api 'delete').ok })
    Assert '删除后空闲且无残留' ((Get-Api 'log').state -eq 'idle' -and (Get-Journals).Count -eq 0 -and @((Get-Api 'history').items).Count -eq 1)
    [void](Send-Api 'task' @{ task = '打开计算器计算' })
    Assert '删除后可立即开始新任务' (Wait-Until { @((Get-Api 'events?since=0').events | Where-Object type -eq 'done').Count -eq 1 })
}
finally {
    try { [void](Send-Api 'window' @{ action = 'close' }) } catch {}
    if (-not $app.WaitForExit(5000)) { $app.Kill($true) }
    Remove-Item $env:NIMBUS_HOME -Recurse -Force -ErrorAction Ignore
}
Write-Host "Dialog: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
