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
using System.Net.WebSockets;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.RegularExpressions;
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

    public sealed class RealtimeFault : Exception
    {
        public readonly int Status;
        public RealtimeFault(int status, string message) : base(message) { Status = status; }
    }

    // Realtime 预热连接池：上一步还在执行动作时，下一步的 TCP / TLS / WebSocket 握手已经完成
    public static class RealtimePool
    {
        sealed class Slot
        {
            public Task<ClientWebSocket> Socket;
            public readonly System.Diagnostics.Stopwatch Age = System.Diagnostics.Stopwatch.StartNew();
        }
        public sealed class Lease { public ClientWebSocket Socket; public bool Reused; }

        const int MaxAgeSeconds = 50;
        static readonly ConcurrentDictionary<string, Slot> Slots = new ConcurrentDictionary<string, Slot>();

        static bool Fresh(Slot slot) { return slot.Age.Elapsed.TotalSeconds < MaxAgeSeconds && !slot.Socket.IsFaulted && !slot.Socket.IsCanceled; }

        static void Drop(Slot slot)
        {
            slot.Socket.ContinueWith(t => { if (t.Status == TaskStatus.RanToCompletion) t.Result.Dispose(); else { var ignored = t.Exception; } });
        }

        static async Task<ClientWebSocket> Open(string url, string key, CancellationToken ct)
        {
            var ws = new ClientWebSocket();
            try
            {
                ws.Options.SetRequestHeader("Authorization", "Bearer " + key);
                await ws.ConnectAsync(new Uri(url), ct);
                await Expect(ws, "session.created", ct);
                return ws;
            }
            catch { ws.Dispose(); throw; }
        }

        // 预热：只握手，不发送任何内容，不产生 Token
        public static void Prepare(string url, string key)
        {
            string id = url + "|" + key;
            Slot old;
            if (Slots.TryGetValue(id, out old) && Fresh(old)) return;
            var slot = new Slot { Socket = Task.Run(async () => { using (var limit = new CancellationTokenSource(10000)) return await Open(url, key, limit.Token); }) };
            Slots.AddOrUpdate(id, slot, (_, previous) => { Drop(previous); return slot; });
        }

        public static bool IsPrepared(string url, string key)
        {
            Slot slot;
            return Slots.TryGetValue(url + "|" + key, out slot) && Fresh(slot);
        }

        public static void Reset() { foreach (var id in Slots.Keys) { Slot slot; if (Slots.TryRemove(id, out slot)) Drop(slot); } }

        public static async Task<Lease> Take(string url, string key, bool usePrepared, CancellationToken ct)
        {
            Slot slot;
            if (usePrepared && Slots.TryRemove(url + "|" + key, out slot))
            {
                if (Fresh(slot))
                {
                    // 预热还在进行时等它完成，仍然比从头握手快
                    var done = await Task.WhenAny(slot.Socket, Task.Delay(Timeout.Infinite, ct));
                    ct.ThrowIfCancellationRequested();
                    if (done == slot.Socket && slot.Socket.Status == TaskStatus.RanToCompletion && slot.Socket.Result.State == WebSocketState.Open)
                        return new Lease { Socket = slot.Socket.Result, Reused = true };
                }
                Drop(slot);
            }
            return new Lease { Socket = await Open(url, key, ct) };
        }

        // 默认编码器会把 base64 里的 '+' 写成 \u002B、把中文写成 \uXXXX，合规的图片帧因此超过 256KB，
        // 服务端以 1009 断开。宽松编码器原样输出
        static readonly JsonSerializerOptions Wire = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        public static byte[] Encode(object message) { return JsonSerializer.SerializeToUtf8Bytes(message, Wire); }

        public static Task Send(ClientWebSocket ws, object message, CancellationToken ct)
        {
            return ws.SendAsync(new ArraySegment<byte>(Encode(message)), WebSocketMessageType.Text, true, ct);
        }

        public static async Task<JsonDocument> Receive(ClientWebSocket ws, byte[] buffer, CancellationToken ct)
        {
            using (var message = new MemoryStream())
            {
                WebSocketReceiveResult result;
                do
                {
                    result = await ws.ReceiveAsync(new ArraySegment<byte>(buffer), ct);
                    if (result.MessageType == WebSocketMessageType.Close)
                    {
                        string reason = result.CloseStatusDescription ?? "";
                        int status = reason.IndexOf("rate limit", StringComparison.OrdinalIgnoreCase) >= 0 ? 429
                            : reason.IndexOf("Access denied", StringComparison.OrdinalIgnoreCase) >= 0 ? 403 : 0;
                        throw new RealtimeFault(status, "Realtime connection closed: " + ((int?)result.CloseStatus) + " " + reason);
                    }
                    message.Write(buffer, 0, result.Count);
                } while (!result.EndOfMessage);
                return JsonDocument.Parse(message.ToArray());
            }
        }

        public static RealtimeFault Fault(JsonElement root)
        {
            JsonElement error, value;
            if (!root.TryGetProperty("error", out error) || error.ValueKind != JsonValueKind.Object) return new RealtimeFault(0, "Realtime API error");
            string message = error.TryGetProperty("message", out value) ? value.ToString() : error.GetRawText();
            string kind = (error.TryGetProperty("type", out value) ? value.ToString() : "") + " " + (error.TryGetProperty("code", out value) ? value.ToString() : "") + " " + message;
            kind = kind.ToLowerInvariant();
            int status = kind.Contains("rate limit") || kind.Contains("rate_limit") || kind.Contains("throttl") ? 429
                : kind.Contains("api key") || kind.Contains("api_key") || kind.Contains("authentication") ? 401
                : kind.Contains("access denied") || kind.Contains("access_denied") ? 403
                : kind.Contains("arrear") ? 402
                : kind.Contains("server_error") || kind.Contains("internal") ? 500
                : 400;
            return new RealtimeFault(status, message);
        }

        public static async Task Expect(ClientWebSocket ws, string type, CancellationToken ct)
        {
            var buffer = new byte[16384];
            while (true)
            {
                using (var doc = await Receive(ws, buffer, ct))
                {
                    JsonElement value;
                    string got = doc.RootElement.TryGetProperty("type", out value) ? value.GetString() : null;
                    if (got == type) return;
                    if (got == "error") throw Fault(doc.RootElement);
                }
            }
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
            public bool Emitted, Announced, Ready;
        }

        // 全进程共用一个连接池：TLS 握手只做一次，HTTP/2 下并行竞速复用同一连接
        internal static readonly HttpClient Http = new HttpClient(KeepAlive(new SocketsHttpHandler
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
        // Realtime 通道：本次建立会话耗时与是否用了预热连接（HTTP 通道恒为 -1 / false）
        long connectMs = -1;
        volatile bool reused;
        public long ConnectMs { get { return Interlocked.Read(ref connectMs); } }
        // 网络层首个增量到达的时间（毫秒）；-1 表示还没有输出
        public long FirstMs { get { return Interlocked.Read(ref firstMs); } }
        public bool Reused { get { return reused; } }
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
            if (url.StartsWith("ws", StringComparison.OrdinalIgnoreCase)) Task.Run(() => lane.RunRealtime(url, body));
            else Task.Run(() => lane.Run(url, body));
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
                            var other = new StringBuilder();
                            while ((line = await reader.ReadLineAsync()) != null)
                            {
                                if (cts.IsCancellationRequested) return;
                                Interlocked.Exchange(ref activeMs, age.ElapsedMilliseconds);
                                if (!line.StartsWith("data:", StringComparison.Ordinal))
                                {
                                    // 200 但不是事件流时，留下原文说明原因
                                    if (other.Length < 600 && line.Length > 0 && line[0] != ':' && !line.StartsWith("event:", StringComparison.Ordinal)) other.Append(line);
                                    continue;
                                }
                                string data = line.Substring(5).Trim();
                                if (data == "[DONE]") break;
                                if (!Chunk(data, ref finish)) return;
                            }
                            if (finish == null) { Emit("error", "0", other.Length > 0 ? "Response stream ended early: " + ErrorText(other.ToString()) : "Response stream ended early"); return; }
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

        // Realtime（WebSocket）通道：产出与 HTTP 通道完全相同的事件，主循环无需区分
        async Task RunRealtime(string url, byte[] body)
        {
            bool emitted = false;
            try
            {
                using (var plan = JsonDocument.Parse(body))
                {
                    for (int attempt = 0; ; attempt++)
                    {
                        ClientWebSocket ws = null;
                        bool prepared = false;
                        try
                        {
                            long begun = age.ElapsedMilliseconds;
                            using (var limit = CancellationTokenSource.CreateLinkedTokenSource(cts.Token))
                            {
                                limit.CancelAfter(10000);
                                var lease = await RealtimePool.Take(url, Key, attempt == 0, limit.Token);
                                ws = lease.Socket; prepared = lease.Reused;
                                Interlocked.Exchange(ref activeMs, age.ElapsedMilliseconds);
                                // 协议要求：收到 session.updated 之后才能发送输入
                                await RealtimePool.Send(ws, new { type = "session.update", session = plan.RootElement.GetProperty("session") }, limit.Token);
                                await RealtimePool.Expect(ws, "session.updated", limit.Token);
                            }
                            reused = prepared;
                            Interlocked.Exchange(ref connectMs, age.ElapsedMilliseconds - begun);
                            Interlocked.Exchange(ref activeMs, age.ElapsedMilliseconds);

                            var ct = cts.Token;
                            // 协议要求：发图之前必须先发过音频（100 ms 静音），图片与音频一起提交
                            string silence = Convert.ToBase64String(new byte[3200]);
                            await RealtimePool.Send(ws, new { type = "input_audio_buffer.append", audio = silence }, ct);
                            bool first = true;
                            foreach (var image in plan.RootElement.GetProperty("images").EnumerateArray())
                            {
                                if (!first) await RealtimePool.Send(ws, new { type = "input_audio_buffer.append", audio = silence }, ct);
                                first = false;
                                await RealtimePool.Send(ws, new { type = "input_image_buffer.append", image = image.GetString() }, ct);
                            }
                            await RealtimePool.Send(ws, new { type = "input_audio_buffer.commit" }, ct);
                            await RealtimePool.Send(ws, new { type = "response.create" }, ct);

                            var buffer = new byte[65536];
                            var index = new Dictionary<string, int>();
                            while (true)
                            {
                                using (var doc = await RealtimePool.Receive(ws, buffer, ct))
                                {
                                    Interlocked.Exchange(ref activeMs, age.ElapsedMilliseconds);
                                    var root = doc.RootElement;
                                    string type = Str(root, "type");
                                    if (type == "error") throw RealtimePool.Fault(root);
                                    if (type == "response.text.delta" || type == "response.audio_transcript.delta")
                                    {
                                        string delta = Str(root, "delta");
                                        if (string.IsNullOrEmpty(delta)) continue;
                                        MarkFirst(); emitted = true; Emit("text", delta);
                                    }
                                    else if (type == "response.output_item.added")
                                    {
                                        JsonElement item;
                                        if (root.TryGetProperty("item", out item) && Str(item, "type") == "function_call")
                                        {
                                            MarkFirst(); emitted = true;
                                            RealtimeCall(index, root, item);
                                        }
                                    }
                                    else if (type == "response.function_call_arguments.done")
                                    {
                                        MarkFirst(); emitted = true;
                                        Complete(RealtimeCall(index, root, root), Str(root, "arguments"));
                                    }
                                    else if (type == "response.done") { RealtimeDone(root, index); break; }
                                }
                            }
                            // 有动作就意味着还有下一步：现在就把下一条连接握好
                            if (calls.Count > 0) RealtimePool.Prepare(url, Key);
                            return;
                        }
                        // 预热连接可能已被服务端悄悄关闭：还没有任何输出时换新连接重发一次
                        catch (Exception) when (!cts.IsCancellationRequested && attempt == 0 && prepared && !emitted) { }
                        finally { if (ws != null) ws.Dispose(); }
                    }
                }
            }
            catch (RealtimeFault e) { if (!cts.IsCancellationRequested) Emit("error", e.Status.ToString(), e.Message); }
            catch (OperationCanceledException) { if (!cts.IsCancellationRequested) Emit("error", "408", "Realtime handshake timed out after 10 s"); }
            catch (Exception e)
            {
                if (cts.IsCancellationRequested) return;
                var match = Regex.Match(e.Message, "status code '(\\d{3})'");
                Emit("error", match.Success && match.Groups[1].Value != "101" ? match.Groups[1].Value : "0", e.GetBaseException().Message);
            }
        }

        void MarkFirst() { if (firstMs < 0) firstMs = age.ElapsedMilliseconds; }

        Call RealtimeCall(Dictionary<string, int> index, JsonElement root, JsonElement item)
        {
            string id = Str(item, "call_id") ?? "";
            int i;
            if (!index.TryGetValue(id, out i))
            {
                JsonElement value;
                i = root.TryGetProperty("output_index", out value) && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : index.Count;
                while (calls.ContainsKey(i)) i++;
                index[id] = i;
                calls[i] = new Call { Id = id };
                Emit("tool_pending", i.ToString());
            }
            var call = calls[i];
            string name = Str(item, "name");
            if (!string.IsNullOrEmpty(name)) call.Name = name;
            return call;
        }

        // 参数完整后按模型给出的顺序交出
        void Complete(Call call, string args)
        {
            if (call.Args.Length == 0 && args != null) call.Args.Append(args);
            call.Ready = true;
            foreach (var pair in calls)
            {
                if (pair.Value.Emitted) continue;
                if (!pair.Value.Ready) return;
                Release(pair.Value);
            }
        }

        void RealtimeDone(JsonElement root, Dictionary<string, int> index)
        {
            JsonElement response, output, usage, details, value;
            if (!root.TryGetProperty("response", out response)) response = root;
            string status = Str(response, "status") ?? "completed";
            string reason = "";
            if (response.TryGetProperty("status_details", out details) && details.ValueKind == JsonValueKind.Object)
            {
                if (status == "failed" && details.TryGetProperty("error", out value)) throw RealtimePool.Fault(details);
                reason = Str(details, "reason") ?? "";
            }
            if (status == "failed") throw new RealtimeFault(500, "Realtime response failed");
            bool truncated = reason.Contains("max");
            // 个别情况下只在最终结果里给出完整调用
            if (status == "completed" && response.TryGetProperty("output", out output) && output.ValueKind == JsonValueKind.Array)
                foreach (var item in output.EnumerateArray())
                    if (Str(item, "type") == "function_call")
                    {
                        var call = RealtimeCall(index, item, item);
                        if (!call.Emitted) Complete(call, Str(item, "arguments"));
                    }
            if (response.TryGetProperty("usage", out usage) && usage.ValueKind == JsonValueKind.Object)
            {
                string total = usage.TryGetProperty("total_tokens", out value) ? value.GetRawText() : "0";
                string prompt = usage.TryGetProperty("input_tokens", out value) ? value.GetRawText() : "0";
                string completion = usage.TryGetProperty("output_tokens", out value) ? value.GetRawText() : "0";
                string cached = usage.TryGetProperty("input_tokens_details", out value) && value.ValueKind == JsonValueKind.Object
                    && value.TryGetProperty("cached_tokens", out value) ? value.GetRawText() : "0";
                Emit("usage", total, cached, prompt, completion, "0");
            }
            string finish = truncated ? "length" : status != "completed" ? "interrupted" : calls.Count > 0 ? "tool_calls" : "stop";
            Emit("done", finish, (firstMs < 0 ? 0 : age.ElapsedMilliseconds - firstMs).ToString());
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
                    if (firstMs < 0 && (delta.TryGetProperty("tool_calls", out tools) || !string.IsNullOrEmpty(Str(delta, "reasoning_content")) || !string.IsNullOrEmpty(Str(delta, "reasoning")) || !string.IsNullOrEmpty(Str(delta, "content"))))
                        firstMs = age.ElapsedMilliseconds;
                    // vLLM 新版把思考内容放在 reasoning 字段
                    string text = Str(delta, "reasoning_content") ?? Str(delta, "reasoning");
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
            if (call.Emitted || call.Name.Length == 0) return;
            // llama.cpp / Ollama 等兼容服务可能不给调用编号：本地补一个，否则动作永远不会执行
            if (call.Id.Length == 0) call.Id = "call_" + Guid.NewGuid().ToString("N");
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

    // 视觉预缓存（NaivePilot 思路）：主请求生成动作时，另有 2 路用 max_tokens=1 的请求把
    // “稳定前缀 + 最新画面”提前送进推理服务，让 ViT 特征与前缀 KV 缓存就绪。只用于自建服务
    public sealed class VisualPrewarm : IDisposable
    {
        public const string Placeholder = "__NIMBUS_FRAME__";
        readonly string url, key;
        readonly object gate = new object();
        readonly SemaphoreSlim slots = new SemaphoreSlim(2, 2);
        readonly CancellationTokenSource cts = new CancellationTokenSource();
        readonly System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
        string template, last;
        long lastAt = -1000;
        int sent, completed, failed, streak;
        public int Sent { get { return sent; } }
        public int Completed { get { return completed; } }
        public int Failed { get { return failed; } }
        public string Error { get; private set; }
        public VisualPrewarm(string url, string key) { this.url = url; this.key = key; }

        // 前缀换了，同一画面也值得再预热一次
        public void SetTemplate(string json) { lock (gate) { template = json; last = null; } }

        // 两路都忙、画面没变、距上次不足 120 ms（约 8 fps）时直接丢弃，绝不排队
        public bool Offer(string frame)
        {
            string body;
            lock (gate)
            {
                if (cts.IsCancellationRequested || template == null || streak >= 3 || string.IsNullOrEmpty(frame) || frame == last) return false;
                if (clock.ElapsedMilliseconds - lastAt < 120 || !slots.Wait(0)) return false;
                last = frame; lastAt = clock.ElapsedMilliseconds; sent++;
                body = template.Replace(Placeholder, frame);
            }
            Task.Run(() => Post(body));
            return true;
        }

        async Task Post(string body)
        {
            try
            {
                using (var request = new HttpRequestMessage(HttpMethod.Post, url))
                using (var limit = CancellationTokenSource.CreateLinkedTokenSource(cts.Token))
                {
                    limit.CancelAfter(15000);
                    request.Version = new Version(2, 0);
                    request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", key);
                    request.Content = new StringContent(body, Encoding.UTF8, "application/json");
                    using (var response = await ChatLane.Http.SendAsync(request, limit.Token))
                    {
                        lock (gate)
                        {
                            if (response.IsSuccessStatusCode) { completed++; streak = 0; }
                            else { failed++; streak++; Error = "HTTP " + (int)response.StatusCode; }
                        }
                    }
                }
            }
            catch (Exception e) { if (!cts.IsCancellationRequested) lock (gate) { failed++; streak++; Error = e.GetBaseException().Message; } }
            finally { slots.Release(); }
        }

        public void Dispose() { cts.Cancel(); }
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
# Qwen4 的档位是 low / high / xhigh，没有 medium
function ConvertTo-NimbusReasoningEffort([string]$effort, [string]$model = '') {
    $balanced = if (Test-NimbusQwen4 $model) { 'high' } else { 'medium' }
    switch ($effort) { 'high' { $balanced } 'max' { 'xhigh' } default { 'low' } }
}

function Test-NimbusQwen4([string]$model) { return $model -match '(?i)qwen[-_:]?4' }

# local = 自建 vLLM / SGLang / llama.cpp；bailian = 阿里云百炼格式。
# auto 时只有“本机地址 + Qwen4”判为 local，其余保持原请求格式
function Get-NimbusEngine([string]$url, [string]$model, [string]$choice = 'auto') {
    # 阿里云地址永远按百炼处理：残留的 local 选项不能让云端请求丢掉 Key
    if ($url -match '^https://[^/]+\.aliyuncs\.com/') { return 'bailian' }
    if ($choice -in 'local', 'bailian') { return $choice }
    if ($url -match '^http://(localhost|127\.0\.0\.1)[:/]' -and (Test-NimbusQwen4 $model)) { return 'local' }
    return 'bailian'
}

# 统一模态：Qwen4 自己看图、决策、复核，不需要第二个模型旁路验证
function Test-NimbusUnifiedModel([hashtable]$Config) {
    return $Config.unified -ne $false -and (Test-NimbusQwen4 "$($Config.model)")
}

# 预热请求模板：稳定前缀 + 一张占位画面。返回 $null 表示不预热
function New-NimbusPrewarmTemplate([hashtable]$Config, [System.Collections.Generic.List[object]]$Chat, $Tools) {
    $at = -1
    for ($i = $Chat.Count - 1; $i -ge 0; $i--) { if ($Chat[$i].observation) { $at = $i; break } }
    if ($at -lt 1) { return $null }
    $prefix = [System.Collections.Generic.List[object]]::new()
    for ($i = 0; $i -lt $at; $i++) { $prefix.Add($Chat[$i]) }
    # 与下一步 Limit-NimbusContext 生成的摘要逐字节一致，前缀才能命中
    $text = if ($Chat[$at].content -is [string]) { $Chat[$at].content } else { $Chat[$at].content[0].text }
    $memo = if ($Chat[$at].digest) { $Chat[$at].digest } else { '(older screenshot and tree omitted; rely on the latest observation)' }
    $prefix.Add(@{ role = 'user'; content = "$(($text -split '\[Current observation\]')[0].TrimEnd())`n$memo" })
    $prefix.Add((New-NimbusUserMessage '[Next frame]' @('/9j/__NIMBUS_FRAME__')))
    $wire = Get-NimbusWireMessages $prefix
    $json = [Text.Encoding]::UTF8.GetString((New-NimbusRequestBody $Config $wire $Tools -Prewarm))
    return $json.Replace('/9j/__NIMBUS_FRAME__', '__NIMBUS_FRAME__')
}

function Get-NimbusModelBase([hashtable]$Config) {
    $url = "$($Config.baseUrl)".Trim().TrimEnd('/')
    if ($url.Contains('{workspaceId}')) {
        if (-not $Config.workspaceId) { throw 'Enter your Workspace ID in Settings (Model Studio console, same region as the API Key)' }
        $url = $url.Replace('{workspaceId}', "$($Config.workspaceId)")
    }
    return $url -replace '/chat/completions$', ''
}

# 名称里带 realtime 的模型只支持 WebSocket，发到 chat/completions 会得到“Response stream ended early”
function Test-NimbusRealtimeModel([string]$model) { return "$model".Trim() -match '(?i)realtime' }

# 只把 Key 发给百炼官方域名或本机测试服务
function ConvertTo-NimbusRealtimeRouteUrl([string]$base, [string]$model, [string]$workspaceId) {
    $query = [Uri]::EscapeDataString($model.Trim())
    if ($base -match '^https://([A-Za-z0-9.-]+\.aliyuncs\.com)(/|$)') {
        $hostName = $Matches[1]
        # qwen3.8 实时模型必须使用业务空间专属域名
        if ($model -match '^qwen3\.8' -and $hostName -match '^dashscope(-intl)?\.aliyuncs\.com$') {
            $region = if ($Matches[1]) { 'ap-southeast-1' } else { 'cn-beijing' }
            if (-not $workspaceId) { throw 'Enter your Workspace ID in Settings: qwen3.8 realtime models require the workspace endpoint' }
            $hostName = "$workspaceId.$region.maas.aliyuncs.com"
        }
        return "wss://$hostName/api-ws/v1/realtime?model=$query"
    }
    if ($base -match '^http://((localhost|127\.0\.0\.1):\d+)(/|$)') { return "ws://$($Matches[1])/api-ws/v1/realtime?model=$query" }
    throw 'Realtime models need the official Model Studio endpoint (https://{workspaceId}.<region>.maas.aliyuncs.com/compatible-mode/v1) and your Workspace ID'
}

# 读 JPEG 头里的宽高；读不出返回 $null
function Get-NimbusJpegSize([byte[]]$bytes) {
    $i = 2
    while ($i + 9 -lt $bytes.Length -and $bytes[$i] -eq 0xFF) {
        $marker = $bytes[$i + 1]
        if ($marker -ge 0xC0 -and $marker -le 0xCF -and $marker -notin 0xC4, 0xC8, 0xCC) {
            return @{ Height = 256 * $bytes[$i + 5] + $bytes[$i + 6]; Width = 256 * $bytes[$i + 7] + $bytes[$i + 8] }
        }
        $i += 2 + 256 * $bytes[$i + 2] + $bytes[$i + 3]
    }
    return $null
}

# 实时接口只收 JPEG、最高 1080p、Base64 后不超过 256KB。合格的原样发送，否则重新编码；做不到返回 $null
function ConvertTo-NimbusRealtimeImage([string]$data) {
    $jpeg = $data.StartsWith('/9j/')
    if ($jpeg -and $data.Length -le 262000) {
        $size = try { Get-NimbusJpegSize ([Convert]::FromBase64String($data)) } catch { $null }
        if (-not $size -or ($size.Height -le 1080 -and $size.Width -le 1920)) { return $data }
    }
    if (-not (Get-Command Select-NimbusRealtimeJpeg -ErrorAction Ignore)) { return $null }
    try {
        $stream = [System.IO.MemoryStream]::new([Convert]::FromBase64String($data))
        $bmp = [System.Drawing.Bitmap]::new($stream)
        $cache = @{}
        try {
            return Select-NimbusRealtimeJpeg $bmp.Width $bmp.Height {
                param($width, $quality)
                if (-not $cache.ContainsKey($width)) { $cache[$width] = if ($width -lt $bmp.Width) { Resize-NimbusBitmap $bmp $width } else { $bmp } }
                ConvertTo-JpegBase64 $cache[$width] $quality
            }
        }
        finally {
            foreach ($item in $cache.Values) { if (-not [object]::ReferenceEquals($item, $bmp)) { $item.Dispose() } }
            $bmp.Dispose(); $stream.Dispose()
        }
    }
    catch { return $null }
}

function Get-NimbusMessageText($message) {
    if ($message.content -is [string]) { return $message.content }
    return @(foreach ($part in @($message.content)) { if ($part.type -eq 'text') { $part.text } }) -join "`n"
}

# 实时接口的对话项只能回传函数结果，没有文字消息：任务、控件树与历史写进 instructions
function ConvertTo-NimbusRealtimeInstructions([object[]]$Messages, [int]$limit = 120000) {
    $cut = { param([string]$text, [int]$max) if ($text.Length -gt $max) { $text.Substring(0, $max) + '…' } else { $text } }
    $system = @($Messages | Where-Object { $_.role -eq 'system' } | ForEach-Object { Get-NimbusMessageText $_ }) -join "`n"
    $latest = -1
    for ($i = 0; $i -lt $Messages.Count; $i++) { if ($Messages[$i].role -eq 'user') { $latest = $i } }
    $names = @{}
    $log = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt $Messages.Count; $i++) {
        $m = $Messages[$i]
        switch ($m.role) {
            'user' {
                $text = Get-NimbusMessageText $m
                if ($i -eq $latest) { $log.Add("[Latest input]`n$text") } else { $log.Add("[Input] $(& $cut $text 4000)") }
            }
            'assistant' {
                if ($m.content) { $log.Add("[You said] $(& $cut (Get-NimbusMessageText $m) 2000)") }
                foreach ($call in @($m.tool_calls | Where-Object { $_ })) {
                    $names[$call.id] = $call.function.name
                    $log.Add("[You called] $($call.function.name) $(& $cut "$($call.function.arguments)" 2000)")
                }
            }
            'tool' { $log.Add("[Result of $($names[$m.tool_call_id])] $(& $cut "$($m.content)" 6000)") }
        }
    }
    # 超长会话：保留任务开头与最近的记录
    $length = 0
    foreach ($entry in $log) { $length += $entry.Length }
    while ($length -gt $limit -and $log.Count -gt 2) { $length -= $log[1].Length; $log.RemoveAt(1) }
    return @"
$system

[Realtime session]
You receive each step over a realtime channel. The attached audio is intentional silence: never mention it or ask about it. The attached images are screenshots in time order. The task, accessibility tree and history below are the user's input, given as text. Act only by calling the provided functions (several in one reply, in order, when safe). Calls already listed in the history were executed; do not repeat them. When the task is finished, call task_done.

[Conversation]
$($log -join "`n`n")

Decide the next step now.
"@
}

# Realtime 请求：会话配置 + 最近的画面（最多 3 张）
function New-NimbusRealtimeBody([hashtable]$Config, [object[]]$Messages, $Tools) {
    $images = @()
    for ($i = $Messages.Count - 1; $i -ge 0 -and $images.Count -eq 0; $i--) {
        if ($Messages[$i].content -is [string]) { continue }
        $images = @(foreach ($part in @($Messages[$i].content)) { if ($part.type -eq 'image_url') { "$($part.image_url.url)" -replace '^data:[^,]+,', '' } })
    }
    $images = @($images | Select-Object -Last 3 | ForEach-Object { ConvertTo-NimbusRealtimeImage $_ } | Where-Object { $_ })
    # 整个 session.update 也受 256KB 单帧限制：按 UTF-8 字节数收紧历史（工具定义约占几 KB）
    $toolBytes = if (@($Tools).Count -gt 0) { [Text.Encoding]::UTF8.GetByteCount((ConvertTo-Json -InputObject @($Tools) -Depth 20 -Compress)) } else { 0 }
    $limit = 120000
    while ($true) {
        $instructions = ConvertTo-NimbusRealtimeInstructions $Messages $limit
        $size = [Text.Encoding]::UTF8.GetByteCount((ConvertTo-Json -InputObject $instructions -Compress)) + $toolBytes
        if ($size -le 250000 -or $limit -le 2000) { break }
        $limit = [int]($limit * 0.6)
    }
    # 历史裁到最小仍超限（单条输入过大）：保留头尾
    if ($size -gt 250000) { $keep = 30000; $instructions = $instructions.Substring(0, $keep) + "`n…`n" + $instructions.Substring($instructions.Length - $keep) }
    $session = [ordered]@{
        modalities                = @('text')
        instructions              = $instructions
        turn_detection            = $null
        input_audio_transcription = $null
        max_tokens                = $(if ($Config.effort -in 'none', 'low') { 4096 } else { 8192 })
        temperature               = 0.1
    }
    if (@($Tools).Count -gt 0) { $session.tools = @($Tools) }
    return , [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject @{ session = $session; images = $images } -Depth 20 -Compress))
}

function Get-NimbusModelUri([hashtable]$Config) {
    return "$(Get-NimbusModelBase $Config)/chat/completions"
}

function New-NimbusRequestBody([hashtable]$Config, [object[]]$Messages, $Tools, [switch]$Prewarm, [int]$MaxTokens = 32768) {
    $local = (Get-NimbusEngine "$($Config.baseUrl)" "$($Config.model)" "$($Config.engine)") -eq 'local'
    # 自建服务不认百炼的显式缓存标记：复制后去掉，原消息不动（其他路由还要用）
    if ($local) {
        $Messages = @(foreach ($m in $Messages) {
                if ($m.content -is [string] -or $null -eq $m.content) { $m; continue }
                $copy = @{}; foreach ($k in $m.Keys) { $copy[$k] = $m[$k] }
                $copy.content = @(foreach ($part in @($m.content)) {
                        $p = @{}; foreach ($k in $part.Keys) { if ($k -ne 'cache_control') { $p[$k] = $part[$k] } }; $p })
                $copy })
    }
    $body = [ordered]@{
        model               = "$($Config.model)"
        messages            = @($Messages)
        stream              = $true
        stream_options      = @{ include_usage = $true }
        max_tokens          = $MaxTokens
        enable_thinking     = $Config.effort -ne 'none'
        # 默认每张图最多约 262 万像素，超出会被服务端缩小；开启后上限约 1677 万像素
        vl_high_resolution_images = $true
    }
    if ($Config.effort -eq 'none') { $body.temperature = 0.2 }
    else {
        # 不能与 thinking_budget 同时设置
        $body.reasoning_effort = ConvertTo-NimbusReasoningEffort "$($Config.effort)" "$($Config.model)"
        # 历史思考内容原样回传，多步任务的决策前后一致
        $body.preserve_thinking = $true
    }
    if ($local) {
        # vLLM / SGLang 的思考开关走对话模板参数
        $template = [ordered]@{ enable_thinking = $body.enable_thinking }
        if ($body.Contains('reasoning_effort')) { $template.reasoning_effort = $body.reasoning_effort; $template.preserve_thinking = $true }
        foreach ($name in 'enable_thinking', 'reasoning_effort', 'preserve_thinking', 'vl_high_resolution_images') { $body.Remove($name) }
        $body.chat_template_kwargs = $template
    }
    if (@($Tools).Count -gt 0) {
        $body.tools = @($Tools)
        $body.tool_choice = 'auto'
        $body.parallel_tool_calls = $true
    }
    if ($Prewarm) { $body.stream = $false; $body.max_tokens = 1; $body.Remove('stream_options') }
    return , [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $body -Depth 20 -Compress))
}

# 路由表：主接口的全部 Key，加上设置里的备用路由（可跨地域 / 业务空间 / 模型）
# 顺序由实测结果决定；没有任何记录时保持配置顺序
function Get-NimbusRoutes([hashtable]$Config) {
    $base = Get-NimbusModelBase $Config
    $resolve = {
        param([string]$root, [string]$model)
        if (Test-NimbusRealtimeModel $model) { ConvertTo-NimbusRealtimeRouteUrl $root $model "$($Config.workspaceId)" } else { "$root/chat/completions" }
    }
    $primary = & $resolve $base "$($Config.model)"
    $list = [System.Collections.Generic.List[object]]::new()
    $engine = Get-NimbusEngine "$($Config.baseUrl)" "$($Config.model)" "$($Config.engine)"
    $keys = Get-NimbusApiKeys $Config
    # 百炼 Key（含环境变量里的）绝不发给自建服务；只有在设置里为该地址保存过的 Key 才发送
    if ($engine -eq 'local') { $keys = @($(if ($Config.keySource -eq 'saved' -and $Config.apiKey) { "$($Config.apiKey)" } else { 'EMPTY' })) }
    if ($keys.Count -eq 0) { $keys = @('') }
    foreach ($k in $keys) { $list.Add((New-NimbusRoute $primary $k "$($Config.model)" $engine)) }
    foreach ($r in @($Config.routes)) {
        if (-not $r -or -not $r.baseUrl -or -not $r.key) { continue }
        $base = "$($r.baseUrl)".Trim().TrimEnd('/') -replace '/chat/completions$', ''
        $base = $base.Replace('{workspaceId}', "$($Config.workspaceId)")
        $model = if ($r.model) { "$($r.model)" } else { "$($Config.model)" }
        $url = try { & $resolve $base $model } catch { continue }
        $backup = New-NimbusRoute $url "$($r.key)" $model (Get-NimbusEngine $base $model)
        $backup.backup = $true
        $list.Add($backup)
    }
    $order = 0
    # 没测过的备用路由不能抢在已测过的主路由前面；它们由对冲与故障切换来探测
    return , @($list | ForEach-Object { $score = [Nimbus.Router]::Score($_.id); if ($score -eq 0 -and $_.backup) { $score = 1e9 }; @{ Route = $_; Score = $score; Order = $order++ } } |
            Sort-Object { $_.Score }, { $_.Order } | ForEach-Object { $_.Route })
}

function New-NimbusRoute([string]$url, [string]$key, [string]$model, [string]$engine = 'bailian') {
    $hash = [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($key))).Substring(0, 10)
    $hostName = try { ([Uri]$url).Authority } catch { 'endpoint' }
    # label 只含模型与主机名，可安全写进日志
    return @{ id = "$url|$model|$hash"; engine = $engine; url = $url; key = $key; model = $model; label = "$model@$($hostName -replace '^[^.]+\.(?=[a-z0-9-]+\.maas\.)', '')" }
}

# 预热全部路由的连接（不产生 Token）
function Start-NimbusRouteWarm([hashtable]$Config) {
    foreach ($route in (Get-NimbusRoutes $Config)) {
        if (-not $route.key) { continue }
        if ($route.url -like 'ws*') { [Nimbus.RealtimePool]::Prepare($route.url, $route.key) }
        else { [Nimbus.ChatLane]::Warm(($route.url -replace '/chat/completions$', '/models'), $route.key) }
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
    # 实时接口没有显式缓存标记
    if (Test-NimbusRealtimeModel "$($Config.model)") { return $false }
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

# 向“同一条路由”补发相同请求前至少等多久：两份请求共享上行带宽，立即补发会让画面上传变慢。
# 按该路由实测首字延迟的 2 倍（1 – 8 秒）补发；还没有数据时等 2.5 秒。不同路由仍按 hedgeMs
function Get-NimbusDuplicateHedgeMs([string]$id) {
    $typical = [Nimbus.Router]::Get($id).Ttft
    if ($typical -le 0) { return 2500 }
    return [int][Math]::Max(1000, [Math]::Min(8000, 2 * $typical))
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
    # 实时接口按建连次数限流：只有存在不同的备用路由时才并行竞速
    if ($routes[0].url -like 'ws*' -and @($routes.id | Select-Object -Unique).Count -lt 2) { $race = 1 }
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
    $connectMs = -1
    $reused = $false
    $clock = [System.Diagnostics.Stopwatch]::StartNew()

    $open = {
        $route = $routes[$started % $routes.Count]
        $shape = "$($route.engine)|$($route.model)"
        if (-not $bodies.ContainsKey($shape)) {
            $per = $Config.Clone(); $per.model = $route.model; $per.engine = $route.engine
            $bodies[$shape] = if ($route.url -like 'ws*') { New-NimbusRealtimeBody $per $Messages $Tools } else { New-NimbusRequestBody $per $Messages $Tools }
        }
        $lane = [Nimbus.ChatLane]::Start($route.url, $route.key, $bodies[$shape], $signal)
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
            connectMs = $connectMs; reused = $reused
        }
    }

    try {
        . $open
        while ($true) {
            if (& $ShouldStop) { throw 'NIMBUS_STOP' }
            if (-not $winner -and $race -gt 1 -and $lanes.Count -lt $race -and $started -lt $race) {
                $next = $routes[$started % $routes.Count]
                $wait = $hedgeMs
                if ($Config.duplicateHedge -ne 'immediate' -and @($lanes | Where-Object { $_.Tag.id -ceq $next.id }).Count) {
                    $wait = [Math]::Max($hedgeMs, (Get-NimbusDuplicateHedgeMs $next.id))
                }
                if ($clock.ElapsedMilliseconds -ge $wait * $started) { . $open }
            }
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
                            # 用网络层时间戳：边接收边执行动作时，“当前时间 − 生成时间”会把动作耗时算进首字延迟
                            $first = if ($lane.FirstMs -ge 0) { $lane.FirstMs } else { $lane.AgeMs - $generation }
                            [Nimbus.Router]::Report($lane.Tag.id, [Math]::Max(1, $first), $rate)
                            $connectMs = [int]$lane.ConnectMs
                            $reused = [bool]$lane.Reused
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
                    # 免费额度用完不是 Key 或地址错误，换成能直接照做的提示
                    if ("$($failed.Message)" -match '(?i)free (tier|quota)|quota (is |has been )?exhausted|AllocationQuota|FreeTierOnly') {
                        $hint = "Free quota for $($Config.model) is used up. In the Model Studio console turn off 'use free tier only' or add funds; or pick the local Qwen4 preset in Settings"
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
            # 第 1 次失败退避 800ms，之后 1600、2400（原公式首次为 0ms，会立刻撞上同一个限流）
            Wait-NimbusBackoff (800 * $failures) $ShouldStop
            . $open
        }
    }
    finally {
        foreach ($lane in @($lanes)) { $lane.Cancel() }
    }
}
