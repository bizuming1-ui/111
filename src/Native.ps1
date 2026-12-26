# Nimbus · Win32 底层接口（输入、窗口、DPI）
if (-not ('Nimbus.Native' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Nimbus
{
    public class WindowInfo
    {
        public long Handle;
        public string Title;
        public int ProcessId;
        public int Left;
        public int Top;
        public int Width;
        public int Height;
        public bool Minimized;
    }

    public static class Native
    {
        [StructLayout(LayoutKind.Sequential)]
        public struct POINT { public int X; public int Y; }

        [StructLayout(LayoutKind.Sequential)]
        public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }

        [StructLayout(LayoutKind.Sequential)]
        public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }

        [StructLayout(LayoutKind.Sequential)]
        public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }

        [StructLayout(LayoutKind.Explicit)]
        public struct InputUnion
        {
            [FieldOffset(0)] public MOUSEINPUT mi;
            [FieldOffset(0)] public KEYBDINPUT ki;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct INPUT { public uint type; public InputUnion U; }

        public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

        [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
        [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
        [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
        [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
        [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT point);
        [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hWnd, uint flags);
        // 屏幕坐标处的顶层窗口句柄（GA_ROOT）
        public static long RootWindowAt(int x, int y)
        {
            IntPtr hit = WindowFromPoint(new POINT { X = x, Y = y });
            return hit == IntPtr.Zero ? 0 : GetAncestor(hit, 2).ToInt64();
        }
        [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
        [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr hWnd);
        [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
        [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
        [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hWnd);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
        [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
        [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
        [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc proc, IntPtr lParam);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
        [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool attach);
        [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
        [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int vk);
        [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hWnd, int index);
        [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr hWnd, int index, int value);
        [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hWnd, int attr, out int value, int size);

        [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
        [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint ms);

        // 整串文字一次提交给系统：比逐字符调用快得多，且中间不会被其他输入插入
        public static bool TypeText(string text)
        {
            if (string.IsNullOrEmpty(text)) return true;
            INPUT[] batch = new INPUT[text.Length * 2];
            for (int n = 0; n < text.Length; n++)
            {
                batch[n * 2].type = 1;
                batch[n * 2].U.ki.wScan = text[n];
                batch[n * 2].U.ki.dwFlags = 4;
                batch[n * 2 + 1] = batch[n * 2];
                batch[n * 2 + 1].U.ki.dwFlags = 6;
            }
            SendChecked(batch);
            return true;
        }

        // SendInput 返回实际插入的事件数；少于请求数即失败，带原因抛给调用层（工具结果记为 ok=false）
        static void SendChecked(INPUT[] inputs)
        {
            uint sent = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));
            if (sent != (uint)inputs.Length) throw new InvalidOperationException(DescribeInputFailure(sent, inputs.Length, Marshal.GetLastWin32Error()));
        }

        public static string DescribeInputFailure(uint sent, int requested, int error)
        {
            return "Input blocked by Windows: SendInput inserted " + sent + " of " + requested + " events (Win32 error " + error + "); the target may be running as administrator or the desktop is locked";
        }

        // 绝对坐标移动事件（覆盖整个虚拟桌面），拖拽时应用能收到连续的移动消息
        public static void MoveAbsolute(int x, int y)
        {
            int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
            INPUT i = new INPUT();
            i.type = 0;
            i.U.mi.dx = (int)Math.Round((x - vx) * 65535.0 / Math.Max(1, vw - 1));
            i.U.mi.dy = (int)Math.Round((y - vy) * 65535.0 / Math.Max(1, vh - 1));
            i.U.mi.dwFlags = 0x0001 | 0x8000 | 0x4000;
            Send(i);
        }

        // 按真实时间插值的最小急动度轨迹：掉帧也不会拖长总时长
        public static void Glide(int x, int y, int durationMs, bool dragging)
        {
            POINT from;
            GetCursorPos(out from);
            System.Diagnostics.Stopwatch watch = System.Diagnostics.Stopwatch.StartNew();
            // 长距离移动走一条很浅的弧线（像手腕带动鼠标）；短距离与拖拽保持直线，避免划出子菜单或带偏滑块
            double dx = x - from.X, dy = y - from.Y, length = Math.Sqrt(dx * dx + dy * dy);
            double arc = !dragging && length > 400 ? Math.Min(24.0, length * 0.025) : 0;
            double ax = arc > 0 ? -dy / length * arc : 0, ay = arc > 0 ? dx / length * arc : 0;
            while (durationMs > 0)
            {
                double t = Math.Min(1.0, watch.Elapsed.TotalMilliseconds / durationMs);
                if (t >= 1.0) break;
                double e = t * t * t * (t * (t * 6 - 15) + 10);
                double bend = Math.Sin(Math.PI * e);
                int cx = (int)Math.Round(from.X + dx * e + ax * bend);
                int cy = (int)Math.Round(from.Y + dy * e + ay * bend);
                if (dragging) MoveAbsolute(cx, cy); else SetCursorPos(cx, cy);
                System.Threading.Thread.Sleep(7);
            }
            if (dragging) MoveAbsolute(x, y);
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("Cannot move the cursor: the desktop is locked or not accessible");
            POINT at;
            if (GetCursorPos(out at) && (at.X != x || at.Y != y)) SetCursorPos(x, y);
        }

        // 两帧 32 位 BGRA 缩略图中明显变化的“像素”数：R/G/B 任一通道差值超过阈值记 1 个，Alpha 不参与。
        // 总像素数 = Length / 4
        public static int DiffCount(byte[] a, byte[] b, int threshold)
        {
            if (a == null || b == null || a.Length != b.Length) return int.MaxValue;
            int count = 0, i = 0;
            int width = System.Numerics.Vector<byte>.Count;
            if (System.Numerics.Vector.IsHardwareAccelerated && threshold >= 0 && threshold < 255)
            {
                var limit = new System.Numerics.Vector<byte>((byte)threshold);
                var rgb = new System.Numerics.Vector<uint>(0x00FFFFFFu);
                var one = System.Numerics.Vector<uint>.One;
                var lanes = System.Numerics.Vector<uint>.Zero;
                for (; i <= a.Length - width; i += width)
                {
                    var x = new System.Numerics.Vector<byte>(a, i);
                    var y = new System.Numerics.Vector<byte>(b, i);
                    var diff = System.Numerics.Vector.Max(x, y) - System.Numerics.Vector.Min(x, y);
                    var over = System.Numerics.Vector.AsVectorUInt32(System.Numerics.Vector.GreaterThan(diff, limit)) & rgb;
                    lanes += System.Numerics.Vector.Min(over, one);
                }
                for (int k = 0; k < System.Numerics.Vector<uint>.Count; k++) count += (int)lanes[k];
            }
            for (; i + 3 < a.Length; i += 4)
                if (Math.Abs(a[i] - b[i]) > threshold || Math.Abs(a[i + 1] - b[i + 1]) > threshold || Math.Abs(a[i + 2] - b[i + 2]) > threshold) count++;
            return count;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct BITMAPINFOHEADER { public int biSize; public int biWidth; public int biHeight; public short biPlanes; public short biBitCount; public int biCompression; public int biSizeImage; public int biXPelsPerMeter; public int biYPelsPerMeter; public int biClrUsed; public int biClrImportant; }

        [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hWnd);
        [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hWnd, IntPtr dc);
        [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
        [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
        [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, ref BITMAPINFOHEADER info, uint usage, out IntPtr bits, IntPtr section, uint offset);
        [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
        [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
        [DllImport("gdi32.dll")] static extern int SetStretchBltMode(IntPtr dc, int mode);
        [DllImport("gdi32.dll")] static extern bool SetBrushOrgEx(IntPtr dc, int x, int y, IntPtr previous);
        [DllImport("gdi32.dll")] static extern bool StretchBlt(IntPtr dest, int x, int y, int w, int h, IntPtr src, int sx, int sy, int sw, int sh, uint rop);

        // 稳定性检测用：屏幕一步缩放到小位图，不再先复制整屏。mask 区域（Nimbus 悬浮窗）按屏幕内相对坐标涂黑
        public static byte[] CaptureFrame(int x, int y, int w, int h, int outW, int outH, int maskX, int maskY, int maskW, int maskH)
        {
            IntPtr screen = GetDC(IntPtr.Zero);
            if (screen == IntPtr.Zero) throw new InvalidOperationException("Cannot access the screen");
            IntPtr memory = IntPtr.Zero, bitmap = IntPtr.Zero, previous = IntPtr.Zero;
            try
            {
                memory = CreateCompatibleDC(screen);
                BITMAPINFOHEADER info = new BITMAPINFOHEADER();
                info.biSize = 40; info.biWidth = outW; info.biHeight = -outH; info.biPlanes = 1; info.biBitCount = 32;
                IntPtr bits;
                bitmap = CreateDIBSection(screen, ref info, 0, out bits, IntPtr.Zero, 0);
                if (bitmap == IntPtr.Zero) throw new InvalidOperationException("Cannot create bitmap");
                previous = SelectObject(memory, bitmap);
                SetStretchBltMode(memory, 4); // HALFTONE：按区域平均，细小变化不会被漏采
                SetBrushOrgEx(memory, 0, 0, IntPtr.Zero);
                if (!StretchBlt(memory, 0, 0, outW, outH, screen, x, y, w, h, 0x00CC0020)) throw new InvalidOperationException("Screen capture failed");
                byte[] pixels = new byte[outW * outH * 4];
                Marshal.Copy(bits, pixels, 0, pixels.Length);
                MaskFrame(pixels, w, h, outW, outH, maskX, maskY, maskW, maskH);
                return pixels;
            }
            finally
            {
                if (previous != IntPtr.Zero) SelectObject(memory, previous);
                if (bitmap != IntPtr.Zero) DeleteObject(bitmap);
                if (memory != IntPtr.Zero) DeleteDC(memory);
                ReleaseDC(IntPtr.Zero, screen);
            }
        }

        // 向外取整：任何沾到遮挡区域的像素都清零
        public static void MaskFrame(byte[] pixels, int w, int h, int outW, int outH, int maskX, int maskY, int maskW, int maskH)
        {
            if (maskW <= 0 || maskH <= 0 || w <= 0 || h <= 0) return;
            int left = Math.Max(0, (int)Math.Floor(maskX * (double)outW / w)), top = Math.Max(0, (int)Math.Floor(maskY * (double)outH / h));
            int right = Math.Min(outW, (int)Math.Ceiling((maskX + maskW) * (double)outW / w)), bottom = Math.Min(outH, (int)Math.Ceiling((maskY + maskH) * (double)outH / h));
            for (int row = top; row < bottom; row++)
                if (right > left) Array.Clear(pixels, (row * outW + left) * 4, (right - left) * 4);
        }

        static void Send(INPUT input)
        {
            SendChecked(new INPUT[] { input });
        }

        public static void Mouse(uint flags, int data)
        {
            INPUT i = new INPUT();
            i.type = 0;
            i.U.mi.dwFlags = flags;
            i.U.mi.mouseData = unchecked((uint)data);
            Send(i);
        }

        public static void Key(int vk, bool up, bool extended)
        {
            INPUT i = new INPUT();
            i.type = 1;
            i.U.ki.wVk = (ushort)vk;
            i.U.ki.dwFlags = (uint)((up ? 2 : 0) | (extended ? 1 : 0));
            Send(i);
        }

        public static void UnicodeChar(char c)
        {
            INPUT down = new INPUT();
            down.type = 1;
            down.U.ki.wScan = c;
            down.U.ki.dwFlags = 4;
            Send(down);
            INPUT up = down;
            up.U.ki.dwFlags = 6;
            Send(up);
        }

        public static WindowInfo Describe(IntPtr h)
        {
            StringBuilder sb = new StringBuilder(512);
            GetWindowText(h, sb, sb.Capacity);
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            RECT r;
            GetWindowRect(h, out r);
            WindowInfo w = new WindowInfo();
            w.Handle = h.ToInt64();
            w.Title = sb.ToString();
            w.ProcessId = (int)pid;
            w.Left = r.Left;
            w.Top = r.Top;
            w.Width = r.Right - r.Left;
            w.Height = r.Bottom - r.Top;
            w.Minimized = IsIconic(h);
            return w;
        }

        // 按 Z 序返回可见的顶层窗口
        public static List<WindowInfo> Windows()
        {
            List<WindowInfo> list = new List<WindowInfo>();
            EnumWindows(delegate (IntPtr h, IntPtr l)
            {
                if (!IsWindowVisible(h)) return true;
                int cloaked = 0;
                DwmGetWindowAttribute(h, 14, out cloaked, 4);
                if (cloaked != 0) return true;
                WindowInfo w = Describe(h);
                if (w.Title.Length == 0 || w.Title == "Program Manager") return true;
                list.Add(w);
                return true;
            }, IntPtr.Zero);
            return list;
        }

        [DllImport("user32.dll")] public static extern bool SetWindowDisplayAffinity(IntPtr hWnd, uint affinity);

        [DllImport("user32.dll", SetLastError = true)] static extern bool OpenClipboard(IntPtr owner);
        [DllImport("user32.dll")] static extern bool CloseClipboard();
        [DllImport("user32.dll")] static extern bool EmptyClipboard();
        [DllImport("user32.dll")] static extern uint EnumClipboardFormats(uint format);
        [DllImport("user32.dll")] static extern IntPtr GetClipboardData(uint format);
        [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SetClipboardData(uint format, IntPtr data);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClipboardFormatName(uint format, StringBuilder name, int max);
        [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(uint flags, UIntPtr bytes);
        [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h);
        [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h);
        [DllImport("kernel32.dll")] static extern UIntPtr GlobalSize(IntPtr h);
        [DllImport("kernel32.dll")] static extern IntPtr GlobalFree(IntPtr h);

        public class ClipItem { public uint Format; public byte[] Data; }

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateWindowEx(uint exStyle, string cls, string name, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
        [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr hWnd);

        static void OpenClipboardRetry(IntPtr owner)
        {
            for (int i = 0; i < 20; i++)
            {
                if (OpenClipboard(owner)) return;
                System.Threading.Thread.Sleep(15);
            }
            throw new InvalidOperationException("Clipboard is locked by another program");
        }

        // 只有以全局内存保存的格式能按字节备份。位图句柄类格式跳过：图片另有 CF_DIB / CF_DIBV5 / PNG，系统会从中合成 CF_BITMAP
        public static bool IsMemoryClipboardFormat(uint format)
        {
            if (format == 2 || format == 3 || format == 9 || format == 14) return false;
            if (format >= 0x80 && format <= 0x8E) return false;
            if (format >= 0x200 && format <= 0x3FF) return false;
            return true;
        }

        // 备份剪贴板的全部内存格式（文字、图片、文件列表、HTML、RTF…）。与线程单元模式（STA/MTA）无关
        public static List<ClipItem> SaveClipboard()
        {
            var items = new List<ClipItem>();
            OpenClipboardRetry(IntPtr.Zero);
            try
            {
                for (uint f = EnumClipboardFormats(0); f != 0; f = EnumClipboardFormats(f))
                {
                    if (!IsMemoryClipboardFormat(f)) continue;
                    if (f >= 0xC000)
                    {
                        var name = new StringBuilder(128);
                        GetClipboardFormatName(f, name, name.Capacity);
                        if (name.ToString() == "DataObject" || name.ToString() == "Ole Private Data") continue;
                    }
                    IntPtr h = GetClipboardData(f);
                    if (h == IntPtr.Zero) continue;
                    long size = (long)GlobalSize(h).ToUInt64();
                    if (size <= 0 || size > 268435456) continue;
                    IntPtr p = GlobalLock(h);
                    if (p == IntPtr.Zero) continue;
                    try { var data = new byte[size]; Marshal.Copy(p, data, 0, (int)size); items.Add(new ClipItem { Format = f, Data = data }); }
                    finally { GlobalUnlock(h); }
                }
            }
            finally { CloseClipboard(); }
            return items;
        }

        public static void RestoreClipboard(List<ClipItem> items)
        {
            if (items == null || items.Count == 0) return;
            // 以 NULL 打开再 EmptyClipboard 会让 SetClipboardData 失败，因此用一个仅消息窗口作为所有者
            IntPtr owner = CreateWindowEx(0, "STATIC", null, 0, 0, 0, 0, 0, new IntPtr(-3), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            if (owner == IntPtr.Zero) throw new InvalidOperationException("Cannot create the clipboard owner window");
            try
            {
            OpenClipboardRetry(owner);
            try
            {
                EmptyClipboard();
                int failed = 0;
                foreach (var item in items)
                {
                    IntPtr h = GlobalAlloc(0x0002, (UIntPtr)(ulong)item.Data.Length);
                    IntPtr p = h == IntPtr.Zero ? IntPtr.Zero : GlobalLock(h);
                    if (p == IntPtr.Zero) { if (h != IntPtr.Zero) GlobalFree(h); failed++; continue; }
                    Marshal.Copy(item.Data, 0, p, item.Data.Length);
                    GlobalUnlock(h);
                    // 成功后内存归系统所有；失败时由我们释放
                    if (SetClipboardData(item.Format, h) == IntPtr.Zero) { GlobalFree(h); failed++; }
                }
                if (failed > 0) throw new InvalidOperationException(failed + " clipboard format(s) could not be restored");
            }
            finally { CloseClipboard(); }
            }
            finally { DestroyWindow(owner); }
        }

        public static bool Focus(IntPtr h)
        {
            if (IsIconic(h)) ShowWindow(h, 9);
            uint pid;
            uint fore = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
            uint me = GetCurrentThreadId();
            AttachThreadInput(me, fore, true);
            BringWindowToTop(h);
            bool ok = SetForegroundWindow(h);
            AttachThreadInput(me, fore, false);
            if (!ok)
            {
                // 模拟一次 Alt 以解除前台锁定
                // 尽力而为：这里失败由下面 SetForegroundWindow 的返回值体现，不抛异常
                INPUT[] alt = new INPUT[2];
                alt[0].type = 1; alt[0].U.ki.wVk = 0x12;
                alt[1] = alt[0]; alt[1].U.ki.dwFlags = 2;
                SendInput(2, alt, Marshal.SizeOf(typeof(INPUT)));
                ok = SetForegroundWindow(h);
            }
            return ok;
        }
    }
}
'@
}
