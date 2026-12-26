#Requires -Version 7.0
<#
  Nimbus 启动器：启动本地服务并弹出 App 窗口
  用法: pwsh -File .\Start-Nimbus.ps1
  启动失败时会弹窗提示，详情写入 %LOCALAPPDATA%\Nimbus\launch.log
#>
param(
    [int]$Port = 0,
    [switch]$NoWindow,
    # 安装脚本用：服务就绪时写入 ok，失败时写入 error
    [string]$ReadyFile,
    # 全性能档：写入一次设置（之后仍可在界面里改）。不改变确认策略
    [switch]$Unleashed,
    # 自建 Qwen4 服务地址，例如 http://localhost:8000/v1
    [string]$LocalUrl
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dataDir = Join-Path ($env:LOCALAPPDATA ?? [System.IO.Path]::GetTempPath()) 'Nimbus'

function Write-NimbusLaunchStatus([string]$status) {
    if ($ReadyFile) { try { Set-Content -LiteralPath $ReadyFile -Value $status -Encoding utf8 } catch {} }
}

function Show-NimbusError([string]$message, [string]$detail) {
    try {
        [void](New-Item -ItemType Directory -Path $dataDir -Force)
        Set-Content -LiteralPath (Join-Path $dataDir 'launch.log') -Value "$(Get-Date -Format s)`n$message`n$detail" -Encoding utf8
    }
    catch {}
    # 先回传状态：弹窗会一直阻塞到用户点掉
    Write-NimbusLaunchStatus "error: $message"
    if ($IsWindows -and -not $NoWindow) {
        try {
            Add-Type -AssemblyName System.Windows.Forms
            [void][System.Windows.Forms.MessageBox]::Show($message, 'Nimbus', 'OK', 'Error')
            return
        }
        catch {}
    }
    Write-Host $message -ForegroundColor Red
}

# 按固定位置与注册表查找 Edge / Chrome
function Find-NimbusBrowser {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
        "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
        "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
        "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe"
        "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe"
    )
    if ($IsWindows) {
        foreach ($hive in 'HKCU:', 'HKLM:') {
            foreach ($name in 'msedge.exe', 'chrome.exe') {
                $candidates += (Get-ItemProperty -Path "$hive\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\$name" -ErrorAction Ignore).'(default)'
            }
        }
    }
    return $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}

try {
    # 模块加载放在 try 内：任何一个文件缺失或损坏都能让用户看到原因
    foreach ($file in 'Native', 'Desktop', 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config', 'Server') { . (Join-Path $root "src/$file.ps1") }
    if (-not ('Nimbus.Native' -as [type])) { throw 'src/Native.ps1 is invalid (Nimbus.Native missing); reinstall' }

    if ($IsWindows) { Initialize-NimbusDesktop }

    $profileChange = @{}
    if ($Unleashed) {
        $profileChange = @{ speed = 'turbo'; effort = 'low'; eager = $true; fastSettle = $true; smartWait = $true; unified = $true; prewarm = 'auto'; hires = $false; race = 2; hedgeMs = 2000 }
    }
    if ($LocalUrl) { $profileChange.baseUrl = $LocalUrl; $profileChange.model = 'qwen4-35b-a3b'; $profileChange.engine = 'local' }
    if ($profileChange.Count) { Save-NimbusConfig ([pscustomobject]$profileChange) }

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
        $exe = Find-NimbusBrowser
        if ($exe) {
            $profileDir = Join-Path $env:LOCALAPPDATA 'Nimbus\browser'
            try {
                # 浏览器工作目录不要落在安装目录内，否则更新时无法替换
                $browser = Start-Process -FilePath $exe -WorkingDirectory $env:LOCALAPPDATA -PassThru -ArgumentList @(
                    "--app=$url", "--user-data-dir=`"$profileDir`"", '--window-size=1240,840',
                    '--no-first-run', '--no-default-browser-check', '--disable-background-mode', '--disable-background-timer-throttling', '--disable-renderer-backgrounding'
                )
            }
            # Edge / Chrome 启动被拦截时退回默认浏览器
            catch { Start-Process $url }
        }
        else { Start-Process $url }
    }
    else { Write-Host "Nimbus: $url" }

    Start-NimbusServer -Root $root -Port $Port -Token $token -Browser $browser -OnReady { Write-NimbusLaunchStatus 'ok' }
}
catch {
    Show-NimbusError "Nimbus failed to start: $($_.Exception.Message)" "$($_.ScriptStackTrace)"
    exit 1
}
