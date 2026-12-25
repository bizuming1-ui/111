#Requires -Version 7.0
# 优化项自证：路由网络、生成速度计量、自适应稳定等待、备用路由加密保存。
# 模型是本地模拟服务端，画面是构造的字节帧；不操作鼠标键盘。
# 用法: pwsh -File proof/Test-Optimize.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

# Native.ps1 只在调用时才需要 user32，任何系统上都应能编译通过
foreach ($file in 'Native', 'Desktop', 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }

$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-opt-$PID"
$env:DASHSCOPE_API_KEY = $null
$env:DASHSCOPE_WORKSPACE_ID = $null

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

Assert 'Native.ps1 的 C#（含弧线移动）可编译' ([bool]('Nimbus.Native' -as [type]))

# ── 路由表 ──
$config = @{ baseUrl = 'http://127.0.0.1:1/v1'; model = 'm'; apiKey = 'k1'; extraKeys = @('k2') }
$routes = Get-NimbusRoutes $config
Assert '主 Key 与备用 Key 各为一条独立路由' ($routes.Count -eq 2 -and ($routes.key -join ',') -ceq 'k1,k2')
[Nimbus.Router]::Report($routes[0].id, 3000, 40)
[Nimbus.Router]::Report($routes[1].id, 300, 150)
Assert '按实测首字延迟与 tok/s 排序' ((Get-NimbusRoutes $config)[0].key -ceq 'k2')
[Nimbus.Router]::Fail($routes[1].id, 429)
Assert '限流路由进入冷却并排到最后' ((Get-NimbusRoutes $config)[0].key -ceq 'k1')
Assert '路由标签不含 Key' (-not ((Get-NimbusRoutes $config).label -match 'k1|k2'))
[Nimbus.Router]::Reset()

# ── 备用路由配置 ──
Save-NimbusConfig ([pscustomobject]@{ apiKey = 'sk-main'; workspaceId = 'ws-1'; routes = "https://{workspaceId}.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1 | sk-route-secret | qwen3.8-flash" })
$saved = Get-Content (Join-Path $env:NIMBUS_HOME 'config.json') -Raw
$loaded = Get-NimbusConfig
Assert '备用路由整行加密落盘' ($saved -notmatch 'sk-route-secret' -and $saved -notmatch 'ap-southeast-1')
Assert '备用路由读取并替换业务空间' (@($loaded.routes).Count -eq 1 -and (Get-NimbusRoutes $loaded)[1].url -ceq 'https://ws-1.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/chat/completions')
Save-NimbusConfig ([pscustomobject]@{ routes = '' })
Assert '留空保持已保存的路由' (@((Get-NimbusConfig).routes).Count -eq 1)
$message = ''; try { Save-NimbusConfig ([pscustomobject]@{ routes = 'http://evil.example/v1 | sk-x' }) } catch { $message = "$_" }
Assert '备用路由拒绝明文 HTTP' ($message -match 'https://')
Save-NimbusConfig ([pscustomobject]@{ routes = '-' })
Assert '填 - 清空备用路由' (@((Get-NimbusConfig).routes).Count -eq 0)
Assert '默认开启快速稳定检测与 2 路对冲' ($loaded.fastSettle -eq $true -and $loaded.race -eq 2)

# ── 自适应稳定等待（用构造帧代替屏幕）──
$still = [byte[]]::new(20736)
$opened = [byte[]]::new(20736); for ($i = 0; $i -lt 4000; $i++) { $opened[$i] = 200 }
$script:frame = $still
function Get-NimbusFrame { return , $script:frame }
function Measure-Settle([bool]$fast, [byte[]]$after, [string]$speed = 'fast') {
    $script:frame = $still
    Set-NimbusSettleBaseline $fast
    $script:frame = $after
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    Wait-NimbusUiSettled $speed
    return $watch.ElapsedMilliseconds
}
$null = Measure-Settle $true $opened
$quick = ((1..5 | ForEach-Object { Measure-Settle $true $opened }) | Sort-Object)[2]
$old = ((1..5 | ForEach-Object { Measure-Settle $false $opened }) | Sort-Object)[2]
Assert "画面明显变化并静止：提前进入下一步（中位 $quick ms < 原逻辑 $old ms）" ($quick -lt $old - 40 -and $quick -ge 115 -and $script:NimbusSettled)
$unchanged = Measure-Settle $true $still
Assert "画面没有明显变化：不提前（$unchanged ms ≥ 原最短 210 ms）" ($unchanged -ge 205)
$slow = Measure-Settle $true $opened 'deliberate'
Assert "慢速演示保持原等待（$slow ms）" ($slow -ge 500)
$script:frames = 0
function Get-NimbusFrame {
    $script:frames++
    $f = [byte[]]::new(20736)
    # 持续变化的画面（加载动画）
    for ($i = 0; $i -lt 400; $i++) { $f[$i] = ($script:frames % 2) * 200 }
    return , $f
}
$script:SettleBaseline = $still
$watch = [System.Diagnostics.Stopwatch]::StartNew()
Wait-NimbusUiSettled 'fast'
Assert "画面持续变化：等到上限且不判为稳定（$($watch.ElapsedMilliseconds) ms）" ($watch.ElapsedMilliseconds -ge 780 -and -not $script:NimbusSettled)

# ── 真实流式请求：跨路由切换与速度计量 ──
$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-opt-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow

function Invoke-Turn([hashtable]$override, [scriptblock]$onTool) {
    $c = @{ baseUrl = "http://127.0.0.1:$port/v1"; model = 'qwen3.8-flash'; effort = 'low'; apiKey = 'ok'; race = 1; hedgeMs = 300 }
    foreach ($k in $override.Keys) { $c[$k] = $override[$k] }
    $request = @{ Config = $c; Messages = @(@{ role = 'user'; content = 'u' }); Tools = @(); OnDelta = { }; ShouldStop = { $false } }
    if ($onTool) { $request.OnToolCall = $onTool }
    Invoke-NimbusModelTurn @request
}

try {
    for ($i = 0; $i -lt 50; $i++) {
        try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 }
    }
    $r = Invoke-Turn @{ apiKey = 'bad'; routes = @(@{ baseUrl = "http://127.0.0.1:$port/v1"; key = 'ok'; model = 'qwen-backup' }) }
    $sent = Get-Content $log -Encoding utf8 | Select-Object -Last 1 | ConvertFrom-Json
    Assert '主路由 401 时切换到备用路由与其模型' ($r.toolCalls.Count -eq 3 -and $sent.body.model -ceq 'qwen-backup' -and $r.route -like 'qwen-backup@*')

    $r = Invoke-Turn @{ apiKey = 'eager' } { param($c) Start-Sleep -Milliseconds 700 }
    Assert "生成时间取网络层实测（$($r.generation) ms），不含执行动作（整轮 $($r.elapsed) ms）" ($r.generation -gt 0 -and $r.elapsed - $r.generation -ge 700)

    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    [Nimbus.Router]::Reset()
    $r = Invoke-Turn @{ apiKey = 'slow'; extraKeys = @('ok'); race = 2 }
    $first = $watch.ElapsedMilliseconds
    $watch.Restart()
    $r = Invoke-Turn @{ apiKey = 'slow'; extraKeys = @('ok'); race = 2 }
    Assert "慢路由被记住：下一轮直接走快路（$first ms → $($watch.ElapsedMilliseconds) ms）" ($watch.ElapsedMilliseconds -lt $first -and $r.lanes -eq 1)
}
finally {
    if (-not $server.HasExited) { $server.Kill() }
    Remove-Item $log -ErrorAction Ignore
    Remove-Item $env:NIMBUS_HOME -Recurse -Force -ErrorAction Ignore
}
Write-Host "Optimize: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
