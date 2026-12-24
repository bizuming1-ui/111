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

        static void Send(INPUT input)
        {
            SendInput(1, new INPUT[] { input }, Marshal.SizeOf(typeof(INPUT)));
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
                Key(0x12, false, false);
                Key(0x12, true, false);
                ok = SetForegroundWindow(h);
            }
            return ok;
        }
    }
}
'@
}
