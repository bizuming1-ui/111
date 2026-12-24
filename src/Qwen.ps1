# Nimbus · Qwen3.8-Omni-Flash-Realtime 实时客户端（WebSocket）
# 会话常驻：实时画面持续写入输入缓冲区，静音音频作为时间轴；每一步 = 提交缓冲区 + response.create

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

# “推理强度”四档在实时模型上对应画面精度：分辨率与视频聚合（normal 的画面 token 是 none 的 1/4）
function Get-NimbusVideoProfile([string]$effort) {
    switch ($effort) {
        'none' { return @{ Width = 1280; Compact = 'normal' } }
        'low' { return @{ Width = 1600; Compact = 'normal' } }
        'max' { return @{ Width = 1920; Compact = 'none' } }
        default { return @{ Width = 1600; Compact = 'none' } }
    }
}

function Get-NimbusRealtimeUri([hashtable]$Config) {
    $url = "$($Config.baseUrl)".Trim()
    if ($url.Contains('{workspaceId}')) {
        if (-not $Config.workspaceId) { throw '请先在设置中填写业务空间 ID（WorkspaceId），它和 API Key 在同一地域的百炼控制台查看' }
        $url = $url.Replace('{workspaceId}', "$($Config.workspaceId)")
    }
    $join = if ($url.Contains('?')) { '&' } else { '?' }
    return "$url${join}model=$([Uri]::EscapeDataString("$($Config.model)"))"
}

# 这些设置只能在会话开始时确定，变化后需要重建会话
function Get-NimbusSessionSignature([hashtable]$Config) {
    return "$(Get-NimbusRealtimeUri $Config)|$($Config.effort)|$($Config.apiKey)"
}

# 握手不阻塞调用方：读取屏幕的同时连接已经在建立
function Start-NimbusRealtimeConnect([hashtable]$Config, [string]$Key) {
    $socket = [System.Net.WebSockets.ClientWebSocket]::new()
    $socket.Options.SetRequestHeader('Authorization', "Bearer $Key")
    $socket.Options.KeepAliveInterval = [TimeSpan]::FromSeconds(20)
    try { $socket.Options.CollectHttpResponseDetails = $true } catch {}
    $cts = [System.Threading.CancellationTokenSource]::new(15000)
    return @{ Socket = $socket; Cts = $cts; Key = $Key; Task = $socket.ConnectAsync([Uri](Get-NimbusRealtimeUri $Config), $cts.Token) }
}

function New-NimbusSessionState($socket, [string]$key, [string]$signature) {
    return [hashtable]::Synchronized(@{
            Socket = $socket; Key = $key; Signature = $signature; SendLock = [object]::new()
            Buffer = [byte[]]::new(65536); Message = [System.IO.MemoryStream]::new(); Pending = $null
            Known = [System.Collections.Generic.HashSet[string]]::new()
            AudioClock = [System.Diagnostics.Stopwatch]::StartNew()
            FrameClock = [System.Diagnostics.Stopwatch]::StartNew()
            PendingFrames = 0; Frames = 0; Change = 0.0
        })
}

function Send-NimbusRealtime($Session, [hashtable]$Message) {
    $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $Message -Depth 20 -Compress))
    # ClientWebSocket 同一时刻只允许一个发送：画面线程与任务线程共用此锁
    [System.Threading.Monitor]::Enter($Session.SendLock)
    try {
        $task = $Session.Socket.SendAsync([ArraySegment[byte]]::new($bytes), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, [System.Threading.CancellationToken]::None)
        if (-not $task.Wait(15000)) { throw 'NIMBUS_CLOSED: 发送超时' }
    }
    catch { throw "NIMBUS_CLOSED: $($_.Exception.GetBaseException().Message)" }
    finally { [System.Threading.Monitor]::Exit($Session.SendLock) }
}

# 最多等待 waitMs；返回一个完整事件或 $null。未完成的接收会保留到下次
function Receive-NimbusRealtime($Session, [int]$waitMs = 30) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    do {
        try {
            if (-not $Session.Pending) {
                $Session.Pending = $Session.Socket.ReceiveAsync([ArraySegment[byte]]::new($Session.Buffer), [System.Threading.CancellationToken]::None)
            }
            if (-not $Session.Pending.Wait([Math]::Max(0, $waitMs - [int]$watch.ElapsedMilliseconds))) { return $null }
            $result = $Session.Pending.Result
        }
        catch { throw "NIMBUS_CLOSED: $($_.Exception.GetBaseException().Message)" }
        $Session.Pending = $null
        if ($result.MessageType -eq [System.Net.WebSockets.WebSocketMessageType]::Close) {
            throw "NIMBUS_CLOSED: $($Session.Socket.CloseStatusDescription)"
        }
        $Session.Message.Write($Session.Buffer, 0, $result.Count)
        if ($result.EndOfMessage) {
            $text = [Text.Encoding]::UTF8.GetString($Session.Message.ToArray())
            $Session.Message.SetLength(0)
            return ConvertFrom-NimbusJson $text
        }
    } while ($watch.ElapsedMilliseconds -le $waitMs)
    return $null
}

# 静音 PCM16 / 16kHz：画面帧按真实时间落在音频时间轴上，模型由此感知时间流逝
function Send-NimbusSilence($Session, [int]$ms) {
    $ms = [Math]::Max(100, [Math]::Min(2000, $ms))
    Send-NimbusRealtime $Session @{ type = 'input_audio_buffer.append'; audio = [Convert]::ToBase64String([byte[]]::new($ms * 32)) }
    $Session.AudioClock.Restart()
}

# 接口要求图片之前必须先有音频
function Send-NimbusFrame($Session, [string]$Jpeg) {
    [System.Threading.Monitor]::Enter($Session.SendLock)
    try {
        Send-NimbusSilence $Session ([int]$Session.AudioClock.ElapsedMilliseconds)
        Send-NimbusRealtime $Session @{ type = 'input_image_buffer.append'; image = $Jpeg }
        $Session.FrameClock.Restart()
        $Session.PendingFrames++
        $Session.Frames++
    }
    finally { [System.Threading.Monitor]::Exit($Session.SendLock) }
}

function Test-NimbusRealtimeAlive($Session) {
    return [bool]($Session -and $Session.Socket.State -eq [System.Net.WebSockets.WebSocketState]::Open)
}

function Close-NimbusRealtime($Session) {
    if (-not $Session) { return }
    try { $Session.Socket.Abort() } catch {}
    try { $Session.Socket.Dispose() } catch {}
}

function New-NimbusSessionUpdate([hashtable]$Config, [string]$Instructions, $Tools) {
    return @{
        type    = 'session.update'
        session = @{
            modalities     = @('text')
            instructions   = $Instructions
            turn_detection = $null
            # 音频只是静音时间轴，不需要语音转写
            input_audio_transcription = $null
            tools          = @($Tools)
            temperature    = 0.2
            max_tokens     = 16384
            audio          = @{ input = @{ format = @{ type = 'pcm'; sample_rate = 16000 } } }
            video          = @{ input = @{ representation_compact = (Get-NimbusVideoProfile $Config.effort).Compact } }
        }
    }
}

# 连接 + 配置。Key 无效或欠费时切换备用 Key；限流与网络错误退避重试
function Open-NimbusRealtime {
    param([hashtable]$Config, [string]$Instructions, $Tools, [scriptblock]$ShouldStop, [int]$Offset = 0, $Pending)
    $pool = [System.Collections.Generic.List[string]]::new()
    foreach ($k in (Get-NimbusApiKeys $Config)) { $pool.Add($k) }
    if ($pool.Count -eq 0) { $pool.Add('') }
    $retry = 0
    while ($true) {
        $attempt = if ($Pending) { $Pending } else { Start-NimbusRealtimeConnect $Config $pool[$Offset % $pool.Count] }
        $Pending = $null
        $session = $null
        $status = 0
        try {
            while (-not $attempt.Task.IsCompleted) {
                if (& $ShouldStop) { throw 'NIMBUS_STOP' }
                Start-Sleep -Milliseconds 10
            }
            if ($attempt.Task.IsFaulted -or $attempt.Task.IsCanceled) {
                try { $status = [int]$attempt.Socket.HttpStatusCode } catch {}
                $detail = if ($attempt.Task.Exception) { $attempt.Task.Exception.GetBaseException().Message } else { '连接超时' }
                throw "NIMBUS_CLOSED: $detail"
            }
            $session = New-NimbusSessionState $attempt.Socket $attempt.Key (Get-NimbusSessionSignature $Config)
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            $sent = $false
            while ($true) {
                if (& $ShouldStop) { throw 'NIMBUS_STOP' }
                if ($watch.ElapsedMilliseconds -gt 15000) { throw 'NIMBUS_CLOSED: 会话初始化超时' }
                $message = Receive-NimbusRealtime $session 30
                if (-not $message) { continue }
                if ($message.type -eq 'error') { throw "接口错误: $($message.error.message)" }
                if ($message.type -eq 'session.created' -and -not $sent) {
                    Send-NimbusRealtime $session (New-NimbusSessionUpdate $Config $Instructions $Tools)
                    $sent = $true
                }
                elseif ($message.type -eq 'session.updated') { return $session }
            }
        }
        catch {
            if ($session) { Close-NimbusRealtime $session } else { try { $attempt.Socket.Dispose() } catch {} }
            $reason = "$($_.Exception.Message)"
            if (-not $reason.StartsWith('NIMBUS_CLOSED')) { throw }
            if ($status -in 401, 402, 403 -and $pool.Count -gt 1) { [void]$pool.Remove($attempt.Key); continue }
            $retry++
            if ($retry -lt 4 -and ($status -eq 0 -or $status -eq 429 -or $status -ge 500)) {
                $Offset++
                Wait-NimbusBackoff (800 * $retry) $ShouldStop
                continue
            }
            $hint = switch ($status) {
                401 { 'API Key 无效，请在设置中检查（需与业务空间同一地域）' }
                402 { '百炼账户欠费' }
                403 { '没有访问权限，请检查 API Key、业务空间 ID 与模型开通状态' }
                404 { '接口地址或模型名称不存在' }
                429 { '请求过于频繁' }
                default { '无法连接 Qwen 实时接口' }
            }
            throw "$hint$(if ($status) { " (HTTP $status)" }): $($reason -replace '^NIMBUS_CLOSED:\s*', '')"
        }
    }
}

# 把本轮输入写进会话并请求回复。整段持锁，画面线程不会插到提交中间
function Submit-NimbusTurn($Session, [hashtable]$Config, [hashtable]$Turn) {
    [System.Threading.Monitor]::Enter($Session.SendLock)
    try {
        $outputs = @($Turn.Outputs)
        $unknown = @($outputs | Where-Object { -not $Session.Known.Contains($_.call_id) })
        if ($unknown.Count -gt 0) {
            # 会话是新建的，不认识这些调用：改用文字回放
            Send-NimbusRealtime $Session @{ type = 'session.update'; session = @{ instructions = $Turn.Replay } }
        }
        else {
            foreach ($item in $outputs) {
                Send-NimbusRealtime $Session @{ type = 'conversation.item.create'; item = @{ type = 'function_call_output'; call_id = $item.call_id; output = $item.output } }
                [void]$Session.Known.Remove($item.call_id)
            }
            if ($Turn.Instructions) {
                Send-NimbusRealtime $Session @{ type = 'session.update'; session = @{ instructions = $Turn.Instructions; tools = @($Turn.Tools) } }
            }
        }
        $frames = @($Turn.Frames | Where-Object { $_ })
        foreach ($frame in $frames) { Send-NimbusFrame $Session $frame }
        if ($frames.Count -eq 0) { Send-NimbusSilence $Session ([int]$Session.AudioClock.ElapsedMilliseconds) }
        Send-NimbusRealtime $Session @{ type = 'input_audio_buffer.commit' }
        Send-NimbusRealtime $Session @{ type = 'response.create' }
        $Session.PendingFrames = 0
        $Session.Change = 0.0
    }
    finally { [System.Threading.Monitor]::Exit($Session.SendLock) }
}

# 任务结束时补交未回复的工具结果（不触发新回复），下一任务可直接复用会话
function Complete-NimbusOutputs($Session, $Outputs) {
    if (-not (Test-NimbusRealtimeAlive $Session)) { return }
    foreach ($item in @($Outputs)) {
        if (-not $item -or -not $Session.Known.Contains($item.call_id)) { continue }
        Send-NimbusRealtime $Session @{ type = 'conversation.item.create'; item = @{ type = 'function_call_output'; call_id = $item.call_id; output = $item.output } }
        [void]$Session.Known.Remove($item.call_id)
    }
}

# 执行一轮回复。Live.Session 是当前会话（画面线程向它推流）。
# race > 1 时为“对冲竞速”：hedgeMs 内无输出就另开会话并行请求，先出字者胜出，其余立即关闭；只执行胜者的动作
function Invoke-NimbusRealtimeTurn {
    param(
        [Parameter(Mandatory)] [hashtable]$Live,
        [Parameter(Mandatory)] [hashtable]$Config,
        # Instructions, Replay, Tools, Outputs, Frames。注意不能叫 $Turn：回调按动态作用域读取调用方的 $turn
        [Parameter(Mandatory)] [hashtable]$Request,
        [Parameter(Mandatory)] [scriptblock]$OnDelta,
        [Parameter(Mandatory)] [scriptblock]$ShouldStop,
        # 可选：某个工具调用的参数传完后立即回调
        [scriptblock]$OnToolCall
    )
    $race = [Math]::Max(1, [Math]::Min(4, [int]$(if ($Config.race) { $Config.race } else { 1 })))
    $hedgeMs = if ($null -ne $Config.hedgeMs) { [int]$Config.hedgeMs } else { 800 }
    $keys = Get-NimbusApiKeys $Config
    $lanes = [System.Collections.Generic.List[hashtable]]::new()
    $winner = $null
    $failures = 0
    $lanesUsed = 0
    $content = [Text.StringBuilder]::new()
    $calls = [ordered]@{}
    $announced = @{}
    $usage = $null
    $finish = $null
    $ttft = 0
    $started = [System.Diagnostics.Stopwatch]::StartNew()
    $quiet = [System.Diagnostics.Stopwatch]::StartNew()

    # 新开一路：新会话用文字回放补齐上下文
    $openLane = {
        param([int]$offset)
        $session = Open-NimbusRealtime -Config $Config -Instructions $Request.Replay -Tools $Request.Tools -ShouldStop $ShouldStop -Offset $offset
        try { Submit-NimbusTurn $session $Config @{ Outputs = @(); Frames = $Request.Frames; Replay = $Request.Replay; Tools = $Request.Tools } }
        catch { Close-NimbusRealtime $session; throw }
        return $session
    }

    try {
        $primary = $Live.Session
        if ((Test-NimbusRealtimeAlive $primary) -and $primary.Signature -ceq (Get-NimbusSessionSignature $Config)) {
            try { Submit-NimbusTurn $primary $Config $Request }
            catch {
                if ("$_" -notmatch 'NIMBUS_CLOSED') { throw }
                Close-NimbusRealtime $primary
                $primary = & $openLane 0
            }
        }
        else {
            Close-NimbusRealtime $primary
            $Live.Session = $null
            $primary = & $openLane 0
        }
        $Live.Session = $primary
        $lanes.Add($primary)
        $lanesUsed = 1
        $started.Restart()
        $quiet.Restart()

        while ($true) {
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            if (-not $winner -and $lanes.Count -lt $race -and $started.ElapsedMilliseconds -ge $hedgeMs * $lanesUsed -and $lanesUsed -lt $race) {
                $lanesUsed++
                try { $lanes.Add((& $openLane ($lanesUsed - 1))) }
                catch { if ("$_" -match 'NIMBUS_STOP') { throw } }
            }

            $failed = $null
            foreach ($lane in @($lanes)) {
                if ($winner -and -not [object]::ReferenceEquals($lane, $winner)) { continue }
                try {
                    $message = Receive-NimbusRealtime $lane $(if ($lanes.Count -gt 1 -and -not $winner) { 10 } else { 40 })
                    if (-not $message) { continue }
                    if ($message.type -eq 'error') {
                        $text = "$($message.error.code) $($message.error.message)"
                        if ($text -match '(?i)rate|limit|throttl|internal|timeout|unavailable|expired') { throw "NIMBUS_CLOSED: $text" }
                        throw "接口错误: $($message.error.message)"
                    }
                }
                catch {
                    if ("$_" -notmatch 'NIMBUS_CLOSED') { throw }
                    $failed = "$($_.Exception.Message)" -replace '^NIMBUS_CLOSED:\s*', ''
                    Close-NimbusRealtime $lane
                    [void]$lanes.Remove($lane)
                    continue
                }
                $quiet.Restart()
                $type = "$($message.type)"
                if (-not $winner -and $type -match '^response\.(text\.delta|audio_transcript\.delta|function_call_arguments\.(delta|done)|done)$') {
                    $winner = $lane
                    $ttft = [int]$started.ElapsedMilliseconds
                    foreach ($other in @($lanes)) {
                        if (-not [object]::ReferenceEquals($other, $winner)) { Close-NimbusRealtime $other; [void]$lanes.Remove($other) }
                    }
                    $Live.Session = $winner
                }

                if ($type -in 'response.text.delta', 'response.audio_transcript.delta') {
                    [void]$content.Append($message.delta)
                    & $OnDelta 'text' $message.delta
                }
                elseif ($type -eq 'response.function_call_arguments.delta') {
                    if (-not $announced[$message.call_id]) { $announced[$message.call_id] = $true; & $OnDelta 'tool_pending' '' }
                }
                elseif ($type -eq 'response.function_call_arguments.done' -or ($type -eq 'response.output_item.done' -and $message.item.type -eq 'function_call')) {
                    $item = if ($message.item) { $message.item } else { $message }
                    $id = "$($item.call_id)"
                    if ($id -and $item.name -and -not $calls.Contains($id)) {
                        $calls[$id] = @{ id = $id; type = 'function'; function = @{ name = "$($item.name)"; arguments = "$($item.arguments)" } }
                        [void]$lane.Known.Add($id)
                        if ($OnToolCall) { & $OnToolCall $calls[$id] }
                        $quiet.Restart()
                    }
                }
                elseif ($type -eq 'response.done') {
                    $response = $message.response
                    foreach ($item in @($response.output)) {
                        if ($item.type -eq 'function_call' -and $item.call_id -and -not $calls.Contains("$($item.call_id)")) {
                            $calls["$($item.call_id)"] = @{ id = "$($item.call_id)"; type = 'function'; function = @{ name = "$($item.name)"; arguments = "$($item.arguments)" } }
                            [void]$lane.Known.Add("$($item.call_id)")
                        }
                    }
                    $usage = $response.usage
                    $finish = "$($response.status)"
                    if ($finish -eq 'failed') { throw "接口错误: $($response.status_details.error.message)" }
                    if ($finish -eq 'incomplete' -and "$($response.status_details.reason)" -match 'max') { $finish = 'length' }
                    return @{ content = $content.ToString(); toolCalls = @($calls.Values); usage = $usage; finish = $finish; ttft = $ttft; lanes = $lanesUsed }
                }
            }

            if ($lanes.Count -eq 0 -or $quiet.ElapsedMilliseconds -gt 60000) {
                # 已经拿到动作或文字：按现有内容返回，绝不重新请求以免重复执行
                if ($calls.Count -gt 0 -or $content.Length -gt 0) {
                    Close-NimbusRealtime $Live.Session
                    return @{ content = $content.ToString(); toolCalls = @($calls.Values); usage = $null; finish = 'interrupted'; ttft = $ttft; lanes = $lanesUsed }
                }
                foreach ($lane in @($lanes)) { Close-NimbusRealtime $lane }
                $lanes.Clear()
                $winner = $null
                $failures++
                if ($failures -ge 4) { throw "模型响应中断，请重试 $failed" }
                # 首次立即重连（常见于空闲会话被服务端回收），之后退避
                Wait-NimbusBackoff (1500 * ($failures - 1)) $ShouldStop
                $session = & $openLane $failures
                $lanes.Add($session)
                $Live.Session = $session
                $quiet.Restart()
            }
        }
    }
    catch {
        foreach ($lane in @($lanes)) { Close-NimbusRealtime $lane }
        throw
    }
}
