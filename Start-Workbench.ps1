#Requires -Version 7.0
<#
  Nimbus Workbench: live view, annotation overlay, optional terminal.
  -Terminal enables a real shell. Do not enable it while the Nimbus agent is running a task.
#>
param([switch]$Terminal, [switch]$BuildOnly, [switch]$NoWindow)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows only' }

$out = Join-Path $env:LOCALAPPDATA 'Nimbus\workbench-bin'
$exe = Join-Path $out 'Nimbus.Workbench.exe'
if (-not (Get-Command dotnet -ErrorAction Ignore)) { throw 'Install the .NET 8 SDK: winget install Microsoft.DotNet.SDK.8' }
& dotnet build (Join-Path $PSScriptRoot 'workbench\Nimbus.Workbench.csproj') -c Release -o $out --nologo
if ($LASTEXITCODE -ne 0) { throw "dotnet build failed ($LASTEXITCODE)" }
if ($BuildOnly) { return }

$probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$probe.Start()
$port = $probe.LocalEndpoint.Port
$probe.Stop()
$bytes = [byte[]]::new(32)
[System.Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
$token = [Convert]::ToHexString($bytes)

$arguments = @("$port", "`"$((Get-Process -Id $PID).Path)`"")
if ($Terminal) { $arguments += '--terminal' }
$env:NIMBUS_WB_TOKEN = $token
try { $server = Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru }
finally { Remove-Item Env:NIMBUS_WB_TOKEN -ErrorAction SilentlyContinue }

try {
    Start-Sleep -Milliseconds 800
    if ($server.HasExited) { throw "Workbench exited with code $($server.ExitCode)" }
    $url = "http://127.0.0.1:$port/#t=$token"
    $browser = @(
        "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
        "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
        "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
        "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe"
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($NoWindow -or -not $browser) {
        Write-Host "Workbench: $url  (Ctrl+C to stop)"
        $server.WaitForExit()
    }
    else {
        $userData = Join-Path $env:LOCALAPPDATA 'Nimbus\workbench-browser'
        $window = Start-Process -FilePath $browser -WorkingDirectory $env:LOCALAPPDATA -PassThru -ArgumentList @(
            "--app=$url", "--user-data-dir=`"$userData`"", '--no-first-run', '--no-default-browser-check', '--disable-background-mode')
        $window.WaitForExit()
    }
}
finally {
    if (-not $server.HasExited) { $server.Kill($true) }
}
