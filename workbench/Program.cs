using System;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Http;
using Microsoft.Extensions.Logging;

namespace Nimbus.Workbench
{
    static class Program
    {
        static readonly object PtyGate = new object();
        static PtySession _pty;
        static string _token, _origin, _authority, _shell;
        static bool _terminal;

        [STAThread]
        static int Main(string[] args)
        {
            Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
            _token = Environment.GetEnvironmentVariable("NIMBUS_WB_TOKEN");
            // Child shells must not inherit the token.
            Environment.SetEnvironmentVariable("NIMBUS_WB_TOKEN", null);
            if (args.Length < 2 || _token == null || _token.Length < 32)
            {
                Console.Error.WriteLine("usage: Nimbus.Workbench <port> <pwsh path> [--terminal]; NIMBUS_WB_TOKEN required");
                return 2;
            }
            int port = int.Parse(args[0]);
            _shell = args[1];
            _terminal = args.Contains("--terminal");
            _authority = "127.0.0.1:" + port;
            _origin = "http://" + _authority;

            var builder = WebApplication.CreateSlimBuilder();
            builder.Logging.ClearProviders();
            builder.WebHost.ConfigureKestrel(o => o.Listen(IPAddress.Loopback, port));
            var app = builder.Build();
            app.UseWebSockets();
            app.Run(Handle);
            // Start before any Form exists so no UI synchronization context can deadlock this wait.
            app.StartAsync().GetAwaiter().GetResult();

            Overlay.Create();
            Application.Run(new ApplicationContext());
            lock (PtyGate) { _pty?.Dispose(); }
            return 0;
        }

        static async Task Handle(HttpContext ctx)
        {
            if (ctx.Request.Host.Value != _authority) { ctx.Response.StatusCode = 403; return; }
            string path = ctx.Request.Path.Value;
            if (path == "/" && ctx.Request.Method == "GET")
            {
                ctx.Response.ContentType = "text/html; charset=utf-8";
                ctx.Response.Headers["Cache-Control"] = "no-store";
                ctx.Response.Headers["X-Content-Type-Options"] = "nosniff";
                ctx.Response.Headers["X-Frame-Options"] = "DENY";
                using var page = typeof(Program).Assembly.GetManifestResourceStream("page.html");
                await page.CopyToAsync(ctx.Response.Body);
                return;
            }
            if (path != "/ws/video" && path != "/ws/term" && path != "/ws/overlay") { ctx.Response.StatusCode = 404; return; }

            string protocol = "nimbus." + _token;
            bool tokenOk = CryptographicOperations.FixedTimeEquals(
                Encoding.UTF8.GetBytes(ctx.Request.Headers["Sec-WebSocket-Protocol"].ToString()),
                Encoding.UTF8.GetBytes(protocol));
            if (ctx.Request.Headers["Origin"].ToString() != _origin || !tokenOk) { ctx.Response.StatusCode = 403; return; }
            if (path == "/ws/term" && !_terminal && ctx.WebSockets.IsWebSocketRequest) { ctx.Response.StatusCode = 423; return; }
            if (!ctx.WebSockets.IsWebSocketRequest) { ctx.Response.StatusCode = 400; return; }

            using var ws = await ctx.WebSockets.AcceptWebSocketAsync(protocol);
            try
            {
                if (path == "/ws/video") await ScreenStream.Run(ws, ctx.RequestAborted);
                else if (path == "/ws/term") await Terminal(ws, ctx.RequestAborted);
                else await Annotate(ws, ctx.RequestAborted);
            }
            catch (OperationCanceledException) { }
            catch (WebSocketException) { }
        }

        public static async Task<string> ReadText(WebSocket ws, CancellationToken ct)
        {
            var buffer = new byte[4096];
            using var message = new MemoryStream();
            WebSocketReceiveResult result;
            do
            {
                result = await ws.ReceiveAsync(new ArraySegment<byte>(buffer), ct);
                if (result.MessageType == WebSocketMessageType.Close) return null;
                message.Write(buffer, 0, result.Count);
                if (message.Length > 65536) return null;
            } while (!result.EndOfMessage);
            return Encoding.UTF8.GetString(message.ToArray());
        }

        static async Task Annotate(WebSocket ws, CancellationToken ct)
        {
            string text;
            while ((text = await ReadText(ws, ct)) != null)
            {
                try { using var doc = JsonDocument.Parse(text); Overlay.Apply(doc.RootElement); }
                catch (Exception e) when (e is JsonException || e is InvalidOperationException || e is FormatException) { }
            }
        }

        static async Task Terminal(WebSocket ws, CancellationToken ct)
        {
            PtySession pty;
            lock (PtyGate)
            {
                if (_pty == null || _pty.Exited) { _pty?.Dispose(); _pty = new PtySession(_shell, 100, 30); }
                pty = _pty;
            }
            var (replay, sink) = pty.Attach();
            using var cts = CancellationTokenSource.CreateLinkedTokenSource(ct);
            var pump = Task.Run(async () =>
            {
                if (replay.Length > 0) await ws.SendAsync(new ArraySegment<byte>(replay), WebSocketMessageType.Binary, true, cts.Token);
                await foreach (var chunk in sink.Reader.ReadAllAsync(cts.Token))
                    await ws.SendAsync(new ArraySegment<byte>(chunk), WebSocketMessageType.Binary, true, cts.Token);
                await ws.CloseOutputAsync(WebSocketCloseStatus.NormalClosure, "detached", cts.Token);
            });
            try
            {
                string text;
                while ((text = await ReadText(ws, ct)) != null)
                {
                    try
                    {
                        using var doc = JsonDocument.Parse(text);
                        var m = doc.RootElement;
                        switch (m.GetProperty("t").GetString())
                        {
                            case "in": pty.Write(m.GetProperty("d").GetString()); break;
                            case "resize": pty.Resize(m.GetProperty("cols").GetInt32(), m.GetProperty("rows").GetInt32()); break;
                            case "destroy": pty.Dispose(); break;
                        }
                    }
                    catch (Exception e) when (e is JsonException || e is InvalidOperationException || e is IOException || e is System.Collections.Generic.KeyNotFoundException) { }
                }
            }
            finally
            {
                pty.Detach(sink);
                try { await pump.WaitAsync(TimeSpan.FromSeconds(2)); }
                catch (Exception) { cts.Cancel(); }
            }
        }
    }
}
