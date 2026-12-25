#Requires -Version 7.0
# 端到端自证：真实的 src/Realtime.ps1 与本地服务，对接按官方协议校验的模拟实时接口。
# 用法: pwsh -File proof/Test-Realtime.ps1 [-Export <结果.json>]
param([string]$Export)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
foreach ($file in 'Native', 'Model', 'Realtime', 'Live', 'Config', 'Desktop') { . (Join-Path $root "src/$file.ps1") }

$script:failed = 0
$script:passed = 0
$script:results = [System.Collections.Generic.List[object]]::new()
function Assert([string]$name, $condition) {
    $script:results.Add(@{ name = $name; ok = [bool]$condition })
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}
function Get-FreePort {
    $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $probe.Start(); $p = $probe.LocalEndpoint.Port; $probe.Stop(); return $p
}
function Wait-Until([scriptblock]$condition, [int]$ms = 4000) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $ms) { if (& $condition) { return $true }; Start-Sleep -Milliseconds 20 }
    return $false
}

$port = Get-FreePort
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-rt-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow
$app = $null
$oldHome = $env:NIMBUS_HOME
$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-rt-home-$PID"

try {
    for ($i = 0; $i -lt 50; $i++) { try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 } }
    $config = @{ baseUrl = "http://127.0.0.1:$port/v1"; apiKey = 'ok'; perception = $true; vision = $true; realtimeModel = 'qwen3.8-omni-flash-realtime'; workspaceId = ''; perceptionIntervalMs = 100 }

    Assert '官方地址推导出业务空间实时接口' ((Get-NimbusRealtimeUri @{ baseUrl = 'https://{workspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1'; workspaceId = 'ws-1'; realtimeModel = 'qwen3.8-omni-flash-realtime' }) -ceq 'wss://ws-1.cn-beijing.maas.aliyuncs.com/api-ws/v1/realtime?model=qwen3.8-omni-flash-realtime')
    Assert '自定义代理与缺业务空间时不推导（Key 不外发）' (-not (Get-NimbusRealtimeUri @{ baseUrl = 'https://proxy.example.com/v1'; realtimeModel = 'm' }) -and -not (Get-NimbusRealtimeUri @{ baseUrl = 'https://{workspaceId}.cn-beijing.maas.aliyuncs.com/v1'; realtimeModel = 'm' }))
    $off = foreach ($change in @{ perception = $false }, @{ vision = $false }, @{ apiKey = '' }) { $c = $config.Clone(); foreach ($k in $change.Keys) { $c[$k] = $change[$k] }; Start-NimbusPerception $c 't' }
    Assert '关闭感知 / 关闭视觉 / 无 Key 时退回单模型' (@($off | Where-Object { $_ }).Count -eq 0)

    $sizes = { param($w, $q) 'x' * [int]($w * $w * 9 / 16 * $q / 400) }
    $data = Select-NimbusRealtimeJpeg 3840 2160 $sizes
    Assert '实时帧不超过 256KB 且优先保分辨率' ($data.Length -le 262000 -and $data.Length -eq (& $sizes 1920 50).Length)
    Assert '小屏不放大' ((Select-NimbusRealtimeJpeg 1280 720 { param($w, $q) "$w" }) -ceq '1280')
    Assert '无法压到限制内时放弃该帧' ($null -eq (Select-NimbusRealtimeJpeg 3840 2160 { param($w, $q) 'x' * 300000 }))
    Assert '最高分辨率档位（闪电档除外）' ((Get-NimbusVideoProfile 'low' $true).Width -eq 3840 -and (Get-NimbusVideoProfile 'none' $true).Width -eq 1600 -and (Get-NimbusVideoProfile 'low').Width -eq 2560)
    Assert '送帧节奏：动作后立即、变化时约 2 fps、静止不送' ((Test-NimbusRealtimeDue $true 0 0) -and (Test-NimbusRealtimeDue $false 500 0.01) -and -not (Test-NimbusRealtimeDue $false 100 0.5) -and -not (Test-NimbusRealtimeDue $false 5000 0))

    # 真实的 Get-NimbusRealtimeFrame：只把 GDI+ 换成替身，验证缩放缓存与位图释放
    $script:disposed = 0; $script:resized = 0
    function New-FakeBitmap([int]$w, [int]$h) { $b = [pscustomobject]@{ Width = $w; Height = $h }; $b | Add-Member -MemberType ScriptMethod -Name Dispose -Value { $script:disposed++ } -PassThru }
    function Get-NimbusScreenBitmap { New-FakeBitmap 3840 2160 }
    function Resize-NimbusBitmap($source, [int]$maxWidth) { $script:resized++; New-FakeBitmap $maxWidth ([int]($maxWidth * 9 / 16)) }
    function ConvertTo-JpegBase64($bitmap, [int]$quality) { 'x' * [int]($bitmap.Width * $bitmap.Width * 9 / 16 * $quality / 400) }
    $data = Get-NimbusRealtimeFrame
    Assert '取帧：同一宽度只缩放一次，位图全部释放' ($data.Length -eq 259200 -and $script:resized -eq 1 -and $script:disposed -eq 2)

    $jpeg = [Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9))
    $link = Start-NimbusPerception $config '打开记事本'
    $link.PushFrame($jpeg)
    Assert '实时感知返回结论' (Wait-Until { $link.Latest })
    Assert '结论内容与耗时' ($link.Latest.Text -match '^state=ready' -and $link.Latest.LatencyMs -ge 0)
    $events = @(Get-Content $log -Encoding utf8 | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object realtime)
    $order = @($events.event)
    Assert '协议顺序：配置 → 音频 → 图像 → 提交 → 请求回复' (($order -join ',') -ceq 'session.update,input_audio_buffer.append,input_image_buffer.append,input_audio_buffer.commit,response.create')
    Assert '手动模式、仅文本输出、模型参数正确' ($null -eq $events[0].session.turn_detection -and ($events[0].session.modalities -join '') -ceq 'text' -and $events[0].path -match 'model=qwen3\.8-omni-flash-realtime')

    $link.Bump()
    Assert '动作后旧结论立即作废' (-not $link.Latest -and $link.NeedsFrame)
    $link.PushFrame($jpeg)
    Assert '新画面产生新结论' (Wait-Until { $link.Latest })
    Assert '拼入观察的文字带时效与免责' ((Get-NimbusPerceptionNote $link) -match '\[Omni live view\].*trust the screenshot.*state=ready')
    $before = $link.FramesSent
    $link.PushFrame('x' * 262145)
    Start-Sleep -Milliseconds 300
    Assert '超限帧被拒绝' ($link.FramesSent -eq $before)
    $link.Dispose()

    $c = $config.Clone(); $c.perceptionIntervalMs = 600
    Remove-Item $log -ErrorAction Ignore
    $link = Start-NimbusPerception $c 't'
    foreach ($i in 1..30) { $link.PushFrame($jpeg); Start-Sleep -Milliseconds 50 }
    Start-Sleep -Milliseconds 700
    $creates = @(Get-Content $log -Encoding utf8 | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object event -eq 'response.create')
    Assert "限频：30 帧只发起 $($creates.Count) 次请求" ($creates.Count -ge 2 -and $creates.Count -le 4)
    Assert '每次请求最多带最新 2 帧' (-not ($creates | Where-Object { $_.images -gt 2 }))
    $link.Dispose()

    $c = $config.Clone(); $c.apiKey = 'rtslow'
    $link = Start-NimbusPerception $c 't'
    $link.PushFrame($jpeg)
    Start-Sleep -Milliseconds 200
    $reads = @(foreach ($i in 1..20) { (Measure-Command { [void](Get-NimbusPerceptionNote $link) }).TotalMilliseconds })
    $median = ($reads | Sort-Object)[10]
    Assert "慢模型不阻塞主循环（读取中位数 $([Math]::Round($median, 2)) ms）" ($median -lt 20 -and -not (Get-NimbusPerceptionNote $link))
    $link.Dispose()

    $c = $config.Clone(); $c.apiKey = 'rtfail'
    $link = Start-NimbusPerception $c 't'
    foreach ($i in 1..3) { $link.PushFrame($jpeg); Start-Sleep -Milliseconds 800 }
    Assert '鉴权失败：3 次后放弃，不抛异常' ((Wait-Until { $link.Dead } 5000) -and -not $link.Latest -and $link.Error)

    # ── 真实的画面线程循环驱动真实链路（只有取屏换成虚拟实现）──
    $live = New-NimbusLive
    $link = Start-NimbusPerception $config 't'
    $live.Active = $true; $live.Realtime = $link
    $script:loops = 0; $script:frameCalls = 0
    function Get-NimbusFrame {
        $script:loops++
        if ($script:loops -eq 4) { $link.Bump() }
        if ($script:loops -ge 12) { $live.Quit = $true }
        return , [byte[]]::new(64)
    }
    function Get-NimbusRealtimeFrame { $script:frameCalls++; return $jpeg }
    Invoke-NimbusLiveLoop $live
    Assert "画面线程：静止画面只在开始与动作后各送一帧（实际 $($script:frameCalls)）" ($script:frameCalls -eq 2)
    Assert '画面线程送出的帧得到结论' (Wait-Until { $link.Latest })
    $live = New-NimbusLive
    $live.Active = $true; $live.Paused = $true; $live.Realtime = $link
    # 有人正在看预览（仍会截屏），但暂停期间一帧都不能发给模型
    $live.ViewedAt = [DateTime]::UtcNow
    function Get-NimbusScreenshot { return @{ Full = 'QUJD'; Thumb = 'QUJD' } }
    $script:loops = 8; $script:frameCalls = 0
    function Get-NimbusFrame { $script:loops++; if ($script:loops -ge 12) { $live.Quit = $true }; return , [byte[]]::new(64) }
    $link.Bump()
    Invoke-NimbusLiveLoop $live
    Assert '等待确认（暂停）时可预览但不上传任何画面' ($script:frameCalls -eq 0)
    $link.Dispose()

    # ── full 模式：视频流 + Function Calling 验证与委托 ──
    Remove-Item $log -ErrorAction Ignore
    $c = $config.Clone(); $c.omniMode = 'full'
    $link = Start-NimbusPerception $c 'open notepad'
    Assert 'full 模式建立视频流链路' ($link.Stream -and (Get-NimbusOmniMode $c) -eq 'full' -and (Get-NimbusOmniMode $config) -eq 'observe')
    foreach ($i in 1..3) { $link.PushFrame($jpeg); Start-Sleep -Milliseconds 150 }
    Assert '视频帧在提问前已实时推送到服务端' (Wait-Until { $link.FramesSent -ge 3 })
    $verdict = ConvertFrom-NimbusOmniVerdict (Wait-NimbusOmniJob (Start-NimbusOmniVerify $link 't' 'click OK') 4000 $null)
    Assert 'report_screen 函数调用返回结构化结论' ($verdict.state -eq 'ready' -and $verdict.outcome -eq 'succeeded' -and $verdict.note)
    $events = @(Get-Content $log -Encoding utf8 | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object realtime)
    Assert '流式追加先于提交与请求，终结调用已应答' ([array]::IndexOf(@($events.event), 'input_image_buffer.append') -lt [array]::IndexOf(@($events.event), 'response.create') -and 'conversation.item.create' -in $events.event)
    $job = $link.Ask((Get-NimbusOmniExecutePrompt $link 'send hello' 'visible'), (Get-NimbusOmniActionTools))
    $r1 = Wait-NimbusOmniJob $job 4000 $null
    Assert '委托执行：Omni 返回可执行的函数调用' ($r1.Calls.Count -eq 1 -and $r1.Calls[0][1] -eq 'click')
    $r2 = Wait-NimbusOmniJob ($link.Continue([string[]]@($r1.Calls[0][0]), [string[]]@('Clicked'))) 4000 $null
    Assert '回传结果后继续下一步' ($r2.Calls[0][1] -eq 'type_text')
    $link.Dispose()
    $c.apiKey = 'rtfail'
    $link = Start-NimbusPerception $c 't'
    $job = $link.Ask('x', (Get-NimbusOmniVerifyTools))
    Assert 'full 模式鉴权失败：请求结束且无结论，不卡住主循环' ((Wait-Until { $job.Done } 8000) -and -not (Wait-NimbusOmniJob $job 100 $null))
    $link.Dispose()

    $job = [Nimbus.VoiceJob]::Start((Get-NimbusRealtimeUri $config), 'ok', [byte[]]::new(32000))
    Assert '语音转写' ((Wait-Until { $job.Done }) -and $job.Text -ceq '打开记事本' -and -not $job.Error)

    # ── 真实本地服务（Start-NimbusServer）的 HTTP 接口 ──
    $appPort = Get-FreePort
    $token = 'testtoken'
    $boot = "`$ErrorActionPreference='Stop'; foreach (`$f in 'Native','Desktop','Tools','Skills','Model','Realtime','Live','Agent','Config','Server') { . (Join-Path '$root' `"src/`$f.ps1`") }; Start-NimbusServer -Root '$root' -Port $appPort -Token '$token'"
    $app = Start-Process (Get-Process -Id $PID).Path -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($boot))) -PassThru -NoNewWindow
    $api = "http://localhost:$appPort"
    $headers = @{ 'X-Nimbus-Token' = $token }
    Assert '本地服务启动' (Wait-Until { try { [void](Invoke-RestMethod "$api/api/config" -Headers $headers); $true } catch { $false } } 20000)
    [void](Invoke-RestMethod "$api/api/config" -Method Post -Headers $headers -ContentType 'application/json' -Body (@{ apiKey = 'ok'; baseUrl = "http://127.0.0.1:$port/v1"; perception = $false; hires = $false; realtimeModel = 'qwen3.8-omni-flash-realtime' } | ConvertTo-Json))
    $saved = Invoke-RestMethod "$api/api/config" -Headers $headers
    Assert '新设置项可保存并读回，Key 不外泄' ($saved.perception -eq $false -and $saved.hires -eq $false -and $saved.hasKey -and -not $saved.apiKey)
    $body = @{ audio = [Convert]::ToBase64String([byte[]]::new(32000)) } | ConvertTo-Json
    [void](Invoke-RestMethod "$api/api/voice" -Method Post -Headers $headers -ContentType 'application/json' -Body $body)
    $voice = $null
    [void](Wait-Until { $script:voice = Invoke-RestMethod "$api/api/voice" -Headers $headers; $script:voice.done } 8000)
    Assert '语音接口端到端返回文字' ($script:voice.text -ceq '打开记事本')
    $code = (Invoke-WebRequest "$api/api/voice" -SkipHttpErrorCheck).StatusCode
    Assert '无令牌访问语音接口被拒绝' ($code -eq 401)
    $page = (Invoke-WebRequest "$api/").Content
    Assert '界面含语音按钮与双模型开关' ($page -match 'id="mic"' -and $page -match 'name="perception"')

    if ($Export) { ConvertTo-Json -InputObject @($script:results) | Set-Content -LiteralPath $Export -Encoding utf8NoBOM }
}
catch { Assert "测试中途异常: $($_.Exception.Message) @ $($_.InvocationInfo.ScriptLineNumber) 行" $false }
finally {
    if ($app -and -not $app.HasExited) { $app.Kill($true) }
    if (-not $server.HasExited) { $server.Kill() }
    Remove-Item $log -ErrorAction Ignore
    Remove-Item $env:NIMBUS_HOME -Recurse -Force -ErrorAction Ignore
    $env:NIMBUS_HOME = $oldHome
}
Write-Host "Realtime: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
