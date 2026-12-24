# Nimbus · 本地配置与任务历史（API Key 使用 Windows DPAPI 加密，不会进入代码仓库）

function Get-NimbusHome {
    $base = if ($env:NIMBUS_HOME) { $env:NIMBUS_HOME }
    else { Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Nimbus' }
    if (-not (Test-Path $base)) { [void](New-Item -ItemType Directory -Path $base -Force) }
    return $base
}

function Get-NimbusConfig {
    $config = @{
        apiKey = ''; baseUrl = 'https://api.deepseek.com'; model = 'deepseek-flash'
        effort = 'high'; approval = 'smart'; speed = 'fast'; hud = 'mini'; vision = $true; maxSteps = 60
        agent = 'general'; eager = $true; disabledSkills = @()
    }
    $file = Join-Path (Get-NimbusHome) 'config.json'
    $keySource = 'none'
    if (Test-Path $file) {
        # 配置文件损坏时使用默认值，而不是让设置页和任务全部报错
        $saved = try { Get-Content $file -Raw | ConvertFrom-Json } catch { $null }
        foreach ($name in @($config.Keys)) {
            if ($name -ne 'apiKey' -and $null -ne $saved.$name) { $config[$name] = $saved.$name }
        }
        if ($saved.secret) {
            try {
                $secure = ConvertTo-SecureString $saved.secret
                $config.apiKey = [System.Net.NetworkCredential]::new('', $secure).Password
                $keySource = 'saved'
            }
            catch {}
        }
    }
    if (-not $config.apiKey -and $env:DEEPSEEK_API_KEY) {
        $config.apiKey = $env:DEEPSEEK_API_KEY
        $keySource = 'env'
    }
    $config.keySource = $keySource
    return $config
}

function Save-NimbusConfig($incoming) {
    $file = Join-Path (Get-NimbusHome) 'config.json'
    $saved = @{}
    if (Test-Path $file) {
        try { (Get-Content $file -Raw | ConvertFrom-Json).PSObject.Properties | ForEach-Object { $saved[$_.Name] = $_.Value } }
        catch { Copy-Item -Path $file -Destination "$file.bak" -Force }
    }
    $allowed = @{
        effort = 'none', 'low', 'high', 'max'; approval = 'strict', 'smart', 'auto'
        speed = 'turbo', 'fast', 'balanced', 'deliberate'; hud = 'mini', 'minimize', 'keep'
    }
    foreach ($name in $allowed.Keys) { if ($incoming.$name -in $allowed[$name]) { $saved[$name] = $incoming.$name } }
    if ($null -ne $incoming.eager) { $saved.eager = [bool]$incoming.eager }
    if ($incoming.agent -and "$($incoming.agent)" -cmatch '^[a-z0-9-]{1,64}$') { $saved.agent = "$($incoming.agent)" }
    if ($null -ne $incoming.disabledSkills) { $saved.disabledSkills = @($incoming.disabledSkills | ForEach-Object { "$_" }) }
    if ($incoming.model) { $saved.model = "$($incoming.model)".Trim() }
    if ($incoming.baseUrl) {
        $url = "$($incoming.baseUrl)".Trim()
        if ($url -notmatch '^https://') { throw '接口地址必须以 https:// 开头' }
        # 更换接口地址时必须重新输入 Key，避免 Key 被发往别处
        $current = if ($saved.baseUrl) { $saved.baseUrl } else { 'https://api.deepseek.com' }
        if ($url -ne $current -and -not $incoming.apiKey) { $saved.Remove('secret') }
        $saved.baseUrl = $url
    }
    if ($null -ne $incoming.vision) { $saved.vision = [bool]$incoming.vision }
    if ($incoming.maxSteps) { $saved.maxSteps = [Math]::Max(5, [Math]::Min(200, [int]$incoming.maxSteps)) }
    if ($incoming.apiKey) {
        $secure = ConvertTo-SecureString "$($incoming.apiKey)".Trim() -AsPlainText -Force
        $saved.secret = ConvertFrom-SecureString $secure
    }
    $saved | ConvertTo-Json | Set-Content -Path $file -Encoding utf8
}

function Get-NimbusHistory {
    $file = Join-Path (Get-NimbusHome) 'history.json'
    if (-not (Test-Path $file)) { return }
    try { Get-Content $file -Raw | ConvertFrom-Json | Where-Object { $_.task } } catch {}
}

function Save-NimbusHistory([string]$task, [string]$summary, [bool]$success) {
    $entry = [pscustomobject]@{ time = (Get-Date -Format 'MM-dd HH:mm'); task = $task; summary = $summary; success = $success }
    $items = @($entry) + @(Get-NimbusHistory) | Select-Object -First 40
    ConvertTo-Json -InputObject @($items) -Depth 4 | Set-Content -Path (Join-Path (Get-NimbusHome) 'history.json') -Encoding utf8
}
