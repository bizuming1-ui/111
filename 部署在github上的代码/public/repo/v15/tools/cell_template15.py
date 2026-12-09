# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v15  "Meridian"   -   ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core (file `mc`) is still BYTE-FOR-BYTE untouched, and so are the v12 / v13 / v14 layers: same world, saves, controls, multiplayer, recipes.
#  The ladder is v15 -> v14 -> v13 -> v12 -> plain v11 and every layer that does not validate is dropped, never forced.  What v15 changes (all of it measured, none of it cosmetic):
#
#    * Aurora HD pack, restored   v12/packs/aurora.mkp (128 px albedo / height / specular for 32 materials) was never pushed to GitHub, so every Kaggle run silently fell back to the
#                                 v9 materials.  v15 re-bakes it where it is missing: it installs the minimal Rust toolchain itself when rustc is absent, takes the 66 source tiles from an
#                                 embedded 19 KB table (no node needed) and accepts the result ONLY if the raw SHA-256 equals the one published in the manifest.  The simulator serves the file.
#    * Forge 2.7x faster          forge15.c: per-direction offset tables, exact reciprocal division (checked exhaustively), a branch-free interior path.  The atlas bytes are IDENTICAL to v14
#                                 (the naive Rust twin forge.rs still audits it on a fixture AND on the real window), so the same time buys ~2.7x more Monte-Carlo samples (default 480 passes).
#    * Forge JS twin             forge15.mjs is a bit-identical JavaScript twin of forge15.c (scripts/selftest15.mjs proves it on a fixture and on a real window).  The browser simulator wires it
#                                 in for any run that has a Python-side bake window; note that a tab generates its world inside the page, so there Forge still skips exactly as in v14.
#    * Honest resources           cgroup-aware core count (v14 only looked at the CPU affinity), RAM / CPU telemetry, BLAS thread env for notebook NumPy, PROFILE = light | balanced | max.
#                                 CPU is used by REAL work (the Forge bake, then a nice-10 refinement daemon at CPU_TARGET); the cell never burns cycles or pins memory for show.
#
#  Switches: CONFIG14["PROFILE"] | ["V14"] = False -> exactly v13.1 | ["HELIOS"] = False -> v13 shader | ["FORGE"] = False -> no bake | ["KEEPALIVE"] = False -> no daemon | ["RUST_EARLY"] = False.
#  Languages: Python (loader) | C (forge15.c + terrain) | Rust (forge.rs audit + aurora pack) | GLSL / JavaScript (Helios in the page, forge15.mjs in the simulator) | TypeScript (simulator).
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, struct, subprocess
from urllib.parse import quote

CONFIG14 = {
    "REPO": "bizuming1-ui/111",   # GitHub "owner/name"
    "REF": "main",                # branch, tag or full commit SHA (pin a SHA for a frozen, reproducible build)
    "LAYERS": ["v13", "v12"],     # tried in this order; [] = plain v11 core.  v13 = Zenith (smoothness) + Aurora pack, v12 = Aurora pack only
    "PACK": "aurora",             # material pack name (packs/<name>.mkp) or "" / "none" for the pure v11 look
    "CORE": "mc",                 # path of the v11 core inside the repo
    "ROOTS": ["", "public/repo/", "部署在github上的代码/public/repo/"],   # where the repo keeps `mc` and v12/ v13/ (first hit is remembered)
    "AUTO_ROOT": True,            # none of ROOTS matches? list the repo (GitHub API / jsDelivr data API), find the folder that holds `mc`, remember it
    "PERF": True,                 # v13 kernels (mesher / light / tick bursts).  False = exactly the v12 behaviour (the manifest's patched_base hash)
    "REBAKE": True,               # Aurora pack file missing in the repo: re-bake it with rustc + node when both exist (accepted only on the published raw SHA-256)
    "OFFLINE": False,             # True = never touch the network, use the cache / Kaggle Input only
    "CACHE": True,
    "AUDIT_C": True,              # compile + run packcheck.c / meshhash.c (needs gcc) as independent audits
    "NODE_PROOF": True,           # run v13/tools/selftest13.js with node (when node exists): the patched JS must prove itself bit-identical
    "REGEN_CHECK": False,         # re-bake the pack with rustc on this machine and require the identical SHA-256 (needs rustc + node)
    "MIRRORS": [],                # extra base URLs ending with '/', tried first, e.g. ["https://my.host/repo/"]
    "TIMEOUT": 25,
    # ---- v14 "Helios" ----------------------------------------------------------------------------------------------------------------------------
    "V14": True,                  # the v14 layer on top of the v13 layer (False = exactly v13.1). It is dropped automatically when it does not validate
    "HELIOS": True,               # V14 world shader: sun-aware aerial perspective, sky-chroma ambient, terrain AO / mountain shadows / cavity (the page falls back to the v13 shader if a driver refuses it)
    "FORGE": True,                # bake the terrain light atlas natively on every core (forge.c, audited by the Rust twin forge.rs when rustc exists)
    "FORGE_PASSES": 480,          # max Monte-Carlo passes (8 jittered azimuths per texel each) ...
    "FORGE_SECONDS": 15,          # ... or this many wall-clock seconds, whichever comes first (min 8 passes). Every core runs at ~100% for that time
    "FORGE_THREADS": 0,           # 0 = every core of the notebook (cgroup quota respected)
    "KEEPALIVE": True,            # after the game is shown, a low-priority daemon keeps refining the atlas on all cores (resumed by the next Run). stop_forge() ends it
    "CPU_TARGET": 0.95,           # fraction of the daemon's cores it keeps busy (duty-cycle governor); 1.0 = no sleeping at all
    "KEEPALIVE_NICE": 10,         # scheduling priority of the daemon: your own notebook work always wins
    "KEEPALIVE_HOURS": 11,        # the daemon stops by itself after this long (Kaggle sessions end at 12 h)
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
    # ---- v15 "Meridian" -----------------------------------------------------------------------------------------------
    "PROFILE": "balanced",        # "light" (6 s bake, no daemon) | "balanced" (the defaults above) | "max" (4000 passes / 40 s, daemon at CPU_TARGET 1.0, still nice 10)
    "RUST_EARLY": True,           # rustc missing and the Aurora pack not published: install the minimal Rust toolchain now (rustup, once) and re-bake the pack (hash-checked)
    "FORGE_PASSES_WEB": 24,       # browser simulator: the JavaScript twin of Forge runs on one thread inside the worker ...
    "FORGE_SECONDS_WEB": 10,      # ... for at most this many seconds (min 4 passes)
    "THREADS_ENV": True,          # OPENBLAS / MKL / OMP_NUM_THREADS = cores for NumPy BLAS in your own cells (setdefault: never overrides yours)
    "TELEMETRY": True,            # print cores / RAM / CPU at start and end
}
CONFIG15 = CONFIG14

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
CACHE_DIR = "/tmp/.mk14_cache"


def say(msg):
    print("[v14 %6.2fs] %s" % (time.time() - _T0, msg))
    sys.stdout.flush()


# ---------------------------------------------------------------------------------- environment
def work_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def sha256(b):
    return hashlib.sha256(b).hexdigest()


_DEAD = set()
_ROOT_OK = [None]


def http_get(url, timeout):
    """binary GET. Pyodide (browser simulator): synchronous XHR (legal inside a worker). Elsewhere: urllib."""
    if EMSCRIPTEN:
        from js import XMLHttpRequest
        x = XMLHttpRequest.new()
        x.open("GET", url, False)
        x.overrideMimeType("text/plain; charset=x-user-defined")
        try:
            x.timeout = int(timeout * 1000)
        except Exception:
            pass
        x.send()
        if int(x.status) != 200:
            raise IOError("HTTP %s" % x.status)
        s = str(x.responseText)
        return s.encode("latin-1") if not _wide(s) else bytes(ord(c) & 255 for c in s)
    import urllib.request
    req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v14-loader"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def _wide(s):
    # x-user-defined decoding maps raw bytes 0x80-0xFF to U+F780-U+F7FF in real browsers: those need the & 255 path
    for c in s:
        if ord(c) > 255:
            return True
    return False


def roots_order():
    rs = list(CONFIG14["ROOTS"])
    if _ROOT_OK[0] is not None and _ROOT_OK[0] in rs:
        rs.remove(_ROOT_OK[0])
        rs.insert(0, _ROOT_OK[0])
    return rs


def mirror_urls(path):
    """(url, root) pairs: simulator mirror first, then raw.githubusercontent and the three jsDelivr hosts, for every repo layout we know."""
    c = CONFIG14
    out = []
    env_m = os.environ.get("MK15_MIRROR", "") or os.environ.get("MK14_MIRROR", "") or os.environ.get("MK13_MIRROR", "") or os.environ.get("MK12_MIRROR", "")
    for base in list(c["MIRRORS"]) + ([env_m] if env_m else []):
        out.append((base.rstrip("/") + "/" + quote(path), ""))
    repo, ref = c["REPO"], c["REF"]
    for root in roots_order():
        p = quote(root + path)
        out += [("https://raw.githubusercontent.com/%s/%s/%s" % (repo, ref, p), root),
                ("https://cdn.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p), root),
                ("https://fastly.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p), root),
                ("https://gcore.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p), root)]
    return out


def cache_path(path, digest):
    return os.path.join(CACHE_DIR, (digest[:16] if digest else "nohash") + "_" + path.replace("/", "_"))


_KI = []


def _ki_index():
    """every file below /kaggle/input (listed once). Attach a dataset holding the repo folder and the loader runs with Internet OFF."""
    if not _KI:
        idx = []
        top = "/kaggle/input"
        if os.path.isdir(top):
            for dp, dn, fn in os.walk(top):
                for f in fn:
                    idx.append(os.path.join(dp, f))
                if len(idx) > 60000:
                    break
        _KI.append(idx)
    return _KI[0]


def kaggle_input(path, want_sha=None):
    """a file of an attached Kaggle dataset: <anything>/<path>  (for the core also a bare file named `mc` / `mc.py`). Prefers the copy whose SHA-256 matches."""
    core = CONFIG14["CORE"]
    suffix = "/" + path
    cands = []
    for p in _ki_index():
        if p.endswith(suffix) or (path == core and os.path.basename(p) in (core, core + ".py")):
            cands.append(p)
    cands.sort(key=len)
    for p in cands:
        try:
            if want_sha and sha256(open(p, "rb").read()) != want_sha:
                continue
        except Exception:
            continue
        return p
    return None


_DISCOVERED = [False]
_FAILS = []


def discover_root():
    """v13.1: none of CONFIG14['ROOTS'] matched. Ask GitHub (tree API) and, if that is blocked, jsDelivr's data API for the real file list, find the folder that
    holds `mc` next to v13/manifest.json (or v12/manifest.json), and put it first. True when a new folder was found."""
    c = CONFIG14
    if _DISCOVERED[0] or not c.get("AUTO_ROOT", True) or c["OFFLINE"]:
        return False
    _DISCOVERED[0] = True
    repo, ref = c["REPO"], quote(c["REF"], safe="")
    paths = None
    for url, kind in (("https://api.github.com/repos/%s/git/trees/%s?recursive=1" % (repo, ref), "gh"),
                      ("https://data.jsdelivr.com/v1/packages/gh/%s@%s?structure=flat" % (repo, ref), "jsd")):
        try:
            d = json.loads(http_get(url, c["TIMEOUT"]).decode("utf-8"))
            if kind == "gh":
                paths = [t["path"] for t in d.get("tree", []) if t.get("type") == "blob"]
            else:
                paths = [f["name"].lstrip("/") for f in d.get("files", [])]
            if paths:
                break
        except Exception as e:
            say("folder discovery via %s failed: %s" % (url.split("/")[2], str(e)[:70]))
    if not paths:
        return False
    have, core, found = set(paths), c["CORE"], []
    for p in paths:
        if p == core or p.endswith("/" + core):
            root = p[:len(p) - len(core)]
            score = sum(1 for sib in ("v13/manifest.json", "v12/manifest.json") if root + sib in have)
            found.append((-score, len(root), root))
    if not found:
        return False
    found.sort()
    root = found[0][2]
    if root in c["ROOTS"]:
        return False
    c["ROOTS"].insert(0, root)
    say("repo folder discovered: %s  (none of the configured ROOTS matched)" % (repr(root) if root else "<repo root>"))
    return True


def _net_get(path, want_sha, want_size, t0):
    tried = set()
    for u, root in mirror_urls(path):
        host = u.split("/")[2]
        if host in _DEAD or (host, root) in tried:
            continue
        try:
            b = http_get(u, CONFIG14["TIMEOUT"])
        except Exception as e:
            if "404" not in str(e):      # a 404 only means "file not there"; the host itself is fine
                _DEAD.add(host)
                _FAILS.append((host, str(e)[:50]))
                say("mirror %s: %s -> next" % (host, str(e)[:60]))
            else:
                tried.add((host, root))
                _FAILS.append((host, "404"))
            continue
        if want_sha and sha256(b) != want_sha:
            say("mirror %s served a file with a different SHA-256 for %s (stale CDN?) -> next" % (host, path))
            _FAILS.append((host, "sha mismatch"))
            continue
        if want_size and len(b) != want_size:
            continue
        if root and _ROOT_OK[0] is None:
            _ROOT_OK[0] = root
            say("repo layout found: %s" % root)
        if CONFIG14["CACHE"] and want_sha:
            try:
                os.makedirs(CACHE_DIR, exist_ok=True)
                open(cache_path(path, want_sha), "wb").write(b)
            except Exception:
                pass
        say("fetch  %-30s %7.0f KB  %5.0f ms  via %s%s" % (path, len(b) / 1024.0, (time.time() - t0) * 1000, host, "  sha256 ok" if want_sha else ""))
        return b
    return None


def explain_failure(path):
    """one readable paragraph instead of a bare OSError: which hosts said what, and what to do about it"""
    seen = {}
    for host, why in _FAILS:
        seen[(host, why)] = seen.get((host, why), 0) + 1
    rows = ", ".join("%s: %s%s" % (h, w, " x%d" % n if n > 1 else "") for (h, w), n in sorted(seen.items())) or "no request was made (OFFLINE?)"
    net_dead = any(w != "404" and w != "sha mismatch" for (h, w) in seen)
    hint = ("The Internet looks OFF for this notebook: switch it on (Notebook options / right panel -> Internet) or attach a dataset that contains the repo folder "
            "(or just the file `mc`) and run again - it is found under /kaggle/input.") if net_dead else (
            "GitHub / jsDelivr answered, but `%s` is not in any known folder of %s@%s: check CONFIG14['REPO'], ['REF'] and ['ROOTS'] "
            "(is the file pushed? is the branch right?)." % (path, CONFIG14["REPO"], CONFIG14["REF"]))
    return "cannot obtain %s | tried: %s | %s" % (path, rows, hint)


def fetch(path, want_sha=None, want_size=None, required=True):
    """bytes of repo file `path`; verified against want_sha when given; cache first when the hash is known."""
    t0 = time.time()
    if CONFIG14["CACHE"] and want_sha:
        cp = cache_path(path, want_sha)
        if os.path.isfile(cp):
            b = open(cp, "rb").read()
            if sha256(b) == want_sha:
                say("cache  %-30s %7.0f KB  sha256 ok" % (path, len(b) / 1024.0))
                return b
    if not CONFIG14["OFFLINE"]:
        for attempt in (0, 1):
            b = _net_get(path, want_sha, want_size, t0)
            if b is not None:
                return b
            if attempt == 0 and discover_root():
                continue                 # a folder we did not know was found -> one more round
            break
    ki = kaggle_input(path, want_sha)
    if ki:
        b = open(ki, "rb").read()
        say("input  %-30s %7.0f KB  from %s" % (path, len(b) / 1024.0, ki))
        return b
    # last resort: the newest cached copy of this path, whatever its hash
    try:
        for fn in sorted(os.listdir(CACHE_DIR)):
            if fn.endswith("_" + path.replace("/", "_")):
                b = open(os.path.join(CACHE_DIR, fn), "rb").read()
                say("cache  %-30s %7.0f KB  (stale copy, hash not checked)" % (path, len(b) / 1024.0))
                return b
    except Exception:
        pass
    if required:
        raise IOError(explain_failure(path))
    return None


# ---------------------------------------------------------------------------------- patch engine
def apply_patches(src, spec, files, groups=None):
    """exact-once anchors. groups=None -> every patch; else only patches whose 'group' is in groups (ungrouped = 'base').
    returns (patched_source, applied_ids, skipped_ids)"""
    applied, skipped = [], []
    for p in spec.get("patches", []):
        if groups is not None and p.get("group", "base") not in groups:
            continue
        text = p.get("text", "")
        if p.get("file"):
            text = p.get("prefix", "") + files[p["file"]].decode("utf-8") + p.get("suffix", "")
        n = src.count(p["find"])
        if n != 1:
            if not p.get("optional"):
                skipped.append("%s (anchor x%d)" % (p["id"], n))
            continue
        i = src.index(p["find"])
        if p["mode"] == "replace":
            src = src[:i] + text + src[i + len(p["find"]):]
        elif p["mode"] == "before":
            src = src[:i] + text + src[i:]
        else:
            j = i + len(p["find"])
            src = src[:j] + text + src[j:]
        applied.append(p["id"])
    return src, applied, skipped


def sh_run(cmd, timeout=120, cwd=None):
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, universal_newlines=True, cwd=cwd)


def js_syntax_ok(src):
    """node --check on the page script(s) of the patched core. None = node not available."""
    node = shutil.which("node")
    if not node or EMSCRIPTEN:
        return None
    try:
        a = src.index("GAME_TEMPLATE = r'''") + len("GAME_TEMPLATE = r'''")
        tpl = src[a:src.index("'''", a)]
        blocks = re.findall(r"<script[^>]*>(.*?)</script>", tpl, re.S)
        d = os.path.join(CACHE_DIR, "chk")
        os.makedirs(d, exist_ok=True)
        for k, b in enumerate(blocks):
            if len(b) < 2000:
                continue
            p = os.path.join(d, "page%d.js" % k)
            open(p, "w", encoding="utf-8").write(b)
            r = sh_run([node, "--check", p], 60)
            if r.returncode != 0:
                say("node --check failed: " + r.stdout[:300])
                return False
        return True
    except Exception as e:
        say("js syntax check unavailable: %s" % e)
        return None


def node_proof(patched_src, files):
    """v13: the patched page code proves ITSELF in node (zero-allocation mesher == v11 mesher bit for bit, banded minimap == v11 minimap pixel for pixel)."""
    node = shutil.which("node")
    if not node or EMSCRIPTEN or not CONFIG14["NODE_PROOF"] or "v13/tools/selftest13.js" not in files:
        return None
    try:
        d = os.path.join(CACHE_DIR, "proof")
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "selftest13.js"), "wb").write(files["v13/tools/selftest13.js"])
        open(os.path.join(d, "patched.py"), "w", encoding="utf-8").write(patched_src)
        r = sh_run([node, os.path.join(d, "selftest13.js"), os.path.join(d, "patched.py")], 120)
        line = [ln for ln in r.stdout.splitlines() if ln.startswith("{")]
        say("node   selftest13.js  " + (line[-1][:200] if line else r.stdout.strip()[-200:]))
        return r.returncode == 0
    except Exception as e:
        say("node proof skipped: %s" % e)
        return None


# ---------------------------------------------------------------------------------- pack audit (C) and re-bake (Rust)
def audit_c(raw, files):
    cc = shutil.which("gcc") or shutil.which("cc")
    if not cc or EMSCRIPTEN or "v12/native/packcheck.c" not in files:
        return None
    try:
        d = os.path.join(CACHE_DIR, "audit")
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "packcheck.c"), "wb").write(files["v12/native/packcheck.c"])
        open(os.path.join(d, "pack.raw"), "wb").write(raw)
        r = sh_run([cc, "-O2", "-o", os.path.join(d, "packcheck"), os.path.join(d, "packcheck.c"), "-lm"])
        if r.returncode != 0:
            return None
        r = sh_run([os.path.join(d, "packcheck"), os.path.join(d, "pack.raw")])
        say("C      packcheck.c  " + (r.stdout.strip().splitlines() or ["(no output)"])[-1][:160])
        return r.returncode == 0
    except Exception as e:
        say("C audit skipped: %s" % e)
        return None


def ensure_rustc():
    """v15: path of rustc; when it is missing install the minimal toolchain with rustup (the same command the core's lane B uses, so the core finds it and skips its own install)."""
    rc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    if rc and os.path.isfile(rc):
        return rc
    if EMSCRIPTEN or CONFIG14["OFFLINE"] or not CONFIG14.get("RUST_EARLY", True):
        return None
    t0 = time.time()
    say("Rust   rustc missing: installing the minimal toolchain (rustup, once) to re-bake the Aurora HD pack ...")
    try:
        sh_run(["sh", "-c", "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path >/dev/null 2>&1"], 600)
    except Exception as e:
        say("Rust   rustup failed: %s" % str(e)[:80])
    cb = os.path.expanduser("~/.cargo/bin")
    if cb not in os.environ.get("PATH", ""):
        os.environ["PATH"] = os.environ.get("PATH", "") + os.pathsep + cb
    rc = os.path.join(cb, "rustc")
    say("Rust   toolchain %s in %.1fs" % ("ready" if os.path.isfile(rc) else "NOT available (v9 materials stay)", time.time() - t0))
    return rc if os.path.isfile(rc) else None


def bake_pack(core_src, manifest, pm):
    """v15: the pack file is missing in the repo -> bake it here with aurora.rs (Rust).  The 66 source tiles come from the embedded table when the core is the published one
    (no node needed), else from extract_art.js (node).  Returns zlib bytes, or None.  Accepted by the caller only when the raw SHA-256 equals the published one."""
    if EMSCRIPTEN:
        return None
    art = _embedded_art16(core_src)
    node = shutil.which("node")
    if not art and not node:
        return None
    rc = ensure_rustc()
    if not rc:
        return None
    try:
        t0 = time.time()
        need = ["v12/native/aurora.rs"] + ([] if art else ["v12/tools/extract_art.js"])
        files = {}
        for k in need:
            m = manifest["files"][k]
            files[k] = fetch(k, m["sha256"], m.get("size"), required=False)
            if not files[k]:
                return None
        d = os.path.join(CACHE_DIR, "bake")
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "aurora.rs"), "wb").write(files["v12/native/aurora.rs"])
        if art:
            open(os.path.join(d, "art16.bin"), "wb").write(art)
            open(os.path.join(d, "art16.bin.json"), "wb").write(load_v15_files()["v15/data/art16.bin.json"])
        else:
            open(os.path.join(d, "extract_art.js"), "wb").write(files["v12/tools/extract_art.js"])
            open(os.path.join(d, "mc"), "w", encoding="utf-8").write(core_src)
            if sh_run([node, "extract_art.js", "mc", "art16.bin"], 300, d).returncode != 0:
                return None
        if sh_run([rc, "-O", "--edition", "2021", "aurora.rs", "-o", "aurora"], 300, d).returncode != 0:
            return None
        sh_run(["./aurora", "art16.bin", "out.raw"], 300, d)
        raw = open(os.path.join(d, "out.raw"), "rb").read()
        if sha256(raw) != pm.get("raw_sha256"):
            say("Rust   local bake differs from the published pack -> not used")
            return None
        say("Rust   aurora.rs baked the missing pack in %.1fs (%s): raw SHA-256 == the published one" % (time.time() - t0, "embedded art table" if art else "node extraction"))
        return zlib.compress(raw, 9)
    except Exception as e:
        say("Rust bake skipped: %s" % e)
        return None


def regen_rust(core_src, files, want_sha):
    rc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    node = shutil.which("node")
    if EMSCRIPTEN or not (rc and os.path.isfile(rc) and node) or "v12/native/aurora.rs" not in files or "v12/tools/extract_art.js" not in files:
        say("Rust   re-bake skipped (needs rustc + node)")
        return None
    try:
        d = os.path.join(CACHE_DIR, "regen")
        os.makedirs(d, exist_ok=True)
        for k, fn in (("v12/native/aurora.rs", "aurora.rs"), ("v12/tools/extract_art.js", "extract_art.js")):
            open(os.path.join(d, fn), "wb").write(files[k])
        open(os.path.join(d, "mc"), "w", encoding="utf-8").write(core_src)
        sh_run([node, "extract_art.js", "mc", "art16.bin"], 300, d)
        r = sh_run([rc, "-O", "--edition", "2021", "aurora.rs", "-o", "aurora"], 300, d)
        if r.returncode != 0:
            return None
        sh_run(["./aurora", "art16.bin", "out.raw"], 300, d)
        ok = sha256(open(os.path.join(d, "out.raw"), "rb").read()) == want_sha
        say("Rust   aurora.rs re-bake on this machine: raw SHA-256 %s the published pack" % ("==" if ok else "!="))
        return ok
    except Exception as e:
        say("Rust re-bake skipped: %s" % e)
        return None


# ---------------------------------------------------------------------------------- layers
def load_json(b):
    return json.loads(b.decode("utf-8"))


_MANIFESTS = {}


def get_manifest(layer):
    if layer not in _MANIFESTS:
        mb = fetch(layer + "/manifest.json", required=False)
        _MANIFESTS[layer] = load_json(mb) if mb else None
    return _MANIFESTS[layer]


def build_layer(layer, core, core_src, core_known):
    """returns (patched_src, pack_dict, note) for one layer ('v13' / 'v12'), or None when the layer is unavailable / does not validate."""
    c = CONFIG14
    manifest = get_manifest(layer)
    if not manifest:
        say("%s layer: manifest not found -> skipped" % layer)
        return None
    core_meta = manifest.get("files", {}).get(c["CORE"], {})
    if core_meta.get("sha256") and sha256(core) != core_meta["sha256"]:
        core_known = False
    files = {}
    need = [k for k in manifest["files"] if k.startswith(("v12/js/", "v13/js/", "v13/tools/")) or k == layer + "/patches.json"]
    for k in need:
        m = manifest["files"][k]
        files[k] = fetch(k, m["sha256"], m.get("size"))
    spec = load_json(files[layer + "/patches.json"])
    perf = bool(c.get("PERF", True)) or layer != "v13"
    cand, applied, skipped = apply_patches(core_src, spec, files, None if perf else {"base"})
    for s in skipped:
        say("patch skipped: " + s)
    good = True
    if core_known:
        exp = (manifest.get("patched" if perf else "patched_base") or {}).get("sha256")
        good = (sha256(cand.encode("utf-8")) == exp) if exp else True
        say("%s patched core SHA-256 %s the one validated by the author (%d patches%s)" % (layer, "==" if good else "!=", len(applied), "" if perf else ", PERF off"))
    else:
        say("core differs from the validated one (you edited it?) -> safety checks instead of the author's hash")
        try:
            compile(cand, "mc-" + layer, "exec")
        except SyntaxError as e:
            good = False
            say("patched Python does not compile: %s" % e)
        if good:
            good = js_syntax_ok(cand) is not False
        if good and skipped:
            good = False   # a partially patched foreign core is not worth the risk
    if good and applied and layer == "v13" and perf:
        if node_proof(cand, files) is False:
            good = False
            say("node proof FAILED")
    if not (good and applied):
        say("%s layer rejected -> next" % layer)
        return None
    pack_dict = None
    name = (c["PACK"] or "").lower()
    pm = (manifest.get("packs") or {}).get(name) if name and name != "none" else None
    if name and name != "none" and not pm:
        say("pack '%s' not listed in %s manifest -> v9 materials stay" % (name, layer))
    if pm:
        zbytes = fetch(pm["path"], pm["sha256"], pm.get("size"), required=False)
        if not zbytes and c.get("REBAKE", True):
            zbytes = bake_pack(core_src, manifest, pm)
        if not zbytes:
            say("pack %s not reachable (is %s pushed to GitHub?) -> v9 materials stay (everything else is unaffected)" % (name, pm["path"]))
        else:
            try:
                raw = zlib.decompress(zbytes)
            except Exception:
                raw = b""
            if raw[:4] == b"MKP1" and sha256(raw) == pm.get("raw_sha256", sha256(raw)):
                pack_dict = {"b64": base64.b64encode(zbytes).decode("ascii"), "name": name, "sha256": pm["sha256"], "core": pm.get("core", 128)}
                say("pack   %s: %d tiles, %.1f MB raw -> %.0f KB embedded" % (name, pm.get("tiles", 0), len(raw) / 1048576.0, len(zbytes) / 1024.0))
                if c["AUDIT_C"]:
                    for k in ("v12/native/packcheck.c",):
                        try:
                            files[k] = fetch(k, manifest["files"][k]["sha256"], required=False) or b""
                        except Exception:
                            pass
                    files = {k: v for k, v in files.items() if v}
                    if audit_c(raw, files) is False:
                        say("C audit FAILED -> pack not used")
                        pack_dict = None
                if pack_dict and c["REGEN_CHECK"]:
                    for k in ("v12/native/aurora.rs", "v12/tools/extract_art.js"):
                        files[k] = fetch(k, manifest["files"][k]["sha256"], required=False) or b""
                    files = {k: v for k, v in files.items() if v}
                    if regen_rust(core_src, files, pm.get("raw_sha256")) is False:
                        say("re-bake differs -> pack not used")
                        pack_dict = None
            else:
                say("pack content invalid -> v9 materials stay")
    return cand, pack_dict, "v11 core + %d %s patches%s" % (len(applied), layer, " (perf kernels armed)" if (perf and layer == "v13") else "")


@@LAYER15@@
def run_v15():
    global CACHE_DIR
    c = CONFIG14
    CACHE_DIR = os.path.join(work_dir(), ".mk14_cache")
    apply_profile()
    say("MineKaggle v15 Meridian loader | Python %s | %s | repo %s@%s | %s | profile %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"],
        "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub", c.get("PROFILE", "balanced")))
    tune_threads_env()
    if c.get("TELEMETRY", True):
        say("resources: " + resources_line())
    # ---- core: verified when some layer manifest knows its hash, otherwise taken as is
    known_sha, known_size = None, None
    for layer in c["LAYERS"]:
        mf = get_manifest(layer)
        if mf:
            meta = mf.get("files", {}).get(c["CORE"], {})
            known_sha, known_size = meta.get("sha256"), meta.get("size")
            if known_sha:
                break
    core = fetch(c["CORE"], known_sha, known_size, required=False) if known_sha else None
    core_known = core is not None
    if core is None:
        core = fetch(c["CORE"])        # unverified (repo edited since the manifest) or no manifest at all
    core_src = core.decode("utf-8")
    patched_src, pack_dict, note = core_src, None, "plain v11 core"
    used, forge = None, None
    for layer in c["LAYERS"]:
        try:
            res = build_layer(layer, core, core_src, core_known)
        except Exception as e:
            say("%s layer failed (%s) -> next" % (layer, e))
            res = None
        if res:
            patched_src, pack_dict, note = res
            used = layer
            break
    if c.get("V14", True) and used == "v13":
        try:
            r15 = apply_v15(patched_src)
        except Exception as e:
            say("v15 layer failed (%s) -> v13 stays" % e)
            r15 = None
        if r15:
            patched_src, v15_files = r15
            forge = make_forge15(v15_files)
            note = "v15 Meridian layer over " + note
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {}), "FORGE14": forge}
    code = compile(patched_src, "mc-v15", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v15.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s  (download it, open in Chrome / Edge: best frame rate, full GPU)" % dst)
    except Exception:
        pass
    if c.get("TELEMETRY", True):
        say("resources: " + resources_line())
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not (os.environ.get("MK15_NO_RUN") or os.environ.get("MK14_NO_RUN") or os.environ.get("MK13_NO_RUN") or os.environ.get("MK12_NO_RUN")):
    CACHE_DIR = os.path.join(work_dir(), ".mk14_cache")
    NS15 = NS14 = run_v15()
