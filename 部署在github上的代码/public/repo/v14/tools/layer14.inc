# ---------------------------------------------------------------------------------- v14 "Helios": embedded layer + Forge (C / Rust, all cores)
# The v14 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub for them, a truncated paste is detected, and the layer is
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED14 = """@@EMBED14@@"""
EMBED14_SHA = @@EMBED14_SHA@@

_FORGE = {"bin": None, "dir": None}


def load_v14_files():
    """{path: bytes} of the v14 layer: the embedded copy first (hash-checked), the repo's v14/ folder as a second source. None = unavailable."""
    try:
        blob = json.loads(zlib.decompress(base64.b64decode("".join(EMBED14.split()))).decode("utf-8"))
        files = {k: base64.b64decode(v) for k, v in blob.items()}
        bad = [k for k, v in files.items() if sha256(v) != EMBED14_SHA.get(k)]
        if not bad and set(files) == set(EMBED14_SHA):
            return files
        say("embedded v14 payload is damaged (%s) - was the cell copied completely? -> trying the repo copy" % ", ".join(bad or ["file list"]))
    except Exception as e:
        say("embedded v14 payload unreadable (%s) -> trying the repo copy" % str(e)[:80])
    try:
        mf = load_json(fetch("v14/manifest.json"))
        out = {}
        for k, m in mf["files"].items():
            out[k] = fetch(k, m["sha256"], m.get("size"))
        return out
    except Exception as e:
        say("v14 layer unavailable: %s" % str(e)[:120])
        return None


def apply_v14(patched_src):
    """v14 patches over the (v13 / v12 / plain) patched core. Returns (source, files) or None when anything does not validate."""
    files = load_v14_files()
    if not files:
        return None
    spec = load_json(files["v14/patches.json"])
    cand, applied, skipped = apply_patches(patched_src, spec, {k: v for k, v in files.items() if k.endswith(".js")})
    for s in skipped:
        say("v14 patch skipped: " + s)
    need = [p["id"] for p in spec["patches"] if not p.get("optional")]
    if [i for i in need if i not in applied]:
        say("v14 layer rejected: required anchors missing (is the base not the v13 layer?)")
        return None
    try:
        compile(cand, "mc-v14", "exec")
    except SyntaxError as e:
        say("v14 patched Python does not compile: %s" % e)
        return None
    if js_syntax_ok(cand) is False:
        say("v14 patched JavaScript failed node --check -> layer rejected")
        return None
    say("v14 Helios layer: %d patches applied (GLSL V14 variants are compiled by the page and fall back to the v13 shader if a driver refuses them)" % len(applied))
    return cand, files


def _cpu_threads():
    n = os.cpu_count() or 1
    try:
        n = len(os.sched_getaffinity(0))
    except Exception:
        pass
    return n


def _forge_dir():
    d = os.path.join(work_dir(), ".mk14_forge")
    os.makedirs(d, exist_ok=True)
    return d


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


def _build_forge(files):
    cc = shutil.which("gcc") or shutil.which("cc")
    if not cc or EMSCRIPTEN:
        return None
    d = _forge_dir()
    src, exe = os.path.join(d, "forge.c"), os.path.join(d, "forge")
    open(src, "wb").write(files["v14/native/forge.c"])
    for flags in (["-O3", "-march=native"], ["-O3"], ["-O2"]):
        r = sh_run([cc] + flags + ["-pthread", "-o", exe, src], 120)
        if r.returncode == 0:
            _FORGE["bin"], _FORGE["dir"] = exe, d
            return flags
    say("forge.c did not compile: " + r.stdout[-200:])
    return None


def _fnv_of(text):
    m = re.search(r"fnv=([0-9a-f]{8})", text or "")
    return m.group(1) if m else None


def _rust_twin(files, w, pad, size, cols_path):
    """Rust twin (forge.rs): same integer maths -> same bytes. Returns True / False / None (no rustc)."""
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
            say("Rust   forge.rs == forge.c on the real %dx%d window: FNV-1a %s %s" % (size, size, a, "==" if ok else "!= " + str(b)))
        else:
            say("Rust   forge.rs selftest %s forge.c (fnv %s)" % ("==" if ok else "!=", a))
        return ok
    except Exception as e:
        say("Rust twin check skipped: %s" % str(e)[:100])
        return None


def make_forge14(files):
    """the callable that the v14 'py-forge' patch runs inside the core's main(): bake the terrain light atlas on every core, start the keep-warm daemon."""
    cfg = CONFIG14

    def forge14(c, seed, n, threads, log):
        payload = {"shader": bool(cfg.get("HELIOS", True))}
        if not (cfg.get("FORGE", True) and c) or EMSCRIPTEN:
            log.stage("C", "forge.c  (terrain light atlas)", 0, False, "skipped: " + ("no native bake in this runtime -> V14 shader without the atlas" if not c else "CONFIG14['FORGE'] = False"))
            return payload
        t0 = time.time()
        stop_forge()
        flags = _build_forge(files)
        if not flags:
            log.stage("C", "forge.c  (no C compiler)", 0, False, "V14 shader without the atlas")
            return payload
        w, size = int(c["w"]), n * 16
        pad = (w - size) // 2
        d = _FORGE["dir"]
        cols = os.path.join(d, "cols.bin")
        open(cols, "wb").write(c["cols"])
        twin = _rust_twin(files, w, pad, size, cols)
        if twin is False:
            log.stage("Rust", "forge.rs vs forge.c", (time.time() - t0) * 1000, False, "MISMATCH -> atlas not used")
            return payload
        threads = max(1, int(cfg.get("FORGE_THREADS") or 0) or threads)
        state = os.path.join(d, "state_%dx%d_%08x.bin" % (size, size, zlib.crc32(c["cols"][:1 << 20]) & 0xFFFFFFFF))
        out = os.path.join(d, "atlas.bin")
        cmd = [_FORGE["bin"], "bake", "cols=" + cols, "out=" + out, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads,
               "passes=%d" % int(cfg.get("FORGE_PASSES", 160)), "minpasses=8", "seconds=%s" % cfg.get("FORGE_SECONDS", 20), "state=" + state]
        log.say("v14 Forge: %dx%d light atlas | %d threads | up to %d Monte-Carlo passes or %ss (the CPU is the limit)" % (size, size, threads, int(cfg.get("FORGE_PASSES", 160)), cfg.get("FORGE_SECONDS", 20)))
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
        last = ""
        for ln in p.stdout:
            last = ln.strip() or last
            if "pass" in ln or "done" in ln:
                log.say("  " + ln.strip())
        if p.wait() != 0 or not os.path.isfile(out):
            log.stage("C", "forge.c", (time.time() - t0) * 1000, False, "bake failed: " + last[:120])
            return payload
        fnv = int(_fnv_of(last) or "0", 16)
        raw = open(out, "rb").read()
        z = zlib.compress(raw, 9)
        passes = int((re.search(r"passes=(\d+)", last) or [0, 0])[1])
        payload.update({"b64": base64.b64encode(z).decode("ascii"), "size": size, "x0": int(c["cx0"]) * 16, "z0": int(c["cz0"]) * 16, "fnv": fnv, "passes": passes,
                        "engine": "C + Rust" if twin else "C"})
        log.stage("C", "forge.c  terrain light atlas x%d threads" % threads, (time.time() - t0) * 1000, True,
                  "%dx%d | %d passes | %.2f MB -> %.0f KB | C%s | %s" % (size, size, passes, len(raw) / 1048576.0, len(z) / 1024.0, " == Rust (bit-identical)" if twin else "",
                                                                       "fnv %08x" % fnv))
        if cfg.get("KEEPALIVE", True):
            try:
                lf = open(os.path.join(d, "daemon.log"), "ab")
                nice = int(cfg.get("KEEPALIVE_NICE", 10))
                nice_bin = shutil.which("nice")
                dm = subprocess.Popen(([nice_bin, "-n", str(nice)] if nice_bin else []) + [_FORGE["bin"], "daemon", "cols=" + cols, "w=%d" % w, "pad=%d" % pad, "size=%d" % size, "threads=%d" % threads, "state=" + state,
                                       "target=%s" % cfg.get("CPU_TARGET", 0.95), "seconds=%d" % int(float(cfg.get("KEEPALIVE_HOURS", 11)) * 3600)],
                                      stdout=lf, stderr=subprocess.STDOUT, start_new_session=True)   # `nice` execs the daemon (same pid); no preexec_fn: it is unsafe next to the core's worker threads
                open(os.path.join(d, "daemon.pid"), "w").write(str(dm.pid))
                log.say("v14 keep-warm: Forge daemon pid %d refines the light atlas on %d threads at ~%d%% CPU (nice %d, state saved every 20 s, resumed by the next Run). Stop it: stop_forge()  or  CONFIG14['KEEPALIVE'] = False" %
                        (dm.pid, threads, int(float(cfg.get("CPU_TARGET", 0.95)) * 100), nice))
            except Exception as e:
                log.say("keep-warm daemon not started: %s" % str(e)[:100])
        return payload
    return forge14


