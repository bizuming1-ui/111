# Nimbus · 本地 HTTP 服务（仅监听 localhost，所有接口需要一次性令牌）

function Send-NimbusResponse($context, [int]$status, [string]$type, [byte[]]$bytes) {
    $res = $context.Response
    $res.StatusCode = $status
    $res.ContentType = $type
    $res.Headers['Cache-Control'] = 'no-store'
    $res.Headers['X-Content-Type-Options'] = 'nosniff'
    $res.ContentLength64 = $bytes.Length
    $res.OutputStream.Write($bytes, 0, $bytes.Length)
    $res.Close()
}

function Send-NimbusJson($context, $data, [int]$status = 200) {
    $json = ConvertTo-Json -InputObject $data -Depth 8 -Compress
    Send-NimbusResponse $context $status 'application/json; charset=utf-8' ([Text.Encoding]::UTF8.GetBytes($json))
}

function New-NimbusState {
    return [hashtable]::Synchronized(@{
            Events   = [System.Collections.ArrayList]::new()
            Messages = [System.Collections.ArrayList]::new()
            Running  = $false
            Stop     = $false
            Pending  = $null
            Reply    = $null
            Quit     = $false
            Live     = New-NimbusLive
            Voice    = $null
            Session  = [Guid]::NewGuid().ToString('N')
            Memory   = $null
            LogCache = $null
            Omni     = $null
            OmniKey  = $null
        })
}

# 工作运行空间常驻复用：脚本只加载一次，HTTP 连接跨任务保持，任务启动几乎零延迟
function Get-NimbusWorkerRunspace([string]$Root) {
    # 上一个任务的管线可能还在收尾，等它结束；卡住则换新的运行空间
    # 还在预热时耐心等它完成：丢弃半热的运行空间等于回到冷启动
    $patience = if ($script:WorkerIsWarmup) { 30000 } else { 3000 }
    $script:WorkerIsWarmup = $false
    if ($script:WorkerHandle -and -not $script:WorkerHandle.AsyncWaitHandle.WaitOne($patience)) {
        # Dispose 会阻塞到管线结束，这里只发停止信号后弃用
        try { [void]$script:Worker.BeginStop($null, $null) } catch {}
        $script:Worker = $null
        $script:WorkerHandle = $null
        $script:Runspace = $null
    }
    if ($script:Worker) {
        try { $script:Worker.Dispose() } catch {}
        $script:Worker = $null
        $script:WorkerHandle = $null
    }
    if ($script:Runspace -and $script:Runspace.RunspaceStateInfo.State -eq 'Opened') { return $script:Runspace }

    $runspace = [runspacefactory]::CreateRunspace()
    if ($IsWindows) { $runspace.ApartmentState = 'STA' }
    $runspace.ThreadOptions = 'ReuseThread'
    $runspace.Open()
    $script:Runspace = $runspace
    return $runspace
}

$script:WorkerLoader = {
    param($Root)
    foreach ($file in 'Native', 'Desktop', 'Tools', 'Skills', 'Model', 'Realtime', 'Live', 'Agent', 'Config') { . (Join-Path $Root "src/$file.ps1") }
}

# 启动服务时在后台预热：加载脚本、无障碍组件，并提前建立到百炼的 HTTP 连接
function Start-NimbusWarmup([string]$Root, [hashtable]$State) {
    $worker = [powershell]::Create()
    $worker.Runspace = Get-NimbusWorkerRunspace $Root
    [void]$worker.AddScript({
            param($Root, $Loader, $State)
            . ([scriptblock]::Create($Loader)) $Root
            try {
                Initialize-NimbusDesktop
                $config = Get-NimbusConfig
                if ($config.apiKey) { Start-NimbusRouteWarm $config }
                # Omni 链路启动即连接（不发画面）
                if ($config.apiKey) { [void](Get-NimbusOmniLink $State $config '') }
            }
            catch {}
            # 本地预热：截图运行空间与无障碍组件首次加载较慢，提前做掉（画面不离开本机）
            try {
                [void](Receive-NimbusScreenshot (Start-NimbusScreenshot 640 400))
                [void](Get-NimbusUiTree)
                $script:ElementMap = @{}
                $script:TargetHandle = 0
            }
            catch {}
        }.ToString()).AddArgument($Root).AddArgument($script:WorkerLoader.ToString()).AddArgument($State)
    $script:Worker = $worker
    $script:WorkerHandle = $worker.BeginInvoke()
    $script:WorkerIsWarmup = $true
}

function Start-NimbusTask([string]$task, [hashtable]$State, [hashtable]$Config, [string]$Root) {
    $State.Running = $true
    $State.Stop = $false
    $State.Reply = $null
    Add-NimbusEvent $State 'user' @{ text = $task }

    $worker = [powershell]::Create()
    $worker.Runspace = Get-NimbusWorkerRunspace $Root
    [void]$worker.AddScript({
            param($Root, $Task, $State, $Config, $Loader)
            $ErrorActionPreference = 'Stop'
            try {
                if (-not (Get-Command Invoke-NimbusAgent -ErrorAction Ignore)) { . ([scriptblock]::Create($Loader)) $Root }
                Initialize-NimbusDesktop
                # 运行空间复用时清掉上一任务的元素编号与目标窗口
                $script:ElementMap = @{}
                $script:TargetHandle = 0
                $script:LastCursor = $null
                Invoke-NimbusAgent -Task $Task -State $State -Config $Config
            }
            catch {
                $message = "$($_.Exception.Message)"
                # 与主线程读取事件使用同一把锁
                if (Get-Command Add-NimbusEvent -ErrorAction Ignore) { Add-NimbusEvent $State 'error' @{ text = $message } }
                else { [void]$State.Events.Add(@{ type = 'error'; text = $message; seq = $State.Events.Count + 1 }) }
                $State.Running = $false
            }
        }.ToString()).AddArgument($Root).AddArgument($task).AddArgument($State).AddArgument($Config).AddArgument($script:WorkerLoader.ToString())
    $script:WorkerHandle = $worker.BeginInvoke()
    return $worker
}

# ── 执行日志：事件流按时间线整理（去掉图片、合并流式增量、密钥打码），附汇总指标 ──
# 增量整理：已处理过的事件缓存在 State 里，每次只处理新增部分，长会话里打开日志面板也不拖慢服务
function New-NimbusLogCache([string]$session) {
    return @{
        session = $session; done = 0; pending = $null; text = [System.Text.StringBuilder]::new()
        timeline = [System.Collections.Generic.List[object]]::new(); steps = [System.Collections.Generic.List[object]]::new()
        prompt = 0L; cached = 0L; completion = 0L; tools = 0; failed = 0; errors = 0; tasks = 0
        tpsSum = 0.0; tpsCount = 0; ttftSum = 0.0; ttftCount = 0; first = 0L; last = 0L
        previousEnd = 0L; taskStart = 0L; gapSum = 0L; gapCount = 0; gapMax = 0L
    }
}

# -Tail 0 返回完整时间线（导出用）；大于 0 只带最后 N 条（面板刷新用），汇总与步骤表始终是全量
function Get-NimbusExecutionLog([hashtable]$State, [hashtable]$Config, [int]$Tail = 0) {
    $cache = $State.LogCache
    if (-not $cache -or $cache.session -ne "$($State.Session)" -or $cache.done -gt $State.Events.Count) {
        $cache = $State.LogCache = New-NimbusLogCache "$($State.Session)"
    }
    [System.Threading.Monitor]::Enter($State.Events.SyncRoot)
    try {
        $count = $State.Events.Count
        $events = @(if ($cache.done -lt $count) { $State.Events.GetRange($cache.done, $count - $cache.done) })
    }
    finally { [System.Threading.Monitor]::Exit($State.Events.SyncRoot) }

    foreach ($e in $events) {
        if (-not $cache.first) { $cache.first = [long]$e.at }
        $cache.last = [long]$e.at
        $type = $e.type
        $delta = $type -eq 'thinking' -or $type -eq 'text'
        if ($cache.pending -and (-not $delta -or $cache.pending.type -ne $type)) {
            $cache.pending.text = Protect-NimbusText $cache.text.ToString()
            $cache.timeline.Add($cache.pending)
            $cache.pending = $null
            [void]$cache.text.Clear()
        }
        # 相邻的思考 / 回复增量合并成一条：日志可读，体积也小得多
        if ($delta) {
            if (-not $cache.pending) {
                # gapMs：距上一条记录结束的间隔；taskMs：距本任务开始
                $cache.pending = [ordered]@{ seq = $e.seq; at = $e.at; type = $type; gapMs = $(if ($cache.previousEnd) { [long]$e.at - $cache.previousEnd } else { 0L }); taskMs = [long]$e.at - $cache.taskStart; durationMs = 0L; chunks = 0; text = '' }
            }
            $cache.pending.chunks++
            $cache.pending.durationMs = [long]$e.at - [long]$cache.pending.at
            $cache.previousEnd = [long]$e.at
            [void]$cache.text.Append("$($e.text)")
            continue
        }
        if ($type -eq 'user') { $cache.taskStart = [long]$e.at; $cache.previousEnd = 0L }
        elseif (-not $cache.taskStart) { $cache.taskStart = [long]$e.at }
        $item = [ordered]@{ seq = $e.seq; at = $e.at; type = $type; gapMs = $(if ($cache.previousEnd) { [long]$e.at - $cache.previousEnd } else { 0L }); taskMs = [long]$e.at - $cache.taskStart }
        $cache.previousEnd = [long]$e.at
        foreach ($key in $e.Keys) {
            if ($key -eq 'seq' -or $key -eq 'at' -or $key -eq 'type' -or $key -eq 'image') { continue }
            $value = $e[$key]
            $item[$key] = if ($value -is [string]) { Protect-NimbusText $value } else { $value }
        }
        $cache.timeline.Add($item)
        switch ($type) {
            'user' { $cache.tasks++ }
            'usage' {
                $cache.steps.Add($item)
                $cache.prompt += [long]$e.prompt; $cache.cached += [long]$e.cached; $cache.completion += [long]$e.completion
                if ($null -ne $e.tps) { $cache.tpsSum += $e.tps; $cache.tpsCount++ }
                if ($null -ne $e.ttft) { $cache.ttftSum += $e.ttft; $cache.ttftCount++ }
            }
            'timing' {
                if ([int]$e.step -gt 1) {
                    $cache.gapSum += [long]$e.stepGapMs; $cache.gapCount++
                    $cache.gapMax = [Math]::Max($cache.gapMax, [long]$e.stepGapMs)
                }
            }
            'subagent' { $cache.prompt += [long]$e.prompt; $cache.cached += [long]$e.cached; $cache.completion += [long]$e.completion }
            'tool' { $cache.tools++ }
            'tool_result' { if (-not $e.ok) { $cache.failed++ } }
            'error' { $cache.errors++ }
        }
    }
    $cache.done = $count

    $total = $cache.timeline.Count
    $from = if ($Tail -gt 0) { [Math]::Max(0, $total - $Tail) } else { 0 }
    $timeline = [System.Collections.Generic.List[object]]::new($cache.timeline.GetRange($from, $total - $from))
    # 还在流式输出中的那一条给快照，缓存里的继续累积
    if ($cache.pending) {
        $open = [ordered]@{}
        foreach ($key in $cache.pending.Keys) { $open[$key] = $cache.pending[$key] }
        $open.text = Protect-NimbusText $cache.text.ToString()
        $timeline.Add($open)
    }
    $sum = [ordered]@{
        tasks = $cache.tasks; steps = $cache.steps.Count; prompt = $cache.prompt; cached = $cache.cached; completion = $cache.completion
        tools = $cache.tools; failed = $cache.failed; errors = $cache.errors
        hitPercent = $(if ($cache.prompt -gt 0) { [Math]::Round(100.0 * $cache.cached / $cache.prompt, 1) })
        avgTps = $(if ($cache.tpsCount) { [Math]::Round($cache.tpsSum / $cache.tpsCount, 1) })
        avgTtftMs = $(if ($cache.ttftCount) { [int]($cache.ttftSum / $cache.ttftCount) })
        durationMs = $cache.last - $cache.first
        avgStepGapMs = $(if ($cache.gapCount) { [int]($cache.gapSum / $cache.gapCount) })
        maxStepGapMs = $(if ($cache.gapCount) { [long]$cache.gapMax })
    }
    $settings = [ordered]@{}
    # 只列白名单里的设置项：Key、业务空间 ID、接口地址不进日志
    foreach ($name in 'model', 'effort', 'speed', 'approval', 'race', 'hedgeMs', 'vision', 'hires', 'perception', 'omniMode', 'explicitCache', 'eager', 'instant', 'maxSteps', 'omniGate', 'smartWait', 'fastSettle', 'engine', 'prewarm', 'unified', 'interleave', 'subagents', 'duplicateHedge') { $settings[$name] = $Config[$name] }
    $status = if ($State.Pending) { 'waiting' } elseif ($State.Running) { 'running' } else { 'idle' }
    return [ordered]@{
        app = 'Nimbus'; format = 1; generatedAt = (Get-Date -Format 'o'); session = "$($State.Session)"
        state = $status; settings = $settings; summary = $sum; steps = @($cache.steps); total = $total; timeline = $timeline
    }
}

# 删除当前对话：内存里的消息与事件、本会话的观察日志文件、本会话写入的最近任务
function Remove-NimbusConversation([hashtable]$State) {
    $file = if ($State.Memory) { $State.Memory.file }
    if ($file -and (Test-Path -LiteralPath $file)) { Remove-Item -LiteralPath $file -Force -ErrorAction Stop }
    $removed = Remove-NimbusHistorySession "$($State.Session)"
    Reset-NimbusConversation $State
    return $removed
}

function Reset-NimbusConversation([hashtable]$State) {
    $State.Messages.Clear()
    # 下一个任务开启新的观察日志
    $State.Memory = $null
    $State.Events.Clear()
    $State.LogCache = $null
    if ($State.Omni) { $State.Omni.Refresh() }
    $State.Pending = $null
    $State.Live.Keyframes.Clear()
    $State.Live.Sent = 0
    $State.Live.Latest = $null
    $State.Session = [Guid]::NewGuid().ToString('N')
}

function Invoke-NimbusRoute($context, [hashtable]$State, [string]$Token, [string]$Root, [int]$Port) {
    $req = $context.Request
    $path = $req.Url.AbsolutePath

    # 防 DNS 重绑定
    if ($req.Headers['Host'] -notin "localhost:$Port", "127.0.0.1:$Port") { Send-NimbusJson $context @{ error = 'forbidden' } 403; return }

    $static = @{
        '/'        = 'index.html', 'text/html; charset=utf-8'
        '/app.css' = 'app.css', 'text/css; charset=utf-8'
        '/app.js'  = 'app.js', 'text/javascript; charset=utf-8'
    }
    if ($req.HttpMethod -eq 'GET' -and $static.ContainsKey($path)) {
        $file, $type = $static[$path]
        Send-NimbusResponse $context 200 $type ([System.IO.File]::ReadAllBytes((Join-Path $Root "ui/$file")))
        return
    }
    if (-not $path.StartsWith('/api/')) { Send-NimbusJson $context @{ error = 'not found' } 404; return }
    if ($req.Headers['X-Nimbus-Token'] -cne $Token) { Send-NimbusJson $context @{ error = 'unauthorized' } 401; return }

    $body = $null
    if ($req.HttpMethod -eq 'POST') {
        $reader = [System.IO.StreamReader]::new($req.InputStream, [Text.Encoding]::UTF8)
        $raw = $reader.ReadToEnd()
        if ($raw) { $body = ConvertFrom-NimbusJson $raw }
    }

    switch ("$($req.HttpMethod) $path") {
        'GET /api/events' {
            $since = [int]$req.QueryString['since']
            # 先读运行状态再取事件，保证 running=false 时结束事件一定已在本批或之前
            $running = [bool]$State.Running
            [System.Threading.Monitor]::Enter($State.Events.SyncRoot)
            try {
                $count = $State.Events.Count
                $slice = @(if ($since -lt $count) { $State.Events.GetRange($since, [Math]::Min(400, $count - $since)) })
            }
            finally { [System.Threading.Monitor]::Exit($State.Events.SyncRoot) }
            Send-NimbusJson $context @{ events = $slice; running = $running }
        }
        'GET /api/log' { Send-NimbusJson $context (Get-NimbusExecutionLog $State (Get-NimbusConfig) ([int]$req.QueryString['tail'])) }
        'POST /api/delete' {
            # 执行中：先请求停止，客户端在任务收尾后再调用一次
            if ($State.Running) { $State.Stop = $true; Send-NimbusJson $context @{ ok = $false; stopping = $true }; return }
            Send-NimbusJson $context @{ ok = $true; removed = (Remove-NimbusConversation $State) }
        }
        'GET /api/live' {
            # 有人在看时画面线程才截屏；since 相同则不重复传图
            $live = $State.Live
            $live.ViewedAt = [DateTime]::UtcNow
            $frame = $live.Latest
            $data = @{ seq = 0; streaming = [bool]($live.Active -and -not $live.Paused); frames = [int]$live.Sent }
            if ($frame) {
                $data.seq = $frame.seq
                $data.change = $frame.change
                $data.ageMs = [int]([DateTime]::UtcNow - $frame.at).TotalMilliseconds
                if ($frame.seq -ne [int]$req.QueryString['since']) { $data.image = $(if ($req.QueryString['full'] -eq '1') { $frame.full } else { $frame.thumb }) }
            }
            Send-NimbusJson $context $data
        }
        'GET /api/config' {
            $c = Get-NimbusConfig
            $c.hasKey = [bool]$c.apiKey
            $c.keyCount = (Get-NimbusApiKeys $c).Count
            $c.Remove('apiKey')
            $c.Remove('extraKeys')
            $c.routeCount = @($c.routes).Count
            $c.Remove('routes')
            Send-NimbusJson $context $c
        }
        'POST /api/config' {
            Save-NimbusConfig $body
            Send-NimbusJson $context @{ ok = $true }
        }
        'GET /api/library' { Send-NimbusJson $context (Get-NimbusLibrary (Get-NimbusConfig) $Root) }
        'POST /api/library/install' {
            $kind = "$($body.kind)"
            $content = if ($body.catalog) {
                $name = "$($body.catalog)"
                if ($name -cnotmatch '^[a-z0-9-]+$') { throw 'Invalid name' }
                Get-Content -LiteralPath (Join-Path $Root "catalog/${kind}s/$name/$(Get-NimbusItemFileName $kind)") -Raw -Encoding utf8
            }
            elseif ($body.url) { Get-NimbusRemoteItem "$($body.url)" $kind }
            else { "$($body.content)" }
            # preview：只返回内容给用户审阅，确认后再安装
            if ($body.preview) { Send-NimbusJson $context @{ content = $content }; return }
            Send-NimbusJson $context @{ ok = $true; name = (Install-NimbusItem $kind $content $Root) }
        }
        'POST /api/library/remove' {
            if ($State.Running) { Send-NimbusJson $context @{ error = 'A task is running' } 409; return }
            Remove-NimbusItem "$($body.kind)" "$($body.name)"
            Send-NimbusJson $context @{ ok = $true }
        }
        'POST /api/voice' {
            # 按住说话：浏览器送来 16 kHz 单声道 PCM16，由实时模型服务转写；后台进行，不阻塞服务循环
            $config = Get-NimbusConfig
            $uri = Get-NimbusRealtimeUri $config
            if (-not $config.apiKey -or -not $uri) { Send-NimbusJson $context @{ error = 'Voice input requires a Model Studio API Key, Workspace ID and the official endpoint' } 400; return }
            if ("$($body.audio)".Length -gt 2700000) { Send-NimbusJson $context @{ error = 'Recording too long (max 60 s)' } 400; return }
            $pcm = [Convert]::FromBase64String("$($body.audio)")
            if ($pcm.Length -lt 6400) { Send-NimbusJson $context @{ error = 'Recording too short' } 400; return }
            $State.Voice = [Nimbus.VoiceJob]::Start($uri, "$($config.apiKey)", $pcm)
            Send-NimbusJson $context @{ ok = $true }
        }
        'GET /api/voice' {
            $job = $State.Voice
            if (-not $job) { Send-NimbusJson $context @{ done = $true; text = ''; error = 'No recording' }; return }
            Send-NimbusJson $context @{ done = [bool]$job.Done; text = "$($job.Text)"; error = "$($job.Error)" }
        }
        'GET /api/history' { Send-NimbusJson $context @{ items = @(Get-NimbusHistory) } }
        'POST /api/task' {
            $task = "$($body.task)".Trim()
            if (-not $task) { Send-NimbusJson $context @{ error = 'Task is empty' } 400; return }
            if ($State.Running) { Send-NimbusJson $context @{ error = 'A task is already running' } 409; return }
            $config = Get-NimbusConfig
            $config.root = $Root
            if (-not $config.apiKey -and (Get-NimbusEngine $config.baseUrl $config.model $config.engine) -ne 'local') { Send-NimbusJson $context @{ error = 'Enter your DashScope API Key in Settings first' } 400; return }
            try { [void](Get-NimbusModelUri $config) }
            catch { Send-NimbusJson $context @{ error = "$($_.Exception.Message) (set it in Settings)" } 400; return }
            $script:Worker = Start-NimbusTask $task $State $config $Root
            Send-NimbusJson $context @{ ok = $true }
        }
        'POST /api/stop' { $State.Stop = $true; Send-NimbusJson $context @{ ok = $true } }
        'POST /api/reply' {
            if ($body.id -and $body.id -eq $State.Pending) {
                $State.Reply = @{ id = $body.id; approved = [bool]$body.approved; text = "$($body.text)" }
            }
            Send-NimbusJson $context @{ ok = $true }
        }
        'POST /api/reset' {
            if ($State.Running) { Send-NimbusJson $context @{ error = 'A task is running' } 409; return }
            Reset-NimbusConversation $State
            Send-NimbusJson $context @{ ok = $true }
        }
        'POST /api/window' {
            if ($body.action -eq 'close') { $State.Stop = $true; $State.Quit = $true }
            elseif ($body.action -in 'minimize', 'zoom') { Set-NimbusWindowState $body.action }
            Send-NimbusJson $context @{ ok = $true }
        }
        default { Send-NimbusJson $context @{ error = 'not found' } 404 }
    }
}

function Start-NimbusServer {
    param([string]$Root, [int]$Port, [string]$Token, $Browser, [scriptblock]$OnReady)

    $listener = [System.Net.HttpListener]::new()
    $listener.Prefixes.Add("http://localhost:$Port/")
    $listener.Start()
    try { [void][Nimbus.Native]::timeBeginPeriod(1) } catch {}
    $state = New-NimbusState
    $lastSeen = [DateTime]::UtcNow
    try { Start-NimbusWarmup $Root $state } catch {}
    try { Start-NimbusLiveFeed $state.Live $Root } catch {}
    $pending = $null
    $warmed = [DateTime]::UtcNow

    try {
        if ($OnReady) { & $OnReady }
        while (-not $state.Quit) {
            if (-not $pending) { $pending = $listener.GetContextAsync() }
            $arrived = $false
            # 单个连接异常（客户端中途断开）不能让整个服务退出
            try { $arrived = $pending.Wait(200) }
            catch {
                if (-not $listener.IsListening) { throw }
                $pending = $null
            }
            if ($arrived) {
                $context = $pending.Result
                $pending = $null
                $lastSeen = [DateTime]::UtcNow
                try { Invoke-NimbusRoute $context $state $Token $Root $Port }
                catch {
                    try { Send-NimbusJson $context @{ error = "$($_.Exception.Message)" } 500 } catch {}
                }
            }
            # 空闲时每 55 秒保活一次全部模型路由（GET /models，不产生 Token），下一个任务不必重新握手
            if (-not $state.Running -and ([DateTime]::UtcNow - $warmed).TotalSeconds -gt 55) {
                $warmed = [DateTime]::UtcNow
                try {
                    $config = Get-NimbusConfig
                    if ($config.apiKey) { Start-NimbusRouteWarm $config }
                }
                catch {}
            }
            # 窗口关闭且不再轮询时自动退出
            if ($Browser -and $Browser.HasExited -and ([DateTime]::UtcNow - $lastSeen).TotalSeconds -gt 75) { break }
        }
    }
    finally {
        $state.Stop = $true
        $state.Live.Quit = $true
        if ($state.Omni) { try { $state.Omni.Dispose() } catch {} }
        Start-Sleep -Milliseconds 300
        $listener.Stop()
        $listener.Close()
        if ($Browser -and -not $Browser.HasExited) { try { [void]$Browser.CloseMainWindow() } catch {} }
    }
}
