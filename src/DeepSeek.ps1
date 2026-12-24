# Nimbus · DeepSeek 流式客户端（OpenAI 兼容接口）
# 模型名 deepseek-flash 当前由 DeepSeek-V4.1-Flash-1214 提供服务

function Invoke-DeepSeekStream {
    param(
        [Parameter(Mandatory)] $Messages,
        [Parameter(Mandatory)] $Tools,
        [Parameter(Mandatory)] [hashtable]$Config,
        [Parameter(Mandatory)] [scriptblock]$OnDelta,
        [Parameter(Mandatory)] [scriptblock]$ShouldStop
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

    $client = [System.Net.Http.HttpClient]::new()
    $client.Timeout = [TimeSpan]::FromMinutes(10)
    try {
        $response = $null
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

        while ($true) {
            $lineTask = $reader.ReadLineAsync()
            while (-not $lineTask.Wait(60)) { if (& $ShouldStop) { throw 'NIMBUS_STOP' } }
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            $line = $lineTask.Result
            if ($null -eq $line) { break }
            if (-not $line.StartsWith('data:')) { continue }
            $data = $line.Substring(5).Trim()
            if ($data -eq '[DONE]') { break }
            $chunk = $data | ConvertFrom-Json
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
                if ($part.function.name) {
                    $calls[$index].name = $part.function.name
                    & $OnDelta 'tool_pending' $part.function.name
                }
                if ($part.function.arguments) { [void]$calls[$index].args.Append($part.function.arguments) }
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
    finally { $client.Dispose() }
}
