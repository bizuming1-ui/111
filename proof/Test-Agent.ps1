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
foreach ($file in 'Tools', 'Skills', 'Model', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }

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
    return @{ Full = 'QUJD'; Thumb = (New-VirtualShot ($lines[0] -replace '^活动窗口: ', '') "$($lines[1])") }
}
function Get-NimbusScreenshot { return Receive-NimbusScreenshot }
function Get-NimbusTargetWindow { @{ Handle = 1; ProcessId = 1; Title = 'virtual' } }
function Get-NimbusProcessName { 'virtual' }
function Test-NimbusUserTakeover { $false }
function Test-NimbusElementStale { $false }
function Wait-NimbusUiSettled {}
function Set-NimbusTargetFocus {}
function Set-NimbusWindowState {
    # 等待确认时，Agent 会先调整窗口：在这里扮演用户点“允许/拒绝”
    if ($script:state.Pending) { $script:state.Reply = @{ id = $script:state.Pending; approved = $script:approve; text = '' } }
}
function Invoke-NimbusTool([string]$name, $a, [hashtable]$config) {
    $script:acted.Add($name)
    Add-NimbusEvent $script:state 'sim_action' @{ name = $name; args = $a }
    switch ($name) {
        'open_app' { return "已启动 $($a.target)" }
        'type_text' { return '已输入' }
        'click' { return '已点击' }
        'wait_for' { return "已出现「$($a.text)」（120 ms）" }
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

function Invoke-Scenario([string]$id, [bool]$approve = $true, [string]$branch = 'turns') {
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
    $script:state.Running = $true
    Add-NimbusEvent $script:state 'user' @{ text = $script:scenario.task }
    Invoke-NimbusAgent -Task $script:scenario.task -State $script:state -Config $config
    $requests = @(if (Test-Path $log) { Get-Content $log -Encoding utf8 | ForEach-Object { ($_ | ConvertFrom-Json).body } })
    return @{ events = @($script:state.Events); requests = $requests; acted = @($script:acted) }
}

try {
    for ($i = 0; $i -lt 50; $i++) {
        try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 }
    }

    $default = Get-NimbusConfig
    Assert '默认模型与地址' ($default.model -ceq 'deepseek-v4.1-flash-1214' -and $default.baseUrl -match 'compatible-mode/v1$' -and $default.effort -eq 'low')

    $traces = [ordered]@{}
    $poem = Invoke-Scenario 'poem'
    $traces.poem = @{ task = $script:scenario.task; approve = $poem.events }
    $done = $poem.events | Where-Object { $_.type -eq 'done' }
    Assert '记事本场景：完整执行并成功' ($done.success -and ($poem.acted -join ',') -ceq 'open_app,wait_for,type_text')
    Assert '出错事件为零' (-not ($poem.events | Where-Object { $_.type -eq 'error' }))
    $second = $poem.requests[1].messages
    Assert '思考内容回传 + 每个调用有对应结果' ($second[2].reasoning_content -and $second[2].tool_calls.Count -eq 2 -and $second[3].tool_call_id -ceq $second[2].tool_calls[0].id -and $second[4].role -eq 'tool' -and $second[5].role -eq 'user')
    Assert '系统提示逐字节稳定（可命中缓存）' ($poem.requests[0].messages[0].content -ceq $poem.requests[2].messages[0].content)
    Assert '工具清单与原版一致（17 个）' ($poem.requests[0].tools.Count -eq 17)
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

    $stuck = Invoke-Scenario 'stuck'
    $last = $stuck.requests[3]
    Assert '原地打转触发 Guard 提示' ((ConvertTo-Json $last.messages[-1] -Depth 6) -match '【提示】')
    Assert '卡住后思考强度升一档' ($last.reasoning_effort -eq 'high' -and $stuck.requests[0].reasoning_effort -eq 'low')

    # ── run_powershell：后台子进程、海量输出、错误文本 ──
    $script:ShouldStop = $null
    $held = '$i = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, ''-NoProfile -Command Start-Sleep 8''); $i.UseShellExecute = $false; [void][Diagnostics.Process]::Start($i); ''hi'''
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $output = Invoke-NimbusShell $held 30
    Assert "后台子进程不阻塞命令返回（$($timer.ElapsedMilliseconds) ms）" ($output -ceq 'hi' -and $timer.ElapsedMilliseconds -lt 6000)
    $output = Invoke-NimbusShell '$s = ''x'' * 1000; foreach ($i in 1..20000) { $s }'
    Assert '海量输出只保留前 8000 字' ($output.Length -lt 8100 -and $output.EndsWith('…(输出已截断)'))
    $output = Invoke-NimbusShell 'Write-Error boom; exit 3'
    Assert '错误以纯文本返回（不是 CLIXML）' ($output -match '退出码 3' -and $output -match 'boom' -and $output -notmatch 'CLIXML')

    # ── 配置迁移与安全 ──
    $file = Join-Path $env:NIMBUS_HOME 'config.json'
    $secret = ConvertFrom-SecureString (ConvertTo-SecureString 'sk-old' -AsPlainText -Force)
    @{ provider = 'qwen'; secret = $secret; baseUrl = 'wss://{workspaceId}.ap-southeast-1.maas.aliyuncs.com/api-ws/v1/realtime'; model = 'qwen3.8-omni-flash-realtime'; effort = 'high' } | ConvertTo-Json | Set-Content $file
    $c = Get-NimbusConfig
    Assert 'Qwen 配置迁移：保留 Key 与地域，换新模型' ($c.apiKey -ceq 'sk-old' -and $c.baseUrl -ceq 'https://{workspaceId}.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1' -and $c.model -ceq 'deepseek-v4.1-flash-1214' -and $c.effort -eq 'high')
    @{ provider = 'qwen'; secret = $secret; baseUrl = 'wss://proxy.example.com/api-ws/v1/realtime' } | ConvertTo-Json | Set-Content $file
    Assert '自定义代理地址：丢弃旧 Key' (-not (Get-NimbusConfig).apiKey)
    @{ secret = $secret; baseUrl = 'https://api.deepseek.com' } | ConvertTo-Json | Set-Content $file
    $c = Get-NimbusConfig
    Assert '遗留官方配置：Key 与地址都不沿用' (-not $c.apiKey -and $c.baseUrl -match 'aliyuncs')
    Remove-Item $file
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
