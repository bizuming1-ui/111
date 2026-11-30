"""原生扩展测试：python3 agent/tests/test_native.py"""
import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from native import FrameDiff, Qos

W, H = 640, 360
fd = FrameDiff(W, H, 32)
assert fd.native, "C 库未加载"
frame = bytearray(W * H * 4)
n, r, tiles = fd.diff(bytes(frame))
assert n == tiles, "首帧应全部变化"
n, r, _ = fd.diff(bytes(frame))
assert n == 0 and r == (0, 0, 0, 0), "静止帧应为 0"
# 只改动 (100..140, 50..70) 一小块
for y in range(50, 70):
    for x in range(100, 140):
        frame[(y * W + x) * 4] = 255
n, r, _ = fd.diff(bytes(frame))
assert 0 < n <= 6, n
assert r[0] <= 100 and r[2] >= 140 and r[1] <= 50 and r[3] >= 70, r
assert fd.diff(bytes(frame))[0] == 0
# 性能：1080p 全帧
big = FrameDiff(1920, 1080, 32)
buf = os.urandom(1920 * 1080 * 4)
big.diff(buf)
t = time.perf_counter()
for _ in range(10):
    big.diff(buf)
ms = (time.perf_counter() - t) * 100
print(f"C framediff 1080p: {ms:.1f} ms/帧, tiles={big.tiles}")
assert big.diff(buf)[0] == 0

q = Qos(12, 4000)
assert q.native, "C++ 库未加载"
q0, f0 = q.quality, q.fps
for _ in range(10):
    q.update(900, 800_000, False)
assert q.quality < q0 and q.fps < f0 and q.scale < 1.0, (q.quality, q.fps, q.scale)
low = q.quality
for _ in range(60):
    q.update(40, 30_000, True, 0.5)
assert q.quality > low and q.fps > 4, (q.quality, q.fps)
print(f"C++ qos: 拥塞后 Q{low} → 恢复后 Q{q.quality}, fps={q.fps:.1f}, scale={q.scale:.2f}")
print("OK")
