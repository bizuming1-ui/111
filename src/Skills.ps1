# Nimbus · 技能（SKILL.md，遵循 agentskills.io 开放格式）与 Agent 角色（AGENT.md）
# 来源三处：内置 <程序>/skills|agents、推荐库 <程序>/catalog、用户安装 %APPDATA%/Nimbus
# 安装的内容只是给模型的文字指南：Agent 的 tools 只能收窄工具范围，任何内容都改不了确认策略

$script:NimbusNamePattern = '^[a-z0-9]+(-[a-z0-9]+)*$'
$script:NimbusMaxItemBytes = 64KB

function ConvertFrom-NimbusMarkdown([string]$content) {
    $text = $content.TrimStart([char]0xFEFF) -replace "`r`n", "`n"
    if ($text -notmatch '(?s)^---\n(.*?)\n---\n?(.*)$') { throw '缺少 --- 包围的头部信息（name、description）' }
    $header = $Matches[1]
    $body = $Matches[2].Trim()
    $meta = @{}
    $last = $null
    foreach ($line in $header -split "`n") {
        if ($line -match '^([A-Za-z][\w-]*):\s*(.*)$') {
            $last = $Matches[1].ToLower()
            $value = $Matches[2].Trim().Trim('"', "'")
            $meta[$last] = if ($value -in '>', '|', '>-', '|-') { '' } else { $value }
        }
        # 多行 description 的续行
        elseif ($last -and $line -match '^\s+(\S.*)$') { $meta[$last] = "$($meta[$last]) $($Matches[1])".Trim() }
    }
    if ("$($meta.name)" -cnotmatch $script:NimbusNamePattern -or $meta.name.Length -gt 64) { throw 'name 只能使用小写字母、数字和连字符（最长 64）' }
    $description = "$($meta.description)".Trim()
    if (-not $description -or $description.Length -gt 1024) { throw 'description 必填且不超过 1024 字' }
    if (-not $body) { throw '正文不能为空' }
    return @{
        name        = $meta.name
        title       = if ($meta.title) { $meta.title } else { $meta.name }
        description = $description
        tools       = @("$($meta.tools)".Trim('[', ']') -split '[,\s]+' | Where-Object { $_ })
        body        = $body
    }
}

function Get-NimbusItemFileName([string]$kind) {
    if ($kind -eq 'skill') { return 'SKILL.md' }
    if ($kind -eq 'agent') { return 'AGENT.md' }
    throw '类型只能是 skill 或 agent'
}

function Read-NimbusItems([string]$folder, [string]$kind, [string]$source) {
    if (-not (Test-Path -LiteralPath $folder)) { return }
    $file = Get-NimbusItemFileName $kind
    foreach ($dir in Get-ChildItem -LiteralPath $folder -Directory | Sort-Object Name) {
        $path = Join-Path $dir.FullName $file
        if (-not (Test-Path -LiteralPath $path)) { continue }
        # 单个损坏的文件不影响其他条目
        try {
            $item = ConvertFrom-NimbusMarkdown (Get-Content -LiteralPath $path -Raw -Encoding utf8)
            if ($item.name -cne $dir.Name) { continue }
            $item.source = $source
            $item
        }
        catch {}
    }
}

# 内置优先：用户安装的同名条目不能顶替内置条目
function Get-NimbusInstalled([string]$kind, [string]$root) {
    $folder = "${kind}s"
    $seen = @{}
    $items = @()
    if ($root) { $items += @(Read-NimbusItems (Join-Path $root $folder) $kind 'builtin') }
    $items += @(Read-NimbusItems (Join-Path (Get-NimbusHome) $folder) $kind 'user')
    foreach ($item in $items) {
        if (-not $seen.ContainsKey($item.name)) { $seen[$item.name] = $true; $item }
    }
}

function Get-NimbusCatalog([string]$kind, [string]$root) {
    Read-NimbusItems (Join-Path $root "catalog/${kind}s") $kind 'catalog'
}

function Get-NimbusAgentProfile([string]$name, [string]$root) {
    if (-not $name -or $name -eq 'general') { return $null }
    return Get-NimbusInstalled 'agent' $root | Where-Object { $_.name -ceq $name } | Select-Object -First 1
}

function Get-NimbusPromptExtras([hashtable]$config) {
    $text = ''
    $agent = Get-NimbusAgentProfile "$($config.agent)" "$($config.root)"
    if ($agent) { $text += "`n当前角色：$($agent.title)`n$($agent.body)`n" }
    $off = @($config.disabledSkills)
    $skills = @(Get-NimbusInstalled 'skill' "$($config.root)" | Where-Object { $_.name -notin $off })
    if ($skills.Count -gt 0) {
        $text += "`n可用技能（任务与某项相符时，先用 load_skill 读取指南再动手）：`n"
        $text += ($skills | ForEach-Object { "- $($_.name): $($_.description)" }) -join "`n"
    }
    return $text
}

function Get-NimbusSkillBody([string]$name, [string]$root, $disabled) {
    $skill = Get-NimbusInstalled 'skill' $root | Where-Object { $_.name -ceq $name -and $_.name -notin @($disabled) } | Select-Object -First 1
    if (-not $skill) { throw "没有名为 $name 的可用技能" }
    return "【技能指南: $($skill.name)】`n$($skill.body)"
}

# 把 GitHub 网页链接换成原始文件链接
function ConvertTo-NimbusRawUrl([string]$url) {
    $url = $url.Trim()
    if ($url -notmatch '^https://') { throw '链接必须以 https:// 开头' }
    if ($url -match '^https://github\.com/([^/]+)/([^/]+)/(blob|tree)/(.+?)/?$') {
        $url = "https://raw.githubusercontent.com/$($Matches[1])/$($Matches[2])/$($Matches[4])"
    }
    return $url
}

function Get-NimbusRemoteItem([string]$url, [string]$kind) {
    $url = ConvertTo-NimbusRawUrl $url
    if ($url -notmatch '\.md$') { $url = "$($url.TrimEnd('/'))/$(Get-NimbusItemFileName $kind)" }
    $client = [System.Net.Http.HttpClient]::new()
    try {
        $client.Timeout = [TimeSpan]::FromSeconds(15)
        $client.MaxResponseContentBufferSize = $script:NimbusMaxItemBytes
        return $client.GetStringAsync($url).GetAwaiter().GetResult()
    }
    finally { $client.Dispose() }
}

function Install-NimbusItem([string]$kind, [string]$content, [string]$root) {
    $file = Get-NimbusItemFileName $kind
    if ([Text.Encoding]::UTF8.GetByteCount($content) -gt $script:NimbusMaxItemBytes) { throw '文件超过 64 KB' }
    $item = ConvertFrom-NimbusMarkdown $content
    $builtin = @(Read-NimbusItems (Join-Path $root "${kind}s") $kind 'builtin') | Where-Object { $_.name -ceq $item.name }
    if ($builtin -or $item.name -eq 'general') { throw "$($item.name) 是内置名称，请换一个" }
    $dir = Join-Path (Get-NimbusHome) "${kind}s/$($item.name)"
    [void](New-Item -ItemType Directory -Path $dir -Force)
    Set-Content -LiteralPath (Join-Path $dir $file) -Value $content -Encoding utf8NoBOM
    return $item.name
}

function Remove-NimbusItem([string]$kind, [string]$name) {
    [void](Get-NimbusItemFileName $kind)
    if ($name -cnotmatch $script:NimbusNamePattern) { throw '名称不合法' }
    $dir = Join-Path (Get-NimbusHome) "${kind}s/$name"
    if (-not (Test-Path -LiteralPath $dir)) { throw '只能删除自己安装的条目' }
    Remove-Item -LiteralPath $dir -Recurse -Force
}

function Get-NimbusLibrary([hashtable]$config, [string]$root) {
    $result = @{ agent = "$($config.agent)"; disabledSkills = @($config.disabledSkills) }
    foreach ($kind in 'skill', 'agent') {
        $installed = @(Get-NimbusInstalled $kind $root)
        $names = @($installed | ForEach-Object name)
        $result["${kind}s"] = @($installed | ForEach-Object { @{ name = $_.name; title = $_.title; description = $_.description; source = $_.source; tools = @($_.tools) } })
        $result["${kind}Catalog"] = @(Get-NimbusCatalog $kind $root | Where-Object { $_.name -notin $names } | ForEach-Object { @{ name = $_.name; title = $_.title; description = $_.description } })
    }
    return $result
}
