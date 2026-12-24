#Requires -Version 7.0
<#
  Nimbus 启动器：启动本地服务并弹出 App 窗口
  用法: pwsh -File .\Start-Nimbus.ps1
#>
param(
    [int]$Port = 0,
    [switch]$NoWindow
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
foreach ($file in 'Native', 'Desktop', 'Tools', 'Skills', 'Qwen', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }

function Show-NimbusError([string]$message) {
    try {
        Add-Type -AssemblyName System.Windows.Forms
        [void][System.Windows.Forms.MessageBox]::Show($message, 'Nimbus', 'OK', 'Error')
    }
    catch { Write-Host $message -ForegroundColor Red }
}

try {
    if ($IsWindows) { Initialize-NimbusDesktop }

    if (-not $Port) {
        $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $probe.Start()
        $Port = $probe.LocalEndpoint.Port
        $probe.Stop()
    }
    $bytes = [byte[]]::new(24)
    [System.Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
    $token = [Convert]::ToHexString($bytes)
    $url = "http://localhost:$Port/#t=$token"

    $browser = $null
    if (-not $NoWindow) {
        $candidates = @(
            "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
            "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
            "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
            "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe"
        )
        $exe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
        if ($exe) {
            $profileDir = Join-Path $env:LOCALAPPDATA 'Nimbus\browser'
            # 浏览器工作目录不要落在安装目录内，否则更新时无法替换
            $browser = Start-Process -FilePath $exe -WorkingDirectory $env:LOCALAPPDATA -PassThru -ArgumentList @(
                "--app=$url", "--user-data-dir=`"$profileDir`"", '--window-size=1240,840',
                '--no-first-run', '--no-default-browser-check', '--disable-background-mode', '--disable-background-timer-throttling', '--disable-renderer-backgrounding'
            )
        }
        else { Start-Process $url }
    }
    else { Write-Host "Nimbus: $url" }

    Start-NimbusServer -Root $root -Port $Port -Token $token -Browser $browser
}
catch {
    Show-NimbusError "Nimbus 启动失败: $($_.Exception.Message)"
    exit 1
}
