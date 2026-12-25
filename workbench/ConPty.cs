using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Channels;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;

namespace Nimbus.Workbench
{
    sealed class PtySession : IDisposable
    {
        const int RingLimit = 256 * 1024;
        readonly object _gate = new object();
        readonly LinkedList<byte[]> _ring = new LinkedList<byte[]>();
        readonly FileStream _input, _output;
        int _ringBytes;
        Channel<byte[]> _sink;
        IntPtr _console, _process;
        bool _closed;

        public bool Exited { get { lock (_gate) return _closed; } }

        public PtySession(string shell, int cols, int rows)
        {
            if (!CreatePipe(out var inRead, out var inWrite, IntPtr.Zero, 0) ||
                !CreatePipe(out var outRead, out var outWrite, IntPtr.Zero, 0))
                throw new Win32Exception();
            int hr = CreatePseudoConsole(new COORD(cols, rows), inRead, outWrite, 0, out _console);
            if (hr != 0) Marshal.ThrowExceptionForHR(hr);

            var size = IntPtr.Zero;
            InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
            var attributes = Marshal.AllocHGlobal(size);
            try
            {
                if (!InitializeProcThreadAttributeList(attributes, 1, 0, ref size) ||
                    !UpdateProcThreadAttribute(attributes, 0, (IntPtr)0x00020016, _console, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero))
                    throw new Win32Exception();
                var si = new STARTUPINFOEX();
                si.StartupInfo.cb = Marshal.SizeOf<STARTUPINFOEX>();
                // Null std handles keep the child from inheriting redirected handles of this host.
                si.StartupInfo.dwFlags = 0x100;
                si.lpAttributeList = attributes;
                // The terminal is English-only: set the UI culture for this session without touching the user's system locale.
                const string english = "[cultureinfo]::DefaultThreadCurrentUICulture = 'en-US'; [cultureinfo]::CurrentUICulture = 'en-US'; $env:DOTNET_CLI_UI_LANGUAGE = 'en'; $env:VSLANG = '1033'";
                var command = new StringBuilder("\"" + shell + "\" -NoLogo -NoExit -Command \"" + english + "\"");
                string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
                if (!CreateProcessW(null, command, IntPtr.Zero, IntPtr.Zero, false, 0x00080000, IntPtr.Zero, home, ref si, out var pi))
                    throw new Win32Exception();
                CloseHandle(pi.hThread);
                _process = pi.hProcess;
                DeleteProcThreadAttributeList(attributes);
            }
            finally { Marshal.FreeHGlobal(attributes); }

            inRead.Dispose();
            outWrite.Dispose();
            _input = new FileStream(inWrite, FileAccess.Write);
            _output = new FileStream(outRead, FileAccess.Read);
            new Thread(ReadLoop) { IsBackground = true }.Start();
            new Thread(() => { WaitForSingleObject(_process, 0xFFFFFFFF); Dispose(); CloseHandle(_process); }) { IsBackground = true }.Start();
        }

        void ReadLoop()
        {
            var buffer = new byte[8192];
            try
            {
                int n;
                while ((n = _output.Read(buffer, 0, buffer.Length)) > 0)
                {
                    var chunk = buffer.AsSpan(0, n).ToArray();
                    lock (_gate)
                    {
                        _ring.AddLast(chunk);
                        _ringBytes += n;
                        while (_ringBytes > RingLimit) { _ringBytes -= _ring.First.Value.Length; _ring.RemoveFirst(); }
                        _sink?.Writer.TryWrite(chunk);
                    }
                }
            }
            catch (IOException) { }
            catch (ObjectDisposedException) { }
            lock (_gate) { _sink?.Writer.TryComplete(); }
        }

        // Snapshot and subscribe under one lock so no output is lost or duplicated.
        public (byte[], Channel<byte[]>) Attach()
        {
            lock (_gate)
            {
                _sink?.Writer.TryComplete();
                _sink = Channel.CreateUnbounded<byte[]>();
                if (_closed) _sink.Writer.TryComplete();
                var replay = new MemoryStream();
                foreach (var chunk in _ring) replay.Write(chunk, 0, chunk.Length);
                return (replay.ToArray(), _sink);
            }
        }

        // Merge whatever is already queued into one message: adds no delay, sends far fewer frames under heavy output.
        public static async Task Forward(ChannelReader<byte[]> reader, Func<ArraySegment<byte>, Task> send, CancellationToken ct)
        {
            var batch = new MemoryStream();
            while (await reader.WaitToReadAsync(ct))
            {
                batch.SetLength(0);
                while (batch.Length < 65536 && reader.TryRead(out var chunk)) batch.Write(chunk, 0, chunk.Length);
                if (batch.Length > 0) await send(new ArraySegment<byte>(batch.GetBuffer(), 0, (int)batch.Length));
            }
        }

        public void Detach(Channel<byte[]> sink)
        {
            lock (_gate)
            {
                sink.Writer.TryComplete();
                if (_sink == sink) _sink = null;
            }
        }

        public void Write(string text)
        {
            if (Exited) return;
            var bytes = Encoding.UTF8.GetBytes(text);
            _input.Write(bytes, 0, bytes.Length);
            _input.Flush();
        }

        public void Resize(int cols, int rows)
        {
            lock (_gate)
            {
                if (!_closed) ResizePseudoConsole(_console, new COORD(Math.Clamp(cols, 18, 500), Math.Clamp(rows, 5, 200)));
            }
        }

        public void Dispose()
        {
            IntPtr console;
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
                console = _console;
            }
            // Outside the lock: the reader must keep draining while the console closes.
            ClosePseudoConsole(console);
            try { _input.Dispose(); } catch (IOException) { }
        }

        [StructLayout(LayoutKind.Sequential)]
        struct COORD { public short X, Y; public COORD(int x, int y) { X = (short)x; Y = (short)y; } }

        [StructLayout(LayoutKind.Sequential)]
        struct STARTUPINFO
        {
            public int cb;
            public IntPtr lpReserved, lpDesktop, lpTitle;
            public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
            public short wShowWindow, cbReserved2;
            public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct STARTUPINFOEX { public STARTUPINFO StartupInfo; public IntPtr lpAttributeList; }

        [StructLayout(LayoutKind.Sequential)]
        struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }

        [DllImport("kernel32.dll", SetLastError = true)] static extern bool CreatePipe(out SafeFileHandle read, out SafeFileHandle write, IntPtr attributes, int size);
        [DllImport("kernel32.dll")] static extern int CreatePseudoConsole(COORD size, SafeFileHandle input, SafeFileHandle output, uint flags, out IntPtr console);
        [DllImport("kernel32.dll")] static extern int ResizePseudoConsole(IntPtr console, COORD size);
        [DllImport("kernel32.dll")] static extern void ClosePseudoConsole(IntPtr console);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags, IntPtr attribute, IntPtr value, IntPtr size, IntPtr previous, IntPtr returnSize);
        [DllImport("kernel32.dll")] static extern void DeleteProcThreadAttributeList(IntPtr list);
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder command, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string directory, ref STARTUPINFOEX startup, out PROCESS_INFORMATION info);
        [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    }
}
