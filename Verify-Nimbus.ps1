# Pull the exact latest commit, verify it, then start the Workbench.
#   irm https://api.github.com/repos/bizuming1-ui/111/contents/Verify-Nimbus.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
& {
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 7 -or -not $IsWindows) { throw 'PowerShell 7 on Windows is required' }

    $repo = 'bizuming1-ui/111'
    $sha = "$(Invoke-RestMethod "https://api.github.com/repos/$repo/commits/main" -Headers @{ Accept = 'application/vnd.github.sha'; 'User-Agent' = 'Nimbus' })".Trim()
    if ($sha -notmatch '^[0-9a-f]{40}$') { throw 'Could not resolve the commit SHA' }
    $work = Join-Path $env:LOCALAPPDATA "Nimbus\verify\$($sha.Substring(0, 7))-$(Get-Date -Format HHmmss)"
    [void](New-Item -ItemType Directory -Path $work -Force)
    $zip = Join-Path $work 'source.zip'
    Invoke-WebRequest "https://github.com/$repo/archive/$sha.zip" -OutFile $zip
    Expand-Archive -LiteralPath $zip -DestinationPath $work
    $root = (Get-ChildItem -LiteralPath $work -Directory | Select-Object -First 1).FullName

    foreach ($file in 'Start-Nimbus.ps1', 'Start-Workbench.ps1', 'src/Native.ps1', 'src/Guard.psm1', 'tests/Guard.Tests.ps1',
        'workbench/Nimbus.Workbench.csproj', 'workbench/Program.cs', 'workbench/ConPty.cs', 'workbench/Screen.cs', 'workbench/web/page.html') {
        if (-not (Test-Path -LiteralPath (Join-Path $root $file))) { throw "Missing $file" }
    }

    $scripts = @(Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object Extension -in '.ps1', '.psm1')
    foreach ($script in $scripts) {
        $errors = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($script.FullName, [ref]$null, [ref]$errors)
        if ($errors) { throw "$($script.Name):$($errors[0].Extent.StartLineNumber) $($errors[0].Message)" }
    }
    Write-Host "PASS AST: $($scripts.Count) files, 0 errors" -ForegroundColor Green

    if (Get-Module -ListAvailable PSScriptAnalyzer) {
        $findings = @($scripts | ForEach-Object { Invoke-ScriptAnalyzer -Path $_.FullName -Severity Error })
        if ($findings.Count) { $findings | Format-Table | Out-Host; throw 'PSScriptAnalyzer reported errors' }
        Write-Host 'PASS PSScriptAnalyzer (errors only)' -ForegroundColor Green
    }
    else { Write-Host 'SKIP PSScriptAnalyzer: not installed' -ForegroundColor Yellow }

    if (-not (Get-Module -ListAvailable Pester | Where-Object Version -ge '5.0')) {
        throw 'Pester 5 required: Install-Module Pester -MinimumVersion 5.0 -Scope CurrentUser -Force -SkipPublisherCheck'
    }
    Import-Module Pester -MinimumVersion 5.0
    $result = Invoke-Pester -Path (Join-Path $root 'tests') -PassThru
    if ($result.FailedCount -or $result.PassedCount -eq 0) { throw 'Pester failed' }

    $pwsh = (Get-Process -Id $PID).Path
    & $pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'Start-Workbench.ps1') -BuildOnly
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    Write-Host 'PASS dotnet build' -ForegroundColor Green

    # CSWSH check against the real host: rejected handshakes are 403, accepted non-upgrade requests are 400.
    $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
    $token = [Convert]::ToHexString([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    $env:NIMBUS_WB_TOKEN = $token
    try { $server = Start-Process (Join-Path $env:LOCALAPPDATA 'Nimbus\workbench-bin\Nimbus.Workbench.exe') -ArgumentList "$port", "`"$pwsh`"" -WindowStyle Hidden -PassThru }
    finally { Remove-Item Env:NIMBUS_WB_TOKEN }
    try {
        Start-Sleep -Seconds 1
        $good = "http://127.0.0.1:$port"
        foreach ($case in @(
                @{ Origin = $good; Token = $token; Expect = 400 }
                @{ Origin = 'https://evil.example'; Token = $token; Expect = 403 }
                @{ Origin = $good; Token = 'wrong'; Expect = 403 })) {
            $response = Invoke-WebRequest "$good/ws/video" -SkipHttpErrorCheck -SkipHeaderValidation -Headers @{ Origin = $case.Origin; 'Sec-WebSocket-Protocol' = "nimbus.$($case.Token)" }
            if ([int]$response.StatusCode -ne $case.Expect) { throw "Handshake check: expected $($case.Expect), got $($response.StatusCode)" }
        }
        Write-Host 'PASS Origin/token checks' -ForegroundColor Green
    }
    finally { if (-not $server.HasExited) { $server.Kill($true) } }

    Write-Host "Verified $sha in $root" -ForegroundColor Cyan
    & $pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'Start-Workbench.ps1')
}
