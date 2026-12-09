# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E  v17 "Lumen" - ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger. The v11 core (file `mc`) and the v12 .. v16 layers are NOT modified: same world, saves, controls, multiplayer, recipes, gameplay, shaders.
#  This cell embeds the complete v16 "Vanguard" cell (SHA-256 checked) and adds ONE layer on top. Ladder: v17 -> v16 -> v15 -> v14 -> v13 -> v12 -> plain v11.
#  Every patch is an exact-once anchor; a layer that does not validate is dropped, never forced.
#
#  WHAT v17 CHANGES  (the picture - on every preset, not only 4K / 8K)
#   * Lumen grade     one extra GLSL block inside the existing post shader, compiled as a separate `V17` variant:
#                       - bilateral local contrast ("clarity"): 12 golden-angle taps in the luminance-ratio domain -> hue preserving, no halos, sky untouched, midtones only
#                       - vibrance: lifts dull colours more than vivid ones, never near-white
#                       - ACES shoulder + warm halation + cool-shadow / warm-light split-tone for the presets that had no grade (Low / Medium / High)
#                     F8 in the game = live A/B between the Lumen picture and the v16 picture (kept in localStorage).  F9 photo mode keeps working (tile-safe: per-pixel steps only).
#   * Build-time proof the new shader is valid: the loader DOWNLOADS a program from the internet (Khronos glslangValidator release), compiles the finished post shader
#                     as GLSL ES 1.00 (what WebGL1 runs) and ships the layer only if it passes. Then the page's driver check + the v10 fallback are the second and third net.
#   * install_tool() / install_deb() / pip_ensure()   general "download and install a program inside the session" helpers (no root needed, cached in /kaggle/working/.mk17).
#   * Throughput      v16's background load engine (CPU / RAM burn with no output) is NOT started by default: it produced nothing for the game and Kaggle's rules apply to idle
#                     load. The useful multi-core work stays: terrain bake (C, 4 threads), Forge light atlas (C / Rust twins, daemon refines it) and the page itself.
#                     CONFIG17["ENGINE"] = True starts it again, exactly as v16 did.
#
#  Switches: CONFIG17["LOOK"] = False -> exact v16 picture | ["STRENGTH"] = {"clarity": 0.4, "vibrance": 0.2, "aces": 0.1, "halo": 0.5, "tone": 1.0, "radius": 6, "hotkey": True}
#            ["VALIDATE"] = False -> skip the glslang download | ["V16"] = {"PROFILE": "balanced", "GAME": {...}, "V15": {...}, "V11": {"SEED": 1}} is forwarded to the v16 loader.
#  Languages: Python (loader / installer) | C (terrain, forge15.c) | Rust (forge audit, Aurora pack) | C++ (relief) | GLSL ES 1.00 (Lumen) | JavaScript (page) | TypeScript (simulator, photo plan).
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, subprocess, builtins, zipfile, tarfile, io, stat, tempfile, urllib.request

CONFIG17 = {
    "LOOK": True,            # the Lumen picture (False = exactly the v16 picture)
    "STRENGTH": {},          # overrides of the look, see above
    "VALIDATE": True,        # download glslangValidator and check the shader before shipping it
    "ENGINE": False,         # True = start v16's idle-load engine again (not recommended)
    "V16": {},               # forwarded to the v16 loader's CONFIG16
    "TOOLS": True,           # allow downloading helper programs at all (False = fully offline run)
}
LOOK17 = {"radius": 6.0, "clarity": 0.30, "vibrance": 0.16, "aces": 0.16, "halo": 0.70, "tone": 1.00, "hotkey": True, "toast": True, "on": True}

EMBED17_V16 = """
@@V16@@
"""
EMBED17 = """
@@FILES@@
"""
V16_SHA = "@@V16_SHA@@"
EMBED17_SHA = @@FILES_SHA@@

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
_NS16 = [None]
_FILES = []
_PATCHED = {}


def say(msg):
    print("[v17 %6.2fs] %s" % (time.time() - _T0, msg))
    sys.stdout.flush()


def _sha(b):
    return hashlib.sha256(b).hexdigest()


def _unpack(text):
    return zlib.decompress(base64.b64decode("".join(text.split())))


def v17_files():
    """{path: bytes} of the v17 layer (patches.json, mk17.js, lumen17_post.glsl); hash-checked. None = damaged."""
    if _FILES:
        return _FILES[0]
    files = None
    try:
        blob = json.loads(_unpack(EMBED17).decode("utf-8"))
        cand = {k: base64.b64decode(v) for k, v in blob.items()}
        bad = [k for k, v in cand.items() if _sha(v) != EMBED17_SHA.get(k)]
        if not bad and set(cand) == set(EMBED17_SHA):
            files = cand
        else:
            say("embedded v17 payload is damaged (%s) - was the cell copied completely?" % ", ".join(bad or ["file list"]))
    except Exception as e:
        say("embedded v17 payload unreadable (%s)" % str(e)[:90])
    _FILES.append(files)
    return files


def v16_source():
    raw = _unpack(EMBED17_V16)
    if _sha(raw) != V16_SHA:
        raise IOError("the embedded v16 cell is damaged: the cell was not copied completely (it must end with the line  NS17 = run_v17()).")
    return raw.decode("utf-8")


# ---------------------------------------------------------------------------------- download / install helpers (usable from your own cells too)
def _work_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def tools_dir(sub=""):
    d = os.path.join(_work_dir(), ".mk17", sub) if sub else os.path.join(_work_dir(), ".mk17")
    os.makedirs(d, exist_ok=True)
    return d


def download(urls, timeout=90, tries=2, headers=None):
    """bytes of the first URL that answers (a list = mirrors, in order). Raises IOError when every mirror failed."""
    urls = [urls] if isinstance(urls, str) else list(urls)
    last = None
    for u in urls:
        for k in range(tries):
            try:
                t0 = time.time()
                req = urllib.request.Request(u, headers=dict({"User-Agent": "minekaggle-v17"}, **(headers or {})))
                with urllib.request.urlopen(req, timeout=timeout) as r:
                    data = r.read()
                say("fetch  %-44s %7.0f KB %5.0f ms" % (u.split("//")[-1][:44], len(data) / 1024.0, (time.time() - t0) * 1000))
                return data
            except Exception as e:
                last = e
                time.sleep(0.4 * (k + 1))
    raise IOError("download failed (%s): %s" % (str(last)[:100], ", ".join(u[:60] for u in urls)))


def github_asset(repo, tag, pattern):
    """browser_download_url of the first release asset of repo@tag whose name matches the regex `pattern` (None when the API is unreachable)."""
    try:
        j = json.loads(download("https://api.github.com/repos/%s/releases/tags/%s" % (repo, tag), timeout=30, tries=1).decode("utf-8"))
        for a in j.get("assets", []):
            if re.search(pattern, a["name"]):
                return a["browser_download_url"]
    except Exception:
        pass
    return None


def install_tool(name, urls, member=None, sha256=None, check=("--version",), env_path=True):
    """Download a program from the internet and make it runnable, without root.
       name    executable name (an already installed one on PATH wins)
       urls    URL or list of mirrors; a .zip / .tar.gz / .tgz is unpacked and `member` (a file name inside it, default = name) is taken
       sha256  optional hash of the downloaded file; a mismatch refuses the install
       check   arguments of a smoke run (the tool must start); () = no smoke run
       Returns the absolute path or None.  Cached in <working>/.mk17/bin, so a second Run costs nothing."""
    if EMSCRIPTEN or not CONFIG17.get("TOOLS", True):
        return shutil.which(name)
    have = shutil.which(name)
    if have:
        return have
    bindir = tools_dir("bin")
    dst = os.path.join(bindir, name)
    try:
        if not os.path.exists(dst):
            data = download(urls)
            if sha256 and _sha(data) != sha256:
                raise IOError("sha256 mismatch for %s" % name)
            low = (urls if isinstance(urls, str) else urls[0]).split("?")[0].lower()
            want = member or name
            if low.endswith(".zip"):
                z = zipfile.ZipFile(io.BytesIO(data))
                hit = [n for n in z.namelist() if os.path.basename(n) == want]
                data = z.read(hit[0]) if hit else None
                if data is not None and len(data) < 256 and b"\0" not in data:        # zip stores a symlink as a tiny file holding its target name
                    tgt = os.path.basename(data.decode("utf-8", "replace").strip())
                    hit = [n for n in z.namelist() if os.path.basename(n) == tgt]
                    data = z.read(hit[0]) if hit else None
            elif low.endswith((".tar.gz", ".tgz", ".tar.xz", ".tar.bz2")):
                t = tarfile.open(fileobj=io.BytesIO(data))
                hit = [m for m in t.getmembers() if (m.isfile() or m.issym()) and os.path.basename(m.name) == want]
                if hit and hit[0].issym():
                    hit = [m for m in t.getmembers() if m.isfile() and os.path.basename(m.name) == os.path.basename(hit[0].linkname)]
                data = t.extractfile(hit[0]).read() if hit else None
            if data is None:
                raise IOError("%s not found inside the archive" % want)
            with open(dst, "wb") as f:
                f.write(data)
            os.chmod(dst, os.stat(dst).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        if check:
            r = subprocess.run([dst] + list(check), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30, universal_newlines=True)
            if r.returncode not in (0, 1):
                raise IOError("smoke run failed: " + r.stdout[-120:])
        if env_path and bindir not in os.environ.get("PATH", ""):
            os.environ["PATH"] = bindir + os.pathsep + os.environ.get("PATH", "")
        return dst
    except Exception as e:
        say("install_tool(%s) failed: %s" % (name, str(e)[:160]))
        try:
            if os.path.exists(dst):
                os.remove(dst)
        except Exception:
            pass
        return None


def install_deb(*packages):
    """apt packages without root and without touching the system: `apt-get download` (or the distro mirror's Packages index as a fallback), `dpkg -x` into
       <working>/.mk17/root, PATH / LD_LIBRARY_PATH extended. Returns the root directory (or None)."""
    if EMSCRIPTEN or not CONFIG17.get("TOOLS", True):
        return None
    root = tools_dir("root")
    try:
        tmp = tempfile.mkdtemp(prefix="mk17deb")
        for p in packages:
            got = False
            r = subprocess.run(["apt-get", "download", p], cwd=tmp, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=120)
            got = r.returncode == 0
            if not got:                                                        # no apt lists: read the mirror's index ourselves
                osr = dict(l.split("=", 1) for l in open("/etc/os-release").read().splitlines() if "=" in l)
                ident, code = osr.get("ID", "").strip('"'), osr.get("VERSION_CODENAME", "").strip('"')
                base, comp = ("http://deb.debian.org/debian", "main") if ident == "debian" else ("http://archive.ubuntu.com/ubuntu", "main")
                import lzma
                idx = lzma.decompress(download("%s/dists/%s/%s/binary-amd64/Packages.xz" % (base, code, comp), timeout=120)).decode("utf-8", "replace")
                m = re.search(r"^Package: %s\n(?:.*\n)*?Filename: (\S+)" % re.escape(p), idx, re.M)
                if m:
                    open(os.path.join(tmp, p + ".deb"), "wb").write(download(base + "/" + m.group(1), timeout=120))
                    got = True
            for f in os.listdir(tmp):
                if f.endswith(".deb"):
                    subprocess.run(["dpkg", "-x", os.path.join(tmp, f), root], check=True)
                    os.remove(os.path.join(tmp, f))
            say("deb    %-30s %s" % (p, "installed into .mk17/root" if got else "NOT found"))
        for sub in ("usr/bin", "bin"):
            d = os.path.join(root, sub)
            if os.path.isdir(d) and d not in os.environ.get("PATH", ""):
                os.environ["PATH"] = d + os.pathsep + os.environ.get("PATH", "")
        libs = [os.path.join(root, s) for s in ("usr/lib/x86_64-linux-gnu", "lib/x86_64-linux-gnu", "usr/lib") if os.path.isdir(os.path.join(root, s))]
        os.environ["LD_LIBRARY_PATH"] = os.pathsep.join(libs + [os.environ.get("LD_LIBRARY_PATH", "")]).strip(os.pathsep)
        shutil.rmtree(tmp, ignore_errors=True)
        return root
    except Exception as e:
        say("install_deb failed: %s" % str(e)[:160])
        return None


def pip_ensure(module, package=None, quiet=True):
    """import `module`; if missing, `pip install package` (default = module) and import again. Returns the module or None."""
    import importlib
    try:
        return importlib.import_module(module)
    except Exception:
        pass
    if EMSCRIPTEN or not CONFIG17.get("TOOLS", True):
        return None
    try:
        subprocess.run([sys.executable, "-m", "pip", "install"] + (["-q"] if quiet else []) + [package or module], check=True, timeout=300)
        importlib.invalidate_caches()
        return importlib.import_module(module)
    except Exception as e:
        say("pip_ensure(%s) failed: %s" % (module, str(e)[:120]))
        return None


# ---------------------------------------------------------------------------------- GLSL proof (glslangValidator, downloaded on demand)
def glslang():
    pat = r"linux-x86_64-release\.zip$"
    url = github_asset("KhronosGroup/glslang", "main-tot", pat) if not shutil.which("glslangValidator") else None
    urls = [u for u in (url, "https://github.com/KhronosGroup/glslang/releases/download/main-tot/glslang-main-linux-x86_64-release.zip") if u]
    return install_tool("glslangValidator", urls, member="glslangValidator", check=("--version",))


def _glsl_check(tool, body, tag):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, tag + ".frag")
        open(p, "w", encoding="utf-8").write(body)
        r = subprocess.run([tool, "-S", "frag", p], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, timeout=60)
        return r.returncode == 0, r.stdout.strip()[-600:]


def glsl_validate(core_src, look):
    """True / False / None (None = could not be decided: no tool, or the tool already rejects the untouched v10 shader)."""
    if EMSCRIPTEN or not CONFIG17.get("VALIDATE", True):
        return None
    m = re.search(r"const FS_POST = `(.*?)`;", core_src, re.S)
    if not m or "${" in m.group(1):
        return None
    tool = glslang()
    if not tool:
        say("GLSL   glslangValidator unavailable (offline?) -> shader proof skipped, the page still checks it on the GPU and falls back by itself")
        return None
    fs = m.group(1)
    fmt = "#define V17 1\n#define V17_RADIUS %.4f\n#define V17_CLARITY %.4f\n#define V17_VIBRANCE %.4f\n#define V17_ACES %.4f\n#define V17_HALO %.4f\n#define V17_TONE %.4f\n"
    defs = fmt % tuple(float(look[k]) for k in ("radius", "clarity", "vibrance", "aces", "halo", "tone"))
    head = "#version 100\n#define V6 1\n#define V10 1\n"
    base_ok, base_msg = _glsl_check(tool, head + fs, "post_v10")
    if not base_ok:
        say("GLSL   the validator rejects even the untouched v10 post shader (%s) -> proof skipped" % base_msg.splitlines()[-1][:80] if base_msg else "?")
        return None
    ok, msg = _glsl_check(tool, head + defs + fs, "post_v17")
    say("GLSL   post shader V17 variant as GLSL ES 1.00: %s%s" % ("OK" if ok else "REJECTED", "" if ok else "\n" + msg))
    return ok


# ---------------------------------------------------------------------------------- the v17 patch layer (over the v16-patched core)
def patch_core17(ns15, src):
    key = (len(src), hash(src))
    if key in _PATCHED:
        return _PATCHED[key]
    out = src
    try:
        if not CONFIG17.get("LOOK", True):
            raise ValueError("CONFIG17['LOOK'] = False")
        files = v17_files()
        if not files:
            raise ValueError("payload unavailable")
        look = dict(LOOK17)
        look.update(CONFIG17.get("STRENGTH") or {})
        look["on"] = True
        js = files["v17/js/mk17.js"].decode("utf-8").replace("/*__MK17_CFG__*/{}", json.dumps(look))
        spec = json.loads(files["v17/patches.json"].decode("utf-8"))
        blobs = {"v17/js/mk17.js": js.encode("utf-8"), "v17/glsl/lumen17_post.glsl": files["v17/glsl/lumen17_post.glsl"]}
        cand, applied, skipped = ns15["apply_patches"](src, spec, blobs, None)
        for s in skipped:
            say("v17 patch skipped: " + s)
        miss = [p["id"] for p in spec["patches"] if not p.get("optional") and p["id"] not in applied]
        if miss:
            raise ValueError("required anchors missing: %s (is the base not the v16 layer?)" % ", ".join(miss))
        builtins.compile(cand, "mc-v17", "exec")
        if ns15["js_syntax_ok"](cand) is False:
            raise ValueError("patched JavaScript failed node --check")
        if glsl_validate(cand, look) is False:
            raise ValueError("the Lumen shader failed the GLSL ES 1.00 check")
        say("v17 Lumen layer: %d patches applied (clarity %.2f | vibrance %.2f | ACES %.2f | halation %.2f | F8 = A/B)" % (
            len(applied), look["clarity"], look["vibrance"], look["aces"], look["halo"]))
        out = cand
    except Exception as e:
        say("v17 layer not applied (%s) -> the v16 game runs unchanged" % str(e)[:220])
    _PATCHED[key] = out
    return out


# ---------------------------------------------------------------------------------- run
class _Builtins(object):
    """what the v16 loader sees as `builtins`: identical, except compile() of the finished core ("mc-v15") first gets the v17 layer."""
    def __getattr__(self, n):
        return getattr(builtins, n)

    def compile(self, source, filename, mode, *a, **k):
        if filename == "mc-v15" and mode == "exec" and isinstance(source, str) and "GAME_TEMPLATE" in source and _NS16[0] is not None:
            source = patch_core17(_NS16[0]["_NS15"][0], source)
        return builtins.compile(source, filename, mode, *a, **k)


def run_v17():
    c = CONFIG17
    try:                                                    # optional JSON override from the environment (tests, simulator): {"LOOK": false, "V16": {...}}
        ov = json.loads(os.environ.get("MK17_CONFIG") or "{}")
        for k, v in ov.items():
            c[k] = dict(c.get(k) or {}, **v) if isinstance(v, dict) and isinstance(c.get(k), dict) else v
    except Exception as e:
        say("MK17_CONFIG ignored: %s" % e)
    say("MineKaggle v17 Lumen loader | Python %s | %s | look %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, "on" if c.get("LOOK", True) else "OFF (= v16 picture)"))
    src16 = v16_source()
    tail = src16.rindex("NS16 = run_v16()")
    if src16[tail:].strip() != "NS16 = run_v16()":
        raise IOError("unexpected end of the embedded v16 cell")
    ns16 = {"__name__": "mk16_loader", "__file__": "kaggle_cell_v16.py"}
    exec(builtins.compile(src16[:tail] + "NS16 = None\n", "kaggle_cell_v16", "exec"), ns16)
    _NS16[0] = ns16
    cfg16 = ns16["CONFIG16"]
    for k, v in (c.get("V16") or {}).items():
        cfg16[k] = dict(cfg16.get(k) or {}, **v) if isinstance(v, dict) and isinstance(cfg16.get(k), dict) else v
    if not c.get("ENGINE", False):
        def _no_engine(ns15):
            say("engine: v16 idle-load engine not started (CONFIG17['ENGINE'] = True starts it) - the Forge light bake keeps the cores busy with useful work")
            return None
        ns16["start_engine"] = _no_engine
    ns16["builtins"] = _Builtins()
    ns = ns16["run_v16"]()
    say("done in %.1fs" % (time.time() - _T0))
    return ns


NS17 = run_v17()
