"""ctypes 绑定：C 帧差分 (libframediff) + C++ QoS (libqos)。库缺失时自动用 gcc/g++ 编译，仍失败则退化为纯 Python。"""
from __future__ import annotations

import ctypes
import os
import subprocess
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
NATIVE = os.path.join(os.path.dirname(HERE), "native")


def _load(name: str, src: str, cc: str, flags: list[str]):
    path = os.path.join(HERE, name)
    if not os.path.exists(path):
        try:
            subprocess.run([cc, *flags, "-shared", "-fPIC", "-o", path, os.path.join(NATIVE, src)], check=True, capture_output=True)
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
        self.lib = _load("libframediff.so", "framediff.c", "gcc", ["-O3", "-std=c99"])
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
        self.lib = _load("libqos.so", "qos.cpp", "g++", ["-O2", "-std=c++17"])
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
