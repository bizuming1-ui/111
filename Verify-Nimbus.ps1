# Pull the exact latest commit, verify it, then start the Workbench.
#   irm https://api.github.com/repos/bizuming1-ui/111/contents/Verify-Nimbus.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
#
# Optional switches (environment variables, because this script is piped into iex):
#   NIMBUS_VERIFY_NOLAUNCH=1   verify only, do not open the Workbench at the end
#   NIMBUS_VERIFY_NOINSTALL=1  never install anything (Pester / .NET SDK); fail with a hint instead
& {
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 7 -or -not $IsWindows) { throw 'PowerShell 7 on Windows is required' }

    $repo = 'bizuming1-ui/111'
    $pesterVersion = '5.6.1'
    $noInstall = [bool]$env:NIMBUS_VERIFY_NOINSTALL
    $base = Join-Path $env:LOCALAPPDATA 'Nimbus'

    function Write-Ok([string]$text) { Write-Host "PASS $text" -ForegroundColor Green }
    function Write-Skip([string]$text) { Write-Host "SKIP $text" -ForegroundColor Yellow }
    function Write-Note([string]$text) { Write-Host "  .. $text" -ForegroundColor DarkGray }

    # Returns the path of a Pester >= 5 manifest, or $null. Never prompts.
    #   1. already installed   2. our private cache   3. nupkg from PowerShell Gallery   4. Install-Module
    function Get-NimbusPester([string]$Cache, [string]$Version, [bool]$NoInstall) {
        $minimum = [version]'5.0'
        $installed = Get-Module -ListAvailable Pester | Where-Object Version -ge $minimum | Sort-Object Version -Descending | Select-Object -First 1
        if ($installed) { return $installed.Path }

        $manifest = Join-Path $Cache "$Version\Pester.psd1"
        if (Test-Path -LiteralPath $manifest) { return $manifest }
        if ($NoInstall) { return $null }

        try {
            Write-Note "Pester 5 not found (Windows ships Pester 3.4); downloading $Version from PowerShell Gallery"
            $staging = Join-Path $Cache "staging-$([Guid]::NewGuid().ToString('N'))"
            [void](New-Item -ItemType Directory -Path $staging -Force)
            $zip = Join-Path $staging 'pester.zip'
            Invoke-WebRequest -Uri "https://www.powershellgallery.com/api/v2/package/Pester/$Version" -OutFile $zip -TimeoutSec 60
            $target = Join-Path $Cache $Version
            Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $staging 'x') -Force
            Get-ChildItem -LiteralPath (Join-Path $staging 'x') -Recurse -File | Unblock-File
            if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target -Recurse -Force }
            Move-Item -LiteralPath (Join-Path $staging 'x') -Destination $target
            Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction Ignore
            if (Test-Path -LiteralPath $manifest) { return $manifest }
        }
        catch { Write-Note "gallery download failed: $($_.Exception.Message)" }

        try {
            Write-Note 'trying Install-Module'
            Install-Module Pester -MinimumVersion 5.0 -Scope CurrentUser -Force -SkipPublisherCheck -AllowClobber -ErrorAction Stop
            $installed = Get-Module -ListAvailable Pester | Where-Object Version -ge $minimum | Sort-Object Version -Descending | Select-Object -First 1
            if ($installed) { return $installed.Path }
        }
        catch { Write-Note "Install-Module failed: $($_.Exception.Message)" }
        return $null
    }

    function Test-NimbusDotnet8 {
        if (-not (Get-Command dotnet -ErrorAction Ignore)) { return $false }
        $sdks = @(& dotnet --list-sdks 2>$null)
        return [bool]($sdks | Where-Object { $_ -match '^(\d+)\.' -and [int]$Matches[1] -ge 8 })
    }

    # ---- 1. fetch the exact latest commit --------------------------------------------------
    $verifyRoot = Join-Path $base 'verify'
    # Each run leaves a folder behind; keep only the three newest.
    Get-ChildItem -LiteralPath $verifyRoot -Directory -ErrorAction Ignore | Sort-Object LastWriteTime -Descending |
        Select-Object -Skip 3 | Remove-Item -Recurse -Force -ErrorAction Ignore

    $sha = $null
    try {
        $sha = "$(Invoke-RestMethod "https://api.github.com/repos/$repo/commits/main" -Headers @{ Accept = 'application/vnd.github.sha'; 'User-Agent' = 'Nimbus' } -TimeoutSec 15)".Trim()
    }
    catch { Write-Note "commit lookup failed (rate limit or offline?): $($_.Exception.Message)" }
    if ($sha -match '^[0-9a-f]{40}$') { $ref = $sha; $label = $sha.Substring(0, 7) }
    else { $sha = 'main'; $ref = 'refs/heads/main'; $label = 'main' }

    $work = Join-Path $verifyRoot "$label-$(Get-Date -Format HHmmss)"
    [void](New-Item -ItemType Directory -Path $work -Force)
    $zip = Join-Path $work 'source.zip'
    Invoke-WebRequest "https://github.com/$repo/archive/$ref.zip" -OutFile $zip
    Expand-Archive -LiteralPath $zip -DestinationPath $work
    $root = (Get-ChildItem -LiteralPath $work -Directory | Select-Object -First 1).FullName

    foreach ($file in 'Start-Nimbus.ps1', 'Start-Workbench.ps1', 'src/Native.ps1', 'src/Model.ps1', 'src/Realtime.ps1', 'src/Guard.psm1', 'tests/Guard.Tests.ps1', 'tests/Core.Tests.ps1',
        'proof/Test-Model.ps1', 'proof/Test-Agent.ps1', 'proof/Test-Realtime.ps1', 'proof/Test-Qwen4.ps1', 'proof/mock_bailian.py', 'proof/mock_realtime.py', 'proof/scenarios.json', 'proof/Test-Dialog.ps1', 'proof/Test-Optimize.ps1', 'proof/Test-Omni.ps1', 'proof/Test-Latency.ps1', 'proof/mock_latency.py', 'proof/Test-LiveRealtime.ps1', 'proof/Measure-Speed.ps1', 'proof/Start-Sim.ps1', 'proof/virtual-desktop.ps1',
        'workbench/Nimbus.Workbench.csproj', 'workbench/Program.cs', 'workbench/ConPty.cs', 'workbench/Screen.cs', 'workbench/web/page.html') {
        if (-not (Test-Path -LiteralPath (Join-Path $root $file))) { throw "Missing $file" }
    }

    # ---- 2. syntax -------------------------------------------------------------------------
    $scripts = @(Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object Extension -in '.ps1', '.psm1')
    foreach ($script in $scripts) {
        $errors = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($script.FullName, [ref]$null, [ref]$errors)
        if ($errors) { throw "$($script.Name):$($errors[0].Extent.StartLineNumber) $($errors[0].Message)" }
    }
    Write-Ok "AST: $($scripts.Count) files, 0 errors"

    if (Get-Module -ListAvailable PSScriptAnalyzer) {
        $findings = @($scripts | ForEach-Object { Invoke-ScriptAnalyzer -Path $_.FullName -Severity Error })
        if ($findings.Count) { $findings | Format-Table | Out-Host; throw 'PSScriptAnalyzer reported errors' }
        Write-Ok 'PSScriptAnalyzer (errors only)'
    }
    else { Write-Skip 'PSScriptAnalyzer: not installed (optional)' }

    # ---- 3. unit tests: Pester 5, or the built-in self test when Pester cannot be had -------
    $pesterManifest = Get-NimbusPester -Cache (Join-Path $base 'tools\Pester') -Version $pesterVersion -NoInstall $noInstall
    if ($pesterManifest) {
        # Windows PowerShell ships Pester 3.4; a loaded 3.x would shadow version 5.
        Remove-Module Pester -Force -ErrorAction Ignore
        Import-Module $pesterManifest -Force
        $result = Invoke-Pester -Path (Join-Path $root 'tests') -PassThru
        if ($result.FailedCount -or $result.PassedCount -eq 0) { throw 'Pester failed' }
        Write-Ok "Pester $((Get-Module Pester).Version): $($result.PassedCount) tests"
    }
    else {
        Write-Host 'WARN Pester 5 unavailable; running the built-in Guard self test instead.' -ForegroundColor Yellow
        Import-Module (Join-Path $root 'src/Guard.psm1') -Force
        $cases = @(Invoke-NimbusGuardSelfTest)
        $failed = @($cases | Where-Object { -not $_.Passed })
        foreach ($case in $failed) { Write-Host "  FAIL $($case.Name)" -ForegroundColor Red }
        if ($failed.Count -or $cases.Count -eq 0) { throw 'Guard self test failed' }
        Write-Ok "Guard self test: $($cases.Count) cases (fallback)"
    }

    # ---- 3b. end-to-end: real agent + model client against the local mock (needs Python) ----
    # The Microsoft Store alias exists without Python installed, so ask each candidate for its version.
    $pythonOk = [bool]('python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } })
    if ($pythonOk) {
        foreach ($test in 'proof/Test-Model.ps1', 'proof/Test-Agent.ps1', 'proof/Test-Realtime.ps1', 'proof/Test-Qwen4.ps1', 'proof/Test-Dialog.ps1', 'proof/Test-Optimize.ps1', 'proof/Test-Omni.ps1', 'proof/Test-Latency.ps1') {
            & (Get-Process -Id $PID).Path -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root $test)
            if ($LASTEXITCODE -ne 0) { throw "$test failed" }
            Write-Ok $test
        }
    }
    else { Write-Skip 'end-to-end tests: Python 3 not installed (optional)' }

    # ---- 4. build the Workbench ------------------------------------------------------------
    $pwsh = (Get-Process -Id $PID).Path
    if (-not (Test-NimbusDotnet8)) {
        if ($noInstall -or -not (Get-Command winget -ErrorAction Ignore)) { throw '.NET 8 SDK required: winget install Microsoft.DotNet.SDK.8' }
        Write-Note 'installing the .NET 8 SDK with winget (a UAC prompt may appear)'
        & winget install --id Microsoft.DotNet.SDK.8 -e --silent --accept-package-agreements --accept-source-agreements
        $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
        if (-not (Test-NimbusDotnet8)) { throw '.NET 8 SDK install did not complete. Install it manually, then rerun: winget install Microsoft.DotNet.SDK.8' }
    }
    & $pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'Start-Workbench.ps1') -BuildOnly
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    Write-Ok 'dotnet build'

    # ---- 5. CSWSH check against the real host ----------------------------------------------
    # Rejected handshakes are 403, accepted non-upgrade requests are 400.
    $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
    $token = [Convert]::ToHexString([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    $env:NIMBUS_WB_TOKEN = $token
    try { $server = Start-Process (Join-Path $base 'workbench-bin\Nimbus.Workbench.exe') -ArgumentList "$port", "`"$pwsh`"" -WindowStyle Hidden -PassThru }
    finally { Remove-Item Env:NIMBUS_WB_TOKEN }
    try {
        # Wait for the listener instead of a fixed sleep: a cold first start can take several seconds.
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        $ready = $false
        while (-not $ready -and -not $server.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            $client = [System.Net.Sockets.TcpClient]::new()
            try { $client.Connect([System.Net.IPAddress]::Loopback, $port); $ready = $true }
            catch { Start-Sleep -Milliseconds 200 }
            finally { $client.Dispose() }
        }
        if (-not $ready) { throw 'Workbench did not start listening within 15 seconds' }

        $good = "http://127.0.0.1:$port"
        foreach ($case in @(
                @{ Origin = $good; Token = $token; Expect = 400 }
                @{ Origin = 'https://evil.example'; Token = $token; Expect = 403 }
                @{ Origin = $good; Token = 'wrong'; Expect = 403 })) {
            $response = Invoke-WebRequest "$good/ws/video" -SkipHttpErrorCheck -SkipHeaderValidation -Headers @{ Origin = $case.Origin; 'Sec-WebSocket-Protocol' = "nimbus.$($case.Token)" }
            if ([int]$response.StatusCode -ne $case.Expect) { throw "Handshake check: expected $($case.Expect), got $($response.StatusCode)" }
        }
        Write-Ok 'Origin/token checks'
    }
    finally { if (-not $server.HasExited) { $server.Kill($true) } }

    Write-Host "Verified $sha in $root" -ForegroundColor Cyan
    if ($env:NIMBUS_VERIFY_NOLAUNCH) { return }
    & $pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'Start-Workbench.ps1')
}
