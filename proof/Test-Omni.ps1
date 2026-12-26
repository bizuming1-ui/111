#Requires -Version 7.0
# 端到端自证：单独运行 qwen3.8-omni-flash-realtime（模型框直接填实时模型）。
# 真实的 Agent 主循环 / 模型层 / 日志；只有 Windows 桌面层与云端模型换成本地实现。
# 用法: pwsh -File proof/Test-Omni.ps1 [-Export <运行日志.json>]
param([string]$Export)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

Add-Type -TypeDefinition @'
namespace Nimbus {
    public static class Native {
        public static short GetAsyncKeyState(int vk) { return 0; }
        public static int DiffCount(byte[] a, byte[] b, int t) { return 0; }
    }
}
'@
foreach ($file in 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }
. (Join-Path $PSScriptRoot 'virtual-desktop.ps1')
# 虚拟截图换成 JPEG（实时接口只收 JPEG）
$script:jpeg = [Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9))
function Receive-NimbusScreenshot { return @{ Full = $script:jpeg; Thumb = (New-VirtualShot) } }

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-omni-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow
$oldHome = $env:NIMBUS_HOME
$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-omni-home-$PID"

$model = 'qwen3.8-omni-flash-realtime'
$official = 'https://{workspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1'

try {
    for ($i = 0; $i -lt 50; $i++) { try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 } }

    function New-TestConfig([string]$key = 'brain') {
        $c = Get-NimbusConfig
        $c.baseUrl = "http://127.0.0.1:$port/v1"; $c.apiKey = $key; $c.model = $model
        $c.hud = 'keep'; $c.instant = $false; $c.journal = $false; $c.root = $root
        return $c
    }
    function Invoke-Turn([string]$key, [scriptblock]$stop = { $false }) {
        $messages = @(@{ role = 'system'; content = 'You are Nimbus.' }, (New-NimbusUserMessage '[Current task] demo' @($script:jpeg)))
        Invoke-NimbusModelTurn -Config (New-TestConfig $key) -Messages $messages -Tools @(Get-NimbusToolSchema) -OnDelta { } -ShouldStop $stop
    }

    # ── 原问题复现 ──
    $signal = [System.Threading.SemaphoreSlim]::new(0)
    $old = [Nimbus.ChatLane]::Start("http://127.0.0.1:$port/v1/chat/completions", 'k', [Text.Encoding]::UTF8.GetBytes("{`"model`":`"$model`"}"), $signal)
    [void]$signal.Wait(5000)
    $e = $null; [void]$old.TryNext([ref]$e)
    Assert '复现原故障：实时模型走 HTTP 得到 Response stream ended early' ($e[0] -eq 'error' -and $e[2] -eq 'Response stream ended early')

    # ── 路由 ──
    $route = (Get-NimbusRoutes @{ baseUrl = $official; workspaceId = 'ws-1'; model = $model; apiKey = 'k' })[0]
    Assert '模型框填实时模型 → 自动走业务空间 WebSocket' ($route.url -ceq "wss://ws-1.cn-beijing.maas.aliyuncs.com/api-ws/v1/realtime?model=$model")
    $route = (Get-NimbusRoutes @{ baseUrl = 'https://dashscope-intl.aliyuncs.com/compatible-mode/v1'; workspaceId = 'ws-1'; model = $model; apiKey = 'k' })[0]
    Assert '公共域名自动换成 qwen3.8 要求的业务空间域名' ($route.url.StartsWith('wss://ws-1.ap-southeast-1.maas.aliyuncs.com/'))
    $message = try { [void](Get-NimbusRoutes @{ baseUrl = 'https://proxy.example.com/v1'; model = $model; apiKey = 'k' }) } catch { "$_" }
    Assert '自定义代理地址不会收到 Key，并给出明确提示' ($message -match 'official Model Studio endpoint')
    $route = (Get-NimbusRoutes @{ baseUrl = $official; workspaceId = 'ws-1'; model = 'qwen3.8-flash'; apiKey = 'k' })[0]
    Assert 'Flash 模型仍走原来的 HTTP 接口' ($route.url -ceq 'https://ws-1.cn-beijing.maas.aliyuncs.com/compatible-mode/v1/chat/completions')
    Assert '实时模型不发送缓存标记' (-not (Test-NimbusExplicitCache @{ baseUrl = $official; model = $model }))

    # ── 图片限制 ──
    Assert '合格 JPEG 原样发送' ((ConvertTo-NimbusRealtimeImage $script:jpeg) -ceq $script:jpeg)
    Assert '超过 256KB 且无法重编码时丢弃，不发超限请求' ($null -eq (ConvertTo-NimbusRealtimeImage ('/9j/' + ('A' * 300000))))
    $sof = [byte[]](0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x08, 0x70, 0x0F, 0x00, 0x03, 0, 0, 0, 0)
    $size = Get-NimbusJpegSize $sof
    Assert '读出 JPEG 尺寸（3840×2160 需缩小）' ($size.Width -eq 3840 -and $size.Height -eq 2160)

    # ── 历史渲染 ──
    $text = ConvertTo-NimbusRealtimeInstructions @(
        @{ role = 'system'; content = 'SYS' }, @{ role = 'user'; content = 'TASK tree' },
        @{ role = 'assistant'; content = ''; tool_calls = @(@{ id = 'c1'; function = @{ name = 'click'; arguments = '{"x":1}' } }) },
        @{ role = 'tool'; tool_call_id = 'c1'; content = 'Clicked' }, @{ role = 'user'; content = 'NEWEST' })
    Assert '系统提示、任务、动作与结果、最新观察全部写入会话' ($text.StartsWith('SYS') -and $text.Contains('TASK tree') -and $text.Contains('[You called] click {"x":1}') -and $text.Contains('[Result of click] Clicked') -and $text.Contains("[Latest input]`nNEWEST"))

    # ── 完整任务 ──
    [Nimbus.Router]::Reset(); [Nimbus.RealtimePool]::Reset()
    Remove-Item -LiteralPath $log -ErrorAction Ignore
    $state = New-NimbusState
    $config = New-TestConfig
    Add-NimbusEvent $state 'user' @{ text = 'Open Notepad and type a greeting' }
    Invoke-NimbusAgent -Task 'Open Notepad and type a greeting' -State $state -Config $config
    $done = @($state.Events | Where-Object { $_.type -eq 'done' })[-1]
    $tools = @($state.Events | Where-Object { $_.type -eq 'tool' } | ForEach-Object { $_.name })
    $usage = @($state.Events | Where-Object { $_.type -eq 'usage' })
    Assert '单独运行实时模型：任务成功' ($done.success -and $done.summary -ceq 'Typed the greeting in Notepad')
    Assert '两个动作按顺序执行' (($tools -join ',') -ceq 'open_app,type_text')
    Assert '零错误事件' (-not ($state.Events | Where-Object { $_.type -eq 'error' }))
    Assert '两步完成，用量来自实时接口' ($usage.Count -eq 2 -and $usage[0].prompt -eq 1800 -and $done.tokens -eq 3720)
    Assert "第二步复用预热连接（建会话 $($usage[1].connectMs) ms）" ($usage[1].reused -and $usage[1].connectMs -ge 0)
    Assert '单独运行时不再开同模型副驾链路' (-not $state.Omni)

    $sent = @(Get-Content $log -Encoding utf8 | ForEach-Object { $_ | ConvertFrom-Json })
    $events = @($sent | Where-Object { $_.realtime } | ForEach-Object { $_.event })
    Assert '全程只用 WebSocket，没有任何 chat/completions 请求' (-not ($sent | Where-Object { $_.body }))
    Assert '事件顺序符合协议' (($events[0..4] -join ',') -ceq 'session.update,input_audio_buffer.append,input_image_buffer.append,input_audio_buffer.commit,response.create')
    $session = ($sent | Where-Object { $_.event -eq 'session.update' })[0].session
    Assert '文本输出、手动模式、带全部工具、含任务与控件树' ($session.modalities[0] -eq 'text' -and $null -eq $session.turn_detection -and 'task_done' -in $session.tools.function.name -and 'omni_execute' -notin $session.tools.function.name -and $session.instructions.Contains('Open Notepad') -and $session.instructions.Contains('Virtual window'))

    # ── 日志时间间隔 ──
    $run = Get-NimbusExecutionLog $state $config
    $timeline = @($run.timeline)
    Assert '每条记录都有毫秒级间隔' (-not ($timeline | Where-Object { $null -eq $_.gapMs -or $null -eq $_.taskMs -or $_.gapMs -lt 0 }))
    $timing = @($timeline | Where-Object { $_.type -eq 'timing' })
    Assert "每一步有分段计时（步间隔 $($timing[1].stepGapMs) ms = 动作 $($timing[1].actMs) + 稳定 $($timing[1].settleMs) + 观察 $($timing[1].observeMs)）" ($timing.Count -eq 2 -and $timing[1].stepGapMs -ge $timing[1].settleMs)
    Assert '汇总含平均与最大步间隔' ($run.summary.avgStepGapMs -eq $timing[1].stepGapMs -and $run.summary.maxStepGapMs -eq $timing[1].stepGapMs)
    $gaps = for ($i = 1; $i -lt $timeline.Count; $i++) { if ($timeline[$i].type -ne 'user') { $timeline[$i].gapMs - ($timeline[$i].at - $timeline[$i - 1].at - [long]$timeline[$i - 1].durationMs) } }
    Assert '记录间隔与时间戳逐条吻合（毫秒）' (-not ($gaps | Where-Object { $_ -ne 0 }))
    if ($Export) { ConvertTo-Json -InputObject $run -Depth 8 | Set-Content -LiteralPath $Export -Encoding utf8 }

    # ── 故障处理 ──
    $message = try { [void](Invoke-Turn 'rtfail') } catch { "$_" }
    Assert "Key 无效给出 401 提示" ($message -match 'Invalid API Key.*HTTP 401')
    $message = try { [void](Invoke-Turn 'rterror') } catch { "$_" }
    Assert '服务端 error 事件原文可见' ($message -match 'Request rejected.*Invalid value: session.tools')
    $reply = Invoke-Turn 'rtclose429'
    Assert '限流关闭后自动退避重试成功' ($reply.toolCalls.Count -eq 2)

    [Nimbus.RealtimePool]::Reset()
    $url = "ws://127.0.0.1:$port/api-ws/v1/realtime?model=$model"
    [Nimbus.RealtimePool]::Prepare($url, 'idleclose')
    Start-Sleep -Milliseconds 900
    $reply = Invoke-Turn 'idleclose'
    Assert '预热连接被服务端关闭时自动换新连接' ($reply.toolCalls.Count -eq 2 -and -not $reply.reused)

    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $message = try { [void](Invoke-Turn 'rtslow' { $watch.ElapsedMilliseconds -ge 200 }) } catch { "$_" }
    Assert "等待回复时可立即停止（$($watch.ElapsedMilliseconds) ms）" ($message -match 'NIMBUS_STOP' -and $watch.ElapsedMilliseconds -lt 900)
}
finally {
    [Nimbus.RealtimePool]::Reset()
    $env:NIMBUS_HOME = $oldHome
    if ($server -and -not $server.HasExited) { $server.Kill() }
    Remove-Item -LiteralPath $log -ErrorAction Ignore
}
Write-Host "Omni: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
