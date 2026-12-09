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
    print("[v15 %6.2fs] %s" % (time.time() - _T0, msg))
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
    req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v15-loader"})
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


# ---------------------------------------------------------------------------------- v15 "Meridian": embedded layer + Forge (C / Rust / JS twins) + honest resource governor
# The v14 / v15 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub for them, a truncated paste is detected, and the layers are
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED15 = """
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
N/ofZdsk81Gh/6BXm2SZ9ZngZsP7rqeRkPWB6HZI811j/W7we8LE8sb9J+8Xig11TFYy97yvaV/YGKRwvajewR4wv9Br5ltqcX6b9kvM7+kOMZ+CcVvxH/
2F6WlX+DfAgVjzgj2BdvlAoZT8j4nONd6Z+pvfTvHM9If83xkRXVTu/+U8Y7NJ6MN2V8wf6W4wUZv1B8KeOLt3iZ/bOMPzjekPEM9ZfxBPfn+IHjz7d4hO
NLFW9xvMH5A8ePHL9y/GNsJrAH8j3lKzI+YPxkfMjxkYyPOd5i/GT+wvEpx+MyXuD4Qz4T/WT8xvmLxIfml/GczK84vi9b8A8yXmP6vOJj3ct0Lu/xMcd/
HO/JfOYVv774pfCneFm+Z/7I8Tk+Z3isavGg6Cfx43yB4efxbG2eKnryexnv8XuGR8bzHK/6Y8RDMp7ieFLmlxxvvuHH8fYrH2P4ZPzO8aCkN+cDPL/kB8
snx7Ny/le+I+nP+UjVnlVVPkfx5lt8KOM7prfMjzgf5fnlfIw/05PjUxkfc/z5Rg+mX2j1Gwpfw7wfFH15PtYHmS++5F/G1yzfjD+/l89MHwk/y6PMXwke
PS51H/L7nE/KK8uLfqrAHgQTxGNSH1geXvmSXqj3VP7C+bzmNBDvNsaRK8aR0/jvfJb1R64Xcn2S3xcsM17J+hPXy2R7rp9wvULWM7l/mHx1ZD1F1se4v6
y/8Hhcz+H+sv7G9VpZL+P+sr7F9Vmuj3B/WX/j+gfX2+T8XB9ys8ZF1Yu5v6xnEjyyHizn53peK2xtZP1H9uf6Spg/d1X963+EnoxfYTKLFXxbZ+uIwsKK
L5KeEj+ur/Y2rbsA5Vqq/3reUPWlbH8zV/SR9fO0txlmrHjv/sGfzTzbV/RFp5yqTzbKa8UfvIkEKOfAPziWreZnfrnbAvI5cEn1n8XtqRyP650KH6rHSv
pyPYv7c73PCOYW4i1wVfV/4fc/Iq+Sv5Lf5274kB+un3I9kOvREj+ul3I9juVT9pf1OOov66Evfsl6HfND4rf/Wqj655v8sjxKfnYmkYJP1pe5P9dfJX+4
Xszyx+NLfLh+LevxTD+pPySPjE9msd0f3uRX1aepnvo/o//MP9Yn+cz1TFnfpPq6kh8grOwD13/f9JP1meuZsj/Ll8SP6cf9uV4t669Ht/GgL8sj4/cmP0
y/t/qunB9tFb1YP2R/wCLkeG/6zetJXL+X9VbuL+u3xB+p/9wf7LfhHzzEZ/EORrYwvo+GmcVyBn21g7ooxHnAs1pFdxE3+2VR8LPwH7avTek9+Bvkxtx+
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
PkQ8vPcv6z4s8hH8Xb95wPKr0anSNvpF/uV41PmI7cf57q3+pO3foM/6Qv3LoF4g7ruy/bA+3+fG/s75EvVMo42VZ51Hrf2Nz1dBvrXqj6LN93nhv8gHfF
7A/WPEP/sX4hn8BPunUulIif532uT76Ob8inwLeoh31hfyCe//2r+sfuv8AX/FerQjdHxrv7P8n+MN5zc+H73Vd+T9y7rPjXhEPuB8zvkj2M+CfMDnW9ib
4xH0g3qR6v5Cnxr0ReebfsQz74/gB20rvwT+yfYIzhd8/oe/3BK5lErPphnTz/VMIS/WZ/28+TvLZ52XuT4m8h32S3x/KHXtGX3jvI/6mrzf8fkZ+zfo83
6I8zvyI58HgnzF/gl7Iv6D/AJ/M/tbcD7n8xr8N/Afrp8Z8MPnT3y/gD7HL8bzfo79O+CH4zfQN+vTOu+gXgTyT5AfWT9c3zP4PuJ4DvzJ2v+gH74/jvMI
/CU4P3C8Yj9FvrPqkbI+g/v5HP/YbyEv7yfIT2hDf6F2T9ff0vZNvyyyhh/UWx1tD8/mfGGtD/ms8yb0Af9i+2n6KpxY5zi+lHd4MvbjespBPoZ9WR6r3m
jwPcTnE+QXru+L+hhYj/1N50emx+cVbb/QcdLw1Us8dyT/O3fterocb8iHXP/jnX8xPfgD50ft76in8Jpf0iM6H3mPnqnfjPyJeq0c//AH6Bv+Y/k3xxP0
he8n1r/WD38fcLyjvm9Qj/q/5fc/+2fwff/r7//a3Rl/4vvf8v/33/9WvZbeNNZR0dIm5n73+998H6M+cXsfUz/9/c/x0mm0ayrsu1c/PU+QU7anpbKK1H
r373//N8KTlepOd5RPS5HU97//6+G6p/ohd/Tj3/8Rt3/3/7t//6dbkVPsJ7//96lH99vf/119UyKWCycNfa5nhPj6+vd/2Ktd/HQzMrmbeEe9GqwXfP/b
5xX8/RXXX//m9z/nR+Sz1vpQM+fz/9z3f8qvkVRuLERZLKSzuaLErmrRkK/o/1L6lmTS9N/S/lE5bpu+OnYURCoSIgei/xZSoRT1qUvaXSlHeSmlcuEQfU
UofSbDfIyn/3ZX+v8UxnA77VFfSN3Thj7oKZrjm/X0WIs+87uiM596IdqmDfrWeuD3rmVheuDHd7RXYf1+gv7I9D36M9PnNuZDftBHv8U/+FUlkp3pp2gt
Iw/0RTw6pv+9fNDXe30wf+/0w+NZHq1v5k/zbOSFfsAf8wN5mD54QRvjmf+2pmWNh3yWvaEvth/4w/j3/DI90Md8Hh/oj/sxPtCHpmHrk+UFf7w+9AV5oE
+MZ/nR5vVAD/pgfQf+x/YEv1gP/cwP+6emz/SuJLvhL/BP5g/z0c9t9LN/BfTgH9wf+JclH/zLsgfLB3nhrxxP7/0J8qPN/CG+IC/aLC/8yaKP9Sx/xXrs
f0H8Qj5uQz7Yi/ULeQJ9MX1LP+AX/LN84CfQJ/cH8W/Nt/JBEL+sT9Cz6HN8Bf7N/gH6VvxhPvRt+XMgP8sX8GPFL9Zj+SA/9M303scf+LfiF/xCX5a8bG
/4W+B/7P9B/kJ8JktuygsNrn5N7SZ+TCWyoaQf6l3dnNo4/atK3Ktp+t71H1dq6+xovwilk16of/VKal9PnVSi9pByQ6Ob21b6J4Qq0acvUZ4PevGkk3RD
wysJtasfoyrhZmi9zuUlxfQSRUX7I+Y/N8ZhM751ebyr9SlH9FdFxw81fVLSKhU7qESsRkkK81fH+970dy+kGaYH+phP61H/sZx2rfnMP+YzfdCDPOta6l
kl/ErayMf0MZ/lPedeDL88H+MhL9bj8aAHeVl/47zjhlx/tjP9aEPfh0btYvQ3vZHDbCfe3fA/vnl9o0+v4HhMb1sf3ww/T/7L0cjbzqb8UPsyixn+0G/p
D/NBb3NqX8z60De3oT+W3ymdjX7A3/PUixh9sP1Pq7BpT27k75t67cXWH9MLxrP8aMM+Oyf2Kg/Lq+Xh9VhevX5iV3L+Yl+MX4VnyrYP9PF8XkXN+phv6d
/yR8gL/TB96Nu7z3zDP9ZjeUEP/g9+2V/gj1Y8QL9o83rgZxfxXu0Df4C9yf9f/c2yL/rZnrAf5sNezA/W34RV6W/6QXywPBgPezB/bF/Mhz3RtuJtH/Hb
hl/4b+DfPJ/5Az+Bvlge+Bf0afEPedm/oD+Od72eRY/9AePZf/R87oe+rfjbRtyaWQ/yI16ZH9jrVZ8x21+ZPuajn/0D4xf3UMzoA+uDf54P+S39wJ6cj8
Af9A152N+xHvzPyh/gn/vBL/QV6NPpjBYpVe07K3Ut7IrKmUyWY1UqlbfqlsxXXWc0ybZVoXeinaiyL7nO85za+d5kTDtTpOo57VGTWPVzZXUdnsraVeor
VYp1Dur2kql4TmuUuavS7kn/PuhYUs5yptu6n+f3x62SmY/1vWlrp4o94ueWiRZ9pzm8+mZ+Zkvt05z4Q//1cNG/X5ncPFXZXebqGrlXFNMr6aINPH82za
4Mvxtf/35rujiqwlaPx3rv+OfxheJ+pm6FGPVjfe5vPpd8ZzO7KlWIhheGn944m1PVUnxp5HkaavqYvwiVfWcwXtZUcfewNvz5C5IP/ITGl9tf+J+eyx7T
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
/uAf87neBfKBpU/QhzxcfwPnB9Bn/Qf13YJ6QKY+EL6H4T+gx/4R2NuqV4X1rXjj9eBfqFfC9ShRXwj6C+oVWvWoWJ9oB/zCv3k+7++wD8v3Vu+Fz1Msbx
DfrE/oi/1f+5Nlf+5HvLD8wXkEbdif98egHhp/j+B8ge8Rq54L50fEo1WPDP4RfB/zeY35h3/DPzGf/Qv+Af3A3la9FvYX1IvD+cCqT4nzANeDgT7Yfm/5
gP8+i/nD3z+An+DvD63zlVW/hr+3oO/g/Gf5A+azP7B/a35YP5xfAnuw/+rz8Q/+nlbwfypy9G15VPpb8if9RSUfZkR0/voeyo+glJ7WaL/t3WI/+PvzTK
rXov1mc3n5Sfnn0fxdxbv6vYkflP88rNL3Uj+b+kH5s5Xhfffz8m8fKD9V5vWftH95sX10f9r+2dKw7alZZH38mPy5VnN+VOH1gExRKWZ99ct2elDWf18z
6bgqMl+0uf1+vOpl9d/fxAo5Mx7tf6Zvjadt9cnQt9Z7Ty9Y/zf8ot+iZ9EHvff8B/R/zd8v+bHo/1If1np/0m8w/2P6DeR/3/4j/Xfyf2z+h/j/5Xpfo/
cfab/n77v6+NL8X/vje/u8989f6vc3+v7nePjT/Pf++zf/eR9fH4/PX/rjx/o/pP+f9r8P5TOL/8qDfq+m3mr4ziB726lSRr+3U69UXGeUXd5VLbN4oP4O
7aetbMtVxQdnr66desV3JvlWTBXn8aO6Xh71e0y5llKFh8lG3TqdR9eZ53M1VW7Wb+r20K57TjubbavytR5Rt3nrUTmrfK5P7aeIuobdmnL62eVKlRb5i7
rGm3WX+u+6X783FH6kfi+/yqnSg/Oi29Q/yC6PxI9+f8l5pP3upZivGXmeXFr/uZiL0XjaX6/OE60/yS1TqtLUP7q59J9cx8utasTveqOup8eaR/y2a4a/
fFPffy7cj6qSofHXeJ3mE79jVZqHryRvg+Sl8S7R69B6nTatdyi0YzRev19zatZcWo/2y+LT/qhug86j5zwXiJ9qZpIifrQ+xrlsTJUfnLu6rqtV5czy+r
2sp7hP+nqsK2eZI/kri3KC9P/UUM4030qpwmV/ULdyh/jbFHKeqi7mITN/mGuRPp4uz+o6r1Z9st/tTvY5nUhfDdLXNJdVqpzR71c8tEhf0G/pIfxi5Jnl
7jmyF52fbuVWw2V/KF7zNP+prOuHZG8ron/S8nT1/fv8iuY/XXxar0br9XLZMfWHnwP91MieD2TPi0v6Jf4V8ROm+fm2fs9I88frdXoN0yZ9R8k/euQfm0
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
2SEeNfQj23bJ0H/s1/4hvsYD4if8/FRz0/cNnQ+a5f1WRaOPFT8d3rTM70lLy2Hd6Hs6HLyo8PKR9sPs/v4P/lUKvfnL7ED2AT/ZzO7uKS8Rjrz6j5b/Kb
7eqNjzoO46oQX5wzyZT/yD/Erbk/lLkn0ctaDz0PxA9GIhsm86v6TziZfY38x6D2/6Ko2a1Z/8vfH/6XisH+ueGpdvOxVrdY4qvV5UvpOf65dO0Vf1Quao
bpmHnkrvl1VXrar3kro18/1P/76a6dXy152KZ+cvdCqcuHTqiuXuKnw9LVQof6gpNShnx5/I/7lOKVtTUXIbla6Pyx7TC531vyed2kVPVfJNT4Wba+/T/D
bKo7KRN347XVX6YVDymR7a3/h9+X0xmKh7NVt1ndt8ufoaf78G6NX35R+9LwN6zO8PXtUI5P/BKBD5/wX5/yffJ4rf+7q+xlnXl6D8lI62/G/YK3e5Z1LK
qV9mKnQvUz4MRZf6bep6hD7tK8VP52uml3JOU+JvXvet/Ke8dsVTKt52lWrMnz/jD6HG01ap+6Dqq1j41jf0kK/92zWmUpP1WKl+8/Pn/1w0vGyzvEqtGp
Saw5S/mZ763v0it/ZYNvEE//8SfxL/Iv9/SH6B4L89Mpf28vV7d9Ov/ej9z8i4/jd6mVvnU+f/bKZ/t99vyji91V/+PijVa6mv5ZfStFs1+8e4c1q8/n1D
a/n9v9+bdJyN+d7NDnLjn7z/G+/SeeKnvWC+fYj++Hnyl/b/3fdYzN14ah4+rFS0/vykQqX21lPTe6KvYuliX6V3NfqKWkWGdGg5Z+l79Vhf+2oWroxVPN
3TpUMeN67q3wZKRU+3lkqnnja+Gt4S9H03fRza4yPO1jX0J/dDW8Umoa5Kq+aGDlXhoaeiTrSt0uAH68fPrZFKr6prV43vQ1clGqOJSnuVleK2RR/rRScv
TUN/GakcWR4evwgndja/g9shZ+ZjPea3UR2Y8aN7pcbyhHIt4nodOdxZfqYfyB9yu1vDf6ye7Bh5QI/1B3rQD4/HfNDj9aBflh/rtXs7l9ssL+SHPLw++A
natr4gH+iBf+ib7QF9gb9QrbP1zXgtP68H+7N9II9lT+gL/DC/0Df8gdvoZ360PZk/2Bf24/Wsfqxn6d9vrI19WH9os35BH20eD3qY/97f2L6QB/qF/Kw/
2APz4R/cxnzWT2B/y77o5/kBP6y/oN/SB7chT7Aez4c92N+D+IE92N7QD+iz/0Me9g/Qg35Zn7Av5rO+An1yvEJ/GA97cnyBHuYzP2iDX0vfgT+y/bmN9e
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
w9/yG/pZX/BvxOPztrIy85Evg375PatAIBD8+G/cg99Qv/s9ltVG/v3l719/8L7rb35f+8/5/6fv236X3sfm/0meL+137+31J34+Yc9f0vuTvT7xe+lfyv
un+R/yz8/6+5/ke6+f9/b6rP1+xl8+pK9P2PPj8fYJ//pT+7Px8An7fInfz9rnQ/FnyfMbf/u58+6f9Pe1eP9svH02H3zc/z+xf3zD/97r60/2/ZA9f6nP
P/nnN+LtQ/78G3k/tD9/LD/+ST+/jKfv7idfOm984jzwm/j/uP6+lk++pO/f+Mcv+fkEv1/KL7/x93/Wx6/j5+v72yf867P6+6U8f8ovf/KnP+n3a+eFz9
rn6+eZT9j3Q/x/TJ8f968/5fePnU8+a7+P58eP+fs/n29/Zj/57PfGl87HX9ovP3a+/9N+8yH/+E08fOj88aH8+dn89rXz5z/Hx2++d770/f4JeX+av9/4
02e/R7/u/3+y79fOMx+378f4/7i9f3p/+1i8fch+n8iPX1r/Q9//v8kXH8o33/j7jN/sHx/az7503vxs+0/npT/l/6/l4z/Z+0fOn7+Jj4/L99nv2Y+dR3
+Ov4/F52f/PuZDf3/x2e+vT5wff+77/7v2/ph9vhRPH7L/Z7/nPuFPn4jPj//968fyzXf3rw/tB584z31IP9+Q/0P+9Kf9+RP6+uz55OP+8o3v6w99D313
//xEPH3j+//j58VP+P+Xvr8+e3787Pn9a/b8bjx8aX/7kD9/Np981t8/5q8f+veMT+Sjj39ffe174kP+/6Xz5Gfbn+DvS/vzN+LhG/769e/rz+5nn90/v6
uvr52PPvv9/K/k/+/ml+/672fPJ989X/xI/v5TPvmaP338+/9r/P7I33986fvuY3/f9qXz1DfOZz9in/+0v//g9/+X+j/7vfkf1P93/73y5/L/D54Pv3Ee
+On8/tPnix85f//g9/93+f3sv8/99H768e//T3zvf8OeP/33Q/+ev/+M/b9kr8/mz/+0/r/078M/rZ9/+7z53fP0N+j92/nhB+P5s/n/638/+I3v/59uf+
n7/z+T7/9z9D51nqllLzGVe7g8qsuplvOceu4hpTLzQVldBsWs65Qyl53KXCYVdZmUsq/9aK8rWfW3diP3pLgdXpQ7vr4kXNKXfrsqPCx23HStFemrVn7R
UuFDteua/s6mbcZXW/RHbk9LHS9daXVdlX1a15gfbhevJ0/fjC4rZ1y8KlVpdQ7qVl9V9E32G/Uv9jN1vUzKrrOptHaqfKvv1PU0LilnUW71mZ/LvppznW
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
AIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKB
QCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCA
QCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAg
EAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAo
FAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAI
BAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQC
AQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQC
gUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEAgEAoFAIBAIBAKBQCAQCAQCgUAgEA
gEAsH/h/jf//u//u//67/8SEJNR+eRGh3PkeT/Gi93/2t12u/+6//5v/6rd6vcp8X0y7BVPpW3zcNk97SsZSu7ybZwn0TS4XHswW7fR73mpry8LAfR9HKw
veLPk+J1Md6e7/jv2+56sk2vRjeit5supsXuDWOihZdhVq8xvQ36w80Yf776Q4vmuJje9WNNf8J9Gz1uAjqZw3jb9cbF7mK67d7N+otxIe1Pth3N34HWfO
lH0zeWY+qPi01vHKuA7rC4WYx7JGMw/j7epmO6b9RrGHkKq2mpe+/HGodhEWNWg14jPO03PNLPBXSi18UkVtd9y8l2sxrxn1ekm+20uHkZBvqy/1ugs1hl
Mdw1SZapN9xV/DHrejvtV15orU0/OryNo4kw1tp1b+NtYTXsprdatinxPl5q2YaRyTaxGES73iS6WbO8wX975ZX+/20QnWv6J9LjAvqNVjQvh0Evrv97eL
xrBjR2Tb3GK//oG2zTYaJzfrVrYJvKhnT5Jte0WDiNi9quDdhmSHadRru3PmlYy0d2jQ37FW/GPrYZ9JpL0uv+zS9KjTDJvXmjv2uQPzXZL7uWf/TS90ls
DX8cR6/rfrRyGkcbR9ixT/rcpLUPse9ttZwRn+iQHFd/ED292mU1uj9Yf85bfy5bf65bf36y/tyx/jyw/jyx/jy3/gx+V+No4WTzO4kSb7HmnvwNsv9NF9
FGZPp3XaxGxc192LtuOJYqN/LfI8XleRxr3Fm/b/+N149217DfrnIYRM93orsf9RsbiqV1eRN+Sw+70Xnpz5S3P85nkcT/mujcULvt5247nP5v+39P+3l1
+TBv9yjOOufFMDo9DVuZaL3dmZfXkQ3F6HrUK7yUaUyt9TAfbik/RDvXRiuxKmcf9tNVPlwuDiknTDe1bf1ULpGue535YLcJD/u6Hb/Pspkt+TW1y/OJzm
WljM4BB5o/r+bricfWw5H+W3hUqmi/vteymZfxLXMa9Srnx2Wm0t40C81wt1XrpB/bhbVewy8XKpFJ7GlefV17V7lXW5kzxQTxMz1Mt535tLjYvOPnkF0+
/L/tfcmW4sqS7b+8aQ5KoslMBm8AohMgCDoJaYakCAkQTQYQINaqf3/bzN0l0cQ5t+ret+oOapArI5CQu8zNtm1r3OMP/TONhuE6J2Ajxu3QvXaKtT74Kx
o33IdG48tbiWsB5jVwejHrQTcE9ky+whR4upt8mYz7jelE6zXMTlvzO+2b2Z3s3cVYjt+ATPGMUvsEjKfxaIxD2LWiEFjrd8a4Fscexh9FYi1ILnjGwcfY
llE5W/RZJ8Z7Jj/9UgX3X78CnnOt7C56myCtX61V4xY6lchdHA7+woYsrajftC5mZ5J4KeTdaaehsaFnn97wjrCP3WDRg12EidnRv0KnqrnQAchrjzX4Cs
tWBLyq4r4NvQ/e8bbstDd+OYh8p30RMhRzBUZDZ+o39ft8Va9hDVK/bMNfNfaek+yW3fGfIV1vBdEbPau8icJtAlzq4T0T7X1a3y+Bt8vFARitr6AvsM9G
Y5ZeoJvA7s78NC61Ia/fWH9g5xb66kB2kDdkunqfNi6Enf1xQYaP/1omjQ0cqZa8RYw12ESDtLEGtvPP0ImG2dQiaz3XpY70/F0DGNI4KD3BeBuP7L4z/P
K79glreXIX9cgvuXK93atFY5DfNOKy2Y0i6ErFbFpKB3+a7RO4QE33t+No2bEPXinWoPPwo7WTN71E7H86AucW+H3pVDfeIor63ehPmJKt7A/9tXUYkL5I
nRmXgF8OYR/WvXNK3md6yXWuOtYthn3ovmOfoXOHXMcaW8xxh+srsgMhI5LN9QYZfYWLcc3sBjXWX8gEPu6nN9MiB3gbbO0Y49SEHQ+T4KZBJ5Izr0XJpu
8DX4fkN+hnDTq68/h5Q/w8Sd5srW8ae14TiSeR12knxC/oM/CSIz0zxD+SN+vL4pDQ//CT2vM8JvSOScjztGl9N8FND+lZsNkkMHSyk1OuN3oC3hDBz8FX
1vdzLenaLXs6m9ZpjjFhRz9tJO/Qy1yfMnmR7wAvsW+h8Y2e/bf+NTqzxD1ZTot1ycW6hE5yDA2d8GK7XMTgUaxTrIfzHY3f0MISbLajMxYCpw70XgXcK+
JdG7wvVXZikh5DV0YGZNrtgWMm26Vjb6CHwK7hfuAcYBMT4D/pevvn0tF1PBfY1kgC4CLsB/yzofnKLkqn6gB2BD2BHl/ZnsDH1iG+5xMulk2B28Aa8MdI
6QrZG971hrX/onkHqwt0CToh5Y5xYhfvBh6C50KHgctuaXgEzh+AhdCXxpzGfxgrWi4s9jWYD3QG72DESncOeB/CJfBcyI0wvdOrSow7YzwNeqJD5uXlYr
JX2IfxIVPIYwc/4FTOyofQGnlN6HInXLtp/TS7WdHA0aGPw/2bUyW5loCNp6Ar9RX4C5kpXZL/V9f8vOa/MU+AzfVXv/tmaSJsaNr4mLdqs6kdf4z12mym
29OxBn+1rl9GzXp1Vt+vgVtrYCS4cf13UJ6AR1S1wTb6YaywdlusIXHS5hXrAl+XVvdv0fN34BtWL79Dur4NzstmBXNKzm4JWAc9eMt4xPjFNYzjzF98jn
ilVI1943kO8IsHmgfPAdeA/bATcM1WdWbPK5E1M4syGU1aydRsti7Welz8vDHTJr15AnurF57R7jVwvz2H/x42H+7Xa3iOq+G9N57j4V1h85oN/2Smxc9m
87Y71yftuVGvDovzaw+tmd5oL7Trm2lEp+GslQLLXlyPe2ZzfBnN3OL405k++RgTr2gGN6DFdbhuXWety9M9mHtpOIsq1m1eouvGjjH+4DI/Gt+spKaZrY
nraNXW1O6FwJeWk5xYTovZsQ/Zko2sTcR5sG3cM5w7mt5w2sP5xG7Q/SPxfuABm/bb6HJgO146FvlFzZp5H/je2wTh6WxDMtb9TCZt7Wi2ap1sPPs0HNvx
DFg/xtiEu1/9FXPdnwLX9A1ioMQtTw6CZwnOBo639XbDBP7zCBzZvBuHTX9W+WHNXPJVsG1bIy4Cv7OGzvwZPM7x1sMc639mmmeN0v+6b6AYAjxbHyk+in
lB/l/e1rt5i8mN+LdPPM+446RHWmcXnDvjD51apb8LPv3y/kB8Q/iXxoV4OfkRD3yS+K0HrIJ//iqspZ6/B/Fxzy/o3Sf0vWS1tV9/8x65rDt2hfIC5I/d
UnKhXAe4yo3eL9jZZzeNz4PS+EB4CHn/9neXP9N51XFKk5DlvnaZN5jd6/nDqP9+m9bT4Wz+x5rhf+iJNaXPGhuzealhbhp45zdr0uiM51erqG//6PoU1g
QcFfGNcwVf87Zmq/220Hvv4OwncG/8L+QLPQcPuZ8H5H8OIbsF/Bs4yAi8s+TcoutoNgxHl31uG107tyXErsGipw3X4734vqvR98PVJnq/wA+Je0vDNu7t
Et+tX2itmdfatjUjeRn1krU+goPBxwnuvndX9R/grvCN+M66ArmZv+CToBcxxyH9jnkwu0fIzgUPdXEPuNYKay8/D/G+kHlqGsfIXR/pGq1dajYrP7AGB/
X5x7SR+N1hwnPjcVq/imOaXeKG8M2LiR5sKxgrf/f+AnPaaUWMKfmlZEPYAV/9AbmuEJPf+l3va+mMaV70rII8IpIH4Vj01oSe3OrgJHuW0YhkR7HkCnEI
9MPsbMTnwDHoUcTYgvkvp8dPxJksG5OwrH06LKb8rvk8p9H+ne2C1hLyETLQ+sCcCULMpa3Rs/e5Hm72fcyjn9Yr1myT9qf1H28r+ARjo8bJ36FTrdBaIh
aAP85w+kTvoX6fpxuSp3i/TvXn4/1zEUMUvp/d/0vIqHF+bx6jd47jqj9ZNmJdmF+Cw4h1Ix8ILGXdat7rk8d22ZiO55Me1C7qrdxolpCN1aM3o5HhMMkS
/qEHLPHl9c++TvJpbEbCh0QUJ7E9I2awZgFsD7LBWvA8OohPmxX6+T/Ez3v6+ZPnJ+Y8Gs9/q7XcEjfsC1/zKecdLdP6b/UuuOeznx5zXZdzW9KcDOGXMW
f5TDwDem3Rum7a1qx9+mRdYAwwSb7CjxtaBP8zs8X1P2b+TDXH4ryual7BlOcFn0h20cK8NgL3hK7RvLEOWLPOkeYm/CS/j9BR9n3t0xV+77Ogo9eh1FEe
T+DHYdKO/cAmjid9cOkUZnq42vySfvQffNbhr5/13TvP1DsrPK6TTWCt69n7sx8ot0Oh0/adzRXwLcU4pCdFjDwE0w0/L5wdH8e/ZTJP2Z+wHUIXbkoXch
9Gvsald7shDkCsNIn9FeIi43ck/M/mwL5T2C37zeF6Qr7mZglMLHyW3Ein+wXM7i8sZfOz6byCsTw/0AVeFPzFYbkYXgP6DkhpcDMFns2A35hHH/xz2Iz0
4c2zCesQy2LszUHZ8cd4f8e7/A7zuaKP3yOerxTla3YJK4u/Rw+/7xXe3j2H5Ep+z2w2KqP5HFwyqI7Xbd1sV6J39XnTbo83w8Zw0xOfr8Tn41vPsDbttn
WzdYHPUbSA31kaUpegL/j5D9n2e7PXtObmbXzzWiF/3niHfe4l9tJaEqep0XOt9aY8nvVa1i3R+fM2fA+ezRg4m7P8EatRvI3YOnr0OcX32/o79+pOY8o5
UDzO10aE08ZhBb/LeQvyz/69f5a+nP0R5h5drblVnbQs/U43EZe8b20a55BhFdlHpwKb37A9vGfz75Ff+UXP7K/JltwyZA2+xe9Ye/1OkypiZMQSLvGTNG
ROlvnMKEwvnH9R7yHWYPjl7+g+fo8KvVt/G98eeBNxvTK4Junxq1xXmfJAwQrvCS6E+JxzeWHnN+VvYhOcO9zaR2VHQu9j5tBB2T6/5mi//5gsr/kfzlVN
D8BDe4TxE8SNXyJn95hDtW+vxlg2oevGYe0u3F9/PQbxuYc1NQ6xW7J+fcN/WY79HT8D3xt+vk8bJdjywd0mR3CYqtlpr92yfQqda0z1J8RujDecN0ecjD
Vcw26/SJ84Hr+3N87tvJIP8VWZK6X8dfJezG+Dc/sU06UyNyRlwjyoy/mg5HteDJk065HKzRGvpfxwkDIPZ18o8/1qvsKn77L8HeVzv8Ly8IPecVE6fLmC
m4LbkQyITygeYFfCdi31ywHpbzTd1lbEk5mLU85ma+29TrL1VnvEraZGWOgZG4pt8J41yuPGJMNwm2y82V7mydq6j3jPY85HNQDIHBybOJ+VVE6jjNMIWX
m7XiziQ8oXkLx6zMkp98+5LdgD3vsEzPmyZmPS9ZvKkVFNT+WmVF6r3xnuPWf4SfqPzyBr+8Y5I+daJWw2O4V8Y6d+eIjLsJZXzgMUdODmd2oXbyo4gpDH
RaxlJ+PECq8KWFRhjrV0EMMwz4IvE5zu4IET+4gPCKvAK3Juzj7fSskf9eGHir7WJwxvJSM7OW0WU8kv1670QT3E0naKe05/9Yy+oZ/70++ec6gZ0V1Mx/
GumT8vyusJL/F5TzoqdDw4yvzD5d1QnzV+DqSuMh6I65vlwizGFVJ2vYTWHfKbzVq18cSuWbPbk5yZK2Hcr3firYKbUb4hHABzEJPT998mycHHmqWLZ47y
d3y1z/ao8FnyGh6r26gQT/XLMXFOysNyTBBwzNH4ek/A6Wbq+8mWcqX43m+y648ufADNzahfEG//xncRf1SoNpBfg78J4YvcHeXdjoq/POtY12KcEPoZcf
zTd+Kbk8bKTx6CMscpZZpvUD6ExJ1Z/jlnFjpEuX2ORfHMVWPlLYbggOJ/fjch/we/x+skfN+KsRz4qz/gb+YjflIexe9uBE50vENAcoVuqtoMsHRNNa4Q
OuM57TU4B+WJLxQvwz41YIpOfs4zqD5V3zMucE7gN7heheK8/bTVu8sf9KcVXgeZW6B8DtVgv7KcO9f1KFa+mwf1N+DZdslb9PAOPbwD+Veae/uTakD4LH
WdKuao416b65IhuIJf9sgPfxGGMA902oR/Z/jLykjilks1GvY/p8RbNG4yJ76GPxe18a6LWJVqirXLYPWUa/neLpNa7Kf/UttUPxfkJnlXYXx3y7Ubjp2E
n3OFjeEdl04tLcT3r+a2Jv3i+iriC+YBNvF2sjH4FI6tGz9H6Qv9h+370vZnFKMaud6TzdP3s7xaU9ljMSdxVHHsp8hJtN+e7F/Uz86ER+I78G1bN8s39J
2hD78KO9KVbcl3zWxf+ADOncHfMJ7A3+3sRNmd+WTTD7mMuxiHchuFOM0R80EcxT46pJhsJXKKWYxsazJnYpb6s/y9gvQ5z3KfHyKOoeIk4VPyuFz6jpl5
KL4H+TY894fEhkMBy2/qPsRLYvxHHFnJa0XMlfm8/rbGeZqZ5rlOCbwt0Y6M/SuJ/YnA/ue80z+wxv8+GP//H9vJ54HDkU5TL1jozNXYHLO/5g/id6zrHx
VvC91MRL63kI9AXJy9y9/qwkNuknEEdnoXT4vcI3SlVqa+JMHT4r5fgh/f7BU+ae+GwqW7tSzTO01X2g+OvUSMAX3Zn95EzHDkeryhPqPa/BNP0FjHKC/U
nfwkHRK1+yM48l7EjFLGdzhB+oOxQ8oTUhzgjGmsn+KzvfrsVx7/ZbGpJnIx6vdE47hexEn0Pe19/VJv95Z6j+2DnnQLetI9hEonSC7LZsMP28V8SMwYAz
0i29coF0j9G2bzt/x/H6lrGZb8lb0lQ3u2znNoBWzM/AfjUM4T9jwvjmMCklllQL6KODfHkfEn4zrljzkn1eC4tIhrBR6j+KM5BV7xOIU6XQG3+oMZfItT
9SleVbVIyFrl5jJ/JTDSigZFbpoS5nLNROSLirVA2ORcu77NW/bHrPX7kM2Tdf9pDc/u6vUa9iUeWQLfs7Wk/4W8hn6uM5s9rflgWr8y3wfukL69Jxr9T+
+6D/Tjt76Wx7H/0XupDqIV8StyOY/aSkfskyON7iedgczwflJWTTFvt9QuOeVJMf9Y4fftWAI/Se+MOrgjrSfLOHpLxf/gc2shT/DSV3UMioN15kT/ixf/
ArxQ8y34BGB2+8Yy6sSn5SJi2xV5kctDrWkCO77nEiHlOA2qCXBOXujr7OVcC/xT+mbyp7IuQLUQ8svkU8fz2sd8Vd/2VsRv4Y+h+wNV/zfcrZDphfT3JL
//q5hbljF/nNdgHvFtr/DtDz0H41Edfka/P/LGYg6BOe49Txe2lV5EXpDzv8zDsS4XqUvgep1eHJTmzI2Lsltyv0ws+iOAOWoefeBDD3MV+Mh5k0Nf9Lwh
3ukdoKev+ZqqrQn+KfL1+X0xdIHqifpwN6d1yjip5AF3uXXoTvF3yT2jQ57zQqyI9Q10xGw57nNOFjp2o/hmsAgT7hulPGNX9EH5d/miSqFHcEg9BrRGIn
9Y4JiMMc5wzRhD79BpSZ55n+8It7UD7PoP9ZAiBktlzRO8s516ymZbhy/g85+pqDsITFklcbAN+JmilhT9GhVsXNi2eaF3W+i12ztixkXJS8LOcL+g3up2
LfY6431vQ3ZYTd67kw/iOgPhk1K/HN4W5UYSJLU/GO+Bz9FzK0V8Io6VIub8HN2Pz/WgYF1XmP743F+Sw6aIqX/cPU9+l+1a4NizTXBdvJFyvWdFNmdeYQ
/pfd2P8ZJzn9yHQLGQwGe1BsAO2AHVszr2kXSeOV+p/YXvwjbw7jLvzmub5bwaIxsc9DF/JdazkcKnfwSdmGxoT/lNxAx9FevKzx/qLrKXWuSkSFaXZUdi
XJa7FZ9zbrepiTzwTfizQk5V4cQredM1baTiaPh9JeNCHletyZlzp7BrfyXrxNnnlWi4Jl5NucZ6SeYXL7AJ0oEN9zF0Yh9xY1gY6+Ryz1dWYy76roOqG7
6oiwisUH13berlt8HR5/se5uyUdOq55v4iWg+qSfjl3qdHOYTW/pCteYfum3/2IS+xjiHs/5QEq7jfn30zn6xOw9/N5lSYC2SanPtdmkeSzYGed1+bm3yF
To9yz2esx0dYah99I2auwPXd7pD6ZdbkU5eOjlilkYBLaJx7oD0cem2HWIWv9VvgeNpwsND0t9mmNp9p1d4YON7bjUlPs5gmNKpamNRunmOxLx7sJqVFqS
p+R7zkTbUq63XOXTZ+2Was81n/h5dw+k/OUW9M8X97rg8/xnrDtlvJELy1NzH+iflGe6rdngZT7X/yH+UFj+5C1EIe+ntkLa0HP0X7csRegr7iFRmWX+74
jOqjLdYa+9trktUb73nJ/A4b4WfHhBNN7lWYCww+HD2H7TPn0PMW9zIQL5Y2W8yHHXwneIjH6n/6zjD2O9cvN43++B37DC4luZKwS9NJTuSnspxKq0q1av
ZL97xN9DfBVs+yN79EtkJzURxC1NBlL3pa/w8z//kn8YmnHEt3UlF2Svz1DXKhXOe7wTHfX3Jju/k9L1byMrvje/mBS9IcbYov8Bzl64q9HMFUjdOiOOKG
+Vwf+dldHZR7X0iGHLPsi7FUn55BuS4Re82JFxN3FbWU1n3eEvEhxt6KHq1sjpU+f1divqH63zO5rJX8XKpFNInnWwLj2qf1Io9BdD85cTzFcTX1i3VbIk
6nfjA9i8NqRU4r9Yo5CHBhR/dSbiefc/w376SuR+J6c/zrRT8GOG29Zhb15r43g/xg7JaGnG8Q8bLN/RSI4TdkI6P8M+Xj6Jk/mHdOqf+d+44o9lPjX5xb
I1Q2KHMZWPOGb9mPOY0k9uFzgvYxzeS5HcYh5Em9q/j8thC2qw9nr2od0I3b69wUbOkI3vEBvd140/jRllXM2WD8fqz1thujSVpfzYH5Ju1LcK68r8t1rl
/+NojeZT+pW4IswA99iqEK+6DAbzY+9f13Eo16TakG4U6Z95wxjx38he5Ps9p2UefSrEeHOFuL+rtM5euL7yC5TINx6T5HbxZx7L6XimWsdDPjFD+Y94BL
ALsl/8v6/Qo5lpj4Evf1IXYTP3MNmPpVj5K7/3v4H6ELc5Zv2E0uHriVt+I9IDrVoyHLNfhjytyllKydWxyO7nteiOvLeF/mGHgv1PDD21ZLA9mDIPb+9R
L4pjTc2tTLR7ks3v8z7UzSb/tb5R6hRQm+wxnvFbaSPlG8FBBfBg8ocOPi3NY0B5W3m2wSawL790QMzvUuir37O/HzG/cDNuArY8x5soePWgVbcwXM+Kn8
kbDrKPZWBV8layZznr9teognluQXXvjlAm8t9AKx/mT5i9wfE5ZlsUyhNuUxP+4b3l75eYoll9zrfIlobrQ/A7EQ5RFOnqOv/QV8nVEFdw7B0S60l3Mw2d
SmE21+NcEhRob8jsHf2Q92Af9+lwOZ01wClhmeRWv+zT2cY5LPEXmc1/eJa/J5vNcMseU5hDxoX15x7RRP8LjeMN6ruBhrRD0V4BONLdaJvnfuTzOdI7vH
HNS+NNi4c0UsxDLB9bvnUF/0mbFA9tmKWo5HvBTfibdku9maZ3vdvsn3C134CErtkpf3gwlbgi8T+pXVBPP83l0/2JD6yV7Ed+Sfsjom66Owg8bvD6MeS3
0+ZDGm6J8RY3cnJ/gKrrWx3yhVL8GWap0ucFm/FPVJ/F5f9RbWmX4mPRHjbJ7tifgUOFmfng89NHch/MHmpb0whyjYPvWfAV8SH7FpaERb1mND5h2d2hbX
ieOzHgfdzd/pMfW8ncNUcY6Af6e+tYzr4mfq88t0cyry59zTRp9vc/wSOR3oJNUAjGpRr9TPoj9Qcb3OI1fO9Ry+pjiO6GEqUb2hsQ3LvQPHottI4qhN/V
iEQddct+tXzgF2vDLWTINeSU4CbG0CfzsV/HNFrIrYV+R0hkcf+tLH5yMZA2NM1g1/S/tGYg3YcJR4SPfIfvwe7b8syeuyv+bfw2eNtWvvoe/p0b5o/+dH
kApf7joW+aS9y/7+EIfQk0c/skyfP6O9UQp/7teX/SPFRftluinkzgrcgfYu0J4B8Er3lu0TEDmI8iT1t0PYSUz87cB7ejG+v7rDYHHNPp0XYu13b9PgUM
gbye/SnosK9zHf91IRJ3W5t+VF/oDl4xn/Nfl4nZrO55PQ3qIV86xHuYv9m4veblG29uK5beIAn4WcRgFDLfK51Ne47XetA/fqQ+YiPr/LhR1pnX3e65Ts
OBYu6QdXp/XAOvMZF7J/42kvSO28oL02W03Gepwbi9SeEPYJnMOrXVTu6LEfmvLfnF8w4kecFjH66rAP9BrtkT6+7oclPLEUjy7n+TvupRU/y/hbxqMqh6
byeAV/9YCN4DwkU1HzIV4DvGtlPlju1z4WYnze08x8QsQQ1eycBa7VyNyb7Jf6lqNk/KSbc5O7nlnZB3KfA9BVDqDAwQOu1chcgKxjVv7iu/E5jx838h2i
y0P9jfLaJ9FDZe397D7ES6t7ro5nIS6gs1Zq636ncpD5TsLUwhwEh8Mz1/kzLxlPYE5mtPdBKvwvy7psn7l3wmhzncQy8mtUMyxco7EKdn2/9yjHnfv9R4
V6WZnrmTnG/FL1MVmPOAaIUbiHk/aXdOIb5Rif65Wc95hN5i2ySf5/BP8j4hWqHYg6m+x1+sU9WULnmWNJfXmbbC4P/T/frPtc1Myw9tneH5qj0uu7Po7Z
UcmYnv+trITttJScrsV9WsH0KZfz0D+Z7TGh/TMcR9L+zLu6IvPx4l4UWV8v7rcxOG9Q4Ll3e25kLbson4R7PANb5z1FI/VO+Tten2oDxbyPyB9T3J1kuU
GF5bv6Ma+z1v9kOcCW15u1wEe4DyyPebJ4J5f3ttjfO0tsayZz7ohlkmUabyVvhr7Yg4VmjybMv0TsP+OclKeBcx8l/3j9PX3YtqUtFd/N/StbLWDRTOzv
yviN6Yg9iA/c5/E9JL/nPM1W7MWPV4JvFfnbRXAqo3WHfzOD/d/WpX0DpfneY65Lcdl87/Kepof6jqz93M+J1uQeV2leec7GfLnXROY1sjMgpD6Xn/MzL/
ccbDzaa7HVD/6WzkKgmGVYpbqNJ8agOmvKZ7+wHsPXI2YHtmFNr9X+/R4H6d+sv8r3PmE9YxHvB3jmTu+GynsyHpUhtwrnPe9sPKthi1r4jfYm3u3DfKqF
Lzv64d2IyuH0oa4/jSuivmsdHuv7fa7JVzDXDdf5rVtbV3tn5fOq3z9v/O3zxJ4w8by7OqfY/3Mdil5QeuYBeh5zbnS1yXO4Ej9ELw/1OtR1ukfsk7JUry
SPMUzF/XQf9Z9IblnhmtyaYgXqizIZdwq9C37RvkQ/Bvfg/BT50+Fr/7GqlyzKmzbdG/dZFePo3B7WEs9E/OPQGUvf8dBijBvHIrcsbXvXSLknYEXneNA5
HObRNHo64u0d7eVQ58i42/ant7huXMc+gav+Bv4cPerFoL6Vkl19W3ix37UT06icB8n1bN7Zbj1VdouxDnSWm0v8eWHtJV955L9r32F/CG5+vC5mTz3/UX
F8GUdwbsYt6RvG3/z6SsZ8l0Lts5z1OBqJ4vAxxcHuwqX3p/P3qD8y7/OResScvDQucHKMRTFxdr+KhVVfcDsFL970O+01dJ5jAlPEsYSRF1W7kefLCM6Y
/vV4+X1YK1WHuct36PF7t/7Iu76bu8in0fxvJp1fcMK8L0/7QF+9B2GfygnxXMayJpTFR3ReUR7LPI6tzhTi79ZpbHWmEa/9i3VR14V/WdcPd3vnMn8tci
KvYyiMK3K19AzOrTz5S+J6nPeQucq8x2rtrx7627t0Xh18s9gn8eu/c0bR0zkUW3u9XDRSvzSkvVCbpTj/54vOxBLnsNnXEP7bbFk7Oj+Lz3YoEaep7rJ9
WJKjeXRO5W5DdnchjrlcUCzapvPIkmyf3UPNLNuH3hlzn/B80wbHtKm3afPkQ/I++BP1hdI9eZ8711DkXqlC3C7OWdurPVS0l8xEvC5+J1zkc164HiRq3Q
qjohXlkt7mdL7LpGfDB79Naf8hz6HWcyYBn0PZofiRP7vjK7S3XWColtVLCzghzlvgnsWgNBJ9duxHRsQlVMxHZ7qkdDZZzDbC53OxvKxfhXiT61O0z1np
P9dXZI0A11Ym5pLpWcc7vHdpjvN9mGb7uGX+6LEPTur4dnj5Tr/FcwnHBQfNxhHx6Ye3pX138Zryi73t8Ny/61+PYnE/xVmEk7xfQfSrCxnQPm7Zz87YCF
/S4ush+ZWs37DO+y4YG+nezvD8Mt5Kpa/93heJs5zgi+CD+EwKOhcGusp57kE5+OL4vyz6lBadyuouN8LromV1PK5vtPa/HvfZ8p6CnJcL/kt51K596Rte
H3Ldci9yR+YgRE8y3v+S5RxyXN78Q+/jl/EeHcrL6pQjTN/tJ7+pKb/5sudS5vihP+dw3Y77am4FzsHyJc6xqt+kr8n6SkKxv7TQAxMRBq8tcf4D9WStg+
5c+ei7Hqoe5W6oD7tZf/Y/ee2XciQZPmY9vA+1KGkXmDfJWdYr7n1+kYdS/JaGRqHGLGLmLP9ubsXZleBiNIcIuFDp8T5ou0J1C+g67R3L8zXidzrP7BKk
tdRdbIhnxcAjHd/HNa7/3kJHp/titR/YNGyd9I3rD8W6XfZ/YS+u3FeIe9XZHcdCDYJini34023J56lNKB/w4NvEXizBvyovOU921p/KfxZ0WV2TvUPyXK
54Np2HiMF7Q8yL+lEpZjmx/ZSSnb9tH/vtYW+iJSMbeo61+KC9XP40w6i8Rwk8ImyLM/4edaqYWxjdivttZE0jO6OQ+3KV7vwQ+f8Cz8twl/pSSId6vC8B
3LcSUL4g+2wvP9scaO8ircHy9hdjGu3i2YPE6yVuV1QOOatXDKaZ/mF+kitxLYHtpUx5rT78Ge7T8N0foifVetGPSfXHSezROcDcp4w1UvlTzmnFj3O4ky
nV0tl+5Vz7083TGFmeuTsRvor3zoSIJy976gV2y/X8c+4vi7K+UuIUi7Loc5T4dy3UoPP7JH8EL1AxY44vPNcMS+5kE2Q91RlXJKzJdMctN3R57zrI9tIJ
XSb5I5bWOPYyKtXRTNQ+889JZpUL9Yq8F/roghLl1Bo8D+5tarbOkO0pO+fS4H0kimOq3pObT+vYrJ/peeIZ9ctgPf+2B49y4WHXOodd74M4ruDSdEYe+7
2b38yvw7YTV/B9PjuW+4YwBvVWq/VDLMzPF/nii8hBOvMq2SlsFPIaHj2H/ZRGfeTsxwxlo7nOF22J6/VG/EKvN1FvWq/IPk3264UesJOysb7gASn1M73n
vUwvMDjHSsLZwbpB/u5G2E7r3ZtWLt5qzmfB4R4+/5WwVuJqoeeB9VbubyT5k+8BT8Q6kzxIX3jPjbzvTfYoks+RevjTbLaTwWwj9uYUudpK7C8pxF/c3z
Yo+AiStbf16HxM6gnTPD73YPPYZ3WHtd/gwpHObJ5zPZt7muhdmC881LrFuZqwU/a1WQ276DPozPfJjM6if7Lv2TPXNRd3sYp4vl270ff70icTz5ly3Yq4
xSW379lDHUP1DWb9GbJeQX1lxEt34AOdyYfsyxR8IZs78U7upSzm/amv6F/Om4p8ydtWRJ5WnC0je7LyeeR4KXVo+hJzaS2AlQ8cifegWyrHsBX4rXwK41
DRNsDXtMRqxpXCWb9JmJ3Ha2+k/m/9whqonoJ7flv/dbfGjvIpz32Uqgbpl+tZfB2kd/E18Y67uJjwHO+huXYNXGxCOdKTRznHVVazynzByz4G+DPOWZTu
8+EiJsjq72Itmi25HqL3hmJC0jNRi/Ey+dG5oZRbZc4j8lM/sSbUF/dFuR3xTHA/nfQCvKVcv48DlW0YD3lk5dP4vN/Jtl/QOY/Pfsz9HdYIeBN99ha014
9qr7BFrKHXjZgvcpw6nV9G3SiS+lQD1qXezmKswrWztfWAgxFjYm86530sxFNd+lsR8LHPGPiMw5BBmtV7pnfrcqS4gM8EAvYMBN7+U5iZ4+NdrCNyk9n5
g8VYXa2N0skG85uAzwyiv0Fhp+wX1HvJ9XrAnGzdLLEnOPu7AIflKYjfj9nfC2F93w3p/ISTOzUJw4+Y28p1hF4jHlhRnsU0wiHtgeK/vbEKuBcHtsG45C
4aF7+TEM+n+dLfnLg7g3xo6NRzRGNIX0Xv1+OeTHHew7U6WImzk2GjdN5DynsfxNkOQk/EOcUnOsvedbJz4Hd8FnLn+kX9gSZxmWlDp3NHQ4fOshmTbCCP
nhr/Zq73kcOxl+RS22RDn5nAt+FUv7xPdbx79YzxV4M66zZ4UPvspZANnvO+mOwRS+TXysRjamfXuazkmaGJusZn0xr0PfO3y32NydGbaTvKFfhlfH4Lm5
ONVR1Pgx/Pf/NgHE079hHPvr0ZtRX07De4UuwXnoOxY7eUaO+z/XmYBj/6xfPeuzbsHtiMNeIzCOla2vjEGp5FPHeMxgvgfrkXky65pSPl2DvyLOisDjNw
rnxOVvb3BGjPrJyXPJ+fzvb4PSgPL65T+SHkTXLVv+jvrpD+YE2hH+01/V0SgY89jc+2Jrmvryuyy3fnCgwPKT/xFaz366E27IxvSaN3qw5pT9uUcuulq9
CnaSPXxfXly11X6NxkGp/4QBW8tdYr1fD7kM7+/jlYB7u3VQyZtgRO3OsIvTeuWZSTT/2tTXmfT7PV1un8JXfaMCfcYzrk8xUnMref/40GXf2NBqmn9XSw
DivAkZjPWaU+81YMDpF8QYf57xZAtw5Y0xts6Py2MmWepREaO+3//p///H9oAaPc
"""
EMBED15_SHA = {
    "v14/js/helios14.js": "babafa88bbd8a2a7a08ec98e347e4756e7164418ca226f33988b153c071f8bbd",
    "v14/native/forge.rs": "349d8ac12831a0591222f2090ce7a7043b62fe6855c2151508fe4c26b8cde797",
    "v14/patches.json": "30982ba75e82c53ff917a707968babd5fd1ab620cd2fb96f1a46a13f81fb46f8",
    "v15/data/art16.bin": "2f3f0ecd928e5a9eee178bafad1960f99ef7556628b118e0fbeb41cfd3a6fbb3",
    "v15/data/art16.bin.json": "3fc2640eea54509acbe481020817335dfee2a8e50973c33b9080a4efb6babc17",
    "v15/native/forge15.c": "2149f99285c3f8ee74374dc42fb94165860d88730539282be27e4ae6856e3931",
    "v15/patches.json": "ab91e739f5d68bc7ecef241bd634efa98bdf241f8f79e7766b5bf4a2bd9c74e3"
}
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
