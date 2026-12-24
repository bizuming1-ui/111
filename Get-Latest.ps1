# 拉取 GitHub 最新提交到当前目录下的 111 文件夹（只拉代码，不安装、不启动）
#   irm https://api.github.com/repos/bizuming1-ui/111/contents/Get-Latest.ps1 -Headers @{ Accept = 'application/vnd.github.raw' } | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 7) { throw '请使用 PowerShell 7 运行' }
    $repo = 'bizuming1-ui/111'
    $target = Join-Path $PWD.ProviderPath '111'
    # 先按提交号下载（避免分支压缩包缓存）；API 限流时退回 main 分支
    $ref = 'refs/heads/main'
    $label = 'main 分支'
    try {
        $sha = "$(Invoke-RestMethod "https://api.github.com/repos/$repo/commits/main" -Headers @{ Accept = 'application/vnd.github.sha'; 'User-Agent' = 'Nimbus' } -TimeoutSec 15)".Trim()
        if ($sha -match '^[0-9a-f]{40}$') { $ref = $sha; $label = $sha.Substring(0, 7) }
    }
    catch { Write-Host '查询提交号失败（可能被 GitHub 限流），改为下载 main 分支' -ForegroundColor Yellow }
    $temp = Join-Path ([IO.Path]::GetTempPath()) "nimbus-$([Guid]::NewGuid().ToString('N'))"
    try {
        [void](New-Item -ItemType Directory -Path $temp)
        Invoke-WebRequest "https://github.com/$repo/archive/$ref.zip" -OutFile (Join-Path $temp 'source.zip')
        Expand-Archive -LiteralPath (Join-Path $temp 'source.zip') -DestinationPath $temp
        $source = (Get-ChildItem -LiteralPath $temp -Directory | Select-Object -First 1).FullName
        # 不删除现有文件夹：旧内容改名保留
        if (Test-Path -LiteralPath $target) {
            $backup = "$target.old-$(Get-Date -Format yyyyMMdd-HHmmss)"
            Move-Item -LiteralPath $target -Destination $backup
            Write-Host "原文件夹已保留为 $backup"
        }
        Copy-Item -LiteralPath $source -Destination $target -Recurse
        Write-Host "已拉取 $label 到 $target" -ForegroundColor Green
    }
    finally { Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction Ignore }
}
