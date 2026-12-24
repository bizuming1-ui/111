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
$project = Join-Path $PSScriptRoot 'workbench'
$stampFile = Join-Path $out 'source.stamp'
# Content hash, not timestamps: files unpacked from a zip keep their commit time.
$stamp = (Get-ChildItem -LiteralPath $project -Recurse -File |
    Where-Object { $_.FullName.Substring($project.Length) -notmatch '^[\\/](bin|obj)[\\/]' } |
    Sort-Object FullName | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash }) -join ''
$upToDate = -not $BuildOnly -and (Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $stampFile) -and
    "$(Get-Content -LiteralPath $stampFile -Raw)".Trim() -ceq $stamp
if (-not $upToDate) {
    if (-not (Get-Command dotnet -ErrorAction Ignore)) { throw 'Install the .NET 8 SDK: winget install Microsoft.DotNet.SDK.8' }
    & dotnet build (Join-Path $project 'Nimbus.Workbench.csproj') -c Release -o $out --nologo
    if ($LASTEXITCODE -ne 0) { throw "dotnet build failed ($LASTEXITCODE)" }
    Set-Content -LiteralPath $stampFile -Value $stamp
}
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
    # Open the browser as soon as the port answers; a cold .NET start can take several seconds.
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    $ready = $false
    while (-not $ready -and -not $server.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        $client = [System.Net.Sockets.TcpClient]::new()
        try { $client.Connect([System.Net.IPAddress]::Loopback, $port); $ready = $true }
        catch { Start-Sleep -Milliseconds 50 }
        finally { $client.Dispose() }
    }
    if ($server.HasExited) { throw "Workbench exited with code $($server.ExitCode)" }
    if (-not $ready) { throw 'Workbench did not start listening within 15 seconds' }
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
