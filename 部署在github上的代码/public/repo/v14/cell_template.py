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

BLOB = """__BLOB__"""   # zlib+base64 of {cell13 (v13.1 loader, verbatim), helios_js, helios_c, patches}; SHA-256 printed below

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
