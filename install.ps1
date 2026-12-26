# Nimbus 一键安装 / 更新 / 启动（PowerShell 7）
#   irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
#
# 开关（管道给 iex 时只能用环境变量）：
#   $env:NIMBUS_UNLEASHED = '1'   全性能档（speed=turbo、并行路由等，不改变确认策略）
#   $env:NIMBUS_NOTOOLS   = '1'   不检测 / 不安装任何开发工具

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $repo = 'bizuming1-ui/111'
    $branch = 'main'

    if ($PSVersionTable.PSVersion.Major -lt 7) {
        Write-Host 'Run this in PowerShell 7 (winget install Microsoft.PowerShell)' -ForegroundColor Yellow
        return
    }
    if (-not $IsWindows) {
        Write-Host 'Nimbus supports Windows 10/11 only' -ForegroundColor Yellow
        return
    }

    $base = Join-Path $env:LOCALAPPDATA 'Nimbus'
    $app = Join-Path $base 'app'

    # ── 语言环境与编辑器：先检测，缺了才用 winget 安装。运行应用本身只需要 PowerShell 7 + Edge/Chrome，
    #    这些工具用于编译工作台（.NET 8）、运行端到端测试（Python 3）和改代码（Git、VS Code），
    #    装不上只提示，不影响应用安装
    function Update-NimbusPath {
        $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
    }
    function Test-NimbusTool([string]$tool) {
        switch ($tool) {
            'git' { return [bool](Get-Command git -ErrorAction Ignore) }
            'dotnet8' {
                if (-not (Get-Command dotnet -ErrorAction Ignore)) { return $false }
                return [bool](@(& dotnet --list-sdks 2>$null) | Where-Object { $_ -match '^(\d+)\.' -and [int]$Matches[1] -ge 8 })
            }
            # 微软商店的占位 python.exe 不算已安装：要求能报出版本号
            'python' { return [bool]('python', 'python3', 'py' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } }) }
            'vscode' { return [bool](Get-Command code -ErrorAction Ignore) -or (Test-Path "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe") -or (Test-Path "$env:ProgramFiles\Microsoft VS Code\Code.exe") }
        }
    }
    function Install-NimbusToolchain {
        $tools = @(
            @{ Key = 'git'; Name = 'Git'; Id = 'Git.Git' }
            @{ Key = 'dotnet8'; Name = '.NET 8 SDK (C#)'; Id = 'Microsoft.DotNet.SDK.8' }
            @{ Key = 'python'; Name = 'Python 3'; Id = 'Python.Python.3.12' }
            @{ Key = 'vscode'; Name = 'Visual Studio Code'; Id = 'Microsoft.VisualStudioCode' }
        )
        $winget = Get-Command winget -ErrorAction Ignore
        foreach ($tool in $tools) {
            if (Test-NimbusTool $tool.Key) { Write-Host "  [OK]      $($tool.Name)" -ForegroundColor Green; continue }
            if (-not $winget) { Write-Host "  [MISSING] $($tool.Name): winget not found; install 'App Installer' from the Microsoft Store, then rerun" -ForegroundColor Yellow; continue }
            Write-Host "  [INSTALL] $($tool.Name) (winget $($tool.Id); a UAC prompt may appear)" -ForegroundColor Cyan
            & winget install --id $tool.Id -e --silent --accept-package-agreements --accept-source-agreements | Out-Host
            $code = $LASTEXITCODE
            Update-NimbusPath
            if (Test-NimbusTool $tool.Key) { Write-Host "  [OK]      $($tool.Name)" -ForegroundColor Green }
            else { Write-Host "  [FAILED]  $($tool.Name) (winget exit $code). Nimbus still works; install it later with: winget install --id $($tool.Id) -e" -ForegroundColor Yellow }
        }
    }
    if ($env:NIMBUS_NOTOOLS) { Write-Host '  * Toolchain check skipped (NIMBUS_NOTOOLS)' -ForegroundColor DarkGray }
    else {
        Write-Host '  * Checking languages and editor...' -ForegroundColor Cyan
        try { Install-NimbusToolchain } catch { Write-Host "  [WARN] toolchain check failed: $($_.Exception.Message)" -ForegroundColor Yellow }
    }
    # 解压到安装目录同一磁盘，避免 TEMP 在其他盘时无法移动文件夹
    $temp = Join-Path $base "staging-$([Guid]::NewGuid().ToString('N'))"
    $backup = Join-Path $base 'app.old'
    New-Item -ItemType Directory -Path $temp -Force | Out-Null

    try {
        Write-Host "  * Downloading from github.com/$repo ..." -ForegroundColor Cyan
        $zip = Join-Path $temp 'source.zip'
        # 先查最新提交号再按提交下载，避免分支压缩包的缓存拿到旧代码；查询失败则退回分支下载
        $ref = "refs/heads/$branch"
        try {
            $sha = "$(Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/commits/$branch" -Headers @{ Accept = 'application/vnd.github.sha'; 'User-Agent' = 'Nimbus' } -TimeoutSec 10)".Trim()
            if ($sha -match '^[0-9a-f]{40}$') { $ref = $sha; Write-Host "  * Latest commit $($sha.Substring(0, 7))" -ForegroundColor DarkGray }
        }
        catch {}
        Invoke-WebRequest -Uri "https://github.com/$repo/archive/$ref.zip" -OutFile $zip
        Expand-Archive -Path $zip -DestinationPath $temp -Force
        $source = (Get-ChildItem -Path $temp -Directory | Select-Object -First 1).FullName

        $launcher = Join-Path $source 'Start-Nimbus.ps1'
        if (-not (Test-Path $launcher)) { throw 'Start-Nimbus.ps1 missing; upload all files to the repository root' }
        foreach ($required in 'src/Native.ps1', 'src/Desktop.ps1', 'src/Tools.ps1', 'src/Skills.ps1', 'src/Model.ps1', 'src/Realtime.ps1', 'src/Live.ps1', 'src/Agent.ps1', 'src/Guard.psm1', 'src/Config.ps1', 'src/Server.ps1', 'ui/index.html', 'ui/app.css', 'ui/app.js') {
            if (-not (Test-Path (Join-Path $source $required))) { throw "Repository is missing $required" }
        }
        # 替换旧版本之前先体检：上传时贴错文件、漏传模块都在这里拦下
        foreach ($script in Get-ChildItem -Path $source -Recurse -Filter *.ps1) {
            $errors = $null
            [void][System.Management.Automation.Language.Parser]::ParseFile($script.FullName, [ref]$null, [ref]$errors)
            if ($errors) { throw "Syntax error in $($script.Name) line $($errors[0].Extent.StartLineNumber): $($errors[0].Message)" }
        }
        if ((Get-Content -LiteralPath (Join-Path $source 'src/Native.ps1') -Raw) -notmatch 'namespace Nimbus') { throw 'src/Native.ps1 has wrong content; check the repository' }
        if ((Get-Content -LiteralPath $launcher -Raw) -notmatch "foreach \(\`$file in ([^)]+?)\)") { throw 'Start-Nimbus.ps1 has wrong content (module list missing)' }
        foreach ($module in $Matches[1] -split ',') {
            $name = $module.Trim(" '")
            if (-not (Test-Path (Join-Path $source "src/$name.ps1"))) { throw "src/$name.ps1 (loaded by Start-Nimbus.ps1) is missing" }
        }

        Write-Host '  * Installing...' -ForegroundColor Cyan
        # 正在运行的旧版本会占用安装目录，导致更新失败
        $markers = "*$(Join-Path $app 'Start-Nimbus.ps1')*", "*$(Join-Path $base 'browser')*"
        Get-CimInstance Win32_Process -Filter "Name = 'pwsh.exe' OR Name = 'msedge.exe' OR Name = 'chrome.exe'" -ErrorAction SilentlyContinue |
            Where-Object { $line = $_.CommandLine; $_.ProcessId -ne $PID -and ($markers | Where-Object { $line -like $_ }) } |
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue; Wait-Process -Id $_.ProcessId -Timeout 5 -ErrorAction SilentlyContinue }

        # 当前目录在安装目录内时无法改名
        if ("$PWD".StartsWith($app, [StringComparison]::OrdinalIgnoreCase)) { Set-Location -LiteralPath $base }

        # 先改名备份，新版本就位后再删除；任何一步失败都还原旧版本
        if (Test-Path $backup) { Remove-Item -Path $backup -Recurse -Force }
        if (Test-Path $app) { Move-Item -Path $app -Destination $backup }
        try { Move-Item -Path $source -Destination $app }
        catch {
            if (Test-Path $backup) { Move-Item -Path $backup -Destination $app }
            throw
        }
        Remove-Item -Path $backup -Recurse -Force -ErrorAction SilentlyContinue
        Get-ChildItem -Path $app -Recurse -File | Unblock-File

        $pwsh = (Get-Process -Id $PID).Path
        $arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$(Join-Path $app 'Start-Nimbus.ps1')`""
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Nimbus.lnk'))
        $link.TargetPath = $pwsh
        $link.Arguments = $arguments
        $link.WorkingDirectory = $app
        $link.WindowStyle = 7
        $link.IconLocation = 'imageres.dll,109'
        $link.Save()

        # 等启动器回报结果，而不是假定启动成功
        $ready = Join-Path $base 'ready.txt'
        Remove-Item -LiteralPath $ready -Force -ErrorAction SilentlyContinue
        # 仅首次启动带上性能参数（写入设置后长期生效，快捷方式无需携带）
        $extra = ''
        if ($env:NIMBUS_UNLEASHED) { $extra += ' -Unleashed' }
        if ($env:NIMBUS_LOCAL_URL -match '^(https://|http://(localhost|127\.0\.0\.1)[:/])[^"\s]*$') { $extra += " -LocalUrl `"$($env:NIMBUS_LOCAL_URL)`"" }
        $process = Start-Process -FilePath $pwsh -ArgumentList "$arguments -ReadyFile `"$ready`"$extra" -WindowStyle Hidden -PassThru
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        $status = ''
        while (-not $status -and $watch.Elapsed.TotalSeconds -lt 60) {
            $exited = $process.HasExited
            if (Test-Path -LiteralPath $ready) { $status = "$(Get-Content -LiteralPath $ready -Raw -ErrorAction SilentlyContinue)".Trim() }
            if ($status -notmatch '^(ok$|error:)') { $status = '' }
            if (-not $status -and $exited) { $status = "error: launcher exited (code $($process.ExitCode))" }
            if (-not $status) { Start-Sleep -Milliseconds 200 }
        }
        if ($status -eq 'ok') { Write-Host '  [OK] Nimbus is running; desktop shortcut created' -ForegroundColor Green }
        elseif ($status) {
            Write-Host "  [FAIL] $($status -replace '^error:\s*', '')" -ForegroundColor Red
            Write-Host "    Log: $(Join-Path $base 'launch.log')" -ForegroundColor DarkGray
        }
        else { Write-Host '  ! Not ready after 60 s; wait or double-click the desktop shortcut' -ForegroundColor Yellow }
        Remove-Item -LiteralPath $ready -Force -ErrorAction SilentlyContinue
    }
    catch {
        Write-Host "  [FAIL] Install failed: $($_.Exception.Message)" -ForegroundColor Red
    }
    finally {
        Remove-Item -Path $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
