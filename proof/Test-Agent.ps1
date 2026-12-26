#Requires -Version 7.0
# 端到端自证：真实的 Agent 主循环 / 工具层 / 风险确认 / 配置迁移 / 模型客户端。
# 只有 Windows 桌面层（截图、无障碍树、鼠标键盘、窗口）换成虚拟实现，模型换成本地脚本服务端。
# 用法: pwsh -File proof/Test-Agent.ps1 [-Export <模拟器轨迹.json>]
param([string]$Export)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

# user32 在非 Windows 上不存在：提供同名替身类型，且不加载 Native.ps1
Add-Type -TypeDefinition @'
namespace Nimbus {
    public static class Native {
        public static short GetAsyncKeyState(int vk) { return 0; }
        public static int DiffCount(byte[] a, byte[] b, int t) { return 0; }
    }
}
'@
foreach ($file in 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }

$env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-test-$PID"
$env:DASHSCOPE_API_KEY = $null
$env:DASHSCOPE_WORKSPACE_ID = $null
$scenarios = Get-Content (Join-Path $PSScriptRoot 'scenarios.json') -Raw -Encoding utf8 | ConvertFrom-Json

# ── 虚拟桌面 ──
$script:acted = [System.Collections.Generic.List[string]]::new()
$script:treeIndex = 0
function New-VirtualShot([string]$title, [string]$detail) {
    $esc = { param($t) [System.Security.SecurityElement]::Escape($t) }
    $svg = "<svg xmlns='http://www.w3.org/2000/svg' width='560' height='315'><rect width='560' height='315' fill='#1f4e79'/><rect x='60' y='40' width='440' height='230' rx='8' fill='#f3f3f3'/><rect x='60' y='40' width='440' height='30' rx='8' fill='#dcdcdc'/><text x='74' y='60' font-size='13' font-family='sans-serif'>$(& $esc $title)</text><text x='80' y='100' font-size='12' font-family='sans-serif'>$(& $esc $detail)</text></svg>"
    return 'data:image/svg+xml;base64,' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($svg))
}
function Get-NimbusBounds { @{ X = 0; Y = 0; Width = 1920; Height = 1080 } }
function Get-NimbusUiTree {
    $trees = @($script:scenario.trees)
    $tree = $trees[[Math]::Min($script:treeIndex, $trees.Count - 1)]
    $script:treeIndex++
    $script:ElementMap = @{ 1 = @{ X = 960; Y = 540; Name = '目标' } }
    $script:lastTree = $tree
    return $tree
}
function Start-NimbusScreenshot { return $null }
function Receive-NimbusScreenshot {
    $lines = "$script:lastTree" -split "`n"
    return @{ Full = 'QUJD'; Thumb = (New-VirtualShot ($lines[0] -replace '^Active window: ', '') "$($lines[1])") }
}
function Get-NimbusScreenshot { return Receive-NimbusScreenshot }
function Get-NimbusTargetWindow { @{ Handle = 1; ProcessId = 1; Title = 'virtual' } }
function Get-NimbusProcessName { 'virtual' }
function Test-NimbusUserTakeover { $false }
function Test-NimbusElementStale { $false }
# 默认不模拟耗时；感知场景里在这段“界面稳定”时间内送一帧，并等实时结论返回
function Wait-NimbusUiSettled {
    $link = $script:state.Live.Realtime
    if (-not $script:perceive -or -not $link) { return }
    $link.PushFrame([Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9)))
    for ($i = 0; $i -lt 150 -and -not $link.Latest; $i++) { Start-Sleep -Milliseconds 20 }
}
function Set-NimbusTargetFocus {}
function Get-NimbusRealtimeFrame { [Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9)) }
function Set-NimbusWindowState {
    # 等待确认时，Agent 会先调整窗口：在这里扮演用户点“允许/拒绝”
    if ($script:state.Pending) { $script:state.Reply = @{ id = $script:state.Pending; approved = $script:approve; text = '' } }
}
function Invoke-NimbusTool([string]$name, $a, [hashtable]$config) {
    $script:acted.Add($name)
    Add-NimbusEvent $script:state 'sim_action' @{ name = $name; args = $a }
    switch ($name) {
        'open_app' { return "Launched $($a.target)" }
        'type_text' { return 'Typed' }
        'click' { return 'Clicked' }
        'wait_for' { return "'$($a.text)' appeared (120 ms)" }
        'run_powershell' { return "Count Name`n----- ----`n   31 .jpg`n   12 .pdf`n    5 .zip" }
        default { return 'ok' }
    }
}

$script:failed = 0
$script:passed = 0
function Assert([string]$name, $condition) {
    if ($condition) { $script:passed++; Write-Host "PASS $name" }
    else { $script:failed++; Write-Host "FAIL $name" -ForegroundColor Red }
}

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
$log = Join-Path ([IO.Path]::GetTempPath()) "nimbus-agent-$port.jsonl"
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '端到端测试需要 Python 3' }
$server = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$port", "`"$log`"" -PassThru -NoNewWindow

function Invoke-Scenario([string]$id, [bool]$approve = $true, [string]$branch = 'turns', [string]$effort = '', [string]$mode = '', [string]$approval = '') {
    $script:scenario = $scenarios | Where-Object id -eq $id
    $script:treeIndex = 0
    $script:approve = $approve
    $script:acted.Clear()
    $script:state = New-NimbusState
    Remove-Item $log -ErrorAction Ignore
    $config = Get-NimbusConfig
    $config.root = $root
    $config.baseUrl = "http://127.0.0.1:$port/v1"
    $config.apiKey = "sc.$id.$branch"
    if ($effort) { $config.effort = $effort }
    if ($mode) { $config.omniMode = $mode }
    if ($approval) { $config.approval = $approval }
    $script:state.Running = $true
    Add-NimbusEvent $script:state 'user' @{ text = $script:scenario.task }
    Invoke-NimbusAgent -Task $script:scenario.task -State $script:state -Config $config
    $requests = @(if (Test-Path $log) { Get-Content $log -Encoding utf8 | ForEach-Object { ($_ | ConvertFrom-Json).body } | Where-Object { $_ } })
    return @{ events = @($script:state.Events); requests = $requests; acted = @($script:acted) }
}

try {
    for ($i = 0; $i -lt 50; $i++) {
        try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 }
    }

    $default = Get-NimbusConfig
    Assert '默认模型与地址' ($default.model -ceq 'qwen3.8-flash' -and $default.baseUrl -match 'compatible-mode/v1$' -and $default.effort -eq 'max' -and $default.omniMode -eq 'full')

    $traces = [ordered]@{}
    $poem = Invoke-Scenario 'poem'
    $traces.poem = @{ task = $script:scenario.task; approve = $poem.events }
    $done = $poem.events | Where-Object { $_.type -eq 'done' }
    Assert '记事本场景：完整执行并成功' ($done.success -and ($poem.acted -join ',') -ceq 'open_app,wait_for,type_text')
    Assert '出错事件为零' (-not ($poem.events | Where-Object { $_.type -eq 'error' }))
    $second = $poem.requests[1].messages
    Assert '思考内容回传 + 每个调用有对应结果' ($second[2].reasoning_content -and $second[2].tool_calls.Count -eq 2 -and $second[3].tool_call_id -ceq $second[2].tool_calls[0].id -and $second[4].role -eq 'tool' -and $second[5].role -eq 'user')
    Assert '系统提示逐字节稳定（可命中缓存）' ($poem.requests[0].messages[0].content -ceq $poem.requests[2].messages[0].content)
    $names = $poem.requests[0].tools.function.name
    $old = 'observe zoom click type_text press_keys scroll drag open_app list_windows focus_window run_powershell wait watch wait_for load_skill ask_user task_done' -split ' '
    Assert '原有工具全部保留，含 hover、recall、omni_execute 与 delegate' ($names.Count -eq 21 -and 'omni_execute' -in $names -and 'delegate' -in $names -and -not ($old | Where-Object { $_ -notin $names }) -and 'hover' -in $names -and 'recall' -in $names)
    Assert '首条消息带图片' ($poem.requests[0].messages[1].content[1].type -eq 'image_url')

    $calc = Invoke-Scenario 'calc'
    $traces.calc = @{ task = $script:scenario.task; approve = $calc.events }
    Assert '计算器场景' (($calc.events | Where-Object { $_.type -eq 'done' }).summary -ceq '1284 × 37 = 47,508')

    $yes = Invoke-Scenario 'files' $true
    Assert 'PowerShell 需确认，允许后执行' (($yes.events | Where-Object { $_.type -eq 'confirm' }) -and $yes.acted -contains 'run_powershell')
    $no = Invoke-Scenario 'files' $false 'denyTurns'
    Assert '拒绝后绝不执行' ($no.acted.Count -eq 0 -and -not ($no.events | Where-Object { $_.type -eq 'done' }).success)
    $traces.files = @{ task = $script:scenario.task; approve = $yes.events; deny = $no.events }

    $instant = Invoke-Scenario 'instant'
    Assert '本地直达不请求模型' ($instant.requests.Count -eq 0 -and $instant.acted -contains 'open_app')
    $traces.instant = @{ task = $script:scenario.task; approve = $instant.events }

    $stuck = Invoke-Scenario 'stuck' $true 'turns' 'low'
    $last = $stuck.requests[3]
    Assert '原地打转触发 Guard 提示' ((ConvertTo-Json $last.messages[-1] -Depth 6) -match '\[Hint\]')
    Assert '卡住后思考强度升一档' ($last.reasoning_effort -eq 'medium' -and $stuck.requests[0].reasoning_effort -eq 'low')

    $chatty = Invoke-Scenario 'chatty'
    $traces.chatty = @{ task = $script:scenario.task; approve = $chatty.events }
    Assert '只说不做时提醒一次，然后真正执行' ($chatty.acted -contains 'drag' -and $chatty.requests.Count -eq 3 -and ($chatty.events | Where-Object { $_.type -eq 'done' }).summary -ceq 'Dragged into the recycle area.')

    # ── 双模型：实时感知进入 Flash 的下一次观察 ──
    $script:perceive = $true
    $dual = Invoke-Scenario 'poem' $true 'turns' '' 'observe'
    $script:perceive = $false
    $traces.dual = @{ task = $script:scenario.task; approve = $dual.events }
    $texts = @($dual.requests | Where-Object { $_.messages } | ForEach-Object { ConvertTo-Json -InputObject $_.messages[-1] -Depth 8 })
    Assert '双模型：Flash 的观察里带有 Omni 实时感知' (($texts -join '') -match '\[Omni live view\]' -and ($dual.events | Where-Object { $_.type -eq 'perception' }))
    Assert '双模型：动作序列与单模型完全一致' (($dual.acted -join ',') -ceq 'open_app,wait_for,type_text')
    Assert '任务结束后实时链路已释放' ($null -eq $script:state.Live.Realtime)

    # ── full 模式：Omni 进入执行循环 ──
    $full = Invoke-Scenario 'poem'
    $traces.copilot = @{ task = $script:scenario.task; approve = $full.events }
    $texts = (@($full.requests | Where-Object { $_.messages } | ForEach-Object { ConvertTo-Json -InputObject $_.messages[-1] -Depth 8 }) -join '')
    Assert 'Omni 验证门：Flash 的下一步带动作后的新鲜结论' ($texts -match '\[Omni live verification\] screen=ready; last action=succeeded' -and @($full.events | Where-Object { $_.type -eq 'omni' }).Count -ge 1)
    Assert '验证门不改变动作序列' (($full.acted -join ',') -ceq 'open_app,wait_for,type_text')
    $delegate = Invoke-Scenario 'delegate'
    $traces.delegate = @{ task = $script:scenario.task; approve = $delegate.events }
    Assert 'omni_execute：Omni 的动作经同一执行管线' (($delegate.acted -join ',') -ceq 'click,type_text')
    $result = @($delegate.requests | Where-Object { $_.messages } | Select-Object -Skip 1 -First 1).messages | Where-Object role -eq 'tool'
    Assert '委托结果回到 Flash' ("$($result[0].content)" -match 'Omni executed 2 action' -and "$($result[0].content)" -match 'success')
    $strict = Invoke-Scenario 'delegate' $false 'turns' '' '' 'strict'
    Assert '确认策略对委托同样生效（拒绝后零动作）' ($strict.acted.Count -eq 0 -and ($strict.events | Where-Object { $_.type -eq 'confirm' }))

    # ── 记忆指针与缓存断点（真实主循环发出的请求）──
    $script:scenario = $scenarios | Where-Object id -eq 'poem'
    $script:treeIndex = 0; $script:approve = $true; $script:acted.Clear(); $script:state = New-NimbusState
    Remove-Item $log -ErrorAction Ignore
    $config = Get-NimbusConfig
    $config.root = $root; $config.baseUrl = "http://127.0.0.1:$port/v1"; $config.apiKey = 'sc.poem.turns'; $config.explicitCache = 'force'
    Invoke-NimbusAgent -Task $script:scenario.task -State $script:state -Config $config
    $requests = @(Get-Content $log -Encoding utf8 | ForEach-Object { ($_ | ConvertFrom-Json).body } | Where-Object { $_ })
    $plain = { param($m) (ConvertTo-Json -InputObject $m -Depth 12 -Compress) -replace ',"cache_control":\{"type":"ephemeral"\}', '' }
    $textOf = { param($m) if ($m.content -is [string]) { $m.content } else { $m.content[0].text } }
    $stable = $true
    for ($i = 1; $i -lt $requests.Count; $i++) {
        $before = @($requests[$i - 1].messages); $after = @($requests[$i].messages)
        $last = -1; for ($j = 0; $j -lt $before.Count; $j++) { if ((ConvertTo-Json -InputObject $before[$j] -Depth 12) -match 'cache_control') { $last = $j } }
        for ($j = 0; $j -le $last; $j++) {
            $a = & $textOf $before[$j]; $b = & $textOf $after[$j]
            if ($a -cne $b -or $before[$j].role -cne $after[$j].role) { $stable = $false }
        }
    }
    Assert '缓存断点之前的前缀在连续请求间逐字节一致' ($requests.Count -eq 3 -and $stable)
    $marks = @($requests | ForEach-Object { ([regex]::Matches((ConvertTo-Json -InputObject $_.messages -Depth 12), 'cache_control')).Count })
    Assert "断点数不超过接口上限 4（实际 $($marks -join '/')）" ($marks[0] -ge 1 -and ($marks | Measure-Object -Maximum).Maximum -le 4)
    $images = @($requests | ForEach-Object { @($_.messages | ForEach-Object { if ($_.content -isnot [string]) { $_.content | Where-Object type -eq 'image_url' } }).Count })
    Assert "每次请求只带最新一张截图（$($images -join '/')）" (($images | Where-Object { $_ -ne 1 }).Count -eq 0)
    Assert '旧观察变成带指针的记忆摘要' ((& $textOf $requests[2].messages[1]) -match '\[Memory #M1\]' -and (& $textOf $requests[2].messages[1]) -notmatch '\[Current observation\]')
    $memory = $script:state.Memory
    Assert 'recall 按编号与关键字取回' ((Find-NimbusMemory $memory 3 '') -match '秋风起处' -and (Find-NimbusMemory $memory $null 'Text editor') -match '#M2')
    $journal = Get-Content -LiteralPath $memory.file -Raw
    Assert '观察日志已落盘且不含截图' ($journal -match '"kind":"observation"' -and $journal -match '"kind":"record"' -and $journal -notmatch 'base64|QUJD')
    Assert '日志中的 Key 打码' ((Protect-NimbusText 'key=sk-abcdefgh12345') -ceq 'key=sk-***')
    $restored = [System.Collections.ArrayList]::new()
    Assert '重启后“继续”可找回文字记录' ((Restore-NimbusRecords (Split-Path $memory.file) $restored 'none') -gt 0 -and $restored[0].content -match 'Notepad')
    $tree1 = "活动窗口: `"计算器`" [calc]`n[1] Text `"显示为 0`" @(500,300)`n[2] Button `"开始`" @(1,1)"
    $tree2 = "活动窗口: `"计算器`" [calc]`n[1] Text `"显示为 47,508`" @(500,300)`n[2] Button `"另存为`" @(1,1)"
    $digest = Get-NimbusDigest $tree2 $tree1 2
    Assert '摘要保留数值与界面变化' ($digest -match '47,508' -and $digest -match 'Added: .*另存为' -and $digest -match 'Removed: .*开始' -and $digest.Length -lt 1000)

    $phrases = '复制', '请帮我刷新', '关闭当前窗口', '打开下载文件夹', '打开 baidu.com', '打开回收站'
    Assert '本地直达新增常用说法' (@($phrases | Where-Object { -not (Resolve-NimbusInstant $_) }).Count -eq 0)
    Assert '文件名与复合指令仍交给模型' (-not (Resolve-NimbusInstant '打开 setup.exe') -and -not (Resolve-NimbusInstant '复制这段话到记事本') -and -not (Resolve-NimbusInstant '打开 报告.docx'))
    Assert '关闭窗口类直达仍需确认' ((Resolve-NimbusInstant '关闭窗口').function.arguments -match '"sensitive":true')
    foreach ($cmd in 'Remove-Service x', 'Stop-Service spooler', 'Disable-NetAdapter *') {
        Assert "自动模式下新增拦截: $cmd" ([bool](Get-NimbusRisk 'run_powershell' ([pscustomobject]@{ command = $cmd }) 'auto'))
    }
    Assert '只读命令不误拦' (-not (Get-NimbusRisk 'run_powershell' ([pscustomobject]@{ command = 'Get-Process | Format-Table' }) 'auto'))
    Assert 'recall 不需要确认' (-not (Get-NimbusRisk 'recall' ([pscustomobject]@{ id = 1 }) 'strict'))

    # ── run_powershell：后台子进程、海量输出、错误文本 ──
    $script:ShouldStop = $null
    $held = '$i = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, ''-NoProfile -Command Start-Sleep 8''); $i.UseShellExecute = $false; [void][Diagnostics.Process]::Start($i); ''hi'''
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $output = Invoke-NimbusShell $held 30
    Assert "后台子进程不阻塞命令返回（$($timer.ElapsedMilliseconds) ms）" ($output -ceq 'hi' -and $timer.ElapsedMilliseconds -lt 6000)
    $output = Invoke-NimbusShell '$s = ''x'' * 1000; foreach ($i in 1..20000) { $s }'
    Assert '海量输出只保留前 8000 字' ($output.Length -lt 8100 -and $output.EndsWith('…(output truncated)'))
    $output = Invoke-NimbusShell 'Write-Error boom; exit 3'
    Assert '错误以纯文本返回（不是 CLIXML）' ($output -match 'exit code 3' -and $output -match 'boom' -and $output -notmatch 'CLIXML')

    # ── 配置迁移与安全 ──
    $file = Join-Path $env:NIMBUS_HOME 'config.json'
    $secret = ConvertFrom-SecureString (ConvertTo-SecureString 'sk-old' -AsPlainText -Force)
    @{ provider = 'qwen'; secret = $secret; baseUrl = 'wss://{workspaceId}.ap-southeast-1.maas.aliyuncs.com/api-ws/v1/realtime'; model = 'qwen3.8-omni-flash-realtime'; effort = 'high' } | ConvertTo-Json | Set-Content $file
    $c = Get-NimbusConfig
    Assert 'Qwen 配置迁移：保留 Key 与地域，换新模型' ($c.apiKey -ceq 'sk-old' -and $c.baseUrl -ceq 'https://{workspaceId}.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1' -and $c.model -ceq 'qwen3.8-flash' -and $c.effort -eq 'high')
    @{ provider = 'qwen'; secret = $secret; baseUrl = 'wss://proxy.example.com/api-ws/v1/realtime' } | ConvertTo-Json | Set-Content $file
    Assert '自定义代理地址：丢弃旧 Key' (-not (Get-NimbusConfig).apiKey)
    @{ secret = $secret; baseUrl = 'https://api.deepseek.com' } | ConvertTo-Json | Set-Content $file
    $c = Get-NimbusConfig
    Assert '遗留官方配置：Key 与地址都不沿用' (-not $c.apiKey -and $c.baseUrl -match 'aliyuncs')
    @{ provider = 'bailian'; secret = $secret; model = 'deepseek-v4.1-flash-1214'; workspaceId = 'ws-9' } | ConvertTo-Json | Set-Content $file
    $c = Get-NimbusConfig
    Assert 'DeepSeek 配置自动换成 Qwen3.8-Flash，Key 与业务空间保留' ($c.model -ceq 'qwen3.8-flash' -and $c.apiKey -ceq 'sk-old' -and $c.workspaceId -ceq 'ws-9')
    Remove-Item $file

    # ── 纯 GUI 能力（真实 Desktop.ps1 的纯计算部分）──
    . (Join-Path $root 'src/Desktop.ps1')
    function Get-NimbusBounds { @{ X = 0; Y = 0; Width = 3840; Height = 2160 } }
    $ticks = @(Get-NimbusRulerTicks 100 200)
    Assert '放大图刻度是全屏坐标' (($ticks.Value -join ',') -ceq '100,120,140,160,180,200')
    $seen = [System.Collections.Generic.List[object]]::new()
    $id = Get-NimbusStateId $seen ([byte[]]@(1, 2, 3))
    Assert '相同画面沿用状态编号' ($id -eq 1 -and (Get-NimbusStateId $seen ([byte[]]@(1, 2, 3))) -eq 1)
    $script:ElementMap = @{ 1 = @{ X = 500; Y = 500; W = 40; H = 40; Role = 'Button'; Name = 'b' } }
    Assert '4K 屏吸附距离随分辨率放大' ((Find-NimbusSnapElement 537 500).Name -ceq 'b' -and -not (Find-NimbusSnapElement 560 500))
    Assert '拖拽标签支持元素编号' ((Get-NimbusActionLabel 'drag' ([pscustomobject]@{ from_element = 1; to_x = 9; to_y = 8; modifiers = @('ctrl') })) -ceq "ctrl+Drag 'b' → (9, 8)")
    foreach ($cmd in 'vssadmin delete shadows', 'net user x /add', 'Start-Process pwsh -Verb RunAs') {
        Assert "危险命令在自动模式下仍需确认: $cmd" ([bool](Get-NimbusRisk 'run_powershell' ([pscustomobject]@{ command = $cmd }) 'auto'))
    }
    Assert '本地直达识别“打开一下记事本”“最大化窗口”' ((Resolve-NimbusInstant '请帮我打开一下记事本') -and (Resolve-NimbusInstant '最大化窗口') -and -not (Resolve-NimbusInstant '打开记事本，写一首诗'))
    Remove-Item $file -ErrorAction Ignore
    Save-NimbusConfig ([pscustomobject]@{ apiKey = 'sk-a'; workspaceId = 'ws-1' })
    Save-NimbusConfig ([pscustomobject]@{ baseUrl = 'https://evil.example/v1' })
    Assert '更换接口地址必须重新输入 Key' (-not (Get-NimbusConfig).apiKey)
    $message = ''; try { Save-NimbusConfig ([pscustomobject]@{ baseUrl = 'http://evil.example' }) } catch { $message = "$_" }
    Assert '拒绝明文 HTTP 地址' ($message -match 'https://')

    if ($Export) {
        Remove-Item $env:NIMBUS_HOME -Recurse -Force
        $public = Get-NimbusConfig
        $public.hasKey = $true; $public.keyCount = 1; $public.keySource = 'saved'
        $public.Remove('apiKey'); $public.Remove('extraKeys')
        $data = @{ config = $public; library = (Get-NimbusLibrary $public $root); scenarios = $traces }
        ConvertTo-Json -InputObject $data -Depth 12 -Compress | Set-Content -LiteralPath $Export -Encoding utf8NoBOM
        Write-Host "已导出模拟器轨迹 $Export"
    }
}
finally {
    if (-not $server.HasExited) { $server.Kill() }
    Remove-Item $log -ErrorAction Ignore
    Remove-Item $env:NIMBUS_HOME -Recurse -Force -ErrorAction Ignore
}
Write-Host "Agent: $script:passed passed, $script:failed failed"
if ($script:failed) { exit 1 }
