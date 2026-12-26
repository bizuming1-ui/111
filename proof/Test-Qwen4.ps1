#Requires -Version 7.0
# Qwen4 接入、图片帧上限、路由、预缓存、边思考边执行的自证。真实代码 + 本地模拟服务，不访问网络。
# 用法: pwsh -File proof/Test-Qwen4.ps1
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

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-qwen4-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_local.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow
$oldHome = $env:NIMBUS_HOME
$oldKey = $env:DASHSCOPE_API_KEY
$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-qwen4-home-$PID"
$env:DASHSCOPE_API_KEY = 'sk-cloud-key-must-not-leak'
function Read-Log { if (Test-Path $log) { @(Get-Content $log | ForEach-Object { $_ | ConvertFrom-Json -Depth 30 }) } else { @() } }

try {
    for ($i = 0; $i -lt 50; $i++) { try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 } }

    function New-TestConfig {
        $c = Get-NimbusConfig
        $c.baseUrl = "http://127.0.0.1:$port/v1"; $c.model = 'qwen4-35b-a3b'
        $c.hud = 'keep'; $c.instant = $false; $c.journal = $false; $c.root = $root; $c.approval = 'auto'
        return $c
    }

    # ── 图片帧上限（原 1009 错误）──
    $bytes = [byte[]]::new(196400); [Random]::new(7).NextBytes($bytes)
    $frame = [Convert]::ToBase64String($bytes)
    $message = @{ type = 'input_image_buffer.append'; image = $frame }
    $plain = [System.Text.Json.JsonSerializer]::SerializeToUtf8Bytes[object]($message).Length
    $sent = [Nimbus.RealtimePool]::Encode($message).Length
    Assert "默认编码器会超过 256KB（$plain）" ($frame.Length -le 262000 -and $plain -gt 262144)
    Assert "修复后图片帧在 256KB 内（$sent）" ($sent -le 262144)

    $tree = "[1] Text `"$('聊天记录' * 40)`" @(1,1)`n" * 600
    $chat = @(@{ role = 'system'; content = 'S' })
    foreach ($i in 1..30) { $chat += @{ role = 'tool'; tool_call_id = "t$i"; content = ('历史' * 3000) } }
    $chat += @{ role = 'user'; content = "[Current observation]`n$tree" }
    $body = [Text.Encoding]::UTF8.GetString((New-NimbusRealtimeBody (New-TestConfig) $chat (Get-NimbusToolSchema))) | ConvertFrom-Json -Depth 30
    $size = [Nimbus.RealtimePool]::Encode(@{ type = 'session.update'; session = @{ instructions = $body.session.instructions } }).Length
    Assert "中文长历史的 session.update 在 256KB 内（$size）" ($size -le 262144)

    # ── Qwen4 请求格式 ──
    Assert '均衡档：Qwen4 用 high，Qwen3.8 仍用 medium' ((ConvertTo-NimbusReasoningEffort 'high' 'qwen4-35b-a3b') -eq 'high' -and (ConvertTo-NimbusReasoningEffort 'high' 'qwen3.8-flash') -eq 'medium')
    Assert '本机 + Qwen4 判为自建服务；百炼地址不变' ((Get-NimbusEngine 'http://localhost:8000/v1' 'Qwen/Qwen4-35B-A3B') -eq 'local' -and (Get-NimbusEngine 'https://x.aliyuncs.com/v1' 'qwen4-35b-a3b') -eq 'bailian' -and (Get-NimbusEngine 'http://127.0.0.1:1/v1' 'qwen3.8-flash') -eq 'bailian')
    $c = New-TestConfig; $c.effort = 'none'
    $marked = @(@{ role = 'system'; content = @(@{ type = 'text'; text = 'S'; cache_control = @{ type = 'ephemeral' } }) })
    $b = [Text.Encoding]::UTF8.GetString((New-NimbusRequestBody $c $marked @())) | ConvertFrom-Json -Depth 30
    Assert '自建服务：思考开关走 chat_template_kwargs，不带百炼专有字段' ($b.chat_template_kwargs.enable_thinking -eq $false -and $null -eq $b.enable_thinking -and $null -eq $b.vl_high_resolution_images -and $null -eq $b.messages[0].content[0].cache_control)
    Assert '原消息的缓存标记保留给百炼路由' ($null -ne $marked[0].content[0].cache_control)

    # ── 统一模态与 Key 隔离 ──
    $c = New-TestConfig
    Assert 'Qwen4 不再开 Omni 副驾；关闭开关后恢复' ((Test-NimbusUnifiedModel $c) -and $null -eq (Start-NimbusPerception $c 'x'))
    Assert '自建服务收不到百炼 Key' ((Get-NimbusRoutes $c)[0].key -eq 'EMPTY')

    # ── 路由 ──
    [Nimbus.Router]::Reset()
    $c = New-TestConfig; $c.routes = @(@{ baseUrl = 'https://backup.example.com/v1'; key = 'k2'; model = 'other' })
    $first = (Get-NimbusRoutes $c)[0]
    [Nimbus.Router]::Report($first.id, 900, 120)
    Assert '测过的主路由不会被从未测过的备用路由插队' ((Get-NimbusRoutes $c)[0].id -ceq $first.id)
    [Nimbus.Router]::Fail($first.id, 403)
    Assert '403 冷却后切到备用路由' ((Get-NimbusRoutes $c)[0].model -eq 'other')
    [Nimbus.Router]::Reset()

    # ── 免费额度提示 ──
    $c = New-TestConfig; $c.engine = 'local'; $c.keySource = 'saved'; $c.apiKey = 'quota'; $c.race = 1
    $err = try { [void](Invoke-NimbusModelTurn -Config $c -Messages @(@{ role = 'user'; content = 'x' }) -OnDelta { } -ShouldStop { $false }); '' } catch { "$_" }
    Assert '免费额度用完给出可操作的提示' ($err -match 'Free quota .* used up' -and $err -match 'HTTP 403')
    [Nimbus.Router]::Reset()

    # ── 真实 Agent 主循环：无 id 工具调用、reasoning 字段、边思考边执行、前缀对齐 ──
    Remove-Item $log -ErrorAction Ignore
    $script:templates = [System.Collections.Generic.List[string]]::new()
    $real = ${function:New-NimbusPrewarmTemplate}
    function New-NimbusPrewarmTemplate($Config, $Chat, $Tools) { $t = & $real $Config $Chat $Tools; if ($t) { $script:templates.Add($t) }; return $t }
    $state = New-NimbusState
    $state.Running = $true
    $c = New-TestConfig; $c.interleave = $true; $c.effort = 'low'; $c.race = 1
    Invoke-NimbusAgent -Task 'demo' -State $state -Config $c
    $events = @($state.Events)
    $requests = @(Read-Log | Where-Object { $_.body.stream })
    Assert '任务完成（无 id 的工具调用被执行）' (@($events | Where-Object { $_.type -eq 'done' -and $_.success }).Count -eq 1)
    Assert 'vLLM 的 reasoning 字段显示为思考内容' (@($events | Where-Object { $_.type -eq 'thinking' }).Count -ge 1)
    $tools = @($events | Where-Object { $_.type -eq 'tool' } | ForEach-Object { $_.label })
    Assert "思考中先按 down，再执行工具调用 tab（$($tools -join ', ')）" ($tools[0] -eq 'Press down' -and $tools[1] -eq 'Press tab')
    Assert '思考中的危险按键被忽略' (-not ($tools -match 'delete'))
    Assert '下一步请求说明了已执行的动作' (($requests[1].body.messages | ConvertTo-Json -Depth 20) -match 'Executed while you were thinking')
    Assert '没有建立 Omni 链路' ($null -eq $state.Omni)
    $template = $script:templates[0] | ConvertFrom-Json -Depth 30
    $n = $template.messages.Count - 1
    $same = $true
    for ($i = 0; $i -lt $n; $i++) {
        if (($template.messages[$i] | ConvertTo-Json -Depth 20 -Compress) -cne ($requests[1].body.messages[$i] | ConvertTo-Json -Depth 20 -Compress)) { $same = $false }
    }
    Assert "预缓存前缀与下一步真实请求逐字节一致（$n 条消息）" ($n -ge 2 -and $same)
    Assert '预缓存请求只生成 1 个 token' ($template.max_tokens -eq 1 -and $template.stream -eq $false)

    # ── 预缓存通道 ──
    Remove-Item $log -ErrorAction Ignore
    $warm = [Nimbus.VisualPrewarm]::new("http://127.0.0.1:$port/v1/chat/completions", 'EMPTY')
    Assert '没有模板时不发送' (-not $warm.Offer('AAAA'))
    $warm.SetTemplate($script:templates[0])
    $a = $warm.Offer('AAAA'); Start-Sleep -Milliseconds 150
    $dup = $warm.Offer('AAAA')
    $b2 = $warm.Offer('BBBB')
    Start-Sleep -Milliseconds 800
    Assert '新画面发送，重复画面丢弃' ($a -and $b2 -and -not $dup -and $warm.Completed -eq 2)
    Assert '画面写入请求体' (@(Read-Log)[0].body.messages[-1].content[1].image_url.url -eq 'data:image/jpeg;base64,AAAA')

    # ── 画面线程 → 预缓存 ──
    $live = New-NimbusLive; $live.Active = $true; $live.Prewarm = $warm
    $warm.SetTemplate($script:templates[0])
    $shell = [powershell]::Create()
    [void]$shell.AddScript({
            param($root, $live)
            . (Join-Path $root 'src/Live.ps1')
            function Get-NimbusFrame { return , [byte[]]::new(64) }
            function Get-NimbusScreenshot { return @{ Full = 'Q0NDQw=='; Thumb = 'x' } }
            Invoke-NimbusLiveLoop $live
        }).AddArgument($root).AddArgument($live)
    $handle = $shell.BeginInvoke()
    Start-Sleep -Milliseconds 1500
    $live.Quit = $true
    [void]$shell.EndInvoke($handle); $shell.Dispose()
    Assert '画面线程把观察同款截图送去预缓存' (@(Read-Log | Where-Object { $_.body.messages[-1].content[1].image_url.url -match 'Q0NDQw==' }).Count -eq 1)
    $warm.Dispose()

    # ── 设置持久化 ──
    Save-NimbusConfig ([pscustomobject]@{ engine = 'local'; prewarm = 'off'; unified = $false; interleave = $true })
    $saved = Get-NimbusConfig
    Assert '新设置项可保存与读回' ($saved.engine -eq 'local' -and $saved.prewarm -eq 'off' -and $saved.unified -eq $false -and $saved.interleave -eq $true)
}
finally {
    if (-not $server.HasExited) { $server.Kill() }
    $env:NIMBUS_HOME = $oldHome
    $env:DASHSCOPE_API_KEY = $oldKey
    Remove-Item $log -ErrorAction Ignore
}

Write-Host "Qwen4: $($script:passed) passed, $($script:failed) failed"
exit $(if ($script:failed) { 1 } else { 0 })
