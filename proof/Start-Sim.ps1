#Requires -Version 7.0
# 在任何系统上启动“真实服务 + 虚拟桌面 + 本地模拟模型”。不会碰鼠标键盘，也不访问网络。
# 用法: pwsh -File proof/Start-Sim.ps1 [-Port 8765] [-Token sim]  然后打开 http://localhost:8765/#t=sim
param([int]$Port = 8765, [string]$Token = 'sim')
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
# 工作运行空间同样加载虚拟桌面
$script:WorkerLoader = {
    param($Root)
    foreach ($file in 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config') { . (Join-Path $Root "src/$file.ps1") }
    . (Join-Path $Root 'proof/virtual-desktop.ps1')
}
if (-not $env:NIMBUS_HOME) { $env:NIMBUS_HOME = Join-Path ([IO.Path]::GetTempPath()) "nimbus-sim-$PID" }
$env:DASHSCOPE_API_KEY = $null
$env:DASHSCOPE_WORKSPACE_ID = $null
if (-not $env:NIMBUS_MOCK_DELAY_MS) { $env:NIMBUS_MOCK_DELAY_MS = '8' }

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start(); $mockPort = $probe.LocalEndpoint.Port; $probe.Stop()
$python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
if (-not $python) { throw '模拟模型服务需要 Python 3' }
$mock = Start-Process $python -ArgumentList "`"$(Join-Path $PSScriptRoot 'mock_bailian.py')`"", "$mockPort" -PassThru -NoNewWindow

$scenarios = Get-Content (Join-Path $PSScriptRoot 'scenarios.json') -Raw -Encoding utf8 | ConvertFrom-Json
$script:RealConfig = ${function:Get-NimbusConfig}
function Get-NimbusConfig {
    $c = & $script:RealConfig
    $c.baseUrl = "http://127.0.0.1:$mockPort/v1"
    $c.apiKey = 'sc.poem.turns'
    $c.hud = 'keep'
    $c.instant = $false
    return $c
}
$script:RealStart = ${function:Start-NimbusTask}
function Start-NimbusTask([string]$task, [hashtable]$State, [hashtable]$Config, [string]$Root) {
    # 按任务内容挑选模拟脚本
    $id = if ($task -match '计算|calculat|compute') { 'calc' } elseif ($task -match 'popup|弹窗') { 'delegate' } elseif ($task -match '下载|文件|download|\bfiles\b') { 'files' } else { 'poem' }
    $Config.apiKey = "sc.$id.turns"
    & $script:RealStart $task $State $Config $Root
}
try { Start-NimbusServer -Root $root -Port $Port -Token $Token }
finally { if (-not $mock.HasExited) { $mock.Kill() } }
