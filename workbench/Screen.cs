using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Net.WebSockets;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace Nimbus.Workbench
{
    static class ScreenStream
    {
        static byte[] Capture()
        {
            var b = Screen.PrimaryScreen.Bounds;
            using var full = new Bitmap(b.Width, b.Height);
            using (var g = Graphics.FromImage(full)) g.CopyFromScreen(b.Location, Point.Empty, b.Size);
            int width = Math.Min(1600, b.Width);
            using var scaled = new Bitmap(full, width, b.Height * width / b.Width);
            var codec = ImageCodecInfo.GetImageEncoders().First(c => c.FormatID == ImageFormat.Jpeg.Guid);
            using var options = new EncoderParameters(1);
            options.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 70L);
            using var stream = new MemoryStream();
            scaled.Save(stream, codec, options);
            return stream.ToArray();
        }

        static Task Send(WebSocket ws, byte type, byte[] payload, CancellationToken ct)
        {
            var frame = new byte[9 + payload.Length];
            BitConverter.GetBytes(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()).CopyTo(frame, 0);
            frame[8] = type;
            payload.CopyTo(frame, 9);
            return ws.SendAsync(new ArraySegment<byte>(frame), WebSocketMessageType.Binary, true, ct);
        }

        public static async Task Run(WebSocket ws, CancellationToken aborted)
        {
            using var cts = CancellationTokenSource.CreateLinkedTokenSource(aborted);
            var closed = Task.Run(async () =>
            {
                try { while (await Program.ReadText(ws, cts.Token) != null) { } }
                finally { cts.Cancel(); }
            });
            byte[] previous = null;
            while (!cts.IsCancellationRequested && ws.State == WebSocketState.Open)
            {
                byte[] jpeg = null;
                try { jpeg = Capture(); }
                catch (Exception e) when (e is System.ComponentModel.Win32Exception || e is ExternalException || e is ArgumentException) { }
                if (jpeg == null)
                {
                    previous = null;
                    await Send(ws, 2, Encoding.UTF8.GetBytes("无法采集屏幕（锁屏、UAC 或远程桌面最小化），恢复后自动继续"), cts.Token);
                    await Task.Delay(1000, cts.Token);
                    continue;
                }
                if (previous == null || !jpeg.AsSpan().SequenceEqual(previous)) await Send(ws, 1, jpeg, cts.Token);
                previous = jpeg;
                await Task.Delay(66, cts.Token);
            }
        }
    }

    sealed class Shape
    {
        public string Kind, Text;
        public float X, Y, X2, Y2;
        public DateTime Until;
    }

    // One window per monitor; a single virtual-desktop window breaks under mixed DPI.
    sealed class Overlay : Form
    {
        static readonly List<Overlay> All = new List<Overlay>();
        readonly List<Shape> _shapes = new List<Shape>();
        readonly System.Windows.Forms.Timer _timer = new System.Windows.Forms.Timer { Interval = 100 };
        readonly bool _primary;

        [DllImport("user32.dll")] static extern bool SetWindowDisplayAffinity(IntPtr window, uint affinity);

        Overlay(Screen screen)
        {
            _primary = screen.Primary;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            Bounds = screen.Bounds;
            BackColor = TransparencyKey = Color.Magenta;
            DoubleBuffered = true;
            _timer.Tick += (s, e) => { if (_shapes.RemoveAll(x => x.Until < DateTime.UtcNow) > 0) Invalidate(); };
            _timer.Start();
        }

        public static void Create()
        {
            foreach (var screen in Screen.AllScreens)
            {
                var form = new Overlay(screen);
                All.Add(form);
                form.Show();
                form.Bounds = screen.Bounds;
            }
        }

        protected override bool ShowWithoutActivation => true;

        protected override CreateParams CreateParams
        {
            get
            {
                var p = base.CreateParams;
                // LAYERED | TRANSPARENT | TOPMOST | NOACTIVATE | TOOLWINDOW
                p.ExStyle |= 0x80000 | 0x20 | 0x8 | 0x08000000 | 0x80;
                return p;
            }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            // Before build 19041 the flag renders a black rectangle, so skip it there.
            if (Environment.OSVersion.Version.Build >= 19041) SetWindowDisplayAffinity(Handle, 0x11);
        }

        static float Number(JsonElement m, string name, float fallback) =>
            m.TryGetProperty(name, out var v) ? (float)v.GetDouble() : fallback;

        public static void Apply(JsonElement m)
        {
            if (All.Count == 0) return;
            string kind = m.GetProperty("kind").GetString();
            if (kind == "clear")
            {
                foreach (var form in All) form.BeginInvoke(new Action(() => { form._shapes.Clear(); form.Invalidate(); }));
                return;
            }
            int monitor = (int)Number(m, "monitor", -1);
            var target = monitor >= 0 && monitor < All.Count ? All[monitor] : All.First(f => f._primary);
            string text = m.TryGetProperty("text", out var t) ? t.GetString() ?? "" : "";
            var shape = new Shape
            {
                Kind = kind,
                Text = text.Length > 120 ? text.Substring(0, 120) : text,
                X = Math.Clamp(Number(m, "x", 0), 0, 1000),
                Y = Math.Clamp(Number(m, "y", 0), 0, 1000),
                X2 = Math.Clamp(Number(m, "x2", 0), 0, 1000),
                Y2 = Math.Clamp(Number(m, "y2", 0), 0, 1000),
                Until = DateTime.UtcNow.AddMilliseconds(Math.Clamp(Number(m, "ttl", 4000), 200, 60000))
            };
            target.BeginInvoke(new Action(() =>
            {
                if (target._shapes.Count >= 200) target._shapes.RemoveAt(0);
                target._shapes.Add(shape);
                target.Invalidate();
            }));
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            // Anti-aliasing would leave magenta fringes against the color key.
            g.SmoothingMode = SmoothingMode.None;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.SingleBitPerPixelGridFit;
            using var pen = new Pen(Color.OrangeRed, 5);
            using var font = new Font("Microsoft YaHei UI", 18, FontStyle.Bold);
            foreach (var s in _shapes)
            {
                float x = s.X / 1000 * Width, y = s.Y / 1000 * Height, x2 = s.X2 / 1000 * Width, y2 = s.Y2 / 1000 * Height;
                var box = RectangleF.FromLTRB(Math.Min(x, x2), Math.Min(y, y2), Math.Max(x, x2), Math.Max(y, y2));
                if (s.Kind == "circle") g.DrawEllipse(pen, box);
                else if (s.Kind == "rect") g.DrawRectangle(pen, box.X, box.Y, box.Width, box.Height);
                else if (s.Kind == "arrow")
                {
                    using var cap = new AdjustableArrowCap(4, 4);
                    using var arrow = new Pen(Color.OrangeRed, 5) { CustomEndCap = cap };
                    g.DrawLine(arrow, x, y, x2, y2);
                }
                else if (s.Kind == "number")
                {
                    g.FillEllipse(Brushes.OrangeRed, x - 22, y - 22, 44, 44);
                    using var center = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
                    g.DrawString(s.Text, font, Brushes.White, new RectangleF(x - 22, y - 22, 44, 44), center);
                }
                else if (s.Kind == "text")
                {
                    var size = g.MeasureString(s.Text, font);
                    g.FillRectangle(Brushes.Black, x, y, size.Width, size.Height);
                    g.DrawString(s.Text, font, Brushes.White, x, y);
                }
            }
        }
    }
}
