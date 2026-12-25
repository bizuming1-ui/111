# Nimbus · Qwen3.8-Flash（阿里云百炼，OpenAI 兼容接口，HTTP/2 + SSE 流式）
# 网络读取与解析在 .NET 后台线程进行：PowerShell 执行动作时回复流照常接收，不会积压或断开

if (-not ('Nimbus.ChatLane' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace Nimbus
{
    // 增量判断一段 JSON 对象参数是否已经写完：花括号归零即完整，字符串内的括号与转义不计
    public sealed class JsonObjectScanner
    {
        int depth;
        bool inString, escaped;
        public bool Complete { get; private set; }

        public bool Push(string chunk)
        {
            foreach (char c in chunk)
            {
                if (Complete) break;
                if (inString)
                {
                    if (escaped) escaped = false;
                    else if (c == '\\') escaped = true;
                    else if (c == '"') inString = false;
                }
                else if (c == '"') inString = true;
                else if (c == '{') depth++;
                else if (c == '}' && depth > 0 && --depth == 0) Complete = true;
            }
            return Complete;
        }
    }

    // 一次流式请求。事件为字符串数组：[类型, 参数...]
    public sealed class ChatLane : IDisposable
    {
        sealed class Call
        {
            public string Id = "", Name = "";
            public readonly StringBuilder Args = new StringBuilder();
            public readonly JsonObjectScanner Scan = new JsonObjectScanner();
            public bool Emitted, Announced;
        }

        // 全进程共用一个连接池：TLS 握手只做一次，HTTP/2 下并行竞速复用同一连接
        static readonly HttpClient Http = new HttpClient(KeepAlive(new SocketsHttpHandler
        {
            PooledConnectionIdleTimeout = TimeSpan.FromMinutes(10),
            PooledConnectionLifetime = TimeSpan.FromMinutes(30),
            ConnectTimeout = TimeSpan.FromSeconds(10)
        })) { Timeout = Timeout.InfiniteTimeSpan };

        // HTTP/2 PING 保活（.NET 5+；旧运行时没有这些属性就跳过）
        static SocketsHttpHandler KeepAlive(SocketsHttpHandler handler)
        {
            var type = typeof(SocketsHttpHandler);
            var delay = type.GetProperty("KeepAlivePingDelay");
            var timeout = type.GetProperty("KeepAlivePingTimeout");
            if (delay != null && timeout != null) { delay.SetValue(handler, TimeSpan.FromSeconds(30)); timeout.SetValue(handler, TimeSpan.FromSeconds(10)); }
            return handler;
        }

        public readonly ConcurrentQueue<string[]> Events = new ConcurrentQueue<string[]>();
        public string Key { get; private set; }
        public object Tag { get; set; }
        // 网络层计时（与 PowerShell 执行动作的耗时无关）：首个增量、流结束、最后一次收到数据
        readonly System.Diagnostics.Stopwatch age = System.Diagnostics.Stopwatch.StartNew();
        long firstMs = -1, activeMs;
        public long IdleMs { get { return age.ElapsedMilliseconds - Interlocked.Read(ref activeMs); } }
        public long AgeMs { get { return age.ElapsedMilliseconds; } }
        readonly CancellationTokenSource cts = new CancellationTokenSource();
        readonly SemaphoreSlim signal;
        readonly SortedDictionary<int, Call> calls = new SortedDictionary<int, Call>();

        ChatLane(string key, SemaphoreSlim signal) { Key = key; this.signal = signal; }

        public static ChatLane Start(string url, string key, byte[] body, SemaphoreSlim signal)
        {
            var lane = new ChatLane(key, signal);
            Task.Run(() => lane.Run(url, body));
            return lane;
        }

        // 预热连接：结果无关紧要，只为提前完成 DNS / TCP / TLS
        public static void Warm(string url, string key)
        {
            Task.Run(async () =>
            {
                try
                {
                    using (var request = new HttpRequestMessage(HttpMethod.Get, url))
                    {
                        request.Version = new Version(2, 0);
                        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", key);
                        using (var limit = new CancellationTokenSource(10000))
                        using (await Http.SendAsync(request, limit.Token)) { }
                    }
                }
                catch { }
            });
        }

        public void Cancel() { try { cts.Cancel(); } catch (ObjectDisposedException) { } }
        public void Dispose() { Cancel(); }

        // 取下一个事件；已经积压的同类文字增量合并成一条，PowerShell 落后时一次追平，从不为凑批而等待
        public bool TryNext(out string[] e)
        {
            if (!Events.TryDequeue(out e)) return false;
            if (e[0] != "reasoning" && e[0] != "text") return true;
            string[] next;
            StringBuilder merged = null;
            while (Events.TryPeek(out next) && next[0] == e[0] && Events.TryDequeue(out next))
            {
                if (merged == null) merged = new StringBuilder(e[1]);
                merged.Append(next[1]);
            }
            if (merged != null) e = new[] { e[0], merged.ToString() };
            return true;
        }

        void Emit(params string[] e)
        {
            Events.Enqueue(e);
            try { signal.Release(); } catch (ObjectDisposedException) { } catch (SemaphoreFullException) { }
        }

        static string Str(JsonElement e, string name)
        {
            JsonElement v;
            return e.ValueKind == JsonValueKind.Object && e.TryGetProperty(name, out v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
        }

        async Task Run(string url, byte[] body)
        {
            try
            {
                using (var request = new HttpRequestMessage(HttpMethod.Post, url))
                {
                    request.Version = new Version(2, 0);
                    request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", Key);
                    request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("text/event-stream"));
                    request.Content = new ByteArrayContent(body);
                    request.Content.Headers.ContentType = new MediaTypeHeaderValue("application/json");
                    using (var response = await Http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, cts.Token))
                    using (cts.Token.Register(() => response.Dispose()))
                    {
                        if (!response.IsSuccessStatusCode)
                        {
                            Emit("error", ((int)response.StatusCode).ToString(), ErrorText(await response.Content.ReadAsStringAsync()));
                            return;
                        }
                        using (var reader = new StreamReader(await response.Content.ReadAsStreamAsync(), Encoding.UTF8))
                        {
                            string line, finish = null;
                            while ((line = await reader.ReadLineAsync()) != null)
                            {
                                if (cts.IsCancellationRequested) return;
                                Interlocked.Exchange(ref activeMs, age.ElapsedMilliseconds);
                                if (!line.StartsWith("data:", StringComparison.Ordinal)) continue;
                                string data = line.Substring(5).Trim();
                                if (data == "[DONE]") break;
                                if (!Chunk(data, ref finish)) return;
                            }
                            if (finish == null) { Emit("error", "0", "Response stream ended early"); return; }
                            // 被长度截断的参数是残缺的，绝不能执行
                            if (finish != "length") Flush(int.MaxValue);
                            Emit("done", finish, (firstMs < 0 ? 0 : age.ElapsedMilliseconds - firstMs).ToString());
                        }
                    }
                }
            }
            catch (Exception e)
            {
                if (!cts.IsCancellationRequested) Emit("error", "0", e.GetBaseException().Message);
            }
        }

        static string ErrorText(string raw)
        {
            try
            {
                using (var doc = JsonDocument.Parse(raw))
                {
                    JsonElement error;
                    var root = doc.RootElement;
                    if (root.TryGetProperty("error", out error) && error.ValueKind == JsonValueKind.Object) return Str(error, "message") ?? raw;
                    return Str(root, "message") ?? raw;
                }
            }
            catch (JsonException) { return raw.Length > 300 ? raw.Substring(0, 300) : raw; }
        }

        bool Chunk(string data, ref string finish)
        {
            using (var doc = JsonDocument.Parse(data))
            {
                var root = doc.RootElement;
                JsonElement error, usage, choices, delta, tools, index, fn, value;
                if (root.TryGetProperty("error", out error) && error.ValueKind == JsonValueKind.Object)
                {
                    Emit("error", "0", Str(error, "message") ?? "API error");
                    return false;
                }
                if (root.TryGetProperty("usage", out usage) && usage.ValueKind == JsonValueKind.Object)
                {
                    string total = usage.TryGetProperty("total_tokens", out value) ? value.GetRawText() : "0";
                    string cached = usage.TryGetProperty("prompt_tokens_details", out value) && value.ValueKind == JsonValueKind.Object
                        && value.TryGetProperty("cached_tokens", out value) ? value.GetRawText() : "0";
                    string prompt = usage.TryGetProperty("prompt_tokens", out value) ? value.GetRawText() : "0";
                    string completion = usage.TryGetProperty("completion_tokens", out value) ? value.GetRawText() : "0";
                    string created = usage.TryGetProperty("prompt_tokens_details", out value) && value.ValueKind == JsonValueKind.Object
                        && value.TryGetProperty("cache_creation_input_tokens", out value) ? value.GetRawText() : "0";
                    Emit("usage", total, cached, prompt, completion, created);
                }
                if (!root.TryGetProperty("choices", out choices) || choices.ValueKind != JsonValueKind.Array || choices.GetArrayLength() == 0) return true;
                var choice = choices[0];
                if (choice.TryGetProperty("delta", out delta) && delta.ValueKind == JsonValueKind.Object)
                {
                    if (firstMs < 0 && (delta.TryGetProperty("tool_calls", out tools) || !string.IsNullOrEmpty(Str(delta, "reasoning_content")) || !string.IsNullOrEmpty(Str(delta, "content"))))
                        firstMs = age.ElapsedMilliseconds;
                    string text = Str(delta, "reasoning_content");
                    if (!string.IsNullOrEmpty(text)) Emit("reasoning", text);
                    text = Str(delta, "content");
                    if (!string.IsNullOrEmpty(text)) Emit("text", text);
                    if (delta.TryGetProperty("tool_calls", out tools) && tools.ValueKind == JsonValueKind.Array)
                    {
                        foreach (var item in tools.EnumerateArray())
                        {
                            int i = item.TryGetProperty("index", out index) ? index.GetInt32() : 0;
                            Call call;
                            if (!calls.TryGetValue(i, out call))
                            {
                                Flush(i);
                                calls[i] = call = new Call();
                            }
                            string id = Str(item, "id");
                            if (!string.IsNullOrEmpty(id)) call.Id = id;
                            if (item.TryGetProperty("function", out fn) && fn.ValueKind == JsonValueKind.Object)
                            {
                                string name = Str(fn, "name");
                                if (!string.IsNullOrEmpty(name)) call.Name = name;
                                string args = Str(fn, "arguments");
                                if (!string.IsNullOrEmpty(args)) { call.Args.Append(args); call.Scan.Push(args); }
                            }
                            if (!call.Announced) { call.Announced = true; Emit("tool_pending", i.ToString()); }
                            // 参数一写完就交出去，不等整段回复结束
                            if (call.Scan.Complete) Release(call);
                        }
                    }
                }
                string reason = Str(choice, "finish_reason");
                if (!string.IsNullOrEmpty(reason)) finish = reason;
            }
            return true;
        }

        // 序号更大的调用开始时，之前的调用必然已经结束；保持模型给出的顺序
        void Flush(int before)
        {
            foreach (var pair in calls) if (pair.Key < before) Release(pair.Value);
        }

        void Release(Call call)
        {
            if (call.Emitted || call.Id.Length == 0 || call.Name.Length == 0) return;
            foreach (var pair in calls)
            {
                if (ReferenceEquals(pair.Value, call)) break;
                if (!pair.Value.Emitted) return;
            }
            call.Emitted = true;
            string args = call.Args.ToString();
            Emit("tool", call.Id, call.Name, args.Trim().Length == 0 ? "{}" : args);
        }
    }

    // 路由网络：进程级记录每条路由的首字延迟与生成速度（指数平滑），失败路由进入冷却
    public sealed class RouteStat
    {
        public double Ttft, Tps;
        public int Samples, Failures;
        public DateTime CoolUntil = DateTime.MinValue;
    }

    public static class Router
    {
        static readonly ConcurrentDictionary<string, RouteStat> Stats = new ConcurrentDictionary<string, RouteStat>();
        public static RouteStat Get(string id) { return Stats.GetOrAdd(id, _ => new RouteStat()); }
        public static void Reset() { Stats.Clear(); }

        static double Blend(double old, double value) { return old <= 0 ? value : old * 0.6 + value * 0.4; }

        // ttftMs / tps 为 0 表示本次没有测到该项
        public static void Report(string id, double ttftMs, double tps)
        {
            var s = Get(id);
            lock (s)
            {
                if (ttftMs > 0) s.Ttft = Blend(s.Ttft, ttftMs);
                if (tps > 0) s.Tps = Blend(s.Tps, tps);
                s.Samples++; s.Failures = 0; s.CoolUntil = DateTime.MinValue;
            }
        }

        // 竞速中被超越：至少已经慢了 waitedMs
        public static void Slow(string id, double waitedMs)
        {
            var s = Get(id);
            lock (s) { s.Ttft = Blend(s.Ttft, Math.Max(waitedMs, s.Ttft) * 1.25); s.Samples++; }
        }

        public static void Fail(string id, int status)
        {
            var s = Get(id);
            lock (s)
            {
                s.Failures++;
                double seconds = status == 401 || status == 402 || status == 403 ? 600
                    : status == 429 ? 20 : Math.Min(120, 10 * Math.Pow(2, Math.Min(4, s.Failures - 1)));
                s.CoolUntil = DateTime.UtcNow.AddSeconds(seconds);
            }
        }

        // 分数越低越优先：预计输出 600 token 所需毫秒。没测过的路由先试一次；冷却中的排最后
        public static double Score(string id)
        {
            var s = Get(id);
            lock (s)
            {
                if (s.CoolUntil > DateTime.UtcNow) return 1e12 + (s.CoolUntil - DateTime.UtcNow).TotalMilliseconds;
                if (s.Samples == 0) return 0;
                return s.Ttft + 600000.0 / (s.Tps > 0 ? s.Tps : 50);
            }
        }
    }
}
'@
}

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

# 界面四档：同时决定截图精度、历史关键帧数量和思考强度。
# Width/Height 是发给模型的当前屏幕上限（从不放大）；LiveWidth 是实时画面与关键帧宽度
# hires：除闪电档外一律发送原生截图（最高 4K，从不放大），Token 与上传时间随之增加
function Get-NimbusVideoProfile([string]$effort, [bool]$hires = $false) {
    if ($hires -and $effort -ne 'none') {
        $base = Get-NimbusVideoProfile $effort
        $base.Width = 3840; $base.Height = 2400
        return $base
    }
    switch ($effort) {
        'none' { return @{ Width = 1600; Height = 1080; LiveWidth = 1280; History = 0 } }
        'high' { return @{ Width = 2560; Height = 1600; LiveWidth = 1600; History = 1 } }
        'max' { return @{ Width = 3840; Height = 2400; LiveWidth = 2560; History = 3 } }
        default { return @{ Width = 2560; Height = 1600; LiveWidth = 1600; History = 0 } }
    }
}

# Qwen3.8 只认 low / medium / xhigh（high、max 会被服务端都当成 xhigh），界面档位需要换算
function ConvertTo-NimbusReasoningEffort([string]$effort) {
    switch ($effort) { 'high' { 'medium' } 'max' { 'xhigh' } default { 'low' } }
}

function Get-NimbusModelBase([hashtable]$Config) {
    $url = "$($Config.baseUrl)".Trim().TrimEnd('/')
    if ($url.Contains('{workspaceId}')) {
        if (-not $Config.workspaceId) { throw 'Enter your Workspace ID in Settings (Model Studio console, same region as the API Key)' }
        $url = $url.Replace('{workspaceId}', "$($Config.workspaceId)")
    }
    return $url -replace '/chat/completions$', ''
}

function Get-NimbusModelUri([hashtable]$Config) {
    return "$(Get-NimbusModelBase $Config)/chat/completions"
}

function New-NimbusRequestBody([hashtable]$Config, [object[]]$Messages, $Tools) {
    $body = [ordered]@{
        model               = "$($Config.model)"
        messages            = @($Messages)
        stream              = $true
        stream_options      = @{ include_usage = $true }
        max_tokens          = 32768
        enable_thinking     = $Config.effort -ne 'none'
        # 默认每张图最多约 262 万像素，超出会被服务端缩小；开启后上限约 1677 万像素
        vl_high_resolution_images = $true
    }
    if ($Config.effort -eq 'none') { $body.temperature = 0.2 }
    else {
        # 不能与 thinking_budget 同时设置
        $body.reasoning_effort = ConvertTo-NimbusReasoningEffort "$($Config.effort)"
        # 历史思考内容原样回传，多步任务的决策前后一致
        $body.preserve_thinking = $true
    }
    if (@($Tools).Count -gt 0) {
        $body.tools = @($Tools)
        $body.tool_choice = 'auto'
        $body.parallel_tool_calls = $true
    }
    return , [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $body -Depth 20 -Compress))
}

# 路由表：主接口的全部 Key，加上设置里的备用路由（可跨地域 / 业务空间 / 模型）
# 顺序由实测结果决定；没有任何记录时保持配置顺序
function Get-NimbusRoutes([hashtable]$Config) {
    $primary = Get-NimbusModelUri $Config
    $list = [System.Collections.Generic.List[object]]::new()
    $keys = Get-NimbusApiKeys $Config
    if ($keys.Count -eq 0) { $keys = @('') }
    foreach ($k in $keys) { $list.Add((New-NimbusRoute $primary $k "$($Config.model)")) }
    foreach ($r in @($Config.routes)) {
        if (-not $r -or -not $r.baseUrl -or -not $r.key) { continue }
        $base = "$($r.baseUrl)".Trim().TrimEnd('/') -replace '/chat/completions$', ''
        $base = $base.Replace('{workspaceId}', "$($Config.workspaceId)")
        $model = if ($r.model) { "$($r.model)" } else { "$($Config.model)" }
        $list.Add((New-NimbusRoute "$base/chat/completions" "$($r.key)" $model))
    }
    $order = 0
    return , @($list | ForEach-Object { @{ Route = $_; Score = [Nimbus.Router]::Score($_.id); Order = $order++ } } |
            Sort-Object { $_.Score }, { $_.Order } | ForEach-Object { $_.Route })
}

function New-NimbusRoute([string]$url, [string]$key, [string]$model) {
    $hash = [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($key))).Substring(0, 10)
    $hostName = try { ([Uri]$url).Authority } catch { 'endpoint' }
    # label 只含模型与主机名，可安全写进日志
    return @{ id = "$url|$model|$hash"; url = $url; key = $key; model = $model; label = "$model@$($hostName -replace '^[^.]+\.(?=[a-z0-9-]+\.maas\.)', '')" }
}

# 预热全部路由的连接（不产生 Token）
function Start-NimbusRouteWarm([hashtable]$Config) {
    foreach ($route in (Get-NimbusRoutes $Config)) {
        if ($route.key) { [Nimbus.ChatLane]::Warm(($route.url -replace '/chat/completions$', '/models'), $route.key) }
    }
}

# 文字加若干张图片的用户消息；没有图片时用纯文字
function New-NimbusUserMessage([string]$text, [string[]]$frames = @()) {
    $images = @($frames | Where-Object { $_ })
    if ($images.Count -eq 0) { return @{ role = 'user'; content = $text } }
    $parts = [System.Collections.Generic.List[object]]::new()
    $parts.Add(@{ type = 'text'; text = $text })
    foreach ($frame in $images) {
        # 放大图可能是无损 PNG，按文件头区分
        $mime = if ($frame.StartsWith('iVBOR')) { 'image/png' } else { 'image/jpeg' }
        $parts.Add(@{ type = 'image_url'; image_url = @{ url = "data:$mime;base64,$frame" } })
    }
    return @{ role = 'user'; content = $parts.ToArray() }
}

# 每一步只保留最新一张截图：更早的观察换成不再变化的文字记忆摘要（含记忆指针 #M，可用 recall 取回全文）。
# 摘要一旦生成就逐字节不变，配合缓存断点，裁剪点之前的前缀持续命中
function Limit-NimbusContext([System.Collections.Generic.List[object]]$Chat, [int]$max = 2) {
    $heavy = @(for ($i = 0; $i -lt $Chat.Count; $i++) { if ($Chat[$i].observation) { $i } })
    if ($heavy.Count -lt $max) { return 0 }
    $trimmed = 0
    foreach ($i in $heavy[0..($heavy.Count - 2)]) {
        $text = if ($Chat[$i].content -is [string]) { $Chat[$i].content } else { $Chat[$i].content[0].text }
        $head = ($text -split '\[Current observation\]')[0].TrimEnd()
        $memo = if ($Chat[$i].digest) { $Chat[$i].digest } else { '(older screenshot and tree omitted; rely on the latest observation)' }
        $Chat[$i] = @{ role = 'user'; content = "$head`n$memo" }
        $trimmed++
    }
    return $trimmed
}

# 显式缓存只对百炼官方域名默认开启；自定义代理保持原请求格式
function Test-NimbusExplicitCache([hashtable]$Config) {
    if ($Config.explicitCache -is [bool] -and -not $Config.explicitCache) { return $false }
    if ("$($Config.explicitCache)" -eq 'force') { return $true }
    return "$($Config.baseUrl)" -match '^https://[^/]+\.aliyuncs\.com/'
}

function Add-NimbusCacheMark([hashtable]$Message) {
    if ($Message.content -is [string]) {
        if (-not $Message.content) { return }
        $Message.content = @(@{ type = 'text'; text = $Message.content; cache_control = @{ type = 'ephemeral' } })
        return
    }
    $parts = @($Message.content)
    if ($parts.Count -eq 0) { return }
    $last = $parts[$parts.Count - 1].Clone()
    $last.cache_control = @{ type = 'ephemeral' }
    $parts[$parts.Count - 1] = $last
    $Message.content = $parts
}

function Remove-NimbusCacheMarks([object[]]$Messages) {
    $removed = $false
    foreach ($m in $Messages) {
        if ($m.content -is [string]) { continue }
        $hit = $false
        foreach ($part in @($m.content)) {
            if ($part -is [System.Collections.IDictionary] -and $part.Contains('cache_control')) { $part.Remove('cache_control'); $hit = $true }
        }
        if (-not $hit) { continue }
        $removed = $true
        # 为打标记而改成数组的单段文字改回字符串
        $parts = @($m.content)
        if ($parts.Count -eq 1 -and $parts[0].type -eq 'text') { $m.content = $parts[0].text }
    }
    return $removed
}

# 发给接口前去掉本地标记字段。显式缓存断点（最多 4 个，这里用 3 个）：
# 系统提示（含工具定义）+ 上一个稳定边界 + 当前稳定边界（最新截图之前、以后不再变化的部分）
function Get-NimbusWireMessages([System.Collections.Generic.List[object]]$Chat, [switch]$ExplicitCache) {
    $marks = @{}
    if ($ExplicitCache -and $Chat.Count -gt 0) {
        for ($i = 0; $i -lt $Chat.Count; $i++) {
            if (-not $Chat[$i].observation) { continue }
            $j = $i - 1
            while ($j -gt 0 -and $Chat[$j].role -eq 'assistant') { $j-- }
            if ($j -gt 0) { $Chat[$j].anchor = $true }
            break
        }
        $anchors = @(for ($i = 1; $i -lt $Chat.Count; $i++) { if ($Chat[$i].anchor) { $i } })
        foreach ($i in @($anchors | Select-Object -Last 2)) { $marks[$i] = $true }
        if ($Chat[0].role -eq 'system') { $marks[0] = $true }
    }
    return , @(for ($i = 0; $i -lt $Chat.Count; $i++) {
            $m = $Chat[$i]
            if (-not $marks[$i] -and -not ($m.ContainsKey('observation') -or $m.ContainsKey('digest') -or $m.ContainsKey('anchor'))) { $m; continue }
            $wire = @{}
            foreach ($k in $m.Keys) { if ($k -notin 'observation', 'digest', 'anchor') { $wire[$k] = $m[$k] } }
            if ($marks[$i]) { Add-NimbusCacheMark $wire }
            $wire
        })
}

# 执行一轮回复。
# race > 1 时为“对冲竞速”：hedgeMs 内无输出就并行追加请求，先出字者胜出，其余立即取消；只执行胜者的动作
function Invoke-NimbusModelTurn {
    param(
        [Parameter(Mandatory)] [hashtable]$Config,
        [Parameter(Mandatory)] [object[]]$Messages,
        $Tools,
        # 回调按动态作用域读取调用方变量，所以参数名不能叫 $turn
        [Parameter(Mandatory)] [scriptblock]$OnDelta,
        [Parameter(Mandatory)] [scriptblock]$ShouldStop,
        # 可选：某个工具调用的参数传完后立即回调
        [scriptblock]$OnToolCall
    )
    $routes = [System.Collections.Generic.List[object]]::new()
    foreach ($r in (Get-NimbusRoutes $Config)) { $routes.Add($r) }
    # 请求体按模型缓存：备用路由使用其他模型时单独序列化一次
    $bodies = @{}
    $race = [Math]::Max(1, [Math]::Min(4, [int]$(if ($Config.race) { $Config.race } else { 1 })))
    $hedgeMs = if ($null -ne $Config.hedgeMs) { [int]$Config.hedgeMs } else { 800 }
    $stallMs = if ($Config.stallMs) { [Math]::Max(5000, [int]$Config.stallMs) } else { 45000 }
    $generation = 0
    $served = ''

    $signal = [System.Threading.SemaphoreSlim]::new(0)
    $lanes = [System.Collections.Generic.List[object]]::new()
    $content = [Text.StringBuilder]::new()
    $reasoning = [Text.StringBuilder]::new()
    $calls = [ordered]@{}
    $winner = $null
    $started = 0
    $failures = 0
    $tokens = 0
    $cached = 0
    $prompt = 0
    $completion = 0
    $created = 0
    $unmarked = $false
    $ttft = 0
    $clock = [System.Diagnostics.Stopwatch]::StartNew()

    $open = {
        $route = $routes[$started % $routes.Count]
        if (-not $bodies.ContainsKey($route.model)) {
            $per = $Config
            if ($route.model -cne "$($Config.model)") { $per = $Config.Clone(); $per.model = $route.model }
            $bodies[$route.model] = New-NimbusRequestBody $per $Messages $Tools
        }
        $lane = [Nimbus.ChatLane]::Start($route.url, $route.key, $bodies[$route.model], $signal)
        $lane.Tag = $route
        $lanes.Add($lane)
        $started++
    }
    $result = {
        param($finish)
        return @{
            content = $content.ToString(); reasoning = $reasoning.ToString(); toolCalls = @($calls.Values)
            usage = @{ total_tokens = $tokens; cached_tokens = $cached; prompt_tokens = $prompt; completion_tokens = $completion; cache_creation_input_tokens = $created }
            finish = $finish; ttft = $ttft; elapsed = [int]$clock.ElapsedMilliseconds; lanes = [Math]::Max(1, $started)
            generation = $generation; route = $served; routes = $routes.Count
        }
    }

    try {
        . $open
        while ($true) {
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            if (-not $winner -and $race -gt 1 -and $lanes.Count -lt $race -and $started -lt $race -and $clock.ElapsedMilliseconds -ge $hedgeMs * $started) { . $open }
            # 有事件立即醒来；清掉累积计数，避免空转
            if ($signal.Wait(20)) { while ($signal.Wait(0)) {} }

            $failed = $null
            foreach ($lane in @($lanes)) {
                if ($winner -and -not [object]::ReferenceEquals($lane, $winner)) { continue }
                $e = $null
                while ($lanes.Contains($lane) -and $lane.TryNext([ref]$e)) {
                    $type = $e[0]
                    if ($type -eq 'error') {
                        $failed = @{ Status = [int]$e[1]; Message = $e[2]; Key = $lane.Key }
                        [Nimbus.Router]::Fail($lane.Tag.id, $failed.Status)
                        $failed.Route = $lane.Tag.id
                        $lane.Cancel(); [void]$lanes.Remove($lane)
                        if ([object]::ReferenceEquals($lane, $winner)) { $winner = $null }
                        break
                    }
                    if (-not $winner) {
                        $winner = $lane
                        $ttft = [int]$clock.ElapsedMilliseconds
                        $served = $winner.Tag.label
                        foreach ($other in @($lanes)) {
                            if (-not [object]::ReferenceEquals($other, $winner)) {
                                # 更早发出却输掉的路由记为慢路，下次排到后面
                                if ($other.AgeMs -gt $winner.AgeMs -and $other.Tag.id -cne $winner.Tag.id) { [Nimbus.Router]::Slow($other.Tag.id, $other.AgeMs) }
                                $other.Cancel(); [void]$lanes.Remove($other)
                            }
                        }
                    }
                    switch ($type) {
                        'reasoning' { [void]$reasoning.Append($e[1]); & $OnDelta 'thinking' $e[1] }
                        'text' { [void]$content.Append($e[1]); & $OnDelta 'text' $e[1] }
                        'tool_pending' { & $OnDelta 'tool_pending' '' }
                        'tool' {
                            $call = @{ id = $e[1]; type = 'function'; function = @{ name = $e[2]; arguments = $e[3] } }
                            $calls[$e[1]] = $call
                            if ($OnToolCall) { & $OnToolCall $call }
                        }
                        'usage' { $tokens = [long]$e[1]; $cached = [long]$e[2]; $prompt = [long]$e[3]; $completion = [long]$e[4]; $created = [long]$e[5] }
                        'done' {
                            $generation = [int]$e[2]
                            $rate = if ($completion -ge 20 -and $generation -ge 100) { 1000.0 * $completion / $generation } else { 0 }
                            [Nimbus.Router]::Report($lane.Tag.id, [Math]::Max(1, $lane.AgeMs - $generation), $rate)
                            return & $result $e[1]
                        }
                    }
                }
            }

            # 按网络静默判断卡死：长参数流式传输期间没有事件，但数据一直在到达
            $limit = if ($calls.Count -eq 0 -and $content.Length -eq 0) { $stallMs } else { 60000 }
            $stuck = $lanes.Count -gt 0 -and @($lanes | Where-Object { $_.IdleMs -le $limit }).Count -eq 0
            if (-not $failed -and -not $stuck) { continue }
            # 已经拿到动作或回复文字：按现有内容返回，绝不重新请求以免重复执行
            if (($calls.Count -gt 0 -or $content.Length -gt 0) -and ($stuck -or $lanes.Count -eq 0)) { return & $result 'interrupted' }
            if ($failed) {
                $status = $failed.Status
                if ($status -in 401, 402, 403 -and @($routes | Where-Object { $_.id -cne $failed.Route }).Count -gt 0) {
                    for ($i = $routes.Count - 1; $i -ge 0; $i--) { if ($routes[$i].id -ceq $failed.Route) { $routes.RemoveAt($i) } }
                    if ($lanes.Count -eq 0) { . $open }
                    continue
                }
                if ($lanes.Count -gt 0) { continue }
                # 带缓存标记的请求被拒（代理或模型不支持）时，还原成普通格式重发一次，任务不中断
                if ($status -eq 400 -and -not $unmarked -and (Remove-NimbusCacheMarks $Messages)) {
                    $unmarked = $true
                    $bodies.Clear()
                    . $open
                    continue
                }
                $retryable = $status -eq 0 -or $status -eq 408 -or $status -eq 429 -or $status -ge 500
                if (-not $retryable -or $failures -ge 3) {
                    $hint = switch ($status) {
                        400 { 'Request rejected' }
                        401 { 'Invalid API Key; check Settings (must be in the same region as the workspace)' }
                        402 { 'Model Studio account in arrears' }
                        403 { 'Access denied; check API Key, Workspace ID and model activation' }
                        404 { 'Endpoint or model not found' }
                        429 { 'Rate limited' }
                        default { 'Cannot reach Model Studio' }
                    }
                    throw "$hint$(if ($status) { " (HTTP $status)" }): $($failed.Message)"
                }
            }
            else {
                foreach ($lane in @($lanes)) { [Nimbus.Router]::Fail($lane.Tag.id, 0); $lane.Cancel() }
                $lanes.Clear()
                if ($failures -ge 3) { throw 'Model response interrupted; try again' }
            }
            $failures++
            $winner = $null
            [void]$reasoning.Clear()
            Wait-NimbusBackoff (800 * ($failures - 1)) $ShouldStop
            . $open
        }
    }
    finally {
        foreach ($lane in @($lanes)) { $lane.Cancel() }
    }
}
