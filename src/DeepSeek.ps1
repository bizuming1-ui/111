# Nimbus · DeepSeek 流式客户端（OpenAI 兼容接口）
# 模型名 deepseek-flash 当前由 DeepSeek-V4.1-Flash-1214 提供服务

# ConvertFrom-Json 会把 "2026-01-05T10:00:00Z" 这类字符串悄悄转成 DateTime，导致输入的文字被改写
function ConvertFrom-NimbusJsonElement([System.Text.Json.JsonElement]$element) {
    switch ($element.ValueKind.ToString()) {
        'Object' {
            $map = [ordered]@{}
            foreach ($p in $element.EnumerateObject()) { $map[$p.Name] = ConvertFrom-NimbusJsonElement $p.Value }
            return [pscustomobject]$map
        }
        'Array' { return , @(foreach ($item in $element.EnumerateArray()) { ConvertFrom-NimbusJsonElement $item }) }
        'String' { return $element.GetString() }
        'Number' { $n = [long]0; if ($element.TryGetInt64([ref]$n)) { return $n }; return $element.GetDouble() }
        'True' { return $true }
        'False' { return $false }
        default { return $null }
    }
}

function ConvertFrom-NimbusJson([string]$json) {
    # 绝大多数数据不含日期，走原生解析
    if ($json -notmatch '\d{4}-\d{2}-\d{2}T') { return $json | ConvertFrom-Json }
    $document = [System.Text.Json.JsonDocument]::Parse($json)
    try { return ConvertFrom-NimbusJsonElement $document.RootElement }
    finally { $document.Dispose() }
}

# 复用连接：省去每一步的 TCP/TLS 握手；空闲 5 分钟内跨任务也保持
$script:NimbusHttp = $null
function Get-NimbusHttpClient {
    if (-not $script:NimbusHttp) {
        $handler = [System.Net.Http.SocketsHttpHandler]::new()
        $handler.PooledConnectionIdleTimeout = [TimeSpan]::FromMinutes(5)
        $handler.EnableMultipleHttp2Connections = $true
        $script:NimbusHttp = [System.Net.Http.HttpClient]::new($handler)
        $script:NimbusHttp.Timeout = [TimeSpan]::FromMinutes(10)
    }
    return $script:NimbusHttp
}

# 优先 HTTP/2（并行请求可复用同一连接），服务端不支持时自动回落
function New-NimbusRequest([System.Net.Http.HttpMethod]$method, [string]$uri) {
    $request = [System.Net.Http.HttpRequestMessage]::new($method, $uri)
    $request.Version = [Version]'2.0'
    $request.VersionPolicy = [System.Net.Http.HttpVersionPolicy]::RequestVersionOrLower
    return $request
}

# 在读取屏幕的同时提前完成 TLS 握手，首个请求少等一次往返。失败无影响
function Start-NimbusPrewarm([hashtable]$Config) {
    try {
        $request = New-NimbusRequest ([System.Net.Http.HttpMethod]::Head) $Config.baseUrl
        [void](Get-NimbusHttpClient).SendAsync($request, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead)
    }
    catch {}
}

# 本次可用的全部 Key：主 Key 在前，去重
function Get-NimbusApiKeys([hashtable]$Config) {
    return , @(@($Config.apiKey) + @($Config.extraKeys) | Where-Object { $_ } | Select-Object -Unique)
}

# 可被停止打断的退避等待
function Wait-NimbusBackoff([int]$ms, [scriptblock]$ShouldStop) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $ms) {
        if (& $ShouldStop) { throw 'NIMBUS_STOP' }
        Start-Sleep -Milliseconds 50
    }
}

# 该行是否带来了实质内容（用于判定竞速胜者）。返回 'yes' / 'no' / 错误信息
function Test-NimbusFirstDelta([string]$line) {
    if (-not $line.StartsWith('data:')) { return 'no' }
    $data = $line.Substring(5).Trim()
    if ($data -eq '[DONE]') { return 'no' }
    $chunk = ConvertFrom-NimbusJson $data
    if ($chunk.error) { return "接口错误: $($chunk.error.message)" }
    if (-not $chunk.choices -or $chunk.choices.Count -eq 0) { return 'no' }
    $choice = $chunk.choices[0]
    if ($choice.finish_reason -or $choice.delta.reasoning_content -or $choice.delta.content -or $choice.delta.tool_calls) { return 'yes' }
    return 'no'
}

# 发起请求并返回第一个真正开始输出的流。
# Race > 1 时为“对冲竞速”：同一请求最多并行 Race 路（间隔 HedgeMs 追加），首个出字者胜出，其余立即取消。
# 只有胜者的内容会被读取和执行，因此动作绝不会重复。
function Open-NimbusStream {
    param(
        [string]$Uri, [string]$Json, [string[]]$Keys, [int]$Race = 1, [int]$HedgeMs = 800,
        [scriptblock]$ShouldStop
    )
    $client = Get-NimbusHttpClient
    $pool = [System.Collections.Generic.List[string]]::new()
    foreach ($k in $Keys) { $pool.Add($k) }
    if ($pool.Count -eq 0) { $pool.Add('') }
    $Race = [Math]::Max(1, [Math]::Min(4, $Race))
    $offset = 0
    $retry = 0
    $started = [System.Diagnostics.Stopwatch]::StartNew()

    while ($true) {
        $lanes = [System.Collections.Generic.List[hashtable]]::new()
        $failure = $null
        $winner = $null
        $round = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            while (-not $winner) {
                if (& $ShouldStop) { throw 'NIMBUS_STOP' }
                $alive = @($lanes | Where-Object { -not $_.dead })
                # 首路立即发出；之后到达对冲间隔、或已发出的全部失败时追加
                if ($lanes.Count -lt $Race -and ($lanes.Count -eq 0 -or $alive.Count -eq 0 -or $round.ElapsedMilliseconds -ge $HedgeMs * $lanes.Count)) {
                    $key = $pool[($offset + $lanes.Count) % $pool.Count]
                    $request = New-NimbusRequest ([System.Net.Http.HttpMethod]::Post) $Uri
                    $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $key)
                    $request.Content = [System.Net.Http.StringContent]::new($Json, [Text.Encoding]::UTF8, 'application/json')
                    $cts = [System.Threading.CancellationTokenSource]::new()
                    $lanes.Add(@{
                            key = $key; cts = $cts; dead = $false; response = $null; reader = $null
                            lines = [System.Collections.Generic.List[string]]::new()
                            task = $client.SendAsync($request, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead, $cts.Token)
                        })
                    continue
                }
                if ($alive.Count -eq 0) { break }

                $tasks = [System.Threading.Tasks.Task[]]@($alive | ForEach-Object { $_.task })
                $i = [System.Threading.Tasks.Task]::WaitAny($tasks, 20)
                if ($i -lt 0) { continue }
                $lane = $alive[$i]
                if ($lane.task.IsFaulted -or $lane.task.IsCanceled) {
                    $lane.dead = $true
                    # 超时导致的取消没有 Exception 对象
                    $detail = if ($lane.task.Exception) { "$($lane.task.Exception.GetBaseException().Message)" } else { '请求超时' }
                    $failure = @{ status = 0; detail = $detail; key = $lane.key }
                }
                elseif (-not $lane.response) {
                    $lane.response = $lane.task.Result
                    if ($lane.response.IsSuccessStatusCode) {
                        $lane.reader = [System.IO.StreamReader]::new($lane.response.Content.ReadAsStreamAsync().Result, [Text.Encoding]::UTF8)
                        $lane.task = $lane.reader.ReadLineAsync()
                    }
                    else {
                        $lane.dead = $true
                        $failure = @{ status = [int]$lane.response.StatusCode; detail = $lane.response.Content.ReadAsStringAsync().Result; key = $lane.key }
                    }
                }
                else {
                    $line = $lane.task.Result
                    if ($null -eq $line) {
                        $lane.dead = $true
                        $failure = @{ status = 0; detail = '模型响应中断，请重试'; key = $lane.key }
                        continue
                    }
                    $lane.lines.Add($line)
                    $verdict = Test-NimbusFirstDelta $line
                    if ($verdict -eq 'yes') { $winner = $lane }
                    elseif ($verdict -eq 'no') { $lane.task = $lane.reader.ReadLineAsync() }
                    else {
                        $lane.dead = $true
                        $failure = @{ status = -1; detail = $verdict; key = $lane.key }
                    }
                }
            }
        }
        finally {
            foreach ($lane in $lanes) {
                if ($winner -and [object]::ReferenceEquals($lane, $winner)) { continue }
                $lane.cts.Cancel()
                if ($lane.response) { $lane.response.Dispose() }
            }
        }
        if ($winner) {
            return @{ response = $winner.response; reader = $winner.reader; lines = $winner.lines; lanes = $lanes.Count; ttft = [int]$started.ElapsedMilliseconds }
        }

        $status = $failure.status
        if ($status -eq -1) { throw $failure.detail }
        # Key 失效 / 欠费 / 限流：有备用 Key 时立即切换
        if ($status -in 401, 402 -and $pool.Count -gt 1) { [void]$pool.Remove($failure.key); continue }
        $retry++
        if ($status -eq 429 -and $pool.Count -gt 1 -and $retry -le $pool.Count) { $offset++; continue }
        if ($retry -lt 4 -and ($status -eq 0 -or $status -eq 429 -or $status -ge 500)) {
            $offset++
            Wait-NimbusBackoff $(if ($status -eq 0) { 1000 * $retry } else { 2000 * $retry }) $ShouldStop
            continue
        }
        if ($status -eq 0) { throw $failure.detail }
        $hint = switch ($status) {
            401 { 'API Key 无效，请在设置中检查' }
            402 { 'DeepSeek 账户余额不足' }
            429 { '请求过于频繁' }
            default { '接口返回错误' }
        }
        throw "$hint (HTTP $status): $($failure.detail)"
    }
}

# 参数只有是一段完整 JSON 时才算传输完毕
function Test-NimbusJsonComplete([string]$json) {
    if (-not $json.TrimEnd().EndsWith('}')) { return $false }
    try { [System.Text.Json.JsonDocument]::Parse($json).Dispose(); return $true } catch { return $false }
}

function Invoke-DeepSeekStream {
    param(
        [Parameter(Mandatory)] $Messages,
        [Parameter(Mandatory)] $Tools,
        [Parameter(Mandatory)] [hashtable]$Config,
        [Parameter(Mandatory)] [scriptblock]$OnDelta,
        [Parameter(Mandatory)] [scriptblock]$ShouldStop,
        # 可选：某个工具调用的参数传完后立即回调（按 index 顺序，每个只回调一次）
        [scriptblock]$OnToolCall
    )

    $body = @{
        model            = $Config.model
        messages         = @($Messages)
        tools            = @($Tools)
        tool_choice      = 'auto'
        stream           = $true
        stream_options   = @{ include_usage = $true }
        max_tokens       = 32000
        reasoning_effort = $Config.effort
    }
    $json = $body | ConvertTo-Json -Depth 20 -Compress
    $uri = "$($Config.baseUrl.TrimEnd('/'))/chat/completions"

    $response = $null
    $reader = $null
    try {
        $stream = Open-NimbusStream -Uri $uri -Json $json -Keys (Get-NimbusApiKeys $Config) -ShouldStop $ShouldStop `
            -Race $(if ($Config.race) { [int]$Config.race } else { 1 }) `
            -HedgeMs $(if ($null -ne $Config.hedgeMs) { [int]$Config.hedgeMs } else { 800 })
        $response = $stream.response
        $reader = $stream.reader
        # 判定胜者时已读出的行，先按原顺序处理
        $buffered = [System.Collections.Generic.Queue[string]]::new()
        foreach ($l in $stream.lines) { $buffered.Enqueue($l) }

        $content = [Text.StringBuilder]::new()
        $reasoning = [Text.StringBuilder]::new()
        $calls = [System.Collections.Generic.SortedDictionary[int, hashtable]]::new()
        $usage = $null
        $finish = $null
        $dispatched = 0

        while ($true) {
            if ($buffered.Count -gt 0) { $line = $buffered.Dequeue() }
            else {
                $lineTask = $reader.ReadLineAsync()
                while (-not $lineTask.Wait(60)) { if (& $ShouldStop) { throw 'NIMBUS_STOP' } }
                $line = $lineTask.Result
            }
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            if ($null -eq $line) { break }
            if (-not $line.StartsWith('data:')) { continue }
            $data = $line.Substring(5).Trim()
            if ($data -eq '[DONE]') { break }
            $chunk = ConvertFrom-NimbusJson $data
            if ($chunk.error) { throw "接口错误: $($chunk.error.message)" }
            if ($chunk.usage) { $usage = $chunk.usage }
            if (-not $chunk.choices -or $chunk.choices.Count -eq 0) { continue }
            $choice = $chunk.choices[0]
            if ($choice.finish_reason) { $finish = $choice.finish_reason }
            $delta = $choice.delta
            if (-not $delta) { continue }
            if ($delta.reasoning_content) {
                [void]$reasoning.Append($delta.reasoning_content)
                & $OnDelta 'thinking' $delta.reasoning_content
            }
            if ($delta.content) {
                [void]$content.Append($delta.content)
                & $OnDelta 'text' $delta.content
            }
            foreach ($part in @($delta.tool_calls)) {
                if ($null -eq $part) { continue }
                $index = [int]$part.index
                if (-not $calls.ContainsKey($index)) { $calls[$index] = @{ id = ''; name = ''; args = [Text.StringBuilder]::new() } }
                if ($part.id) { $calls[$index].id = $part.id }
                # 个别兼容接口不给 id；结果按 id 归档，必须唯一
                elseif (-not $calls[$index].id -and $part.function.name) { $calls[$index].id = "call_$([Guid]::NewGuid().ToString('N'))" }
                if ($part.function.name) {
                    $calls[$index].name = $part.function.name
                    & $OnDelta 'tool_pending' $part.function.name
                }
                if ($part.function.arguments) { [void]$calls[$index].args.Append($part.function.arguments) }
            }
            if ($OnToolCall -and $delta.tool_calls) {
                $keys = @($calls.Keys)
                while ($dispatched -lt $keys.Count) {
                    $ready = $calls[$keys[$dispatched]]
                    if (-not $ready.id -or -not $ready.name -or -not (Test-NimbusJsonComplete $ready.args.ToString())) { break }
                    $dispatched++
                    & $OnToolCall @{ id = $ready.id; type = 'function'; function = @{ name = $ready.name; arguments = $ready.args.ToString() } }
                }
            }
        }

        if (-not $finish -and $calls.Count -eq 0 -and $content.Length -eq 0) { throw '模型响应中断，请重试' }

        $toolCalls = @(foreach ($call in $calls.Values) {
                @{ id = $call.id; type = 'function'; function = @{ name = $call.name; arguments = $call.args.ToString() } }
            })
        return @{
            content   = $content.ToString()
            reasoning = $reasoning.ToString()
            toolCalls = $toolCalls
            usage     = $usage
            finish    = $finish
            ttft      = $stream.ttft
            lanes     = $stream.lanes
        }
    }
    finally {
        # 只释放本次响应，连接留给下一步复用
        if ($reader) { $reader.Dispose() }
        if ($response) { $response.Dispose() }
    }
}
