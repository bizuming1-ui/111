# ---------------------------------------------------------------------------------- v15 "Meridian": embedded layer + Forge (C / Rust / JS twins) + honest resource governor
# The v14 / v15 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub for them, a truncated paste is detected, and the layers are
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED15 = """@@EMBED15@@"""
EMBED15_SHA = @@EMBED15_SHA@@
CORE_SHA_V11 = "765b129be49d4796f08fc75f9f803f8ce098d72f84b818bf98152fe82e6a1856"

_FORGE = {"bin": None, "dir": None}
_EMB = []

PROFILES = {
    "light": {"FORGE_PASSES": 96, "FORGE_SECONDS": 6, "KEEPALIVE": False},
    "max": {"FORGE_PASSES": 4000, "FORGE_SECONDS": 40, "CPU_TARGET": 1.0, "KEEPALIVE": True},
}


def apply_profile():
    p = str(CONFIG14.get("PROFILE", "balanced")).lower()
    if p in PROFILES:
        CONFIG14.update(PROFILES[p])


# ---------------------------------------------------------------------------------- resources (cgroup aware, no tricks)
def _read(p, default=None):
    try:
        return open(p).read().strip()
    except Exception:
        return default


def _cgroup_cpus():
    """CPU quota of the container in cores (cgroup v2 / v1), None = unlimited / unknown."""
    v = _read("/sys/fs/cgroup/cpu.max")
    try:
        if v:
            q, per = v.split()
            return None if q == "max" else float(q) / float(per)
        q, per = _read("/sys/fs/cgroup/cpu/cpu.cfs_quota_us"), _read("/sys/fs/cgroup/cpu/cpu.cfs_period_us")
        if q and per and int(q) > 0:
            return int(q) / float(per)
    except Exception:
        pass
    return None


def _cpu_threads():
    n = os.cpu_count() or 1
    try:
        n = len(os.sched_getaffinity(0))
    except Exception:
        pass
    q = _cgroup_cpus()
    if q:
        n = min(n, max(1, int(q + 0.5)))
    return max(1, n)


def _meminfo():
    d = {}
    for ln in (_read("/proc/meminfo", "") or "").splitlines():
        k, _, v = ln.partition(":")
        try:
            d[k] = int(v.split()[0]) * 1024
        except Exception:
            pass
    return d


def _mem_limit_used():
    mi = _meminfo()
    total = mi.get("MemTotal", 0)
    used = total - mi.get("MemAvailable", 0)
    for lim_p, use_p in (("/sys/fs/cgroup/memory.max", "/sys/fs/cgroup/memory.current"), ("/sys/fs/cgroup/memory/memory.limit_in_bytes", "/sys/fs/cgroup/memory/memory.usage_in_bytes")):
        lim, use = _read(lim_p), _read(use_p)
        try:
            if lim and lim != "max" and int(lim) < (1 << 50):
                total = min(total, int(lim)) if total else int(lim)
                if use:
                    used = int(use)
                break
        except Exception:
            pass
    return total, used


def _cpu_times():
    try:
        f = [int(x) for x in open("/proc/stat").readline().split()[1:]]
        return sum(f) - f[3] - (f[4] if len(f) > 4 else 0), sum(f)
    except Exception:
        return None


def cpu_percent(interval=1.0):
    """measured CPU utilisation of the whole machine over `interval` seconds (0..100), None when /proc is not there."""
    a = _cpu_times()
    if not a:
        return None
    time.sleep(interval)
    b = _cpu_times()
    return 100.0 * (b[0] - a[0]) / max(1, b[1] - a[1])


def resources_line():
    if EMSCRIPTEN:
        try:
            import js
            return "browser tab | %s logical cores reported by the browser | single Python thread + JS forge" % js.navigator.hardwareConcurrency
        except Exception:
            return "browser tab"
    total, used = _mem_limit_used()
    q = _cgroup_cpus()
    return "%d usable cores (quota %s) | RAM %.1f / %.1f GB in use | load %s" % (_cpu_threads(), ("%.1f" % q) if q else "none", used / 1e9, total / 1e9, "/".join("%.2f" % x for x in os.getloadavg()) if hasattr(os, "getloadavg") else "?")


def telemetry(seconds=3.0):
    """call from any cell: measured CPU % over `seconds`, RAM, and whether the Forge daemon is alive."""
    cp = cpu_percent(seconds)
    total, used = _mem_limit_used()
    st = forge_status()
    out = {"cpu_percent": cp, "ram_used_gb": used / 1e9, "ram_total_gb": total / 1e9, "cores": _cpu_threads(), "forge_daemon": st}
    print("[v15] CPU %s | RAM %.1f / %.1f GB | cores %d | forge daemon: %s" % ("%.0f%%" % cp if cp is not None else "n/a", used / 1e9, total / 1e9, out["cores"], st))
    return out


def tune_threads_env():
    if CONFIG14.get("THREADS_ENV", True) and not EMSCRIPTEN:
        n = str(_cpu_threads())
        for k in ("OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS", "OMP_NUM_THREADS", "NUMEXPR_NUM_THREADS"):
            os.environ.setdefault(k, n)


# ---------------------------------------------------------------------------------- embedded files + patches
def load_v15_files():
    """{path: bytes} of the v14 + v15 layers: the embedded copy first (hash-checked), the repo's v14/ folder as a second source for the v14 part. None = unavailable."""
    if _EMB:
        return _EMB[0]
    files = None
    try:
        blob = json.loads(zlib.decompress(base64.b64decode("".join(EMBED15.split()))).decode("utf-8"))
        cand = {k: base64.b64decode(v) for k, v in blob.items()}
        bad = [k for k, v in cand.items() if sha256(v) != EMBED15_SHA.get(k)]
        if not bad and set(cand) == set(EMBED15_SHA):
            files = cand
        else:
            say("embedded v15 payload is damaged (%s) - was the cell copied completely?" % ", ".join(bad or ["file list"]))
    except Exception as e:
        say("embedded v15 payload unreadable (%s)" % str(e)[:80])
    _EMB.append(files)
    return files


def _embedded_art16(core_src):
    files = load_v15_files()
    if files and sha256(core_src.encode("utf-8")) == CORE_SHA_V11:
        return files.get("v15/data/art16.bin")
    return None


def apply_v15(patched_src):
    """v14 patches (terrain atlas + V14 shader) and v15 patches (banner) over the v13-patched core. Returns (source, files) or None when anything does not validate."""
    files = load_v15_files()
    if not files:
        return None
    texts = {k: v for k, v in files.items() if k.endswith(".js")}
    spec = load_json(files["v14/patches.json"])
    cand, applied, skipped = apply_patches(patched_src, spec, texts)
    for s in skipped:
        say("v14 patch skipped: " + s)
    need = [p["id"] for p in spec["patches"] if not p.get("optional")]
    if [i for i in need if i not in applied]:
        say("v14 layer rejected: required anchors missing (is the base not the v13 layer?)")
        return None
    spec15 = load_json(files["v15/patches.json"])
    cand, applied15, skipped15 = apply_patches(cand, spec15, texts)
    for s in skipped15:
        say("v15 patch skipped: " + s)
    try:
        compile(cand, "mc-v15", "exec")
    except SyntaxError as e:
        say("v15 patched Python does not compile: %s" % e)
        return None
    if js_syntax_ok(cand) is False:
        say("v15 patched JavaScript failed node --check -> layer rejected")
        return None
    say("v15 Meridian layer: %d Helios patches + %d v15 patches applied (GLSL V14 variants are compiled by the page and fall back to the v13 shader if a driver refuses them)" % (len(applied), len(applied15)))
    return cand, files


# ---------------------------------------------------------------------------------- Forge (native)
def _forge_dir():
    d = os.path.join(work_dir(), ".mk14_forge")
    os.makedirs(d, exist_ok=True)
    return d


def _daemon_pid():
    try:
        pid = int(open(os.path.join(_forge_dir(), "daemon.pid")).read().strip() or 0)
        if pid > 0 and "forge" in open("/proc/%d/cmdline" % pid, "rb").read().decode("latin-1"):
            return pid
    except Exception:
        pass
    return 0


def forge_status():
    """one line about the keep-warm daemon (alive / not running + the last pass count it logged)."""
    pid = _daemon_pid()
    if not pid:
        return "not running"
    last = ""
    try:
        for ln in open(os.path.join(_forge_dir(), "daemon.log"), "rb").read()[-4000:].decode("latin-1").splitlines():
            if "pass" in ln:
                last = ln.strip()
    except Exception:
        pass
    return "pid %d alive | %s" % (pid, last or "starting")


def stop_forge(wait=6.0):
    """stop the keep-warm daemon of an earlier run (SIGTERM = it saves its state first). Safe to call any time."""
    try:
        import signal
        pid = _daemon_pid()
        try:
            os.remove(os.path.join(_forge_dir(), "daemon.pid"))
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


def _build_forge(files):
    cc = shutil.which("gcc") or shutil.which("cc")
    if not cc or EMSCRIPTEN:
        return None
    d = _forge_dir()
    src, exe = os.path.join(d, "forge15.c"), os.path.join(d, "forge15")
    open(src, "wb").write(files["v15/native/forge15.c"])
    r = None
    for flags in (["-O3", "-march=native", "-funroll-loops"], ["-O3", "-march=native"], ["-O3"], ["-O2"]):
        r = sh_run([cc] + flags + ["-pthread", "-o", exe, src], 120)
        if r.returncode == 0:
            _FORGE["bin"], _FORGE["dir"] = exe, d
            return flags
    say("forge15.c did not compile: " + (r.stdout[-200:] if r else ""))
    return None


def _fnv_of(text):
    m = re.search(r"fnv=([0-9a-f]{8})", text or "")
    return m.group(1) if m else None


def _rust_twin(files, w, pad, size, cols_path):
    """Rust twin (forge.rs, the plain un-optimised arithmetic): the optimised C must write the same bytes. Returns True / False / None (no rustc)."""
    rc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    if EMSCRIPTEN or not (rc and os.path.isfile(rc)):
        return None
    try:
        d = _forge_dir()
        open(os.path.join(d, "forge.rs"), "wb").write(files["v14/native/forge.rs"])
        r = sh_run([rc, "-O", "--edition", "2021", "forge.rs", "-o", "forge_rs"], 240, d)
        if r.returncode != 0:
            say("Rust   forge.rs did not compile -> twin check skipped")
            return None
        a = _fnv_of(sh_run([_FORGE["bin"], "selftest"], 60).stdout)
        b = _fnv_of(sh_run([os.path.join(d, "forge_rs"), "selftest"], 60).stdout)
        ok = bool(a) and a == b
        if ok and cols_path:
            kw = ["cols=" + cols_path, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % _cpu_threads(), "passes=2"]
            a = _fnv_of(sh_run([_FORGE["bin"], "bake", "minpasses=2", "seconds=0", "out=" + os.path.join(d, "twin_c.bin")] + kw, 240).stdout.split("done")[-1])
            b = _fnv_of(sh_run([os.path.join(d, "forge_rs"), "bake"] + kw, 240).stdout)
            ok = bool(a) and a == b
            say("Rust   forge.rs == forge15.c on the real %dx%d window: FNV-1a %s %s" % (size, size, a, "==" if ok else "!= " + str(b)))
        else:
            say("Rust   forge.rs selftest %s forge15.c (fnv %s)" % ("==" if ok else "!=", a))
        return ok
    except Exception as e:
        say("Rust twin check skipped: %s" % str(e)[:100])
        return None


def _forge_js(c, n, log, payload):
    """browser simulator: the JavaScript twin of Forge (forge15.mjs, bit-identical to forge15.c) bakes the atlas inside the worker."""
    cfg = CONFIG14
    try:
        import js
        from pyodide.ffi import to_js
        fn = getattr(js, "mk_forge", None)
    except Exception:
        fn = None
    if fn is None:
        log.stage("JS", "forge15.mjs  (terrain light atlas)", 0, False, "skipped: this host provides no JS forge -> V14 shader without the atlas")
        return payload
    t0 = time.time()
    w, size = int(c["w"]), n * 16
    pad = (w - size) // 2
    maxp, secs = int(cfg.get("FORGE_PASSES_WEB", 24)), float(cfg.get("FORGE_SECONDS_WEB", 10))
    log.say("v15 Forge (JavaScript twin): %dx%d light atlas | 1 thread | up to %d passes or %ss" % (size, size, maxp, secs))
    r = fn(to_js(bytes(c["cols"])), w, pad, size, 4, maxp, secs)
    atlas = bytes(r.atlas.to_py())
    z = zlib.compress(atlas, 6)
    passes = int(r.passes)
    payload.update({"b64": base64.b64encode(z).decode("ascii"), "size": size, "x0": int(c["cx0"]) * 16, "z0": int(c["cz0"]) * 16, "fnv": int(r.fnv), "passes": passes, "engine": "JS (bit-identical to C)"})
    log.stage("JS", "forge15.mjs  terrain light atlas x1 thread", (time.time() - t0) * 1000, True,
              "%dx%d | %d passes | %.2f MB -> %.0f KB | %.0f ms/pass | fnv %08x" % (size, size, passes, len(atlas) / 1048576.0, len(z) / 1024.0, float(r.passMs), int(r.fnv)))
    return payload


def make_forge15(files):
    """the callable that the v14 'py-forge' patch runs inside the core's main(): bake the terrain light atlas (native on every core, JS in the simulator), start the keep-warm daemon."""
    cfg = CONFIG14

    def forge15(c, seed, n, threads, log):
        payload = {"shader": bool(cfg.get("HELIOS", True))}
        if not (cfg.get("FORGE", True) and c):
            log.stage("C", "forge15.c  (terrain light atlas)", 0, False, "skipped: " + ("no bake window in this run -> V14 shader without the atlas" if not c else "CONFIG14['FORGE'] = False"))
            return payload
        if EMSCRIPTEN:
            return _forge_js(c, n, log, payload)
        t0 = time.time()
        stop_forge()
        flags = _build_forge(files)
        if not flags:
            log.stage("C", "forge15.c  (no C compiler)", 0, False, "V14 shader without the atlas")
            return payload
        w, size = int(c["w"]), n * 16
        pad = (w - size) // 2
        d = _FORGE["dir"]
        cols = os.path.join(d, "cols.bin")
        open(cols, "wb").write(c["cols"])
        twin = _rust_twin(files, w, pad, size, cols)
        if twin is False:
            log.stage("Rust", "forge.rs vs forge15.c", (time.time() - t0) * 1000, False, "MISMATCH -> atlas not used")
            return payload
        threads = max(1, int(cfg.get("FORGE_THREADS") or 0) or min(threads, _cpu_threads()))
        state = os.path.join(d, "state_%dx%d_%08x.bin" % (size, size, zlib.crc32(c["cols"][:1 << 20]) & 0xFFFFFFFF))
        out = os.path.join(d, "atlas.bin")
        cmd = [_FORGE["bin"], "bake", "cols=" + cols, "out=" + out, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads,
               "passes=%d" % int(cfg.get("FORGE_PASSES", 480)), "minpasses=8", "seconds=%s" % cfg.get("FORGE_SECONDS", 15), "state=" + state]
        log.say("v15 Forge: %dx%d light atlas | %d threads | up to %d Monte-Carlo passes or %ss (the CPU is the limit) | %s" % (size, size, threads, int(cfg.get("FORGE_PASSES", 480)), cfg.get("FORGE_SECONDS", 15), " ".join(flags)))
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
        last = ""
        for ln in p.stdout:
            last = ln.strip() or last
            if ("pass" in ln and (" 1 " in ln or "pass 8 " in ln or int((re.search(r"pass (\d+)", ln) or [0, 0])[1]) % 64 == 0)) or "done" in ln:
                log.say("  " + ln.strip())
        if p.wait() != 0 or not os.path.isfile(out):
            log.stage("C", "forge15.c", (time.time() - t0) * 1000, False, "bake failed: " + last[:120])
            return payload
        fnv = int(_fnv_of(last) or "0", 16)
        raw = open(out, "rb").read()
        z = zlib.compress(raw, 9)
        passes = int((re.search(r"passes=(\d+)", last) or [0, 0])[1])
        payload.update({"b64": base64.b64encode(z).decode("ascii"), "size": size, "x0": int(c["cx0"]) * 16, "z0": int(c["cz0"]) * 16, "fnv": fnv, "passes": passes,
                        "engine": "C + Rust" if twin else "C"})
        log.stage("C", "forge15.c  terrain light atlas x%d threads" % threads, (time.time() - t0) * 1000, True,
                  "%dx%d | %d passes | %.2f MB -> %.0f KB | C%s | %s" % (size, size, passes, len(raw) / 1048576.0, len(z) / 1024.0, " == Rust (bit-identical)" if twin else "", "fnv %08x" % fnv))
        if cfg.get("KEEPALIVE", True):
            try:
                lf = open(os.path.join(d, "daemon.log"), "ab")
                nice = int(cfg.get("KEEPALIVE_NICE", 10))
                nice_bin = shutil.which("nice")
                dm = subprocess.Popen(([nice_bin, "-n", str(nice)] if nice_bin else []) + [_FORGE["bin"], "daemon", "cols=" + cols, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads, "state=" + state,
                                       "target=%s" % cfg.get("CPU_TARGET", 0.95), "seconds=%d" % int(float(cfg.get("KEEPALIVE_HOURS", 11)) * 3600)],
                                      stdout=lf, stderr=subprocess.STDOUT, start_new_session=True)   # `nice` execs the daemon (same pid); no preexec_fn: it is unsafe next to the core's worker threads
                open(os.path.join(d, "daemon.pid"), "w").write(str(dm.pid))
                log.say("v15 keep-warm: Forge daemon pid %d refines the light atlas on %d threads at ~%d%% CPU (nice %d, state saved every 20 s, resumed by the next Run). Status: forge_status() | telemetry() | stop_forge()" %
                        (dm.pid, threads, int(float(cfg.get("CPU_TARGET", 0.95)) * 100), nice))
            except Exception as e:
                log.say("keep-warm daemon not started: %s" % str(e)[:100])
        return payload
    return forge15


