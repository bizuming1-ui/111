# Nimbus 一键安装 / 更新 / 启动（PowerShell 7）
#   irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $repo = 'bizuming1-ui/111'
    $branch = 'main'

    if ($PSVersionTable.PSVersion.Major -lt 7) {
        Write-Host '请使用 PowerShell 7 运行（winget install Microsoft.PowerShell）' -ForegroundColor Yellow
        return
    }
    if (-not $IsWindows) {
        Write-Host 'Nimbus 目前仅支持 Windows 10/11' -ForegroundColor Yellow
        return
    }

    $base = Join-Path $env:LOCALAPPDATA 'Nimbus'
    $app = Join-Path $base 'app'
    $temp = Join-Path ([IO.Path]::GetTempPath()) "nimbus-$([Guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $temp -Force | Out-Null

    try {
        Write-Host "  ◆ 正在从 github.com/$repo 拉取代码…" -ForegroundColor Cyan
        $zip = Join-Path $temp 'source.zip'
        Invoke-WebRequest -Uri "https://github.com/$repo/archive/refs/heads/$branch.zip" -OutFile $zip
        Expand-Archive -Path $zip -DestinationPath $temp -Force
        $source = (Get-ChildItem -Path $temp -Directory | Select-Object -First 1).FullName

        $launcher = Join-Path $source 'Start-Nimbus.ps1'
        if (-not (Test-Path $launcher)) { throw '仓库中缺少 Start-Nimbus.ps1，请确认所有文件已上传到仓库根目录' }
        foreach ($required in 'src/Native.ps1', 'src/Desktop.ps1', 'src/Tools.ps1', 'src/DeepSeek.ps1', 'src/Agent.ps1', 'src/Config.ps1', 'src/Server.ps1', 'ui/index.html', 'ui/app.css', 'ui/app.js') {
            if (-not (Test-Path (Join-Path $source $required))) { throw "仓库中缺少 $required" }
        }

        Write-Host '  ◆ 正在安装…' -ForegroundColor Cyan
        if (Test-Path $app) { Remove-Item -Path $app -Recurse -Force }
        New-Item -ItemType Directory -Path $base -Force | Out-Null
        Move-Item -Path $source -Destination $app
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

        Start-Process -FilePath $pwsh -ArgumentList $arguments -WindowStyle Hidden
        Write-Host '  ✓ Nimbus 已启动，桌面快捷方式已创建' -ForegroundColor Green
    }
    catch {
        Write-Host "  ✗ 安装失败: $($_.Exception.Message)" -ForegroundColor Red
    }
    finally {
        Remove-Item -Path $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
