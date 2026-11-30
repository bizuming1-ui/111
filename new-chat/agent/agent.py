#!/usr/bin/env python3
"""
ScreenBeam 原生采集代理 —— 共享整台电脑的桌面（不受浏览器权限限制）。

    pip install -r requirements.txt
    python agent.py --server https://你的站点            # 创建房间并打印观看网址
    python agent.py --server http://localhost:3000 --synthetic   # 无显示器时用合成画面自测

流程：Python 采集(mss) → C 瓦片差分(跳过静止帧) → Pillow 编码 JPEG → POST /frame
      → 服务端以 MJPEG 扇出给所有观看者；C++ QoS 控制器根据发送耗时自适应质量/帧率/缩放。
"""
from __future__ import annotations

import argparse
import io
import json
import sys
import time
import urllib.error
import urllib.request

from native import FrameDiff, Qos


def http(method: str, url: str, body: bytes | None = None, headers: dict | None = None, timeout: float = 10.0):
    req = urllib.request.Request(url, data=body, method=method, headers=headers or {})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.loads(r.read() or b"{}")
    except urllib.error.HTTPError as e:
        if e.code == 403 and b"TRAFFIC ACCESS TOKEN" in (e.read() or b"").upper():
            sys.exit("该地址是受保护的沙箱地址（需要 e2b-traffic-access-token）。请改用站点首页显示的公网通道地址作为 --server。")
        raise


class Source:
    """屏幕源：mss 真实采集，或无显示器时的合成画面。"""

    def __init__(self, monitor: int, synthetic: bool):
        self.synthetic = synthetic
        self.t = 0
        if synthetic:
            self.w, self.h = 1280, 720
            return
        import mss  # 延迟导入，便于 --synthetic 在无依赖环境运行

        self.sct = mss.mss()
        mon = self.sct.monitors[monitor]
        self.mon = mon
        self.w, self.h = mon["width"], mon["height"]

    def grab(self) -> bytes:
        """返回 BGRA 原始字节（w*h*4）。"""
        if self.synthetic:
            self.t += 1
            row = bytearray(self.w * 4)
            for x in range(self.w):
                v = (x + self.t * 8) & 255
                row[x * 4 : x * 4 + 4] = bytes((v, 255 - v, (v * 2) & 255, 255))
            return bytes(row) * self.h
        shot = self.sct.grab(self.mon)
        return bytes(shot.bgra)


def encode(bgra: bytes, w: int, h: int, quality: int, scale: float) -> bytes:
    from PIL import Image

    img = Image.frombytes("RGB", (w, h), bgra, "raw", "BGRX")
    if scale < 0.999:
        img = img.resize((max(2, int(w * scale)), max(2, int(h * scale))), Image.BILINEAR)
    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=quality, optimize=False)
    return buf.getvalue()


def stream_loop(server: str, code: str, token: str, src: "Source", fd: FrameDiff, qos: Qos, seconds: float = 0, stop=None, log=print, stats: dict | None = None):
    """采集 → C 差分 → JPEG → POST /frame 的推流循环（agent.py 与 control.py 共用）。
    stop 为 threading.Event 时，置位即退出；返回 (已发送帧数, 跳过的静止帧数)。"""
    frame_url = f"{server}/api/rooms/{code}/frame?token={token}"
    relay, last_sent, started, sent, skipped = 1, 0.0, time.time(), 0, 0
    while (seconds == 0 or time.time() - started < seconds) and not (stop is not None and stop.is_set()):
        t0 = time.time()
        if relay == 0:  # 没有观众：只发心跳，不采集、不编码
            try:
                relay = http("POST", frame_url, b"", timeout=5).get("relay", 0)
            except (urllib.error.URLError, OSError):
                pass
            time.sleep(0.5)
            continue
        bgra = src.grab()
        changed, _rect, tiles = fd.diff(bgra)
        if changed == 0 and t0 - last_sent < 1.0:
            skipped += 1
        else:
            jpeg = encode(bgra, src.w, src.h, qos.quality, qos.scale)
            ok = True
            try:
                relay = http("POST", frame_url, jpeg, {"Content-Type": "image/jpeg"}, timeout=8).get("relay", 0)
            except (urllib.error.URLError, OSError):
                ok = False
            dt = (time.time() - t0) * 1000
            qos.update(dt, len(jpeg), ok, changed / max(1, tiles))
            last_sent = time.time()
            sent += 1
            if sent % 20 == 0:
                log(f"  已发送 {sent} 帧（跳过静止 {skipped}）· {qos.fps:.1f}fps Q{qos.quality} 缩放{qos.scale:.2f} · {len(jpeg)//1024}KB/帧")
        if stats is not None:
            stats.update(sent=sent, skipped=skipped)
        time.sleep(max(0.0, 1.0 / qos.fps - (time.time() - t0)))
    return sent, skipped


def main() -> int:
    ap = argparse.ArgumentParser(description="ScreenBeam 原生采集代理")
    ap.add_argument("--server", default="http://localhost:3000", help="站点地址")
    ap.add_argument("--title", default="我的电脑桌面")
    ap.add_argument("--monitor", type=int, default=1, help="mss 显示器编号（0=全部，1=主屏）")
    ap.add_argument("--fps", type=float, default=12.0, help="最大帧率")
    ap.add_argument("--kbps", type=float, default=4000.0, help="目标码率")
    ap.add_argument("--synthetic", action="store_true", help="使用合成画面（无显示器自测）")
    ap.add_argument("--seconds", type=float, default=0, help="运行时长（0=直到 Ctrl+C）")
    a = ap.parse_args()
    server = a.server.rstrip("/")

    room = http("POST", f"{server}/api/rooms", json.dumps({"title": a.title, "mode": "agent"}).encode(), {"Content-Type": "application/json"})
    code, token = room["code"], room["token"]
    if not room.get("public", True):
        print("\n  ⚠ 服务器的公网通道尚未就绪，下面的网址暂时只有你自己能打开；稍等几秒后重新运行，或访问 "
              f"{server}/api/tunnel 查看公网地址。", flush=True)
    print(f"\n  观看网址： {room['url']}\n  （把这个网址发给对方即可；Ctrl+C 结束共享）\n", flush=True)

    src = Source(a.monitor, a.synthetic)
    fd = FrameDiff(src.w, src.h)
    qos = Qos(a.fps, a.kbps)
    print(f"  采集 {src.w}x{src.h} · 差分={'C' if fd.native else 'Python'} · QoS={'C++' if qos.native else 'Python'}", flush=True)

    stats = {"sent": 0, "skipped": 0}
    try:
        stream_loop(server, code, token, src, fd, qos, a.seconds, stats=stats)
    except KeyboardInterrupt:
        pass
    finally:
        try:
            http("POST", f"{server}/api/rooms/{code}/end?token={token}", b"")
        except (urllib.error.URLError, OSError):
            pass
        fd.close()
    print(f"  已结束：共发送 {stats['sent']} 帧，跳过 {stats['skipped']} 个静止帧")
    return 0


if __name__ == "__main__":
    sys.exit(main())
