# Nimbus 7.0（Rust · DeepSeek-V4.1-Flash-1214）一键安装 / 更新 / 启动 —— PowerShell 7 · Windows 10/11
#   irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
# 没有 Key 时脚本会提示粘贴一次（DPAPI 加密保存在本机，之后不再问）。
# 开关（环境变量）：
#   $env:DEEPSEEK_API_KEY='sk-…'   DeepSeek API Key（https://platform.deepseek.com/api_keys）
#   $env:NIMBUS_UNLEASHED='1'      全性能档（不改变确认策略）
#   $env:NIMBUS_SELFTEST='1'       安装后运行真机点击精度自检
#   $env:NIMBUS_NOPROBE='1'        跳过安装后的 DeepSeek 真实连通验证（连通 + 坐标校准，消耗约 1 万 Token）
#   $env:NIMBUS_BUILD='1'          强制本地编译（不下载 GitHub Release）

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $script:probeFailed = $false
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
        $winget = [bool](Get-Command winget -ErrorAction Ignore)   # Windows 10 LTSC / 旧版可能没有 winget
        if (-not (Get-Command cargo -ErrorAction Ignore)) {
            Write-Host '  * Installing Rust (rustup)...' -ForegroundColor Cyan
            if ($winget) { winget install --id Rustlang.Rustup -e --silent --accept-package-agreements --accept-source-agreements | Out-Host }
            else {
                $init = Join-Path $temp 'rustup-init.exe'
                Invoke-WebRequest 'https://win.rustup.rs/x86_64' -OutFile $init
                & $init -y --profile minimal --default-toolchain stable-x86_64-pc-windows-msvc | Out-Host
            }
            Update-Path
        }
        $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
        $vc = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
        if (-not $vc) {
            Write-Host '  * Installing Visual Studio C++ Build Tools (several GB, UAC prompt)...' -ForegroundColor Cyan
            $vsArgs = '--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
            if ($winget) { winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-package-agreements --accept-source-agreements --override $vsArgs | Out-Host }
            else {
                $vs = Join-Path $temp 'vs_buildtools.exe'
                Invoke-WebRequest 'https://aka.ms/vs/17/release/vs_buildtools.exe' -OutFile $vs
                Start-Process $vs -ArgumentList $vsArgs -Verb RunAs -Wait
            }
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
        if ($probe -and "$probe" -notmatch 'pub mod deepseek;') { throw "Commit $($sha.Substring(0, 7)) is not the DeepSeek version yet: upload every listed file to GitHub first (core/src/deepseek.rs, core/src/prompt.rs and core/src/lib.rs)" }
        foreach ($check in @(@('Cargo.toml', '7.0.0'), @('Cargo.lock', '7.0.0'), @('core/src/lib.rs', 'pub mod deepseek;'), @('core/src/deepseek.rs', 'deepseek-flash'),
            @('core/src/prompt.rs', 'Never write a call as text'), @('core/src/image.rs', 'pub fn upload_size'), @('core/src/space.rs', '1450.0'), @('core/src/policy.rs', 'CONFIG_VERSION: i64 = 6'),
            @('app/src/model.rs', 'complete_with'), @('app/src/agent.rs', 'last.reasoning'), @('app/src/tools.rs', 'zoom_point(win::screen(), region'),
            @('app/src/config.rs', 'deepseekSecret'), @('app/src/server.rs', 'costUsd'), @('app/src/main.rs', 'DEEPSEEK_API_KEY'), @('app/src/vision.rs', 'upload_size'),
            @('app/src/net.rs', 'deepseek::is_official'), @('app/src/selftest.rs', 'DeepSeek-V4.1-Flash'), @('ui/index.html', 'DeepSeek-V4.1-Flash-1214'), @('ui/app.js', 'costUsd'),
            @('core/src/deepseek.rs', 'fn server_confirmed_end'), @('app/src/agent.rs', 'reuse_image: true'), @('app/src/tools.rs', 'self.tree.window == window'),
            @('core/src/policy.rs', 'static CLOCK'), @('core/src/text.rs', 'static ELEMENT_INDEX'),
            @('core/src/ril.rs', 'pub struct ProgramArg'), @('core/src/lib.rs', 'pub mod ril;'), @('core/src/deepseek.rs', 'fn stream_ril'), @('core/src/prompt.rs', 'offers_ril'),
            @('app/src/agent.rs', 'fn brief'), @('app/src/model.rs', 'c.flag("ril")'), @('app/src/config.rs', '"ril": true'), @('ui/index.html', 'name="ril"'), @('ui/app.js', 'f.ril.checked'),
            @('core/src/deepseek.rs', 'pub fn pick_route'), @('app/src/net.rs', 'deepseek::pick_route'), @('app/src/model.rs', 'deepseek::retry_delay'), @('app/src/agent.rs', 'model::STREAM_LOST'))) {
            $body = try { "$((Invoke-WebRequest "https://raw.githubusercontent.com/$repo/$sha/$($check[0])" -Headers $headers).Content)" } catch { 'missing' }
            if ($body -eq 'missing' -or $body -notmatch [regex]::Escape($check[1])) { throw "Commit $($sha.Substring(0, 7)) is only partly updated: $($check[0]) is missing or still the old file" }
        }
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

        # Key：环境变量 > 已保存 > 当场粘贴；一律用 DPAPI 加密保存，之后从桌面快捷方式启动也能用
        $saved = try { (Get-Content (Join-Path $env:APPDATA 'Nimbus\config.json') -Raw | ConvertFrom-Json).deepseekSecret } catch { $null }
        if (-not $env:DEEPSEEK_API_KEY -and -not $saved -and [Environment]::UserInteractive) {
            $typed = Read-Host -MaskInput '  ? Paste your DeepSeek API Key (platform.deepseek.com/api_keys), or press Enter to set it later'
            if ($typed) { $env:DEEPSEEK_API_KEY = $typed.Trim() }
        }
        if ($env:DEEPSEEK_API_KEY) {
            $p = Start-Process $exe -ArgumentList 'save-key' -Wait -PassThru
            if ($p.ExitCode -ne 0) { Write-Host '  ! Could not save the API Key; enter it in Settings' -ForegroundColor Yellow }
        }

        # 用真实 Key 验证模型与动作解析：与正式任务走同一条代码路径
        if (-not $env:NIMBUS_NOPROBE -and ($env:DEEPSEEK_API_KEY -or $saved)) {
            Write-Host '  * Verifying DeepSeek-V4.1-Flash-1214 with your key...' -ForegroundColor Cyan
            $report = Join-Path $base 'probe.txt'
            Remove-Item $report -Force -ErrorAction Ignore
            $probe = Start-Process $exe -ArgumentList 'probe' -PassThru
            if (-not $probe.WaitForExit(150000)) { $probe.Kill() }
            $text = if (Test-Path $report) { "$(Get-Content $report -Raw)".Trim() } else { 'FAIL no probe report' }
            $color = if (-not $text.StartsWith('OK')) { 'Red' } elseif ($text.Contains('WARNING')) { 'Yellow' } else { 'Green' }
            Write-Host "  $text" -ForegroundColor $color
            $script:probeFailed = -not $text.StartsWith('OK')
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
        if ($script:probeFailed) { Write-Host '  ! The app started but the model check FAILED: see the red line above (key, balance or network) before giving it tasks' -ForegroundColor Yellow }
        if (-not $env:DEEPSEEK_API_KEY -and -not $saved) { Write-Host "  * Open Settings and save your DeepSeek API Key (https://platform.deepseek.com/api_keys), then verify with: & '$exe' probe | Out-Null; Get-Content '$base\probe.txt'" -ForegroundColor Cyan }
    }
    catch { Write-Host "  [FAILED] $($_.Exception.Message)" -ForegroundColor Red }
    finally { Remove-Item $temp -Recurse -Force -ErrorAction Ignore }
}
