#Requires -Version 7.0
<#
  真实连通性自检：用本机 Nimbus 已保存的设置（或参数）直连百炼实时模型，做两轮真实调用。
  会消耗少量 Token。不执行任何鼠标键盘动作。
  用法: pwsh -File "$env:LOCALAPPDATA\Nimbus\app\proof\Test-LiveRealtime.ps1"
#>
param([string]$ApiKey, [string]$WorkspaceId, [string]$BaseUrl, [string]$Model = 'qwen3.8-omni-flash-realtime')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
foreach ($file in 'Model', 'Config') { . (Join-Path $root "src/$file.ps1") }

$config = Get-NimbusConfig
if ($ApiKey) { $config.apiKey = $ApiKey }
if ($WorkspaceId) { $config.workspaceId = $WorkspaceId }
if ($BaseUrl) { $config.baseUrl = $BaseUrl }
$config.model = $Model
$config.effort = 'low'
$config.race = 1
$config.routes = @()
$config.extraKeys = @()
if (-not $config.apiKey) { Write-Host 'FAIL 没有 API Key：先在 App 设置里保存，或用 -ApiKey 传入' -ForegroundColor Red; exit 1 }

# 生成一张带文字的测试画面（非 Windows 时用最小 JPEG）
# System.Drawing 只在 Windows 可用：延迟编译，避免其他系统上整个脚本编译失败
$jpeg = [Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9))
if ($IsWindows) {
    $jpeg = & ([scriptblock]::Create(@'
Add-Type -AssemblyName System.Drawing
$bmp = [System.Drawing.Bitmap]::new(640, 360)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::White)
$font = [System.Drawing.Font]::new('Segoe UI', 36)
$g.DrawString('NIMBUS 4827', $font, [System.Drawing.Brushes]::Black, 150, 140)
$ms = [System.IO.MemoryStream]::new()
$bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Jpeg)
$font.Dispose(); $g.Dispose(); $bmp.Dispose()
[Convert]::ToBase64String($ms.ToArray())
'@))
}

$tools = @(@{ type = 'function'; function = @{ name = 'task_done'; description = 'Finish and report'; parameters = @{ type = 'object'; properties = @{ summary = @{ type = 'string' }; success = @{ type = 'boolean' } }; required = @('summary', 'success') } } })
$messages = @(
    @{ role = 'system'; content = 'You are a test agent. Reply only by calling task_done.' }
    (New-NimbusUserMessage 'Read the text in the image and report it in task_done.summary.' @($jpeg))
)

try {
    Write-Host "Model    : $Model"
    Write-Host "Endpoint : $((Get-NimbusRoutes $config)[0].url)"
    foreach ($round in 1, 2) {
        $reply = Invoke-NimbusModelTurn -Config $config -Messages $messages -Tools $tools -OnDelta { } -ShouldStop { $false }
        $call = @($reply.toolCalls)[0]
        Write-Host ("Round {0}  : session {1} ms (pre-warmed: {2}) · first token {3} ms · total {4} ms · tokens {5}" -f $round, $reply.connectMs, $reply.reused, $reply.ttft, $reply.elapsed, $reply.usage.total_tokens)
        if ($call) { Write-Host "           tool call: $($call.function.name) $($call.function.arguments)" }
        else { Write-Host "           text only: $($reply.content)" -ForegroundColor Yellow }
        if (-not $call) { $script:noTool = $true }
        Start-Sleep -Milliseconds 400
    }
}
catch {
    Write-Host "FAIL $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
if ($script:noTool) { Write-Host 'WARN 已连通，但模型没有发起工具调用；请把以上输出发给开发者' -ForegroundColor Yellow; exit 2 }
Write-Host 'PASS 实时模型单独运行链路正常' -ForegroundColor Green
exit 0
