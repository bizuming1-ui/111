# ---------------------------------------------------------------------------------- v15 "Helios II": embedded layers v14 + v15, Forge II (C / Rust / JS, all cores), resource governor
# The v14 and v15 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub, a truncated paste is detected, and both layers are
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED15 = """@@EMBED15@@"""
EMBED15_SHA = @@EMBED15_SHA@@

_FORGE = {"bin": None, "dir": None, "hot": None}


def load_v15_files():
    """{path: bytes} of the v14 + v15 layers: the embedded copy first (hash-checked), the repo's v15/ folder as a second source. None = unavailable."""
    try:
        blob = json.loads(zlib.decompress(base64.b64decode("".join(EMBED15.split()))).decode("utf-8"))
        files = {k: base64.b64decode(v) for k, v in blob.items()}
        bad = [k for k, v in files.items() if sha256(v) != EMBED15_SHA.get(k)]
        if not bad and set(files) == set(EMBED15_SHA):
            return files
        say("embedded v15 payload is damaged (%s) - was the cell copied completely? -> trying the repo copy" % ", ".join(bad or ["file list"]))
    except Exception as e:
        say("embedded v15 payload unreadable (%s) -> trying the repo copy" % str(e)[:80])
    try:
        mf = load_json(fetch("v15/manifest.json"))
        out = {}
        for k, m in mf["files"].items():
            out[k] = fetch(k, m["sha256"], m.get("size"))
        return out
    except Exception as e:
        say("v15 layer unavailable: %s" % str(e)[:120])
        return None


def _apply_checked(src, spec, files, tag):
    """one patch spec over `src`: every non-optional anchor must apply, Python must compile, the page JS must pass node --check. Returns the new source or None."""
    cand, applied, skipped = apply_patches(src, spec, {k: v for k, v in files.items() if k.endswith(".js")})
    for s in skipped:
        say("%s patch skipped: %s" % (tag, s))
    need = [p["id"] for p in spec["patches"] if not p.get("optional")]
    if [i for i in need if i not in applied]:
        say("%s layer rejected: required anchors missing" % tag)
        return None
    try:
        compile(cand, "mc-" + tag, "exec")
    except SyntaxError as e:
        say("%s patched Python does not compile: %s" % (tag, e))
        return None
    if js_syntax_ok(cand) is False:
        say("%s patched JavaScript failed node --check -> layer rejected" % tag)
        return None
    say("%s layer: %d patches applied" % (tag, len(applied)))
    return cand


def apply_v15(patched_src):
    """v14 patches, then v15 patches, over the (v13 / v12 / plain) patched core. Returns (source, files, v15_ok) or None when the v14 base does not validate."""
    files = load_v15_files()
    if not files:
        return None
    c14 = _apply_checked(patched_src, load_json(files["v14/patches.json"]), files, "v14")
    if c14 is None:
        return None
    if not CONFIG15.get("V15", True):
        return c14, files, False
    c15 = _apply_checked(c14, load_json(files["v15/patches.json"]), files, "v15")
    return (c15, files, True) if c15 is not None else (c14, files, False)


# ---------------------------------------------------------------------------------- resource governor
def _rd(p, default=""):
    try:
        with open(p) as f:
            return f.read().strip()
    except Exception:
        return default


def _cpu_threads():
    n = os.cpu_count() or 1
    try:
        n = len(os.sched_getaffinity(0))
    except Exception:
        pass
    return n


def resources():
    """what this notebook REALLY has: affinity, cgroup CPU quota (v2 / v1), RAM (MemTotal / MemAvailable, cgroup limit). Never raises."""
    thr, quota = _cpu_threads(), None
    cm = _rd("/sys/fs/cgroup/cpu.max").split()
    if len(cm) == 2 and cm[0] != "max":
        try:
            quota = float(cm[0]) / float(cm[1])
        except Exception:
            pass
    else:
        q, p = _rd("/sys/fs/cgroup/cpu/cpu.cfs_quota_us"), _rd("/sys/fs/cgroup/cpu/cpu.cfs_period_us")
        try:
            if q and int(q) > 0 and int(p) > 0:
                quota = float(q) / float(p)
        except Exception:
            pass
    if quota:
        thr = max(1, min(thr, int(quota + 0.5)))
    tot = av = 0
    for ln in _rd("/proc/meminfo").splitlines():
        if ln.startswith("MemTotal:"):
            tot = int(ln.split()[1]) * 1024
        elif ln.startswith("MemAvailable:"):
            av = int(ln.split()[1]) * 1024
    lim = _rd("/sys/fs/cgroup/memory.max") or _rd("/sys/fs/cgroup/memory/memory.limit_in_bytes")
    cur = _rd("/sys/fs/cgroup/memory.current") or _rd("/sys/fs/cgroup/memory/memory.usage_in_bytes")
    try:
        if lim and lim != "max" and 0 < int(lim) < (tot or 1 << 62):
            tot = int(lim)
            av = min(av or tot, max(0, tot - int(cur or 0)))
    except Exception:
        pass
    return {"threads": thr, "quota": quota, "ram_total": tot, "ram_avail": av}


def plan_window(res):
    """AUTO_WINDOW: the pre-baked window (chunks per side) the hardware can carry. 32 = the v11 default. Costs ~(n/32)^2 of bake time + RAM (a few hundred MB at 48)."""
    thr, av = res["threads"], res["ram_avail"] or 0
    if thr >= 8 and av >= 16 << 30:
        return 48
    if thr >= 4 and av >= 8 << 30:
        return 40
    return 32


def stop_forge(wait=6.0):
    """stop the keep-warm daemon of an earlier run (SIGTERM = it saves its state first). Safe to call any time."""
    try:
        import signal
        pf = os.path.join(_forge_dir(), "daemon.pid")
        if not os.path.isfile(pf):
            return False
        pid = int(open(pf).read().strip() or 0)
        os.remove(pf)
        if pid <= 0 or "forge" not in open("/proc/%d/cmdline" % pid, "rb").read().decode("latin-1"):
            return False
        os.kill(pid, signal.SIGTERM)
        t0 = time.time()
        while time.time() - t0 < wait and os.path.exists("/proc/%d" % pid):
            time.sleep(0.1)
        return True
    except Exception:
        return False


def _forge_dir():
    d = os.path.join(work_dir(), ".mk15_forge")
    os.makedirs(d, exist_ok=True)
    return d


def _hot_dir(res, need_bytes):
    """RAM-resident scratch (/dev/shm) for the column map / state / atlas when it is writable and has room; else the disk folder."""
    d = _forge_dir()
    if CONFIG15.get("SHM", True) and not EMSCRIPTEN:
        try:
            sh = "/dev/shm"
            if os.path.isdir(sh) and os.access(sh, os.W_OK):
                st = os.statvfs(sh)
                if st.f_bavail * st.f_frsize > need_bytes * 4 and (res["ram_avail"] or 1 << 40) > (1 << 30):
                    h = os.path.join(sh, ".mk15_forge")
                    os.makedirs(h, exist_ok=True)
                    return h
        except Exception:
            pass
    return d


def _build_forge(files):
    cc = shutil.which("gcc") or shutil.which("cc")
    if not cc or EMSCRIPTEN:
        return None
    d = _forge_dir()
    src, exe = os.path.join(d, "forge15.c"), os.path.join(d, "forge15")
    open(src, "wb").write(files["v15/native/forge15.c"])
    for flags in (["-O3", "-march=native"], ["-O3"], ["-O2"]):
        r = sh_run([cc] + flags + ["-pthread", "-o", exe, src], 120)
        if r.returncode == 0:
            _FORGE["bin"], _FORGE["dir"] = exe, d
            return flags
    say("forge15.c did not compile: " + r.stdout[-200:])
    return None


def _fnv_of(text):
    m = re.search(r"fnv=([0-9a-f]{8})", text or "")
    return m.group(1) if m else None


def _twin_check(files, w, pad, size, cols_path, out):
    """forge15.c == forge15.rs == forge15.js, byte for byte (FNV-1a), on the built-in fixture AND the real window (2 passes).  Runs in a thread beside the real bake.
    out = {"rust": True / False / None, "js": ...}  (None = tool missing: not an objection)."""
    d = _FORGE["dir"]
    cbin = _FORGE["bin"]
    kw = ["cols=" + cols_path, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=1", "passes=2"]
    try:
        ref_self = _fnv_of(sh_run([cbin, "selftest"], 60).stdout)
        ref_real = _fnv_of(sh_run([cbin, "bake", "minpasses=2", "seconds=0", "out=" + os.path.join(d, "twin_c.bin")] + kw, 240).stdout.split("done")[-1])
    except Exception as e:
        out["rust"] = out["js"] = None
        say("twin check skipped: %s" % str(e)[:100])
        return
    rc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    out["rust"] = None
    if rc and os.path.isfile(rc):
        try:
            open(os.path.join(d, "forge15.rs"), "wb").write(files["v15/native/forge15.rs"])
            r = sh_run([rc, "-O", "--edition", "2021", "forge15.rs", "-o", "forge15_rs"], 240, d)
            if r.returncode == 0:
                b1 = _fnv_of(sh_run([os.path.join(d, "forge15_rs"), "selftest"], 60).stdout)
                b2 = _fnv_of(sh_run([os.path.join(d, "forge15_rs"), "bake"] + kw, 240).stdout)
                out["rust"] = bool(ref_self) and b1 == ref_self and bool(ref_real) and b2 == ref_real
            else:
                say("Rust   forge15.rs did not compile -> twin check skipped")
        except Exception as e:
            say("Rust twin check skipped: %s" % str(e)[:100])
    node = shutil.which("node")
    out["js"] = None
    if node:
        try:
            open(os.path.join(d, "forge15.js"), "wb").write(files["v15/js/forge15.js"])
            drv = ("const F=require('./forge15.js'),fs=require('fs');const o=[];o.push('fnv='+F.selftest());"
                   "const c=fs.readFileSync(%r);const img=F.bake(c,%d,%d,%d,2);o.push('fnv='+F.fnv1a(img).toString(16).padStart(8,'0'));console.log(o.join('|'));") % (cols_path, w, pad, size)
            r = sh_run([node, "-e", drv], 300, d)
            m = re.findall(r"fnv=([0-9a-f]{8})", r.stdout)
            out["js"] = len(m) == 2 and m[0] == ref_self and m[1] == ref_real
        except Exception as e:
            say("JS twin check skipped: %s" % str(e)[:100])
    out["fnv"] = (ref_self, ref_real)


def make_forge15(files):
    """the callable that the v14 'py-forge' hook runs inside the core's main(): bake the terrain light atlas on every core, start the keep-warm daemon."""
    cfg = CONFIG15

    def forge15(c, seed, n, threads, log):
        payload = {"shader": bool(cfg.get("HELIOS", True))}
        if not (cfg.get("FORGE", True) and c) or EMSCRIPTEN:
            log.stage("C", "forge15.c  (terrain light atlas)", 0, False, "skipped: " + ("no native bake in this runtime (a browser tab has no gcc) -> V14/V15 shader without the atlas" if not c else "CONFIG15['FORGE'] = False"))
            return payload
        t0 = time.time()
        stop_forge()
        res = resources()
        flags = _build_forge(files)
        if not flags:
            log.stage("C", "forge15.c  (no C compiler)", 0, False, "shader without the atlas")
            return payload
        w, size = int(c["w"]), n * 16
        pad = (w - size) // 2
        d = _FORGE["dir"]
        hot = _hot_dir(res, len(c["cols"]))
        _FORGE["hot"] = hot
        cols = os.path.join(hot, "cols.bin")
        open(cols, "wb").write(c["cols"])
        threads = max(1, int(cfg.get("FORGE_THREADS") or 0) or min(res["threads"], max(1, threads)) or threads)
        tw = {}
        th = threading.Thread(target=_twin_check, args=(files, w, pad, size, cols, tw), daemon=True)
        th.start()                                  # the Rust compile + JS twin run beside the bake: no extra wall-clock
        state = os.path.join(hot, "state_%dx%d_%08x.bin" % (size, size, zlib.crc32(c["cols"][:1 << 20]) & 0xFFFFFFFF))
        out = os.path.join(hot, "atlas.bin")
        passes_max = int(cfg.get("FORGE_PASSES", 256))
        cmd = [_FORGE["bin"], "bake", "cols=" + cols, "out=" + out, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads,
               "passes=%d" % passes_max, "minpasses=8", "seconds=%s" % cfg.get("FORGE_SECONDS", 12), "state=" + state]
        log.say("v15 Forge II: %dx%d light atlas | %d threads (quota %s) | RAM %.1f GB, %.1f GB free | hot state in %s | up to %d passes or %ss (the CPU is the limit)" %
                (size, size, threads, ("%.1f cores" % res["quota"]) if res["quota"] else "none", res["ram_total"] / 2.0 ** 30, res["ram_avail"] / 2.0 ** 30, "RAM (/dev/shm)" if hot != d else "disk", passes_max, cfg.get("FORGE_SECONDS", 12)))
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
        last = ""
        for ln in p.stdout:
            last = ln.strip() or last
            if "pass" in ln or "done" in ln or "forge:" in ln:
                log.say("  " + ln.strip())
        if p.wait() != 0 or not os.path.isfile(out):
            log.stage("C", "forge15.c", (time.time() - t0) * 1000, False, "bake failed: " + last[:120])
            return payload
        th.join(300)
        if tw.get("rust") is False or tw.get("js") is False:
            log.stage("Rust", "forge15.rs / .js vs forge15.c", (time.time() - t0) * 1000, False, "MISMATCH (rust=%s js=%s) -> atlas not used" % (tw.get("rust"), tw.get("js")))
            return payload
        langs = "C" + (" == Rust" if tw.get("rust") else "") + (" == JS" if tw.get("js") else "")
        fnv = int(_fnv_of(last) or "0", 16)
        raw = open(out, "rb").read()
        z = zlib.compress(raw, 9)
        passes = int((re.search(r"passes=(\d+)", last) or [0, 0])[1])
        payload.update({"b64": base64.b64encode(z).decode("ascii"), "size": size, "x0": int(c["cx0"]) * 16, "z0": int(c["cz0"]) * 16, "fnv": fnv, "passes": passes,
                        "engine": langs + (" (逐字节一致)" if len(langs) > 1 else ""), "wide": True})
        log.stage("C", "forge15.c  terrain light atlas x%d threads" % threads, (time.time() - t0) * 1000, True,
                  "%dx%d | %d passes | %.2f MB -> %.0f KB | %s%s | fnv %08x" % (size, size, passes, len(raw) / 1048576.0, len(z) / 1024.0, langs, " (bit-identical)" if len(langs) > 1 else "", fnv))
        if cfg.get("KEEPALIVE", True):
            try:
                lf = open(os.path.join(d, "daemon.log"), "ab")
                nice = int(cfg.get("KEEPALIVE_NICE", 10))
                nice_bin = shutil.which("nice")
                args = ["daemon", "cols=" + cols, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads, "state=" + state,
                        "target=%s" % cfg.get("CPU_TARGET", 0.95), "seconds=%d" % int(float(cfg.get("KEEPALIVE_HOURS", 11)) * 3600)]
                if float(cfg.get("CONVERGE_STOP", 0) or 0) > 0:
                    args.append("stoprms=%s" % cfg["CONVERGE_STOP"])
                dm = subprocess.Popen(([nice_bin, "-n", str(nice)] if nice_bin else []) + [_FORGE["bin"]] + args, stdout=lf, stderr=subprocess.STDOUT, start_new_session=True)
                open(os.path.join(d, "daemon.pid"), "w").write(str(dm.pid))   # `nice` execs the daemon (same pid); no preexec_fn: it is unsafe next to the core's worker threads
                log.say("v15 keep-warm: Forge daemon pid %d refines the light atlas on %d threads at ~%d%% CPU (nice %d, state saved every 20 s, resumed by the next Run; progress: %s). Stop it: stop_forge()  or  CONFIG15['KEEPALIVE'] = False" %
                        (dm.pid, threads, int(float(cfg.get("CPU_TARGET", 0.95)) * 100), nice, os.path.join(d, "daemon.log")))
            except Exception as e:
                log.say("keep-warm daemon not started: %s" % str(e)[:100])
        return payload
    return forge15


