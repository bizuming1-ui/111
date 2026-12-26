# Nimbus · 本地配置与任务历史（API Key 使用 Windows DPAPI 加密，不会进入代码仓库）

$script:NimbusDefaultEndpoint = 'https://{workspaceId}.cn-beijing.maas.aliyuncs.com/compatible-mode/v1'
$script:NimbusDefaultModel = 'qwen3.8-flash'

# Qwen Realtime 版配置与本版同属百炼：Key 通用。只有阿里云官方域名才换算地址并保留 Key，
# 自定义代理地址无法换算，丢弃地址和 Key，避免 Key 被发往别处
function Convert-NimbusQwenConfig([hashtable]$saved) {
    $old = "$($saved.baseUrl)"
    if ($old) {
        if ($old -match '^wss://([A-Za-z0-9{}_-]+(\.[A-Za-z0-9_-]+)*\.maas\.aliyuncs\.com)/api-ws/v1/realtime/?$') {
            $saved.baseUrl = "https://$($Matches[1])/compatible-mode/v1"
        }
        else { foreach ($name in 'baseUrl', 'secret', 'extraSecrets', 'routeSecrets') { $saved.Remove($name) } }
    }
    $saved.Remove('model')
    $saved.provider = 'bailian'
    return $saved
}

function Get-NimbusHome {
    $base = if ($env:NIMBUS_HOME) { $env:NIMBUS_HOME }
    else { Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'Nimbus' }
    if (-not (Test-Path $base)) { [void](New-Item -ItemType Directory -Path $base -Force) }
    return $base
}

function Get-NimbusConfig {
    $config = @{
        apiKey = ''; baseUrl = $script:NimbusDefaultEndpoint; model = $script:NimbusDefaultModel; workspaceId = ''; provider = 'bailian'
        effort = 'max'; approval = 'smart'; speed = 'fast'; hud = 'mini'; vision = $true; maxSteps = 60
        agent = 'general'; eager = $true; disabledSkills = @()
        race = 2; hedgeMs = 800; fastSettle = $true; instant = $true; journal = $true; explicitCache = $true
        perception = $true; realtimeModel = 'qwen3.8-omni-flash-realtime'; hires = $true
        omniMode = 'full'; profile = 2
        omniGate = 'auto'; smartWait = $true
        # engine: auto | bailian | local；prewarm: auto(仅 local) | on | off
        engine = 'auto'; prewarm = 'auto'; unified = $true; interleave = $false
        # 并行子 Agent；duplicateHedge: adaptive | immediate（同一路由补发请求的时机，只在 config.json 里改）
        subagents = $true; duplicateHedge = 'adaptive'
    }
    $file = Join-Path (Get-NimbusHome) 'config.json'
    $keySource = 'none'
    $config.routes = @()
    if (Test-Path $file) {
        # 配置文件损坏时使用默认值，而不是让设置页和任务全部报错
        $saved = try { Get-Content $file -Raw | ConvertFrom-Json } catch { $null }
        if ($saved -and $saved.provider -eq 'qwen') {
            $map = @{}
            $saved.PSObject.Properties | ForEach-Object { $map[$_.Name] = $_.Value }
            $saved = [pscustomobject](Convert-NimbusQwenConfig $map)
        }
        # 旧版默认档位 low 升级为最高档（只做一次；主动选过的其他档位保持不变）
        if ($saved -and $saved.profile -ne 2 -and $saved.effort -eq 'low') { $saved.effort = $null }
        # 更早的遗留配置（DeepSeek 官方接口）：保留偏好设置，但绝不把旧 Key 和旧地址用到百炼上
        $legacy = $saved -and $saved.provider -ne 'bailian'
        foreach ($name in @($config.Keys)) {
            if ($name -in 'apiKey', 'profile' -or ($legacy -and $name -in 'baseUrl', 'model', 'provider')) { continue }
            if ($null -ne $saved.$name) { $config[$name] = $saved.$name }
        }
        if ($legacy) { $saved = $null }
        $extra = @(foreach ($item in @($saved.extraSecrets)) {
                if (-not $item) { continue }
                try { [System.Net.NetworkCredential]::new('', (ConvertTo-SecureString $item)).Password } catch {}
            })
        $config.extraKeys = $extra
        $config.routes = @(foreach ($item in @($saved.routeSecrets)) {
                if (-not $item) { continue }
                try { ConvertFrom-NimbusRouteLine ([System.Net.NetworkCredential]::new('', (ConvertTo-SecureString $item)).Password) } catch {}
            })
        if ($saved.secret) {
            try {
                $secure = ConvertTo-SecureString $saved.secret
                $config.apiKey = [System.Net.NetworkCredential]::new('', $secure).Password
                $keySource = 'saved'
            }
            catch {}
        }
    }
    # 旧版保存过的 DeepSeek 模型名自动换成当前模型；Key、业务空间与偏好原样保留
    if ("$($config.model)" -match '^deepseek') { $config.model = $script:NimbusDefaultModel }
    if (-not $config.apiKey -and $env:DASHSCOPE_API_KEY) {
        $config.apiKey = $env:DASHSCOPE_API_KEY
        $keySource = 'env'
    }
    if (-not $config.workspaceId -and $env:DASHSCOPE_WORKSPACE_ID) { $config.workspaceId = $env:DASHSCOPE_WORKSPACE_ID }
    $config.keySource = $keySource
    return $config
}

# 备用路由一行一条：接口地址 | Key | 模型（可省略）。地址必须是 https（本机测试除外）
function ConvertFrom-NimbusRouteLine([string]$line) {
    $parts = @($line.Split('|') | ForEach-Object { $_.Trim() })
    if ($parts.Count -lt 2 -or $parts.Count -gt 3 -or -not $parts[1]) { throw 'Each route is: endpoint | API key | model (optional)' }
    if ($parts[0] -notmatch '^(https://|http://(localhost|127\.0\.0\.1)[:/])') { throw 'Route endpoint must start with https://' }
    $route = @{ baseUrl = $parts[0]; key = $parts[1]; model = '' }
    if ($parts.Count -eq 3 -and $parts[2]) {
        if ($parts[2] -notmatch '^[A-Za-z0-9._:/-]{1,80}$') { throw 'Route model name is invalid' }
        $route.model = $parts[2]
    }
    return $route
}

function Save-NimbusConfig($incoming) {
    $file = Join-Path (Get-NimbusHome) 'config.json'
    $saved = @{}
    if (Test-Path $file) {
        try { (Get-Content $file -Raw | ConvertFrom-Json).PSObject.Properties | ForEach-Object { $saved[$_.Name] = $_.Value } }
        catch { Copy-Item -Path $file -Destination "$file.bak" -Force }
    }
    if ($saved.provider -eq 'qwen') { [void](Convert-NimbusQwenConfig $saved) }
    elseif ($saved.provider -ne 'bailian') {
        foreach ($old in 'secret', 'extraSecrets', 'routeSecrets', 'baseUrl', 'model') { $saved.Remove($old) }
        $saved.provider = 'bailian'
    }
    if ("$($saved.model)" -match '^deepseek') { $saved.Remove('model') }
    if ($saved.profile -ne 2) {
        if ($saved.effort -eq 'low') { $saved.Remove('effort') }
        $saved.profile = 2
    }
    if ($incoming.omniMode -in 'full', 'observe') { $saved.omniMode = "$($incoming.omniMode)" }
    if ($incoming.omniGate -in 'auto', 'always') { $saved.omniGate = "$($incoming.omniGate)" }
    if ($null -ne $incoming.smartWait) { $saved.smartWait = [bool]$incoming.smartWait }
    if ($incoming.engine -in 'auto', 'bailian', 'local') { $saved.engine = "$($incoming.engine)" }
    if ($incoming.prewarm -in 'auto', 'on', 'off') { $saved.prewarm = "$($incoming.prewarm)" }
    if ($null -ne $incoming.unified) { $saved.unified = [bool]$incoming.unified }
    if ($null -ne $incoming.interleave) { $saved.interleave = [bool]$incoming.interleave }
    if ($null -ne $incoming.subagents) { $saved.subagents = [bool]$incoming.subagents }
    if ($incoming.duplicateHedge -in 'adaptive', 'immediate') { $saved.duplicateHedge = "$($incoming.duplicateHedge)" }
    if ($null -ne $incoming.workspaceId) {
        $workspace = "$($incoming.workspaceId)".Trim()
        # 会拼进域名，只允许安全字符
        if ($workspace -and $workspace -notmatch '^[A-Za-z0-9_-]{1,80}$') { throw 'Workspace ID may only contain letters, digits, underscore and hyphen' }
        $saved.workspaceId = $workspace
    }
    $allowed = @{
        effort = 'none', 'low', 'high', 'max'; approval = 'strict', 'smart', 'auto'
        speed = 'turbo', 'fast', 'balanced', 'deliberate'; hud = 'mini', 'minimize', 'keep'
    }
    foreach ($name in $allowed.Keys) { if ($incoming.$name -in $allowed[$name]) { $saved[$name] = $incoming.$name } }
    if ($null -ne $incoming.eager) { $saved.eager = [bool]$incoming.eager }
    if ($null -ne $incoming.instant) { $saved.instant = [bool]$incoming.instant }
    if ($null -ne $incoming.journal) { $saved.journal = [bool]$incoming.journal }
    if ($null -ne $incoming.explicitCache) { $saved.explicitCache = [bool]$incoming.explicitCache }
    if ($null -ne $incoming.perception) { $saved.perception = [bool]$incoming.perception }
    if ($null -ne $incoming.hires) { $saved.hires = [bool]$incoming.hires }
    if ($incoming.realtimeModel -and "$($incoming.realtimeModel)".Trim() -match '^[A-Za-z0-9._-]{1,80}$') { $saved.realtimeModel = "$($incoming.realtimeModel)".Trim() }
    if ($null -ne $incoming.race -and [int]$incoming.race -in 1, 2, 3, 4) { $saved.race = [int]$incoming.race }
    if ($null -ne $incoming.hedgeMs -and [int]$incoming.hedgeMs -in 0, 300, 800, 2000) { $saved.hedgeMs = [int]$incoming.hedgeMs }
    if ($incoming.agent -and "$($incoming.agent)" -cmatch '^[a-z0-9-]{1,64}$') { $saved.agent = "$($incoming.agent)" }
    if ($null -ne $incoming.disabledSkills) { $saved.disabledSkills = @($incoming.disabledSkills | ForEach-Object { "$_" }) }
    if ($incoming.model) { $saved.model = "$($incoming.model)".Trim() }
    if ($incoming.baseUrl) {
        $url = "$($incoming.baseUrl)".Trim()
        if ($url -notmatch '^(https://|http://(localhost|127\.0\.0\.1)[:/])') { throw 'Endpoint must start with https://' }
        # 更换接口地址时必须重新输入 Key，避免 Key 被发往别处
        $current = if ($saved.baseUrl) { $saved.baseUrl } else { $script:NimbusDefaultEndpoint }
        if ($url -ne $current -and -not $incoming.apiKey) { $saved.Remove('secret') }
        if ($url -ne $current) { $saved.Remove('extraSecrets') }
        $saved.baseUrl = $url
    }
    if ($null -ne $incoming.vision) { $saved.vision = [bool]$incoming.vision }
    if ($incoming.maxSteps) { $saved.maxSteps = [Math]::Max(5, [Math]::Min(200, [int]$incoming.maxSteps)) }
    if ($incoming.apiKey) {
        $secure = ConvertTo-SecureString "$($incoming.apiKey)".Trim() -AsPlainText -Force
        $saved.secret = ConvertFrom-SecureString $secure
    }
    # 备用 Key：每行一个；留空保持不变，填 - 清空
    $extraText = "$($incoming.extraKeys)".Trim()
    if ($extraText -eq '-') { $saved.Remove('extraSecrets') }
    elseif ($extraText) {
        $saved.extraSecrets = @($extraText -split '[\s,;]+' | Where-Object { $_ } | Select-Object -Unique -First 8 |
                ForEach-Object { ConvertFrom-SecureString (ConvertTo-SecureString $_ -AsPlainText -Force) })
    }
    if ($null -ne $incoming.fastSettle) { $saved.fastSettle = [bool]$incoming.fastSettle }
    # 备用路由：留空保持不变，填 - 清空。整行（含地址与 Key）一起加密保存
    $routeText = "$($incoming.routes)".Trim()
    if ($routeText -eq '-') { $saved.Remove('routeSecrets') }
    elseif ($routeText) {
        $saved.routeSecrets = @($routeText -split '\r?\n' | ForEach-Object { $_.Trim() } | Where-Object { $_ } | Select-Object -First 6 | ForEach-Object {
                [void](ConvertFrom-NimbusRouteLine $_)
                ConvertFrom-SecureString (ConvertTo-SecureString $_ -AsPlainText -Force)
            })
    }
    $saved | ConvertTo-Json | Set-Content -Path $file -Encoding utf8
}

function Get-NimbusHistory {
    $file = Join-Path (Get-NimbusHome) 'history.json'
    if (-not (Test-Path $file)) { return }
    try { Get-Content $file -Raw | ConvertFrom-Json | Where-Object { $_.task } } catch {}
}

function Save-NimbusHistory([string]$task, [string]$summary, [bool]$success, [string]$session = '') {
    $entry = [pscustomobject]@{ time = (Get-Date -Format 'MM-dd HH:mm'); task = $task; summary = $summary; success = $success; session = $session }
    $items = @($entry) + @(Get-NimbusHistory) | Select-Object -First 40
    ConvertTo-Json -InputObject @($items) -Depth 4 | Set-Content -Path (Join-Path (Get-NimbusHome) 'history.json') -Encoding utf8
}

# 删除某个会话写入的最近任务记录；没有会话编号时什么都不删
function Remove-NimbusHistorySession([string]$session) {
    if (-not $session) { return 0 }
    $all = @(Get-NimbusHistory)
    $keep = @($all | Where-Object { "$($_.session)" -ne $session })
    if ($keep.Count -ne $all.Count) {
        ConvertTo-Json -InputObject @($keep) -Depth 4 | Set-Content -Path (Join-Path (Get-NimbusHome) 'history.json') -Encoding utf8
    }
    return $all.Count - $keep.Count
}
