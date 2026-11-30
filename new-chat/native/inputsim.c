/*
 * inputsim —— 本机输入注入（C）。供 agent/control.py 通过 ctypes 调用：
 *   鼠标移动 / 点击 / 拖动 / 滚轮，Unicode 文本键入，组合键，窗口枚举与激活。
 * 用途：PowerShell 受限语言模式（AppLocker / WDAC）禁止 Add-Type 时，仍可使用 Python + 本库控制电脑。
 * 仅 Windows 实现 (SendInput)；其他系统所有函数返回 -1，sb_supported() 返回 0。
 *
 * 编译：gcc -O2 -shared -o inputsim.dll inputsim.c -luser32   （MinGW / MSYS2）
 *       cl /LD inputsim.c user32.lib                           （MSVC）
 *       gcc -O2 -shared -fPIC -o libinputsim.so inputsim.c     （非 Windows：仅占位桩，便于单元测试）
 */
#include <stddef.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#define SB_API __declspec(dllexport)

static void sleep_ms(int ms) { Sleep((DWORD)ms); }

static UINT send_one(INPUT *in, UINT n) { return SendInput(n, in, (int)sizeof(INPUT)); }

static int mouse(DWORD flags, DWORD data) {
    INPUT in;
    ZeroMemory(&in, sizeof in);
    in.type = INPUT_MOUSE;
    in.mi.dwFlags = flags;
    in.mi.mouseData = data;
    return send_one(&in, 1) == 1 ? 0 : -1;
}

static int is_ext(int vk) { return (vk >= 0x21 && vk <= 0x28) || vk == 0x2D || vk == 0x2E || vk == 0x5B || vk == 0x5C; }

SB_API int sb_supported(void) { return 1; }

SB_API int sb_screen(int *w, int *h) {
    SetProcessDPIAware();
    if (w) *w = GetSystemMetrics(SM_CXSCREEN);
    if (h) *h = GetSystemMetrics(SM_CYSCREEN);
    return 0;
}

SB_API int sb_cursor(int *x, int *y) {
    POINT p;
    if (!GetCursorPos(&p)) return -1;
    if (x) *x = p.x;
    if (y) *y = p.y;
    return 0;
}

SB_API int sb_move(int x, int y) { return SetCursorPos(x, y) ? 0 : -1; }

/* button: 0 左 1 右 2 中 */
SB_API int sb_click(int x, int y, int button, int count) {
    DWORD down = button == 1 ? MOUSEEVENTF_RIGHTDOWN : button == 2 ? MOUSEEVENTF_MIDDLEDOWN : MOUSEEVENTF_LEFTDOWN;
    DWORD up = button == 1 ? MOUSEEVENTF_RIGHTUP : button == 2 ? MOUSEEVENTF_MIDDLEUP : MOUSEEVENTF_LEFTUP;
    if (!SetCursorPos(x, y)) return -1;
    sleep_ms(40);
    for (int i = 0; i < count; i++) {
        if (mouse(down, 0) || (sleep_ms(25), mouse(up, 0))) return -1;
        sleep_ms(70);
    }
    return 0;
}

SB_API int sb_drag(int x1, int y1, int x2, int y2) {
    if (!SetCursorPos(x1, y1)) return -1;
    sleep_ms(60);
    if (mouse(MOUSEEVENTF_LEFTDOWN, 0)) return -1;
    for (int s = 1; s <= 24; s++) {
        SetCursorPos(x1 + (x2 - x1) * s / 24, y1 + (y2 - y1) * s / 24);
        sleep_ms(14);
    }
    sleep_ms(40);
    return mouse(MOUSEEVENTF_LEFTUP, 0);
}

SB_API int sb_wheel(int notches) { return mouse(MOUSEEVENTF_WHEEL, (DWORD)(notches * WHEEL_DELTA)); }

SB_API int sb_key(int vk, int down) {
    INPUT in;
    ZeroMemory(&in, sizeof in);
    in.type = INPUT_KEYBOARD;
    in.ki.wVk = (WORD)vk;
    in.ki.dwFlags = (down ? 0 : KEYEVENTF_KEYUP) | (is_ext(vk) ? KEYEVENTF_EXTENDEDKEY : 0);
    return send_one(&in, 1) == 1 ? 0 : -1;
}

/* 组合键：依次按下 vks[0..n-1]，再逆序释放（Ctrl+Shift+T 之类） */
SB_API int sb_chord(const int *vks, int n) {
    for (int i = 0; i < n; i++) if (sb_key(vks[i], 1)) return -1;
    sleep_ms(30);
    for (int i = n - 1; i >= 0; i--) sb_key(vks[i], 0);
    return 0;
}

/* 以 UTF-16 码元逐个键入（支持中文 / emoji 代理对）；\n 作回车 */
SB_API int sb_text(const unsigned short *s, int len, int delay_ms) {
    for (int i = 0; i < len; i++) {
        unsigned short c = s[i];
        if (c == '\r') continue;
        if (c == '\n') {
            if (sb_key(0x0D, 1) || sb_key(0x0D, 0)) return -1;
        } else {
            INPUT in[2];
            ZeroMemory(in, sizeof in);
            in[0].type = in[1].type = INPUT_KEYBOARD;
            in[0].ki.wScan = in[1].ki.wScan = c;
            in[0].ki.dwFlags = KEYEVENTF_UNICODE;
            in[1].ki.dwFlags = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP;
            if (send_one(in, 2) != 2) return -1;
        }
        if (delay_ms > 0) sleep_ms(delay_ms);
    }
    return 0;
}

SB_API int sb_vk(unsigned short ch) { return VkKeyScanW((WCHAR)ch) & 0xff; }

typedef struct { char *buf; int cap; int len; } WinBuf;

static BOOL CALLBACK enum_cb(HWND h, LPARAM lp) {
    WinBuf *b = (WinBuf *)lp;
    WCHAR title[256];
    char utf8[1024];
    RECT r;
    DWORD pid = 0;
    if (!IsWindowVisible(h)) return TRUE;
    int n = GetWindowTextW(h, title, 256);
    if (n <= 0) return TRUE;
    GetWindowRect(h, &r);
    GetWindowThreadProcessId(h, &pid);
    int ul = WideCharToMultiByte(CP_UTF8, 0, title, n, utf8, (int)sizeof utf8 - 1, NULL, NULL);
    if (ul <= 0) return TRUE;
    utf8[ul] = 0;
    char line[1200];
    /* wsprintfA 不支持 %lld；窗口句柄的有效位只有 32 位，用 %lu 输出 */
    int m = wsprintfA(line, "%lu\t%lu\t%ld,%ld,%ld,%ld\t%s\t", (unsigned long)(UINT_PTR)h, (unsigned long)pid, (long)r.left, (long)r.top, (long)(r.right - r.left), (long)(r.bottom - r.top), IsIconic(h) ? "min" : "");
    if (m < 0) return TRUE;
    int tl = ul < 900 ? ul : 900;
    if (b->len + m + tl + 1 >= b->cap) return FALSE;
    for (int i = 0; i < m; i++) b->buf[b->len++] = line[i];
    for (int i = 0; i < tl; i++) b->buf[b->len++] = utf8[i];
    b->buf[b->len++] = '\n';
    return TRUE;
}

/* 每行：hwnd \t pid \t x,y,w,h \t min? \t 标题(UTF-8)；返回写入的字节数 */
SB_API int sb_windows(char *buf, int cap) {
    WinBuf b = {buf, cap, 0};
    if (cap < 2) return -1;
    EnumWindows(enum_cb, (LPARAM)&b);
    buf[b.len] = 0;
    return b.len;
}

SB_API int sb_focus(long long hwnd) {
    HWND h = (HWND)(INT_PTR)hwnd;
    if (IsIconic(h)) ShowWindow(h, SW_RESTORE);
    DWORD pid;
    DWORD fg = GetWindowThreadProcessId(GetForegroundWindow(), &pid);
    DWORD me = GetCurrentThreadId();
    AttachThreadInput(me, fg, TRUE);
    BringWindowToTop(h);
    BOOL ok = SetForegroundWindow(h);
    AttachThreadInput(me, fg, FALSE);
    return ok ? 0 : -1;
}

SB_API long long sb_foreground(void) { return (long long)(INT_PTR)GetForegroundWindow(); }

#else /* ---- 非 Windows：占位桩 ---- */
#define SB_API __attribute__((visibility("default")))
SB_API int sb_supported(void) { return 0; }
SB_API int sb_screen(int *w, int *h) { if (w) *w = 0; if (h) *h = 0; return -1; }
SB_API int sb_cursor(int *x, int *y) { if (x) *x = 0; if (y) *y = 0; return -1; }
SB_API int sb_move(int x, int y) { (void)x; (void)y; return -1; }
SB_API int sb_click(int x, int y, int b, int c) { (void)x; (void)y; (void)b; (void)c; return -1; }
SB_API int sb_drag(int a, int b, int c, int d) { (void)a; (void)b; (void)c; (void)d; return -1; }
SB_API int sb_wheel(int n) { (void)n; return -1; }
SB_API int sb_key(int vk, int down) { (void)vk; (void)down; return -1; }
SB_API int sb_chord(const int *v, int n) { (void)v; (void)n; return -1; }
SB_API int sb_text(const unsigned short *s, int len, int d) { (void)s; (void)len; (void)d; return -1; }
SB_API int sb_vk(unsigned short ch) { return ch >= 'a' && ch <= 'z' ? ch - 32 : ch; }
SB_API int sb_windows(char *buf, int cap) { if (buf && cap > 0) buf[0] = 0; return -1; }
SB_API int sb_focus(long long hwnd) { (void)hwnd; return -1; }
SB_API long long sb_foreground(void) { return 0; }
#endif
