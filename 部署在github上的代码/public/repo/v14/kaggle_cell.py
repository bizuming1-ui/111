# -*- coding: utf-8 -*-
# =====================================================================================================================
#  M I N E K A G G L E   v14  "Helios"  -  ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# ---------------------------------------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core `mc` stays BYTE-FOR-BYTE untouched, the v12 Aurora pack and the v13 Zenith kernels run exactly as before
#  (the v13.1 loader is embedded verbatim and drives the whole safety chain: mirrors -> SHA-256 -> cache -> exact-once patches -> audits).
#  What v14 adds on top - every piece optional, every piece falls back to the exact v13 behaviour:
#
#   1. HELIOS macro-light      one 256x256 texture (512 blocks wide, follows you): terrain-scale sky occlusion + 192-block soft sun shadows.
#                              The v11 shader only knows a 46-72 block shadow map; mountains never shaded valleys. Now they do.
#                              Same kernel in C (Kaggle CPU) and JS (your tab), compared byte for byte; flat-ground / wall self-test before use.
#   2. FARM (Kaggle CPU)       the cell becomes a small server. Worker threads bake macro tiles for where you ARE and where you are GOING
#                              (ring of neighbour anchors x the next sun positions) at quality 1 -> 2 -> 4 ... 32 and your tab swaps in every better tile.
#                              That is real, useful work: the CPU is as busy as there is quality left to bake, never a burn loop.  /stats shows it.
#   3. TUNNEL (Cloudflare)     CLOUDFLARE_TUNNEL_TOKEN (Kaggle Secret) -> cloudflared -> https://<your-hostname>/  = the game in a FULL browser tab
#                              (real GPU, pointer-lock, best frame rate) and the farm's /macro endpoint, reachable from the notebook iframe too.
#                              No token? a free quick tunnel (trycloudflare.com) is used. No Internet? the tab computes the same tiles itself.
#   4. AURORA, FIXED           the v12 pack file `aurora.mkp` was never pushed to GitHub, so Kaggle fell back to v9 materials. v14 installs rustc up front,
#                              the v13 loader re-bakes the pack with aurora.rs (accepted ONLY on the published SHA-256) and the result is cached on disk.
#   5. SHADOW BOOST            High 2048 -> 3072 px and 4K 3072 -> 4096 px shadow maps (the frame-time governor still sheds load first).
#
#  Languages: Python (this loader, farm, tunnel) | C (helios.c, compiled with terrain.c) | JavaScript (helios14.js in the page) | Rust (aurora.rs, via v13) | TypeScript (simulator)
#  Cloudflare dashboard (named tunnel):  Zero Trust -> Networks -> Tunnels -> your tunnel -> Public Hostname -> Service = HTTP, URL = localhost:8765
# =====================================================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, subprocess, threading, math, builtins, platform
from collections import OrderedDict

CONFIG14 = {
    "HELIOS": True,            # macro-light layer (False = exactly v13)
    "BOOST": True,             # bigger shadow maps
    "STRENGTH": 1.0,           # 0..1.5 how strongly the macro term darkens valleys / mountain shadows
    "SERVE": True,             # start the local server (game page + /macro + /stats)
    "PORT": 8765,              # local port; the Cloudflare Public Hostname must point at http://localhost:<PORT>
    "TUNNEL": "auto",          # "auto" (named tunnel when the secret exists, else quick tunnel) | "named" | "quick" | "off"
    "SECRET_NAME": "CLOUDFLARE_TUNNEL_TOKEN",
    "PUBLIC_URL": "",          # only if the log never shows your hostname: "https://mc.example.com"
    "FARM": True,              # Kaggle-CPU bake farm (needs gcc; without it the tab computes the tiles itself)
    "FARM_THREADS": 0,         # 0 = every core (cgroup aware)
    "Q_MAX": 32,               # highest bake quality of the refinement ladder 1,2,4,8,16,32
    "RING": 3,                 # neighbour anchors (64 blocks apart) pre-baked around you: 3 -> 7x7
    "SUN_SPAN": 14,            # sun positions (steps of ~1.5 deg along the arc) pre-baked ahead of the sun
    "CACHE_MB": 1024,          # tile cache budget (a tile is 128 KB)
    "KEEP_ALIVE": True,        # stay in this cell so the server lives (Stop button / interrupt ends it)
    "HOLD_MINUTES": 700,       # ... for at most this long (Kaggle sessions end after 12 h)
    "PREINSTALL_RUST": True,   # install rustc first so the Aurora pack can be re-baked (needs Internet, ~15 s once)
    "V13": {},                 # overrides for the embedded v13 loader's CONFIG13, e.g. {"PERF": False, "MIRRORS": ["https://my.host/repo/"]}
    "V11": {},                 # overrides for the v11 game CONFIG, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
}

BLOB = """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
TIeTixZacHFZjDDewaNccWDzXngCxdomiOLvnInbXq19c6Dx895rff1jRAr+P66Kwu3mMG0us4A0eHjFXjdgc2deLzybdKh3kzOCSTNAPkqlz9
qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9ql
z9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9qlz9/9Ny9cOgXJrQDcOkujABbLnHsQpr+bvf+zff
/fVfqS+97uNn6m//8i/+9t/9i+/+1Z/+75//p2Vs4jTv2OuLCxXE8dWChxN8K+x7rTn5MWcXCylAapmHM0kOvjwnt+IWtIAtQbR19djhD8lyyX
rsTGfxyHqDudMafbZHkwk4rrOMnnSe/3d/9s9/9Se//d3v/NNf/s6fKOu7P/rv3/3iP/zyr/7ku//4n3/5n//q737rz371h7+g1f3V//qjX/3P
f/vdn//5d7/483X1kLj7sz31dz//g+/+67/81e//9t/85c9/9bv/o6a++53f+9Xv/pe//eOff/dP/tl3f/DffvmHf2ovSzjlXf5hcw0Bes74Rd
W+kJ/J8sUdplXkcBHkRKbq27ngJogQT9v8tOCq27znkPp3SG1+U+m6xcf+dCpuW3Mtk+tloup7vXFGVMNxPM7ISos5ndcUtbbUjCRTTc32mG3o
x040WV9Yf4OK6zRF/TCo6I1F57oxRNWJ11vTN19mdwdI5tG3PyfGuAZ1NCjPIz4+XzQN6SA+3pjSEp08c85qTefWLfvGbMs9X9fdd8fm6Tk9vW
u/96wA9Cqc+A38QIkgi443uN9Sk9mGdfKlc3ZR19Nyzs5pYP37Yl1aef0N5MJMZnVJZBOQJqcbetI30G09nhD/j3jrqeGsNWr0z90agvNen6ZE
/5zbCDkyEifJhk7FJkdPq9PJTAs16T7s8YwniRPRjG8j2mImMfHPMGINfxvO7VYNF2HPrk1OEVI0TxNnqO+c2utiWBHltdVZVo2iS1xq6rxUZ4
K0xlOppNemVHx8YyPt2u3RlAoTvsVAYPVsIWYhg3kpSeMsIgR/YBHp3qfOPv446I8f06/Gxx8DSPyySRtsiELYTKyTvec1tPkASqDuTa/oqzid
8+J0Vm/R+t2V+dwwUD3INWndphdv3cGct5BR2QZlFdBcrqkh8/Q81EUluYouPvlgAa5INg2rNYpoAmwKO9Mv2ZXc0Ff0ivXFXufLF7vPyJJ7lP
46WHZfhvFybdl99QX+fbZM/hPX1jijb0jOPfn1Lcgz3gn54jYSb5aviV5UX9xVzcPDYNlelzFO7mYGe4Z9valS1lZFGKWogRNUTeELB4r+HqZj
LrlUZuH8Ukk+WiTI8wFCXd8Tea+9Hr4lXr8/X6YDiT8yQ5UQw0hhyy+1pdJo7Vv6PwmuZS/a/28QAZFB2RYCmVZS7nBszPMWm+d7o30U59U4vy
qOL+FnTSWMI4l7jDnwAXBM7ENHcE4rlPBluK2MraI8i2zOTENnkyRTL07q8ag+omUnCJFNNDX3q+cdj7bbau02wTjaRfFRq7F25xLmKTdfbXzS
qhh/7fgDRkcNV767d4yea77WuHt76e3R2/8DJWKkHw=="""   # zlib+base64 of {cell13 (v13.1 loader, verbatim), helios_js, helios_c, patches}; SHA-256 printed below

EMSCRIPTEN = sys.platform == "emscripten"
_T0 = time.time()
V14 = {"stage": []}


def say(msg):
    print("[v14 %6.2fs] %s" % (time.time() - _T0, msg))
    sys.stdout.flush()


def sha256(b):
    return hashlib.sha256(b).hexdigest()


def work_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def cores():
    n = os.cpu_count() or 1
    try:
        q, p = open("/sys/fs/cgroup/cpu.max").read().split()[:2]
        if q != "max":
            n = min(n, max(1, int(math.ceil(int(q) / int(p)))))
    except Exception:
        try:
            q = int(open("/sys/fs/cgroup/cpu/cpu.cfs_quota_us").read())
            p = int(open("/sys/fs/cgroup/cpu/cpu.cfs_period_us").read())
            if q > 0:
                n = min(n, max(1, int(math.ceil(q / p))))
        except Exception:
            pass
    return n


class CpuMeter:
    """whole-machine CPU utilisation from /proc/stat (what the Kaggle sidebar shows)"""
    def __init__(self):
        self.last = self._read()
        self.pct = 0.0

    @staticmethod
    def _read():
        try:
            v = [int(x) for x in open("/proc/stat").readline().split()[1:]]
            return sum(v), v[3] + (v[4] if len(v) > 4 else 0)
        except Exception:
            return None

    def sample(self):
        cur = self._read()
        if cur and self.last and cur[0] > self.last[0]:
            self.pct = 100.0 * (1.0 - (cur[1] - self.last[1]) / float(cur[0] - self.last[0]))
        self.last = cur
        return self.pct


# ------------------------------------------------------------------------------------------------ embedded payload
def load_blob():
    raw = zlib.decompress(base64.b64decode("".join(BLOB.split())))
    say("payload %d bytes, SHA-256 %s" % (len(raw), sha256(raw)[:16]))
    return json.loads(raw.decode("utf-8"))


# ------------------------------------------------------------------------------------------------ the farm (C kernel + cache + refinement ladder)
class Farm:
    N, S, P = 256, 2, 48
    G = N + 2 * P
    LADDER = (1, 2, 4, 8, 16, 32)

    def __init__(self, work, threads, qmax, ring, span, cache_mb):
        self.work, self.threads = work, max(1, threads)
        self.ladder = [q for q in self.LADDER if q <= max(1, qmax)] or [1]
        self.ring, self.span, self.budget = ring, span, cache_mb * 1048576
        self.lib = None
        self.lock = threading.RLock()
        self.cache = OrderedDict()      # (seed, tx, tz, sunbin) -> (q, bytes)
        self.hcache = OrderedDict()     # (seed, tx, tz) -> height field (ctypes array)
        self.inflight = set()
        self.focus = None
        self.sun_step = (3, 0)
        self.stop = False
        self.size = 0
        self.stat = {"served": 0, "baked": 0, "busy": 0, "bake_ms": 0.0, "tiles": 0, "qmax_done": 0, "requests": 0}
        self.workers = []

    # ---- build: terrain.c (from the core's C_SOURCE) + helios.c in ONE translation unit
    def build(self, core_src, helios_c, cc):
        import ctypes
        a = core_src.index("C_SOURCE = r'''") + len("C_SOURCE = r'''")
        csrc = core_src[a:core_src.index("'''", a)]
        d = os.path.join(self.work, "helios_build")
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "terrain.c"), "w").write(csrc)
        open(os.path.join(d, "helios.c"), "w").write(helios_c)
        so = os.path.join(d, "libhelios.so")
        tag = sha256((csrc + helios_c + cc).encode())[:12]
        tagf = os.path.join(d, "libhelios.tag")
        if not (os.path.isfile(so) and os.path.isfile(tagf) and open(tagf).read() == tag):
            last = ""
            for flags in (["-O3", "-march=native"], ["-O3"], ["-O2"]):
                r = subprocess.run([cc] + flags + ["-ffp-contract=off", "-shared", "-fPIC", os.path.join(d, "helios.c"), "-o", so, "-lm"],
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=120)
                if r.returncode == 0:
                    open(tagf, "w").write(tag)
                    break
                last = r.stdout[-300:]
            else:
                raise RuntimeError("gcc failed: " + last)
        lib = ctypes.CDLL(so)
        lib.hx_bake.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_double,
                                ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_double, ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
        lib.hx_heights.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
        self.lib = lib
        return so

    # ---- quality tables: Python twin of tables() in helios14.js (the kernel itself uses no trig)
    def tables(self, q, sun):
        import ctypes
        ND, NS = min(256, 12 * q), min(48, 12 + 4 * q)
        DS = 96.0 / NS
        SD = 0 if sun[1] < 0.03 else min(256, 8 * q)
        NT = min(96, 32 + 16 * q)
        DT = 192.0 / NT
        dirs = (ctypes.c_double * (4 * ND * 2))()
        for v in range(4):
            for d in range(ND):
                a = 6.283185307179586 * (d / ND + v / (4 * ND))
                dirs[(v * ND + d) * 2], dirs[(v * ND + d) * 2 + 1] = math.cos(a), math.sin(a)
        ss = (ctypes.c_double * (4 * max(SD, 1) * 3))()
        if SD:
            l = math.sqrt(sun[0] ** 2 + sun[1] ** 2 + sun[2] ** 2)
            fx, fy, fz = sun[0] / l, sun[1] / l, sun[2] / l
            ux, uy, uz = (1.0, 0.0, 0.0) if abs(fy) > 0.95 else (0.0, 1.0, 0.0)
            ax, ay, az = uy * fz - uz * fy, uz * fx - ux * fz, ux * fy - uy * fx
            al = math.sqrt(ax * ax + ay * ay + az * az)
            ax, ay, az = ax / al, ay / al, az / al
            bx, by, bz = fy * az - fz * ay, fz * ax - fx * az, fx * ay - fy * ax
            for v in range(4):
                for s in range(SD):
                    r = 0.05 * math.sqrt((s + 0.5) / SD)
                    an = s * 2.399963229728653 + v * 0.7853981633974483
                    c, d = math.cos(an) * r, math.sin(an) * r
                    dx, dy, dz = fx + ax * c + bx * d, fy + ay * c + by * d, fz + az * c + bz * d
                    hl = math.hypot(dx, dz) or 1e-9
                    o = (v * SD + s) * 3
                    ss[o], ss[o + 1], ss[o + 2] = dx / hl, dz / hl, max(dy / hl, 0.004)
        return dirs, ND, NS, DS, ss, SD, NT, DT

    @staticmethod
    def bin_of(sun):
        l = math.sqrt(sun[0] ** 2 + sun[1] ** 2 + sun[2] ** 2) or 1.0
        az = math.degrees(math.atan2(sun[2], sun[0]))
        el = math.degrees(math.asin(max(-1.0, min(1.0, sun[1] / l))))
        return (int(round(az * 2)), int(round(el * 2)))

    @staticmethod
    def sun_of(b):
        az, el = math.radians(b[0] / 2.0), math.radians(b[1] / 2.0)
        return (math.cos(el) * math.cos(az), math.sin(el), math.cos(el) * math.sin(az))

    def heights(self, seed, tx, tz):
        import ctypes
        k = (seed, tx, tz)
        with self.lock:
            h = self.hcache.get(k)
            if h is not None:
                self.hcache.move_to_end(k)
                return h
        h = (ctypes.c_uint8 * (self.G * self.G))()
        self.lib.hx_heights(ctypes.c_uint32(seed), tx - self.P * self.S, tz - self.P * self.S, self.G, self.S, ctypes.addressof(h), 0, self.G)
        with self.lock:
            self.hcache[k] = h
            while len(self.hcache) > 80:
                self.hcache.popitem(last=False)
        return h

    def bake(self, seed, tx, tz, sb, q):
        import ctypes
        t0 = time.time()
        h = self.heights(seed, tx, tz)
        dirs, ND, NS, DS, ss, SD, NT, DT = self.tables(q, self.sun_of(sb))
        out = (ctypes.c_uint8 * (self.N * self.N * 2))()
        self.lib.hx_bake(ctypes.addressof(h), self.N, self.S, self.P, ctypes.addressof(dirs), ND, NS, DS, ctypes.addressof(ss), SD, NT, DT, ctypes.addressof(out), 0, self.N)
        data = bytes(out)
        with self.lock:
            self.stat["baked"] += 1
            self.stat["bake_ms"] += (time.time() - t0) * 1000.0
            self.stat["qmax_done"] = max(self.stat["qmax_done"], q)
        return data

    def put(self, key, q, data):
        with self.lock:
            old = self.cache.get(key)
            if old and old[0] >= q:
                return
            if old:
                self.size -= len(old[1])
            self.cache[key] = (q, data)
            self.cache.move_to_end(key)
            self.size += len(data)
            while self.size > self.budget and len(self.cache) > 1:
                _, (_, b) = self.cache.popitem(last=False)
                self.size -= len(b)
            self.stat["tiles"] = len(self.cache)

    # ---- request path (HTTP thread): best cached tile, else bake quality 1 right now
    def request(self, seed, tx, tz, sun, have):
        sb = self.bin_of(sun)
        key = (seed, tx, tz, sb)
        with self.lock:
            self.stat["requests"] += 1
            f = self.focus
            if f and f[0] == seed and f[3] != sb:
                step = (sb[0] - f[3][0], sb[1] - f[3][1])
                if abs(step[0]) < 40 and (step[0] or step[1]):
                    self.sun_step = step
            self.focus = (seed, tx, tz, sb)
            hit = self.cache.get(key)
            if hit:
                self.cache.move_to_end(key)
        if hit is None:
            data = self.bake(seed, tx, tz, sb, 1)
            self.put(key, 1, data)
            hit = (1, data)
        if hit[0] <= have:
            return None
        with self.lock:
            self.stat["served"] += 1
        return hit

    # ---- the refinement ladder: what is the most valuable tile to improve next?
    def next_task(self):
        with self.lock:
            f = self.focus
            if not f:
                return None
            seed, tx, tz, sb = f
            best, bs = None, 1e9
            for ring in range(0, self.ring + 1):
                for dx in range(-ring, ring + 1):
                    for dz in range(-ring, ring + 1):
                        if max(abs(dx), abs(dz)) != ring:
                            continue
                        for k in range(-1, self.span + 1):
                            kb = (sb[0] + self.sun_step[0] * k, sb[1] + self.sun_step[1] * k)
                            key = (seed, tx + dx * 64, tz + dz * 64, kb)
                            if key in self.inflight:
                                continue
                            have = self.cache.get(key)
                            nq = next((q for q in self.ladder if q > (have[0] if have else 0)), None)
                            if nq is None:
                                continue
                            sc = ring * 1.0 + max(0, k) * 0.45 + abs(min(0, k)) * 2.0 + math.log2(nq) * 1.3
                            if sc < bs:
                                best, bs = (key, nq), sc
            if best:
                self.inflight.add(best[0])
            return best

    def _worker(self):
        while not self.stop:
            t = None
            try:
                t = self.next_task()
                if not t:
                    time.sleep(0.4)
                    continue
                with self.lock:
                    self.stat["busy"] += 1
                (seed, tx, tz, sb), q = t[0], t[1]
                self.put(t[0], q, self.bake(seed, tx, tz, sb, q))
            except Exception as e:
                say("farm worker: %s" % e)
                time.sleep(1.0)
            finally:
                if t:
                    with self.lock:
                        self.inflight.discard(t[0])
                        self.stat["busy"] = max(0, self.stat["busy"] - 1)

    def start(self):
        for i in range(self.threads):
            th = threading.Thread(target=self._worker, name="helios-%d" % i, daemon=True)
            th.start()
            self.workers.append(th)

    def shutdown(self):
        self.stop = True


# ------------------------------------------------------------------------------------------------ HTTP server (page + /macro + /stats + /health)
def make_server(port, farm, page_ref, meter):
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    from urllib.parse import urlparse, parse_qs

    class H(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *a):
            pass

        def _send(self, code, body=b"", ctype="application/octet-stream", extra=None):
            self.send_response(code)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Private-Network", "true")
            self.send_header("Access-Control-Expose-Headers", "X-HX-Q, X-HX-Ms")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            for k, v in (extra or {}).items():
                self.send_header(k, v)
            self.end_headers()
            if body and self.command != "HEAD":
                self.wfile.write(body)

        def do_OPTIONS(self):
            self.send_response(204)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "*")
            self.send_header("Access-Control-Allow-Private-Network", "true")
            self.send_header("Content-Length", "0")
            self.end_headers()

        do_HEAD = lambda self: self.do_GET()

        def do_GET(self):
            u = urlparse(self.path)
            try:
                if u.path in ("/health", "/api/health"):
                    return self._send(200, json.dumps({"app": "minekaggle-helios", "ok": True, "farm": bool(farm and farm.lib)}).encode(), "application/json")
                if u.path == "/stats":
                    meter.sample()
                    s = {"app": "minekaggle-helios", "cpu_pct": round(meter.pct, 1), "cores": cores(), "uptime_s": round(time.time() - _T0)}
                    if farm:
                        s.update(farm.stat, cache_mb=round(farm.size / 1048576.0, 1), avg_bake_ms=round(farm.stat["bake_ms"] / max(1, farm.stat["baked"]), 1), threads=farm.threads)
                    return self._send(200, json.dumps(s).encode(), "application/json")
                if u.path == "/macro":
                    if not (farm and farm.lib):
                        return self._send(503, b"farm off", "text/plain")
                    q = {k: v[0] for k, v in parse_qs(u.query).items()}
                    seed, tx, tz = int(q["seed"]) & 0xFFFFFFFF, int(q["tx"]), int(q["tz"])
                    if abs(tx) > (1 << 24) or abs(tz) > (1 << 24):
                        return self._send(400, b"range", "text/plain")
                    sun = (float(q["sx"]), float(q["sy"]), float(q["sz"]))
                    t0 = time.time()
                    r = farm.request(seed, tx, tz, sun, int(q.get("have", 0)))
                    if r is None:
                        return self._send(204)
                    return self._send(200, r[1], "application/octet-stream", {"X-HX-Q": str(r[0]), "X-HX-Ms": str(int((time.time() - t0) * 1000))})
                if u.path in ("/", "/index.html", "/game", "/game.html"):
                    p = page_ref[0]
                    if p and os.path.isfile(p):
                        return self._send(200, open(p, "rb").read(), "text/html; charset=utf-8")
                    return self._send(503, "<meta charset=utf-8><body style='font:16px system-ui;background:#10151c;color:#cfe;padding:2em'>MineKaggle is still building - reload in a few seconds.", "text/html; charset=utf-8")
                return self._send(404, b"not found", "text/plain")
            except (BrokenPipeError, ConnectionResetError):
                pass
            except Exception as e:
                try:
                    self._send(400, str(e).encode()[:200], "text/plain")
                except Exception:
                    pass

    class S(ThreadingHTTPServer):
        daemon_threads = True
        allow_reuse_address = True

    srv = S(("0.0.0.0", port), H)
    threading.Thread(target=srv.serve_forever, name="helios-http", daemon=True).start()
    return srv


# ------------------------------------------------------------------------------------------------ Cloudflare tunnel
class Tunnel:
    def __init__(self, work, port, token, mode):
        self.work, self.port, self.token, self.mode = work, port, token, mode
        self.proc, self.url, self.connected, self.lines, self.kind = None, "", False, [], ""

    def ensure_bin(self):
        for p in (shutil.which("cloudflared"), os.path.join(self.work, "cloudflared")):
            if p and os.path.isfile(p):
                try:
                    subprocess.run([p, "--version"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=20, check=True)
                    return p
                except Exception:
                    pass
        import urllib.request
        arch = "arm64" if platform.machine().lower() in ("aarch64", "arm64") else "amd64"
        dst = os.path.join(self.work, "cloudflared")
        last = None
        for url in ("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-%s" % arch,
                    "https://cdn.jsdelivr.net/gh/cloudflare/cloudflared@latest/README.md"):
            if url.endswith(".md"):
                break
            try:
                req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v14"})
                with urllib.request.urlopen(req, timeout=90) as r, open(dst, "wb") as f:
                    shutil.copyfileobj(r, f)
                os.chmod(dst, 0o755)
                subprocess.run([dst, "--version"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=20, check=True)
                return dst
            except Exception as e:
                last = e
        raise RuntimeError("cannot get cloudflared: %s" % last)

    def _read(self):
        host_re = re.compile(r'hostname\\*"\s*:\s*\\*"([A-Za-z0-9][A-Za-z0-9.-]*\.[A-Za-z]{2,})')
        quick_re = re.compile(r"https://[a-z0-9-]+\.trycloudflare\.com")
        for line in iter(self.proc.stdout.readline, ""):
            line = line.rstrip()
            if self.token:
                line = line.replace(self.token, "***")
            self.lines = (self.lines + [line])[-80:]
            m = quick_re.search(line)
            if m and not self.url:
                self.url = m.group(0)
            if "Registered tunnel connection" in line or "Connection " in line and "registered" in line:
                self.connected = True
            if self.kind == "named" and not self.url and ("ingress" in line or "configuration" in line):
                m = host_re.search(line)
                if m:
                    self.url = "https://" + m.group(1)

    def start(self):
        binp = self.ensure_bin()
        env = dict(os.environ)
        if self.kind == "named":
            env["TUNNEL_TOKEN"] = self.token               # never on the command line, never printed
            cmd = [binp, "tunnel", "--no-autoupdate", "--protocol", "http2", "run"]
        else:
            cmd = [binp, "tunnel", "--no-autoupdate", "--protocol", "http2", "--url", "http://127.0.0.1:%d" % self.port]
        self.proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, env=env)
        threading.Thread(target=self._read, name="helios-cf", daemon=True).start()

    def wait(self, timeout):
        t0 = time.time()
        while time.time() - t0 < timeout:
            if self.proc.poll() is not None:
                break
            if self.url and (self.kind == "quick" or self.connected):
                return True
            time.sleep(0.4)
        return bool(self.url)

    def stop(self):
        try:
            if self.proc and self.proc.poll() is None:
                self.proc.terminate()
        except Exception:
            pass


def probe(url, timeout=12):
    import urllib.request
    try:
        with urllib.request.urlopen(urllib.request.Request(url.rstrip("/") + "/health", headers={"User-Agent": "MineKaggle-v14"}), timeout=timeout) as r:
            return json.loads(r.read().decode()).get("app") == "minekaggle-helios"
    except Exception:
        return False


def get_token():
    name = CONFIG14["SECRET_NAME"]
    try:
        from kaggle_secrets import UserSecretsClient
        t = UserSecretsClient().get_secret(name)
        if t:
            return t.strip()
    except Exception:
        pass
    return (os.environ.get(name) or "").strip()


# ------------------------------------------------------------------------------------------------ toolchain
def have_rust():
    return bool(shutil.which("rustc") or os.path.isfile(os.path.expanduser("~/.cargo/bin/rustc")))


def install_rust():
    try:
        say("installing rustc (minimal profile) so the Aurora pack can be re-baked ...")
        r = subprocess.run("curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable", shell=True,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=400)
        os.environ["PATH"] = os.path.expanduser("~/.cargo/bin") + os.pathsep + os.environ.get("PATH", "")
        say("rustc %s" % ("ready" if have_rust() else "NOT installed (%s) -> v9 materials stay" % r.stdout[-120:].replace("\n", " ")))
    except Exception as e:
        say("rustc install skipped: %s" % e)


# ------------------------------------------------------------------------------------------------ the patch layer
def v14_patch(L13, src, P, blob):
    """exact-once anchors on the ALREADY v13-patched core; all-or-nothing for the base group; syntax-checked; never forced"""
    groups = {"base"} | ({"boost"} if CONFIG14["BOOST"] else set())
    cand, applied, skipped = L13["apply_patches"](src, {"patches": P}, {}, groups)
    need = [p["id"] for p in P if p.get("group", "base") in groups and p.get("group", "base") == "base"]
    if skipped and any(s.split(" ")[0] in need for s in skipped):
        say("v14 patches NOT applied (anchor changed: %s) -> exact v13 behaviour" % ", ".join(skipped))
        return src
    try:
        compile(cand, "mc-v14", "exec")
    except SyntaxError as e:
        say("v14 patched Python does not compile (%s) -> exact v13 behaviour" % e)
        return src
    if L13["js_syntax_ok"](cand) is False:
        say("v14 patched page script fails node --check -> exact v13 behaviour")
        return src
    say("v14 layer on the v13 core: %d patches (%s)%s" % (len(applied), ", ".join(applied), "  | skipped: " + ", ".join(skipped) if skipped else ""))
    V14["patched"] = True
    return cand


def run_v14():
    c = CONFIG14
    blob = load_blob()
    L13 = {"__name__": "mk13_cell", "__builtins__": builtins}
    os.environ["MK13_NO_RUN"] = "1"
    exec(compile(blob["cell13"], "v13_kaggle_cell.py", "exec"), L13)
    L13["CONFIG13"].update(c["V13"])
    L13["CONFIG13"]["V11"] = dict(L13["CONFIG13"].get("V11") or {}, **c["V11"])
    work = work_dir()
    say("MineKaggle v14 Helios | Python %s | %s | %d CPU | Helios %s | farm %s | tunnel %s" % (
        sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, cores(), "ON" if c["HELIOS"] else "off",
        "ON" if (c["FARM"] and not EMSCRIPTEN) else "off", c["TUNNEL"] if not EMSCRIPTEN else "n/a"))

    # ---- state shared with the page
    cfg = {"enabled": bool(c["HELIOS"]), "url": "", "strength": float(c["STRENGTH"]), "qmax": int(c["Q_MAX"])}
    farm, srv, tun, page_ref, meter = None, None, None, [None], CpuMeter()
    cap, memo = {}, {}

    # ---- hooks into the embedded v13 loader (no copy of its logic: we only wrap three of its steps)
    def hook_compile(source, name, mode, *a, **k):
        if name == "mc-v13" and c["HELIOS"] and isinstance(source, str):
            k0 = hashlib.md5(source.encode("utf-8")).hexdigest()       # the v13 loader compiles the same text twice (validation, then run)
            if k0 not in memo:
                cap["core_src"] = source
                memo[k0] = v14_patch(L13, source, blob["patches"], blob)
            source = memo[k0]
        return builtins.compile(source, name, mode, *a, **k)

    def hook_exec(code, ns=None, *a):
        if ns is not None and ns.get("__file__") == "mc":
            ns["V14_CFG"] = cfg
        return builtins.exec(code, ns, *a) if ns is not None else builtins.exec(code)

    orig_bake = L13["bake_pack"]

    def hook_bake(core_src, manifest, pm):
        try:
            cp = os.path.join(L13["CACHE_DIR"], "aurora_baked_%s.zz" % pm.get("raw_sha256", "x")[:12])
            if os.path.isfile(cp):
                z = open(cp, "rb").read()
                if sha256(zlib.decompress(z)) == pm.get("raw_sha256"):
                    say("Aurora pack from the local bake cache (raw SHA-256 == published)")
                    return z
            z = orig_bake(core_src, manifest, pm)
            if z:
                os.makedirs(L13["CACHE_DIR"], exist_ok=True)
                open(cp, "wb").write(z)
            return z
        except Exception as e:
            say("bake cache skipped: %s" % e)
            return orig_bake(core_src, manifest, pm)

    L13["compile"], L13["exec"], L13["bake_pack"] = hook_compile, hook_exec, hook_bake

    # ---- 1. Rust first (Aurora re-bake), in the background while the server side comes up
    rust_t = None
    if not EMSCRIPTEN and c["PREINSTALL_RUST"] and not L13["CONFIG13"]["OFFLINE"] and not have_rust():
        rust_t = threading.Thread(target=install_rust, daemon=True)
        rust_t.start()

    # ---- 2. server + farm + tunnel (never in the browser simulator: no sockets / processes there)
    serve = c["SERVE"] and not EMSCRIPTEN
    if serve:
        try:
            if c["FARM"] and c["HELIOS"]:
                cc = shutil.which("gcc") or shutil.which("cc")
                if cc:
                    farm = Farm(work, int(c["FARM_THREADS"]) or cores(), int(c["Q_MAX"]), int(c["RING"]), int(c["SUN_SPAN"]), int(c["CACHE_MB"]))
                else:
                    say("farm: no gcc found -> your tab computes the macro tiles itself (same kernel, quality 1)")
            srv = make_server(int(c["PORT"]), farm, page_ref, meter)
            say("local server on :%d  (/ page, /macro tiles, /stats, /health)" % int(c["PORT"]))
        except Exception as e:
            say("server not started: %s" % e)
        mode = str(c["TUNNEL"]).lower()
        if srv and mode != "off" and not L13["CONFIG13"]["OFFLINE"]:
            token = get_token() if mode in ("auto", "named") else ""
            kind = "named" if (token and mode in ("auto", "named")) else ("quick" if mode in ("auto", "quick") else "")
            if mode == "named" and not token:
                say("TUNNEL='named' but the Secret %s is empty: Add-ons -> Secrets -> add it and tick 'Attached' for this notebook" % c["SECRET_NAME"])
            if kind:
                try:
                    tun = Tunnel(work, int(c["PORT"]), token, kind)
                    tun.kind = kind
                    tun.start()
                    say("cloudflared started (%s tunnel%s) ..." % (kind, ", token from Secret %s" % c["SECRET_NAME"] if kind == "named" else ", free trycloudflare.com URL"))
                except Exception as e:
                    say("tunnel not started: %s" % e)
                    tun = None

    # ---- 3. the farm compiles beside everything else: it needs the core's terrain.c, which hook_compile captures; build lazily here from the repo core
    def build_farm():
        if not farm:
            return
        try:
            for _ in range(600):
                if cap.get("core_src") or V14.get("done"):
                    break
                time.sleep(0.2)
            core_src = cap.get("core_src")
            if not core_src:
                return
            t0 = time.time()
            so = farm.build(core_src, blob["helios_c"], shutil.which("gcc") or shutil.which("cc"))
            farm.start()
            say("FARM  helios.c + terrain.c  gcc -O3 -ffp-contract=off -> %s  | %d worker thread(s) | ladder q=%s | %.1fs" % (os.path.basename(so), farm.threads, "/".join(str(q) for q in farm.ladder), time.time() - t0))
        except Exception as e:
            say("farm disabled: %s" % e)
            farm.lib = None

    ft = None
    if farm:
        ft = threading.Thread(target=build_farm, daemon=True)
        ft.start()

    if tun:
        ok = tun.wait(30)
        pub = (c["PUBLIC_URL"] or tun.url or "").rstrip("/")
        if pub:
            cfg["url"] = pub
            say("public URL: %s" % pub)
        elif tun.proc and tun.proc.poll() is None:
            say("tunnel is up but no hostname was printed: set CONFIG14['PUBLIC_URL'] = 'https://<your hostname>'")
        else:
            say("cloudflared exited: %s" % " | ".join(tun.lines[-4:]))
    elif c["PUBLIC_URL"]:
        cfg["url"] = c["PUBLIC_URL"].rstrip("/")
    if rust_t:
        rust_t.join(300)

    # ---- 4. the whole v13 pipeline (core, v12/v13 layers, native stages), with our hooks
    ns = L13["run_v13"]()
    V14["done"] = True
    gp = ns.get("GAME_PATH")
    if gp and os.path.isfile(gp):
        page_ref[0] = gp
        try:
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v14.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s" % dst)
        except Exception:
            pass
    if ft:
        ft.join(120)

    # ---- 5. report
    if serve and srv:
        if tun and cfg["url"]:
            for i in range(6):
                if probe(cfg["url"]):
                    say("OPEN IN A FULL TAB  ->  %s   (best frame rate; the notebook window works too)" % cfg["url"])
                    break
                time.sleep(2.5)
            else:
                say("tunnel answers, but %s/health does not reach this server: in Cloudflare set the Public Hostname service to  HTTP  localhost:%d" % (cfg["url"], int(c["PORT"])))
        else:
            say("no public URL: the game runs in the notebook window; macro tiles are computed in your tab (quality 1)")
        if farm and farm.lib:
            say("FARM is ready: your tab asks %s/macro, workers refine q 1 -> %d around you and ahead of the sun; live numbers: %s/stats" % (cfg["url"] or "http://127.0.0.1:%d" % int(c["PORT"]), farm.ladder[-1], cfg["url"] or "http://127.0.0.1:%d" % int(c["PORT"])))
        if c["KEEP_ALIVE"] and (tun or farm):
            hold(c, farm, meter, cfg, tun)
    return ns


def hold(c, farm, meter, cfg, tun):
    say("serving ... (stop the cell with the Stop button to end the farm and the tunnel)")
    t_end, n = time.time() + 60.0 * float(c["HOLD_MINUTES"]), 0
    meter.sample()
    try:
        while time.time() < t_end:
            time.sleep(5)
            meter.sample()
            n += 1
            if n % 12 == 0:
                if farm and farm.lib:
                    s = farm.stat
                    say("CPU %5.1f%% | workers busy %d/%d | tiles %d (%.0f MB) | baked %d | best q%d | served %d" % (
                        meter.pct, s["busy"], farm.threads, s["tiles"], farm.size / 1048576.0, s["baked"], s["qmax_done"], s["served"]))
                else:
                    say("CPU %5.1f%% | serving" % meter.pct)
            if tun and tun.proc and tun.proc.poll() is not None:
                say("cloudflared stopped: %s" % " | ".join(tun.lines[-3:]))
                break
    except KeyboardInterrupt:
        say("interrupted")
    finally:
        if farm:
            farm.shutdown()
        if tun:
            tun.stop()
        say("stopped")


if not os.environ.get("MK14_NO_RUN"):
    NS14 = run_v14()
