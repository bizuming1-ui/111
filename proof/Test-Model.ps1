#Requires -Version 7.0
# 端到端自证：真实的 src/Model.ps1 对接本地模拟服务端。用法: pwsh -File proof/Test-Model.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
. (Join-Path $root 'src/Model.ps1')

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-mock-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow
try {
    for ($i = 0; $i -lt 50; $i++) {
        try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 }
    }
    $base = @{ baseUrl = "http://127.0.0.1:$port/v1"; model = 'qwen3.8-flash'; effort = 'low'; apiKey = 'ok'; race = 1; hedgeMs = 300; workspaceId = '' }
    function Invoke-Turn([hashtable]$override = @{}, [scriptblock]$onTool, [scriptblock]$stop = { $false }) {
        $config = $base.Clone()
        foreach ($k in $override.Keys) { $config[$k] = $override[$k] }
        $messages = @(@{ role = 'system'; content = 's' }, (New-NimbusUserMessage 'u' @('QUJD')))
        $args = @{ Config = $config; Messages = $messages; Tools = @(@{ type = 'function'; function = @{ name = 'click'; parameters = @{ type = 'object'; properties = @{}; required = @() } } }); OnDelta = { }; ShouldStop = $stop }
        if ($onTool) { $args.OnToolCall = $onTool }
        Invoke-NimbusModelTurn @args
    }

    $r = Invoke-Turn
    Assert '流式文字与思考完整' ($r.content -ceq '好的' -and $r.reasoning -ceq '想一下。')
    Assert '三个并行工具调用且保持顺序' (($r.toolCalls.id -join ',') -ceq 'call_a,call_b,call_c')
    $typed = (ConvertFrom-NimbusJson $r.toolCalls[1].function.arguments).text
    Assert '带括号引号与日期的参数逐字保真' ($typed -ceq 'a}"{\b 2026-01-05T10:00:00Z 中文')
    Assert '空参数归一为 {}' ($r.toolCalls[2].function.arguments -ceq '{}')
    Assert '用量与缓存命中' ($r.usage.total_tokens -eq 1234 -and $r.usage.cached_tokens -eq 1000 -and $r.finish -eq 'tool_calls')

    $sent = (Get-Content $log -Encoding utf8 | Select-Object -Last 1 | ConvertFrom-Json)
    Assert '请求使用 Qwen3.8-Flash 模型与并行工具' ($sent.body.model -ceq 'qwen3.8-flash' -and $sent.body.parallel_tool_calls -and $sent.path -eq '/v1/chat/completions')
    Assert '思考参数正确' ($sent.body.enable_thinking -and $sent.body.reasoning_effort -eq 'low')
    Assert '图片按 data URL 发送' ($sent.body.messages[1].content[1].image_url.url -ceq 'data:image/jpeg;base64,QUJD')
    [void](Invoke-Turn @{ effort = 'none' })
    $sent = (Get-Content $log -Encoding utf8 | Select-Object -Last 1 | ConvertFrom-Json)
    Assert '闪电档关闭思考' (-not $sent.body.enable_thinking -and $null -eq $sent.body.reasoning_effort)
    Assert '开启高分辨率图像' ($sent.body.vl_high_resolution_images -eq $true)
    $efforts = foreach ($e in 'high', 'max') { [void](Invoke-Turn @{ effort = $e }); (Get-Content $log -Encoding utf8 | Select-Object -Last 1 | ConvertFrom-Json).body }
    Assert '均衡/深度档映射为 medium/xhigh，且保留历史思考、不带 thinking_budget' ($efforts[0].reasoning_effort -ceq 'medium' -and $efforts[1].reasoning_effort -ceq 'xhigh' -and $efforts[0].preserve_thinking -and $null -eq $efforts[0].thinking_budget)
    $png = New-NimbusUserMessage 'z' @('iVBORw0KGgo=')
    Assert 'PNG 放大图按 image/png 发送' ($png.content[1].image_url.url.StartsWith('data:image/png;'))

    $script:firstToolAt = $null
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    [void](Invoke-Turn @{ apiKey = 'eager' } { param($c) if (-not $script:firstToolAt) { $script:firstToolAt = $watch.ElapsedMilliseconds } })
    $total = $watch.ElapsedMilliseconds
    Assert "流式抢跑：首个动作 $($script:firstToolAt) ms，整段回复 $total ms" ($total - $script:firstToolAt -ge 700)

    $r = Invoke-Turn @{ apiKey = 'bad'; extraKeys = @('ok') }
    Assert '401 自动切换备用 Key' ($r.toolCalls.Count -eq 3)
    $r = Invoke-Turn @{ apiKey = 'r429' }
    Assert '429 退避重试' ($r.toolCalls.Count -eq 3)
    $message = ''; try { [void](Invoke-Turn @{ apiKey = 'bad' }) } catch { $message = "$_" }
    Assert '单个无效 Key 给出可读错误' ($message -match 'Invalid API Key.*HTTP 401')
    $message = ''; try { [void](Invoke-Turn @{ apiKey = 'r400' }) } catch { $message = "$_" }
    Assert '400 不重试直接报错' ($message -match 'HTTP 400.*invalid parameter')

    $r = Invoke-Turn @{ apiKey = 'cut' }
    Assert '中途断流：保留已完整的动作且不重发' ($r.finish -eq 'interrupted' -and $r.toolCalls.Count -eq 2)
    $r = Invoke-Turn @{ apiKey = 'length' }
    Assert '长度截断：残缺命令绝不执行' ($r.finish -eq 'length' -and 'call_c' -notin $r.toolCalls.id)

    $watch.Restart()
    $r = Invoke-Turn @{ apiKey = 'slow'; extraKeys = @('ok'); race = 2 }
    Assert "竞速：慢路被快路超越（$($watch.ElapsedMilliseconds) ms < 3000）" ($watch.ElapsedMilliseconds -lt 2500 -and $r.lanes -eq 2)

    $watch.Restart(); $message = ''
    try { [void](Invoke-Turn @{ apiKey = 'slow' } $null { $watch.ElapsedMilliseconds -gt 300 }) } catch { $message = "$_" }
    Assert "停止可立即打断（$($watch.ElapsedMilliseconds) ms）" ($message -match 'NIMBUS_STOP' -and $watch.ElapsedMilliseconds -lt 1500)

    $marked = @(@{ role = 'system'; content = @(@{ type = 'text'; text = 's'; cache_control = @{ type = 'ephemeral' } }) }, @{ role = 'user'; content = 'u' })
    $r = Invoke-NimbusModelTurn -Config ($base + @{} ) -Messages $marked -OnDelta { } -ShouldStop { $false }
    Assert '用量含输入、输出与缓存创建' ($r.usage.prompt_tokens -eq 1180 -and $r.usage.completion_tokens -eq 54 -and $r.usage.cache_creation_input_tokens -eq 64)
    $config = $base.Clone(); $config.apiKey = 'nocache'
    $r = Invoke-NimbusModelTurn -Config $config -Messages $marked -OnDelta { } -ShouldStop { $false }
    Assert '服务端拒绝缓存标记时还原格式后重发' ($r.toolCalls.Count -eq 3 -and $marked[0].content -is [string] -and $marked[0].content -ceq 's')
    $lane = [Nimbus.ChatLane]::Start("http://127.0.0.1:$port/v1/chat/completions", 'ok', [Text.Encoding]::UTF8.GetBytes('{"messages":[]}'), [System.Threading.SemaphoreSlim]::new(0))
    Start-Sleep -Milliseconds 600
    $e = $null; $kinds = @(); while ($lane.TryNext([ref]$e)) { $kinds += $e[0] }
    Assert '积压事件按原顺序取出、同类文字合并' (($kinds -join ',') -match '^reasoning,text,tool_pending,tool,')
    Assert '显式缓存只对百炼官方域名默认开启' ((Test-NimbusExplicitCache @{ baseUrl = 'https://{workspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1' }) -and -not (Test-NimbusExplicitCache $base) -and -not (Test-NimbusExplicitCache @{ baseUrl = 'https://x.aliyuncs.com/v1'; explicitCache = $false }))

    $chat = [System.Collections.Generic.List[object]]::new()
    $chat.Add(@{ role = 'system'; content = 's' })
    foreach ($i in 1..4) { $m = New-NimbusUserMessage "步骤$i`n【当前观察】`n树$i" @('QQ=='); $m.observation = $true; $chat.Add($m) }
    $n = Limit-NimbusContext $chat
    Assert '旧截图分批裁剪，保留最新一张' ($n -eq 3 -and $chat[1].content -is [string] -and $chat[4].content.Count -eq 2)
    $wire = Get-NimbusWireMessages $chat
    Assert '本地标记不会发给接口' ($wire.Count -eq 5 -and @($wire | Where-Object { $_.ContainsKey('observation') }).Count -eq 0)
}
finally {
    if (-not $server.HasExited) { $server.Kill() }
    Remove-Item $log -ErrorAction Ignore
}
Write-Host "Model: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
