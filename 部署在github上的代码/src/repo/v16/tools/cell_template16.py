# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E  v16 "Vanguard" - ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger. The v11 core (file `mc`) and the v12 / v13 / v14 / v15 layers are NOT modified: same world, saves, controls, multiplayer, recipes, shaders.
#  This cell embeds the complete v15 "Meridian" cell (SHA-256 checked) and adds one more layer on top of it. The ladder is v16 -> v15 -> v14 -> v13 -> v12 -> plain v11:
#  every patch is an exact-once anchor, and a layer that does not validate is dropped, never forced.
#
#  WHAT v16 CHANGES
#   * Hold Q          first press = v11 (one item). Keep holding: after 0.28 s the rate ramps 8 -> 40 items / s (bursts merge into ONE drop entity). Ctrl+Q = the whole stack.
#                     v11 threw every key-repeat away (`if (e.repeat ...) return`), so holding Q never did anything.
#   * Pickup          grab radius 0.95 -> 1.75 blocks, magnet 1.6 -> 7.5 blocks, eased pull up to 34 blocks / s (v11: 18 b/s^2 below 1.6 blocks), fresh-drop delay 0.5 s -> 0.12 s.
#                     The magnet only pulls what fits in your inventory, and never pulls what you just threw until you walk away from the spot.
#   * Entity budget   identical drops lying together merge (v11 silently deleted the OLDEST drop above 250 -> items vanished); only the nearest 140 drops are drawn.
#   * Picture         the "高 / High" preset gets head-room: 1.75x supersampling ceiling, 3072 shadow map, 16x anisotropy, stronger bevel. The frame governor still sheds
#                     resolution -> POM -> rays -> bloom first, so a weaker GPU is never worse off. (Set CONFIG16["QUALITY"] = False for the exact v15 look.)
#   * Throughput      after the game is shown, `pulse16` (C, pthreads, AVX/FMA auto-vectorised) fills the IDLE capacity of every core (SCHED_IDLE + nice 19: your notebook, the
#                     game build and the Forge daemon always win) up to CPU_TARGET, and keeps a resident working set (STREAM-triad, really touched memory) of RAM_FRACTION of
#                     the container RAM, shrinking at once when memory gets tight. Without gcc it falls back to NumPy / BLAS. It is load, not game output - and it is OFF with
#                     PROFILE = "light" or CONFIG16["ENGINE"] = False. Control: telemetry16() | pulse_status() | stop_pulse().
#                     (Kaggle's rules apply to how you use your own session; this never touches anybody else's machine.)
#
#  Switches: CONFIG16["PROFILE"] light | balanced | max  -  ["PICKUP"]/["QUALITY"]/["ENGINE"] = False  -  ["GAME"] = {"magnet": 9, "grab": 2.0, "qMax": 60, ...}
#            ["V15"] = {...} is forwarded to the v15 loader's CONFIG14 (REPO, REF, FORGE_SECONDS, ...), ["V11"] = {"SEED": 12345, "ROOM": "friends", ...}.
#  Languages: Python (loader + governor) | C (pulse16.c, forge15.c, terrain) | Rust (forge audit, Aurora pack) | JavaScript / GLSL (page) | TypeScript (simulator) | NumPy / BLAS (fallback load).
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, subprocess, builtins

CONFIG16 = {
    "PROFILE": "max",        # "light" (no background load) | "balanced" (85 % CPU, 30 % RAM) | "max" (97 % CPU, 60 % RAM)
    "PICKUP": True,          # hold-Q drop + big/fast pickup + drop merging (False = exactly the v15 gameplay)
    "QUALITY": True,         # picture-quality head-room for the High preset (False = exact v15 look)
    "ENGINE": True,          # background throughput engine (pulse16). PROFILE "light" turns it off too
    "CPU_TARGET": None,      # 0..1 machine utilisation to hold; None = from the profile
    "RAM_FRACTION": None,    # share of the container RAM kept as resident working set; None = from the profile
    "RAM_MAX_GB": 24.0,      # hard cap of that working set
    "RAM_FLOOR_GB": 3.0,     # it shrinks at once when less than this is free (no OOM)
    "HOURS": 11,             # the engine stops by itself after this long (Kaggle sessions end at 12 h)
    "GAME": {},              # page tuning, e.g. {"magnet": 9, "grab": 2.0, "pullMax": 40, "qMax": 60, "drawMax": 200}
    "V15": {},               # overrides for the v15 loader (its CONFIG14)
    "V11": {},               # overrides for the v11 core CONFIG
    "TELEMETRY": True,
}
PROFILES16 = {
    "light": {"ENGINE": False},
    "balanced": {"CPU_TARGET": 0.85, "RAM_FRACTION": 0.30},
    "max": {"CPU_TARGET": 0.97, "RAM_FRACTION": 0.60},
}

EMBED16_V15 = """
@@V15@@
"""
EMBED16 = """
@@FILES@@
"""
V15_SHA = "@@V15_SHA@@"
EMBED16_SHA = @@FILES_SHA@@

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
_NS15 = [None]
_FILES = []
_PATCHED = {}


def say(msg):
    print("[v16 %6.2fs] %s" % (time.time() - _T0, msg))
    sys.stdout.flush()


def _sha(b):
    return hashlib.sha256(b).hexdigest()


def _unpack(text):
    return zlib.decompress(base64.b64decode("".join(text.split())))


def v16_files():
    """{path: bytes} of the v16 layer (patches.json, mk16.js, pulse16.c); hash-checked. None = damaged."""
    if _FILES:
        return _FILES[0]
    files = None
    try:
        blob = json.loads(_unpack(EMBED16).decode("utf-8"))
        cand = {k: base64.b64decode(v) for k, v in blob.items()}
        bad = [k for k, v in cand.items() if _sha(v) != EMBED16_SHA.get(k)]
        if not bad and set(cand) == set(EMBED16_SHA):
            files = cand
        else:
            say("embedded v16 payload is damaged (%s) - was the cell copied completely?" % ", ".join(bad or ["file list"]))
    except Exception as e:
        say("embedded v16 payload unreadable (%s)" % str(e)[:90])
    _FILES.append(files)
    return files


def v15_source():
    raw = _unpack(EMBED16_V15)
    if _sha(raw) != V15_SHA:
        raise IOError("the embedded v15 cell is damaged: the cell was not copied completely (it must end with the line  NS16 = run_v16()).")
    return raw.decode("utf-8")


# ---------------------------------------------------------------------------------- the v16 patch layer (over the v15-patched core)
def patch_core(ns15, src):
    key = (len(src), hash(src))
    if key in _PATCHED:
        return _PATCHED[key]
    out = src
    try:
        files = v16_files()
        if not files:
            raise ValueError("payload unavailable")
        game = dict(CONFIG16.get("GAME") or {})
        if not CONFIG16.get("PICKUP", True):
            game["on"] = False
        js = files["v16/js/mk16.js"].decode("utf-8").replace("/*__MK16_CFG__*/{}", json.dumps(game))
        spec = json.loads(files["v16/patches.json"].decode("utf-8"))
        groups = ["base"] + (["quality"] if CONFIG16.get("QUALITY", True) else [])
        cand, applied, skipped = ns15["apply_patches"](src, spec, {"v16/js/mk16.js": js.encode("utf-8")}, groups)
        for s in skipped:
            say("v16 patch skipped: " + s)
        need = [p["id"] for p in spec["patches"] if not p.get("optional") and p.get("group", "base") in groups]
        miss = [i for i in need if i not in applied]
        if miss:
            raise ValueError("required anchors missing: %s (is the base not the v15 layer?)" % ", ".join(miss))
        builtins.compile(cand, "mc-v16", "exec")
        if ns15["js_syntax_ok"](cand) is False:
            raise ValueError("patched JavaScript failed node --check")
        say("v16 Vanguard layer: %d patches applied (hold-Q drop %s | pickup %s blocks | quality head-room %s)" % (
            len(applied), "on" if game.get("on", True) else "OFF", game.get("magnet", 7.5) if game.get("on", True) else "v11",
            "on" if CONFIG16.get("QUALITY", True) and "v16-quality-high" in applied else "off"))
        out = cand
    except Exception as e:
        say("v16 layer rejected (%s) -> the v15 game runs unchanged" % str(e)[:220])
    _PATCHED[key] = out
    return out


# ---------------------------------------------------------------------------------- throughput engine (C governor / NumPy fallback)
def _work_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def _edir():
    d = os.path.join(_work_dir(), ".mk16")
    os.makedirs(d, exist_ok=True)
    return d


def _pulse_pid():
    try:
        pid = int(open(os.path.join(_edir(), "pulse.pid")).read().strip() or 0)
        cmd = open("/proc/%d/cmdline" % pid, "rb").read().decode("latin-1")
        if pid > 0 and ("pulse16" in cmd or "mk16-numpy" in cmd):
            return pid
    except Exception:
        pass
    return 0


def pulse_status():
    """one line about the throughput engine (alive / not running + its last log line)."""
    pid = _pulse_pid()
    if not pid:
        return "not running"
    last = ""
    try:
        for ln in open(os.path.join(_edir(), "pulse.log"), "rb").read()[-3000:].decode("latin-1").splitlines():
            if ln.startswith("pulse:") or ln.startswith("numpy-pulse:"):
                last = ln.strip()
    except Exception:
        pass
    return "pid %d alive | %s" % (pid, last or "starting")


def stop_pulse(wait=5.0):
    """stop the throughput engine of an earlier run (SIGTERM = clean exit). Safe to call any time."""
    try:
        import signal
        pid = _pulse_pid()
        try:
            os.remove(os.path.join(_edir(), "pulse.pid"))
        except Exception:
            pass
        if not pid:
            return False
        os.kill(pid, signal.SIGTERM)
        t0 = time.time()
        while time.time() - t0 < wait and os.path.exists("/proc/%d" % pid):
            time.sleep(0.1)
        return True
    except Exception:
        return False


PULSE_PY = r'''
# mk16-numpy: fallback when no C compiler exists. NumPy / BLAS GEMM at duty cycle + resident NumPy buffers, same governor logic as pulse16.c
import os, sys, time, signal
try:
    os.nice(19)
except Exception:
    pass
import numpy as np
cores, target, mem_mb, floor_mb, hours = int(sys.argv[1]), float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5])
stop = [0]
signal.signal(signal.SIGTERM, lambda *a: stop.__setitem__(0, 1))
def avail():
    for ln in open("/proc/meminfo"):
        if ln.startswith("MemAvailable:"):
            return int(ln.split()[1]) / 1024.0
    return 1e9
def cpu():
    v = list(map(int, open("/proc/stat").readline().split()[1:9]))
    return sum(v) - v[3] - v[4], sum(v)
a = np.random.rand(768, 768).astype("float32"); b = np.random.rand(768, 768).astype("float32")
held, duty, (pb, pt), t_end, t_log, flop = [], 0.9, cpu(), time.time() + hours * 3600, time.time(), 0.0
print("numpy-pulse: start | BLAS threads %s | target %.0f%% | resident up to %.0f MB" % (os.environ.get("OPENBLAS_NUM_THREADS", "?"), target * 100, mem_mb)); sys.stdout.flush()
u = 0.0
while not stop[0] and time.time() < t_end:
    t0 = time.time()
    while time.time() - t0 < 0.5 * duty and not stop[0]:
        c = a @ b; a = c / (float(np.abs(c).max()) + 1.0); flop += 2 * 768 ** 3
    time.sleep(max(0.0, 0.5 * (1 - duty)))
    busy, tot = cpu(); u = (busy - pb) / max(1, tot - pt); pb, pt = busy, tot
    duty = min(1.0, max(0.02, duty + 0.6 * (target - u)))
    av = avail()
    if av < floor_mb and held:
        del held[:max(1, len(held) // 8)]
    elif av > floor_mb + 600 and (len(held) + 1) * 256 <= mem_mb:
        held.append(np.ones(32 * 1024 * 1024, dtype=np.float64))
    for h in held[:4]:
        h[::4096] += 1.0
    if time.time() - t_log >= 10:
        print("numpy-pulse: util %3.0f%% (target %.0f%%) duty %3.0f%% | resident %.2f GB | free %.1f GB | %.1f GFLOP/s" % (u * 100, target * 100, duty * 100, len(held) * 0.25, av / 1024.0, flop / (time.time() - t_log) * 1e-9)); sys.stdout.flush()
        t_log, flop = time.time(), 0.0
'''


def start_engine(ns15):
    """after the game is shown: C governor on every core (idle capacity only) + resident working set. Returns a one-line description or None."""
    c = CONFIG16
    if EMSCRIPTEN:
        say("engine: not available inside a browser tab (no processes / threads in WebAssembly) - the simulator panel shows the tab's own meters")
        return None
    if not c.get("ENGINE", True):
        say("engine: off (PROFILE %s / ENGINE False)" % c.get("PROFILE"))
        return None
    try:
        cores = ns15["_cpu_threads"]()
        total, used = ns15["_mem_limit_used"]()
        tgt = float(c["CPU_TARGET"])
        frac = float(c["RAM_FRACTION"])
        floor = float(c["RAM_FLOOR_GB"]) * 1024.0
        free_mb = (total - used) / 1048576.0
        want = max(0.0, min(frac * total / 1048576.0, float(c["RAM_MAX_GB"]) * 1024.0, free_mb - floor))
        stop_pulse()
        d = _edir()
        files = v16_files()
        logf = open(os.path.join(d, "pulse.log"), "ab")
        nice = shutil.which("nice")
        hours = float(c.get("HOURS", 11))
        env = dict(os.environ)
        for k in ("OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS", "OMP_NUM_THREADS"):
            env[k] = str(cores)
        cmd, how = None, ""
        gcc = shutil.which("gcc") or shutil.which("cc")
        if gcc and files:
            src, exe = os.path.join(d, "pulse16.c"), os.path.join(d, "pulse16")
            open(src, "wb").write(files["v16/native/pulse16.c"])
            ok = False
            for flags in (["-O3", "-march=native"], ["-O3"]):
                r = subprocess.run([gcc] + flags + ["-pthread", "-o", exe, src, "-lm"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=120)
                if r.returncode == 0 and subprocess.run([exe, "selftest"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30).returncode == 0:
                    ok = True
                    break
            if ok:
                cmd = [exe, "threads=%d" % cores, "target=%.3f" % tgt, "mem_mb=%d" % want, "floor_mb=%d" % floor, "seconds=%d" % int(hours * 3600)]
                how = "C pulse16 (-O3 -march=native, SCHED_IDLE)"
        if cmd is None:
            try:
                __import__("numpy")
                cmd = [sys.executable, "-c", PULSE_PY, str(cores), str(tgt), str(int(want)), str(int(floor)), str(hours)]
                how = "NumPy / BLAS fallback (no usable gcc)"
            except Exception:
                say("engine: neither gcc nor numpy available -> no background load")
                return None
        p = subprocess.Popen(([nice, "-n", "19"] if nice else []) + cmd, stdout=logf, stderr=subprocess.STDOUT, start_new_session=True, env=env)
        open(os.path.join(d, "pulse.pid"), "w").write(str(p.pid))
        msg = "engine: %s | pid %d | %d cores at ~%d%% machine CPU (idle capacity only) | resident working set up to %.1f GB of %.1f GB (shrinks below %.1f GB free)" % (
            how, p.pid, cores, int(tgt * 100), want / 1024.0, total / 1073741824.0, floor / 1024.0)
        say(msg + " | telemetry16() | pulse_status() | stop_pulse()")
        return msg
    except Exception as e:
        say("engine not started: %s" % str(e)[:160])
        return None


def telemetry16(seconds=3.0):
    """measured CPU % over `seconds`, RAM, Forge daemon and the throughput engine."""
    ns15 = _NS15[0]
    out = {}
    if ns15 is not None and not EMSCRIPTEN:
        out = ns15["telemetry"](seconds)
    print("[v16] throughput engine: %s" % pulse_status())
    return out


# ---------------------------------------------------------------------------------- run
def run_v16():
    c = CONFIG16
    try:                                                    # optional JSON override from the environment (tests, simulator): {"PROFILE": "light", "V15": {...}}
        ov = json.loads(os.environ.get("MK16_CONFIG") or "{}")
        for k, v in ov.items():
            c[k] = dict(c.get(k) or {}, **v) if isinstance(v, dict) and isinstance(c.get(k), dict) else v
    except Exception as e:
        say("MK16_CONFIG ignored: %s" % e)
    prof = str(c.get("PROFILE", "max")).lower()
    if prof not in PROFILES16:
        prof = "balanced"
    for k, v in PROFILES16[prof].items():
        if c.get(k) is None or k == "ENGINE" and v is False:
            c[k] = v
    for k, v in PROFILES16["balanced"].items():
        if c.get(k) is None:
            c[k] = v
    say("MineKaggle v16 Vanguard loader | Python %s | %s | profile %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, prof))
    src15 = v15_source()
    os.environ["MK15_NO_RUN"] = "1"
    ns15 = {"__name__": "mk15_loader", "__file__": "kaggle_cell_v15.py"}
    exec(builtins.compile(src15, "kaggle_cell_v15", "exec"), ns15)
    os.environ.pop("MK15_NO_RUN", None)
    _NS15[0] = ns15
    c14 = ns15["CONFIG14"]
    c14["PROFILE"] = prof
    c14.update(c.get("V15") or {})
    if c.get("V11"):
        c14["V11"] = dict(c14.get("V11") or {}, **c["V11"])

    def _compile(source, filename, mode, *a, **k):          # the v15 loader compiles the finished core under the name "mc-v15": that is where v16 lays its patches
        if filename == "mc-v15" and mode == "exec" and isinstance(source, str) and "GAME_TEMPLATE" in source:
            source = patch_core(ns15, source)
        return builtins.compile(source, filename, mode, *a, **k)
    ns15["compile"] = _compile
    ns = ns15["run_v15"]()
    start_engine(ns15)
    if c.get("TELEMETRY", True) and not EMSCRIPTEN:
        say("resources: " + ns15["resources_line"]())
    say("done in %.1fs" % (time.time() - _T0))
    return ns


NS16 = run_v16()
