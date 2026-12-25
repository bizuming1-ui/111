#Requires -Version 7.0
# 用你自己的真实配置实测每条模型路由的首字延迟与生成速度（会消耗少量 Token）。
# 用法: pwsh -File "$env:LOCALAPPDATA\Nimbus\app\proof\Measure-Speed.ps1" [-Runs 3] [-Effort low]
param([int]$Runs = 3, [ValidateSet('none', 'low', 'high', 'max')][string]$Effort = 'low', [int]$Target = 100)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
foreach ($file in 'Skills', 'Model', 'Config') { . (Join-Path $root "src/$file.ps1") }

$config = Get-NimbusConfig
if (-not $config.apiKey) { throw '请先在 Nimbus 设置中填写 API Key，或设置环境变量 DASHSCOPE_API_KEY' }
$config.effort = $Effort
$prompt = 'Write a numbered list from 1 to 120, each line a short English sentence about computers.'
$rows = foreach ($route in (Get-NimbusRoutes $config)) {
    $single = $config.Clone()
    $single.apiKey = $route.key; $single.extraKeys = @(); $single.routes = @(); $single.race = 1
    $single.baseUrl = $route.url -replace '/chat/completions$', ''; $single.model = $route.model
    $ttft = @(); $tps = @(); $problem = ''
    for ($i = 0; $i -lt $Runs; $i++) {
        try {
            $r = Invoke-NimbusModelTurn -Config $single -Messages @(@{ role = 'user'; content = $prompt }) -OnDelta { } -ShouldStop { $false }
            $ttft += $r.ttft
            if ($r.generation -ge 100) { $tps += 1000.0 * $r.usage.completion_tokens / $r.generation }
        }
        catch { $problem = "$($_.Exception.Message)"; break }
    }
    $median = { param($v) if ($v.Count) { [int](@($v | Sort-Object)[[int][Math]::Floor(($v.Count - 1) / 2)]) } }
    $speed = & $median $tps
    [pscustomobject]@{ Route = $route.label; TTFT_ms = (& $median $ttft); Tok_per_s = $speed; MeetsTarget = $(if ($speed -ge $Target) { 'yes' } else { 'NO' }); Error = $problem }
}
$rows | Format-Table -AutoSize -Wrap
Write-Host "目标 $Target tok/s。生成速度由服务端决定：不达标时换地域 / 模型 / 账号路由，客户端无法让服务端更快。"
