"""ctypes 绑定：C 帧差分 (framediff) + C++ QoS (qos) + C 输入注入 (inputsim)。
库缺失时自动用 gcc/g++ 编译（Windows 用 .dll，Linux 用 .so，macOS 用 .dylib），仍失败则退化为纯 Python / 不可用。"""
from __future__ import annotations

import ctypes
import os
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
NATIVE = os.path.join(os.path.dirname(HERE), "native")


def _libname(base: str) -> str:
    if sys.platform == "win32":
        return base + ".dll"
    return f"lib{base}.dylib" if sys.platform == "darwin" else f"lib{base}.so"


def _load(base: str, src: str, cc: str, flags: list[str], libs: tuple[str, ...] = ()):
    path = os.path.join(HERE, _libname(base))
    if not os.path.exists(path):
        pic = [] if sys.platform == "win32" else ["-fPIC"]
        try:
            subprocess.run([cc, *flags, "-shared", *pic, "-o", path, os.path.join(NATIVE, src), *libs], check=True, capture_output=True)
        except (OSError, subprocess.CalledProcessError):
            return None
    try:
        return ctypes.CDLL(path)
    except OSError:
        return None


class Rect(ctypes.Structure):
    _fields_ = [("x0", ctypes.c_int32), ("y0", ctypes.c_int32), ("x1", ctypes.c_int32), ("y1", ctypes.c_int32)]


class FrameDiff:
    """瓦片差分。diff() 返回 (变化瓦片数, 脏矩形, 总瓦片数)。"""

    def __init__(self, w: int, h: int, tile: int = 32):
        self.w, self.h, self.tile = w, h, tile
        self.lib = _load("framediff", "framediff.c", "gcc", ["-O3", "-std=c99"])
        self._last_crc = None
        self.ctx = None
        if self.lib:
            L = self.lib
            L.fd_new.restype = ctypes.c_void_p
            L.fd_new.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int]
            L.fd_free.argtypes = [ctypes.c_void_p]
            L.fd_tiles.argtypes = [ctypes.c_void_p]
            L.fd_diff.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int, ctypes.POINTER(Rect)]
            self.ctx = L.fd_new(w, h, tile)
            self.tiles = L.fd_tiles(self.ctx)
        else:
            self.tiles = ((w + tile - 1) // tile) * ((h + tile - 1) // tile)

    @property
    def native(self) -> bool:
        return self.ctx is not None

    def diff(self, bgra: bytes):
        if self.ctx:
            r = Rect()
            n = self.lib.fd_diff(self.ctx, bgra, self.w * 4, ctypes.byref(r))
            return n, (r.x0, r.y0, r.x1, r.y1), self.tiles
        crc = zlib.crc32(bgra)  # 纯 Python 退化：整帧 CRC
        changed = crc != self._last_crc
        self._last_crc = crc
        return (self.tiles if changed else 0), ((0, 0, self.w, self.h) if changed else (0, 0, 0, 0)), self.tiles

    def close(self):
        if self.ctx:
            self.lib.fd_free(self.ctx)
            self.ctx = None


class Qos:
    """C++ AIMD 控制器；库缺失时使用等价的 Python 实现。"""

    def __init__(self, max_fps: float = 12.0, target_kbps: float = 4000.0):
        self.lib = _load("qos", "qos.cpp", "g++", ["-O2", "-std=c++17"], ("-static-libgcc", "-static-libstdc++") if sys.platform == "win32" else ())
        self.q = None
        if self.lib:
            L = self.lib
            L.qos_new.restype = ctypes.c_void_p
            L.qos_new.argtypes = [ctypes.c_double, ctypes.c_double]
            L.qos_free.argtypes = [ctypes.c_void_p]
            L.qos_update.argtypes = [ctypes.c_void_p, ctypes.c_double, ctypes.c_double, ctypes.c_int, ctypes.c_double]
            L.qos_quality.argtypes = [ctypes.c_void_p]
            L.qos_quality.restype = ctypes.c_int
            for n in ("qos_fps", "qos_scale", "qos_latency"):
                getattr(L, n).argtypes = [ctypes.c_void_p]
                getattr(L, n).restype = ctypes.c_double
            self.q = L.qos_new(max_fps, target_kbps)
        else:
            self._quality, self._fps, self._scale, self._max = 70.0, min(max_fps, 8.0), 1.0, max_fps

    @property
    def native(self) -> bool:
        return self.q is not None

    def update(self, latency_ms: float, nbytes: int, ok: bool, dirty_ratio: float = 1.0):
        if self.q:
            self.lib.qos_update(self.q, latency_ms, float(nbytes), 1 if ok else 0, dirty_ratio)
        elif not ok or latency_ms > 450 or nbytes > 400_000:
            self._quality, self._fps = max(30.0, self._quality * 0.85), max(1.0, self._fps * 0.75)
        elif latency_ms < 150:
            self._quality, self._fps = min(88.0, self._quality + 2), min(self._max, self._fps + 0.5)

    @property
    def quality(self) -> int:
        return self.lib.qos_quality(self.q) if self.q else round(self._quality)

    @property
    def fps(self) -> float:
        return self.lib.qos_fps(self.q) if self.q else self._fps

    @property
    def scale(self) -> float:
        return self.lib.qos_scale(self.q) if self.q else self._scale


class Input:
    """C 输入注入库（native/inputsim.c）。仅 Windows 可用；其他系统 supported=False。"""

    def __init__(self):
        self.lib = _load("inputsim", "inputsim.c", "gcc", ["-O2", "-std=c11"], ("-luser32",) if sys.platform == "win32" else ())
        self.supported = False
        if not self.lib:
            return
        L = self.lib
        i32, p = ctypes.c_int, ctypes.POINTER(ctypes.c_int)
        L.sb_supported.restype = i32
        L.sb_screen.argtypes = [p, p]
        L.sb_cursor.argtypes = [p, p]
        L.sb_move.argtypes = [i32, i32]
        L.sb_click.argtypes = [i32, i32, i32, i32]
        L.sb_drag.argtypes = [i32, i32, i32, i32]
        L.sb_wheel.argtypes = [i32]
        L.sb_key.argtypes = [i32, i32]
        L.sb_chord.argtypes = [ctypes.POINTER(ctypes.c_int), i32]
        L.sb_text.argtypes = [ctypes.c_char_p, i32, i32]
        L.sb_vk.argtypes = [ctypes.c_ushort]
        L.sb_windows.argtypes = [ctypes.c_char_p, i32]
        L.sb_focus.argtypes = [ctypes.c_longlong]
        L.sb_foreground.restype = ctypes.c_longlong
        self.supported = bool(L.sb_supported())

    def _ok(self, rc: int, what: str):
        if rc != 0:
            raise RuntimeError(f"{what} 失败（目标窗口可能以管理员身份运行，或当前系统不支持）")

    def screen(self):
        w, h = ctypes.c_int(), ctypes.c_int()
        self._ok(self.lib.sb_screen(ctypes.byref(w), ctypes.byref(h)), "读取屏幕")
        return w.value, h.value

    def cursor(self):
        x, y = ctypes.c_int(), ctypes.c_int()
        self._ok(self.lib.sb_cursor(ctypes.byref(x), ctypes.byref(y)), "读取光标")
        return x.value, y.value

    def move(self, x: int, y: int):
        self._ok(self.lib.sb_move(x, y), "移动光标")

    def click(self, x: int, y: int, button: int = 0, count: int = 1):
        self._ok(self.lib.sb_click(x, y, button, count), "点击")

    def drag(self, x1: int, y1: int, x2: int, y2: int):
        self._ok(self.lib.sb_drag(x1, y1, x2, y2), "拖动")

    def wheel(self, notches: int):
        self._ok(self.lib.sb_wheel(notches), "滚轮")

    def text(self, s: str, delay_ms: int = 5):
        raw = s.encode("utf-16-le")
        self._ok(self.lib.sb_text(raw, len(raw) // 2, delay_ms), "键入文本")

    def vk(self, ch: str) -> int:
        return self.lib.sb_vk(ord(ch[0]))

    def chord(self, vks: list[int]):
        arr = (ctypes.c_int * len(vks))(*vks)
        self._ok(self.lib.sb_chord(arr, len(vks)), "按键")

    def windows(self) -> list[dict]:
        buf = ctypes.create_string_buffer(256 * 1024)
        n = self.lib.sb_windows(buf, len(buf))
        out = []
        for line in buf.raw[: max(n, 0)].decode("utf-8", "replace").splitlines():
            f = line.split("\t", 4)
            if len(f) == 5:
                out.append({"hwnd": int(f[0]), "pid": int(f[1]), "rect": f[2], "state": f[3], "title": f[4]})
        return out

    def focus(self, hwnd: int):
        self._ok(self.lib.sb_focus(hwnd), "激活窗口")

    def foreground(self) -> int:
        return int(self.lib.sb_foreground())
