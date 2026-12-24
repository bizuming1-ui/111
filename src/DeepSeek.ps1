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

# 同一任务内复用连接，省去每一步的 TCP/TLS 握手
$script:NimbusHttp = $null
function Get-NimbusHttpClient {
    if (-not $script:NimbusHttp) {
        $script:NimbusHttp = [System.Net.Http.HttpClient]::new()
        $script:NimbusHttp.Timeout = [TimeSpan]::FromMinutes(10)
    }
    return $script:NimbusHttp
}

# 在读取屏幕的同时提前完成 TLS 握手，首个请求少等一次往返。失败无影响
function Start-NimbusPrewarm([hashtable]$Config) {
    try {
        $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Head, $Config.baseUrl)
        [void](Get-NimbusHttpClient).SendAsync($request, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead)
    }
    catch {}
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

    $client = Get-NimbusHttpClient
    $response = $null
    $reader = $null
    try {
        for ($attempt = 1; $attempt -le 4; $attempt++) {
            $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $uri)
            $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $Config.apiKey)
            $request.Content = [System.Net.Http.StringContent]::new($json, [Text.Encoding]::UTF8, 'application/json')
            try {
                $pending = $client.SendAsync($request, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead)
                while (-not $pending.Wait(60)) { if (& $ShouldStop) { throw 'NIMBUS_STOP' } }
                $response = $pending.Result
            }
            catch {
                if ("$_" -match 'NIMBUS_STOP' -or $attempt -ge 4) { throw }
                Start-Sleep -Seconds $attempt
                continue
            }
            if ($response.IsSuccessStatusCode) { break }
            $status = [int]$response.StatusCode
            $detail = $response.Content.ReadAsStringAsync().Result
            if (($status -eq 429 -or $status -ge 500) -and $attempt -lt 4) {
                $response.Dispose()
                Start-Sleep -Seconds (2 * $attempt)
                continue
            }
            $hint = switch ($status) {
                401 { 'API Key 无效，请在设置中检查' }
                402 { 'DeepSeek 账户余额不足' }
                429 { '请求过于频繁' }
                default { '接口返回错误' }
            }
            throw "$hint (HTTP $status): $detail"
        }

        $reader = [System.IO.StreamReader]::new($response.Content.ReadAsStreamAsync().Result, [Text.Encoding]::UTF8)
        $content = [Text.StringBuilder]::new()
        $reasoning = [Text.StringBuilder]::new()
        $calls = [System.Collections.Generic.SortedDictionary[int, hashtable]]::new()
        $usage = $null
        $finish = $null
        $dispatched = 0

        while ($true) {
            $lineTask = $reader.ReadLineAsync()
            while (-not $lineTask.Wait(60)) { if (& $ShouldStop) { throw 'NIMBUS_STOP' } }
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            $line = $lineTask.Result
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
        }
    }
    finally {
        # 只释放本次响应，连接留给下一步复用
        if ($reader) { $reader.Dispose() }
        if ($response) { $response.Dispose() }
    }
}
