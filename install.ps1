# Nimbus 5（Rust · 千问 gui-plus-2026-02-26 · 北京站）一键安装 / 更新 / 启动 —— PowerShell 7
#   irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
# 开关（环境变量）：
#   $env:NIMBUS_UNLEASHED='1'   全性能档（不改变确认策略）
#   $env:NIMBUS_SELFTEST='1'    安装后运行真机点击精度自检
#   $env:NIMBUS_NOPROBE='1'     跳过安装后的 GUI-Plus 真实连通验证（验证消耗约 2 千 Token）
#   $env:NIMBUS_BUILD='1'       强制本地编译（不下载 GitHub Release）
#   $env:DASHSCOPE_API_KEY='sk-…'           阿里云百炼北京地域 API Key（也可启动后在设置里填，DPAPI 加密保存）
#   $env:DASHSCOPE_WORKSPACE_ID='llm-…'     可选：业务空间 ID，走北京专属域名

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $repo = 'bizuming1-ui/111'
    if ($PSVersionTable.PSVersion.Major -lt 7) { Write-Host 'Run this in PowerShell 7 (winget install Microsoft.PowerShell)' -ForegroundColor Yellow; return }
    if (-not $IsWindows) { Write-Host 'Nimbus supports Windows 10/11 only' -ForegroundColor Yellow; return }

    $base = Join-Path $env:LOCALAPPDATA 'Nimbus'
    $dir = Join-Path $base 'rust'          # 旧 PowerShell 版所在的 app\ 不动，可随时回退
    $temp = Join-Path $base "staging-$([Guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $dir, $temp -Force | Out-Null
    $headers = @{ 'User-Agent' = 'Nimbus' }

    function Update-Path { $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User') + ";$env:USERPROFILE\.cargo\bin" }

    function Get-Prebuilt([string]$sha, [string]$out) {
        $tag = "build-$($sha.Substring(0, 7))"
        $url = "https://github.com/$repo/releases/download/$tag"
        $deadline = (Get-Date).AddMinutes(12)
        $grace = (Get-Date).AddSeconds(60)   # 刚推送时 Actions 任务可能还没建立
        while ($true) {
            try {
                Invoke-WebRequest "$url/nimbus.exe" -OutFile $out
                Invoke-WebRequest "$url/nimbus.exe.sha256" -OutFile "$out.sha256"
                $want = "$(Get-Content "$out.sha256" -Raw)".Trim()
                if ((Get-FileHash $out -Algorithm SHA256).Hash -ne $want) { throw 'checksum mismatch' }
                return $true
            }
            catch {
                # GitHub Actions 还在编译就等它；没有 Actions 或编译失败则退回本地编译
                $runs = try { (Invoke-RestMethod "https://api.github.com/repos/$repo/actions/runs?head_sha=$sha" -Headers $headers).workflow_runs } catch { @() }
                $pending = @($runs | Where-Object status -ne 'completed').Count -or (-not @($runs).Count -and (Get-Date) -lt $grace)
                if (-not $pending -or (Get-Date) -gt $deadline) { return $false }
                Write-Host '  * Waiting 20 s for GitHub Actions to publish the build...' -ForegroundColor DarkGray
                Start-Sleep 20
            }
        }
    }

    function Build-Local([string]$ref, [string]$out) {
        Update-Path
        if (-not (Get-Command cargo -ErrorAction Ignore)) {
            Write-Host '  * Installing Rust (winget Rustlang.Rustup)...' -ForegroundColor Cyan
            winget install --id Rustlang.Rustup -e --silent --accept-package-agreements --accept-source-agreements | Out-Host
            Update-Path
        }
        $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
        $vc = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
        if (-not $vc) {
            Write-Host '  * Installing Visual Studio C++ Build Tools (several GB, UAC prompt)...' -ForegroundColor Cyan
            winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-package-agreements --accept-source-agreements --override '--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended' | Out-Host
        }
        & rustup toolchain install stable-x86_64-pc-windows-msvc --profile minimal | Out-Host
        $zip = Join-Path $temp 'source.zip'
        Invoke-WebRequest "https://github.com/$repo/archive/$ref.zip" -OutFile $zip
        Expand-Archive $zip $temp -Force
        $source = (Get-ChildItem $temp -Directory | Select-Object -First 1).FullName
        Write-Host '  * Compiling (first time takes a few minutes)...' -ForegroundColor Cyan
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        $env:CARGO_TARGET_DIR = Join-Path $base 'target'
        & cargo +stable-x86_64-pc-windows-msvc build --release -p nimbus --manifest-path (Join-Path $source 'Cargo.toml') | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed (see messages above)' }
        Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\nimbus.exe') $out -Force
    }

    # GitHub API 匿名访问每小时只有 60 次，超限返回 403：改从提交订阅源读最新提交号
    function Get-LatestSha {
        try { return "$(Invoke-RestMethod "https://api.github.com/repos/$repo/commits/main" -Headers ($headers + @{ Accept = 'application/vnd.github.sha' }))".Trim() }
        catch {
            $feed = (Invoke-WebRequest "https://github.com/$repo/commits/main.atom" -Headers $headers).Content
            if ("$feed" -match 'Commit/([0-9a-f]{40})') { return $Matches[1] }
            throw
        }
    }

    try {
        $sha = Get-LatestSha
        Write-Host "  * Latest commit $($sha.Substring(0, 7))" -ForegroundColor DarkGray
        $probe = try { (Invoke-WebRequest "https://raw.githubusercontent.com/$repo/$sha/core/src/lib.rs" -Headers $headers).Content } catch { '' }
        if ($probe -and "$probe" -notmatch 'pub mod qwen;') { throw "Commit $($sha.Substring(0, 7)) is not the 5.0 code yet: overwrite every listed file on GitHub first (core/src/qwen.rs must exist and core/src/lib.rs must declare 'pub mod qwen;')" }
        $model = try { (Invoke-WebRequest "https://raw.githubusercontent.com/$repo/$sha/app/src/model.rs" -Headers $headers).Content } catch { '' }
        if ($model -and "$model" -notmatch 'x-dashscope-gui-session-id') { throw "Commit $($sha.Substring(0, 7)) is only partly updated: app/src/model.rs is still the old file" }
        $new = Join-Path $temp 'nimbus.exe'
        if ($env:NIMBUS_BUILD -or -not (Get-Prebuilt $sha $new)) { Build-Local $sha $new }

        $version = & $new version | Out-String
        if ($version -notmatch '^nimbus \d') { throw 'The new executable does not run on this PC' }

        Get-Process nimbus -ErrorAction Ignore | Stop-Process -Force
        Get-CimInstance Win32_Process -Filter "Name = 'pwsh.exe' OR Name = 'msedge.exe' OR Name = 'chrome.exe'" -ErrorAction Ignore |
            Where-Object { $_.ProcessId -ne $PID -and ($_.CommandLine -like "*$base\app\Start-Nimbus.ps1*" -or $_.CommandLine -like "*$base\browser*") } |
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction Ignore }
        Start-Sleep -Milliseconds 500
        $exe = Join-Path $dir 'nimbus.exe'
        if (Test-Path $exe) { Copy-Item $exe "$exe.old" -Force }
        Copy-Item $new $exe -Force

        # 混合显卡笔记本上，跑在独显的进程无法使用 DXGI 桌面复制（只能退回慢的 GDI）。
        # 默认让本程序用集显；你在“设置 > 显示 > 显示卡”里自己选过的话保持不动。
        try {
            $gpu = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
            if (-not (Test-Path $gpu)) { New-Item -Path $gpu -Force | Out-Null }
            if ($null -eq (Get-Item $gpu).GetValue($exe)) { New-ItemProperty -Path $gpu -Name $exe -Value 'GpuPreference=1;' -PropertyType String | Out-Null }
        }
        catch { Write-Host "  ! GPU preference not set: $($_.Exception.Message)" -ForegroundColor Yellow }

        $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Nimbus.lnk'))
        $shortcut.TargetPath = $exe
        $shortcut.WorkingDirectory = $base
        $shortcut.Save()

        if ($env:NIMBUS_SELFTEST) {
            Write-Host '  * Precision self-test (do not touch the mouse)...' -ForegroundColor Cyan
            Start-Process $exe -ArgumentList 'selftest' -Wait
            Get-Content (Join-Path $base 'selftest.txt') | Out-Host
        }

        # 用真实 Key 验证会话配置与工具调用：与正式任务走同一条代码路径
        $saved = try { (Get-Content (Join-Path $env:APPDATA 'Nimbus\config.json') -Raw | ConvertFrom-Json).dashscopeSecret } catch { $null }
        if (-not $env:NIMBUS_NOPROBE -and ($env:DASHSCOPE_API_KEY -or $saved)) {
            Write-Host '  * Verifying GUI-Plus with your key...' -ForegroundColor Cyan
            $report = Join-Path $base 'probe.txt'
            Remove-Item $report -Force -ErrorAction Ignore
            $probe = Start-Process $exe -ArgumentList 'probe' -PassThru
            # 首次连接可能要逐个定位服务端不接受的工具，之后走缓存
            if (-not $probe.WaitForExit(150000)) { $probe.Kill() }
            $text = if (Test-Path $report) { "$(Get-Content $report -Raw)".Trim() } else { 'FAIL no probe report' }
            Write-Host "  $text" -ForegroundColor ($text.StartsWith('OK') ? 'Green' : 'Red')
            $log = Join-Path $env:APPDATA 'Nimbus\session.log'
            if (-not $text.StartsWith('OK') -and (Test-Path $log)) {
                Write-Host "  ! Last lines of $log (the app will still start):" -ForegroundColor Yellow
                Get-Content $log -Tail 30 | ForEach-Object { Write-Host "    $_" -ForegroundColor DarkGray }
            }
        }

        $ready = Join-Path $temp 'ready.txt'
        $arguments = @('--ready-file', "`"$ready`"")
        if ($env:NIMBUS_UNLEASHED) { $arguments += '--unleashed' }
        if ($env:NIMBUS_LOCAL_URL) { $arguments += @('--local-url', $env:NIMBUS_LOCAL_URL) }
        $process = Start-Process $exe -ArgumentList $arguments -WorkingDirectory $base -PassThru
        for ($i = 0; $i -lt 150 -and -not (Test-Path $ready) -and -not $process.HasExited; $i++) { Start-Sleep -Milliseconds 200 }
        $status = if (Test-Path $ready) { "$(Get-Content $ready -Raw)".Trim() } else { 'no response' }
        if ($status -ne 'ok') { throw "Nimbus did not start: $status (see $base\launch.log)" }
        Write-Host "  [OK] Nimbus is running ($($version.Trim()), commit $($sha.Substring(0, 7))); desktop shortcut created" -ForegroundColor Green
        if (-not $env:DASHSCOPE_API_KEY -and -not $saved) { Write-Host "  * Open Settings and save your DashScope Beijing API Key (https://bailian.console.aliyun.com), then verify with: & '$exe' probe | Out-Null; Get-Content '$base\probe.txt'" -ForegroundColor Cyan }
    }
    catch { Write-Host "  [FAILED] $($_.Exception.Message)" -ForegroundColor Red }
    finally { Remove-Item $temp -Recurse -Force -ErrorAction Ignore }
}
