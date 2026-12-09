# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v15  "Helios II"   -   ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core (file `mc`) is still BYTE-FOR-BYTE untouched, and so are the v12 / v13 / v14 layers: same world, saves, controls, multiplayer, recipes.
#  Ladder v15 -> v14 -> v13 -> v12 -> plain v11: a layer that does not validate is dropped, never forced.  What v15 changes (measured, not promised):
#
#    * Forge II  (C + Rust + JS)  every ray of the light bake now marches a whole texel ROW at once (contiguous slice of the height map, reciprocal table instead of an integer
#                                 division, AVX2 / AVX-512 auto-vectorised): ~12x faster per core than v14 (36 ms vs 430 ms per Monte-Carlo pass on the real 512x512 window,
#                                 1 core).  Same CPU, ~12x more useful work: 256 passes finish in a few seconds instead of 95 passes in 20 s.
#    * Wide sky occlusion         NEW channel (atlas tile 3, alpha): horizon AO over 144 blocks.  The v15 shader multiplies it into the ambient: valley-scale darkening, brighter ridges.
#    * Three-way proof            forge15.c == forge15.rs == forge15.js, byte for byte (selftest fixture AND the real window), checked IN PARALLEL with the bake - no extra wall-clock.
#    * Resource governor          reads the cgroup CPU quota / RAM limit, sizes threads to what the notebook really has, keeps the hot state in RAM (64-byte aligned arenas, huge
#                                 pages, pre-faulted; atlas state + column map on /dev/shm), never allocates ballast and never goes near the OOM limit.
#    * Measured convergence       every 64 passes the RMS change of the AO channel is printed.  The keep-warm daemon (nice 10, CPU_TARGET) keeps refining; CONVERGE_STOP ends it
#                                 when more passes no longer change a single pixel.
#    * Self-contained             the v14 + v15 files are embedded here (zlib + base64, SHA-256 per file): nothing to push to GitHub, a truncated paste is detected.
#
#  Switches: CONFIG15["V15"] = False -> exactly v14 | ["V14"] = False -> v13.1 | ["FORGE"] = False -> no native bake | ["KEEPALIVE"] = False -> no daemon | ["AUTO_WINDOW"] = True -> bake window from CPU / RAM.
#  Languages: Python (loader, governor) | C (forge15.c + terrain) | Rust (forge15.rs audit + aurora pack) | JavaScript (forge15.js twin, Helios in the page) | GLSL | TypeScript (simulator).  Needs: Python 3 only.
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, struct, subprocess, threading
from urllib.parse import quote

CONFIG15 = {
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
    "V15": True,                  # v15 Helios II: Forge II + wide sky occlusion + resource governor on top of v14 (False = exactly v14)
    "SHM": True,                  # v15: keep the column map + Forge state in RAM (/dev/shm) when there is room (binaries stay on disk: /dev/shm may be noexec)
    "AUTO_WINDOW": False,         # v15: True = pick BAKE_CHUNKS (32 / 40 / 48) from the notebook's real cores + free RAM (a bigger pre-baked window; default False = exactly the v11 default 32)
    "V14": True,                  # the v14 layer on top of the v13 layer (False = exactly v13.1). It is dropped automatically when it does not validate
    "HELIOS": True,               # V14 world shader: sun-aware aerial perspective, sky-chroma ambient, terrain AO / mountain shadows / cavity (the page falls back to the v13 shader if a driver refuses it)
    "FORGE": True,                # bake the terrain light atlas natively on every core (forge.c, audited by the Rust twin forge.rs when rustc exists)
    "FORGE_PASSES": 256,          # max Monte-Carlo passes (8 jittered azimuths per texel each + 4 wide ones) ...
    "FORGE_SECONDS": 12,          # ... or this many wall-clock seconds, whichever comes first (min 8 passes). Every core runs at ~100% for that time (v15: 256 passes take ~3-6 s)
    "FORGE_THREADS": 0,           # 0 = every core of the notebook (cgroup quota respected)
    "KEEPALIVE": True,            # after the game is shown, a low-priority daemon keeps refining the atlas on all cores (resumed by the next Run). stop_forge() ends it
    "CPU_TARGET": 0.95,           # fraction of the daemon's cores it keeps busy (duty-cycle governor); 1.0 = no sleeping at all
    "KEEPALIVE_NICE": 10,         # scheduling priority of the daemon: your own notebook work always wins
    "CONVERGE_STOP": 0.0,         # >0: the daemon stops when the AO channel changes by less than this RMS (in 1/255) over 64 passes. 0 = keep refining until KEEPALIVE_HOURS (user choice: max CPU)
    "KEEPALIVE_HOURS": 11,        # the daemon stops by itself after this long (Kaggle sessions end at 12 h)
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
}

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
CACHE_DIR = "/tmp/.mk15_cache"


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
    rs = list(CONFIG15["ROOTS"])
    if _ROOT_OK[0] is not None and _ROOT_OK[0] in rs:
        rs.remove(_ROOT_OK[0])
        rs.insert(0, _ROOT_OK[0])
    return rs


def mirror_urls(path):
    """(url, root) pairs: simulator mirror first, then raw.githubusercontent and the three jsDelivr hosts, for every repo layout we know."""
    c = CONFIG15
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
    core = CONFIG15["CORE"]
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
    """v13.1: none of CONFIG15['ROOTS'] matched. Ask GitHub (tree API) and, if that is blocked, jsDelivr's data API for the real file list, find the folder that
    holds `mc` next to v13/manifest.json (or v12/manifest.json), and put it first. True when a new folder was found."""
    c = CONFIG15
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
            b = http_get(u, CONFIG15["TIMEOUT"])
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
        if CONFIG15["CACHE"] and want_sha:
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
            "GitHub / jsDelivr answered, but `%s` is not in any known folder of %s@%s: check CONFIG15['REPO'], ['REF'] and ['ROOTS'] "
            "(is the file pushed? is the branch right?)." % (path, CONFIG15["REPO"], CONFIG15["REF"]))
    return "cannot obtain %s | tried: %s | %s" % (path, rows, hint)


def fetch(path, want_sha=None, want_size=None, required=True):
    """bytes of repo file `path`; verified against want_sha when given; cache first when the hash is known."""
    t0 = time.time()
    if CONFIG15["CACHE"] and want_sha:
        cp = cache_path(path, want_sha)
        if os.path.isfile(cp):
            b = open(cp, "rb").read()
            if sha256(b) == want_sha:
                say("cache  %-30s %7.0f KB  sha256 ok" % (path, len(b) / 1024.0))
                return b
    if not CONFIG15["OFFLINE"]:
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
    if not node or EMSCRIPTEN or not CONFIG15["NODE_PROOF"] or "v13/tools/selftest13.js" not in files:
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


def bake_pack(core_src, manifest, pm):
    """v13.1: the pack file is missing in the repo -> bake it here with aurora.rs (Rust) + extract_art.js (node). Returns zlib bytes, or None.
    The caller accepts it only when the raw SHA-256 equals the published one, so a bad toolchain can never inject a wrong pack."""
    rc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    if EMSCRIPTEN or not (rc and os.path.isfile(rc) and shutil.which("node")):
        return None
    try:
        files = {}
        for k in ("v12/native/aurora.rs", "v12/tools/extract_art.js"):
            m = manifest["files"][k]
            files[k] = fetch(k, m["sha256"], m.get("size"), required=False)
            if not files[k]:
                return None
        d = os.path.join(CACHE_DIR, "bake")
        os.makedirs(d, exist_ok=True)
        for k, fn in (("v12/native/aurora.rs", "aurora.rs"), ("v12/tools/extract_art.js", "extract_art.js")):
            open(os.path.join(d, fn), "wb").write(files[k])
        open(os.path.join(d, "mc"), "w", encoding="utf-8").write(core_src)
        if sh_run([shutil.which("node"), "extract_art.js", "mc", "art16.bin"], 300, d).returncode != 0:
            return None
        if sh_run([rc, "-O", "--edition", "2021", "aurora.rs", "-o", "aurora"], 300, d).returncode != 0:
            return None
        sh_run(["./aurora", "art16.bin", "out.raw"], 300, d)
        raw = open(os.path.join(d, "out.raw"), "rb").read()
        if sha256(raw) != pm.get("raw_sha256"):
            say("Rust   local bake differs from the published pack -> not used")
            return None
        say("Rust   aurora.rs baked the missing pack here: raw SHA-256 == the published one")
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
    c = CONFIG15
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


# ---------------------------------------------------------------------------------- v15 "Helios II": embedded layers v14 + v15, Forge II (C / Rust / JS, all cores), resource governor
# The v14 and v15 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub, a truncated paste is detected, and both layers are
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED15 = """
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
"""
EMBED15_SHA = {
    "v14/js/helios14.js": "babafa88bbd8a2a7a08ec98e347e4756e7164418ca226f33988b153c071f8bbd",
    "v14/patches.json": "30982ba75e82c53ff917a707968babd5fd1ab620cd2fb96f1a46a13f81fb46f8",
    "v15/js/forge15.js": "9975df7caf27c43956f4e97a181284f82fa7a3b71197b6751d290b15be993146",
    "v15/native/forge15.c": "53d7f0ef5a89c2ea50688e37fbd0ba77da1b33f055dec8a1094e6d67654e9571",
    "v15/native/forge15.rs": "66edfb9f0354381d75965f2efb21da745f52e57b1677ef29a8e9cce20b05c7de",
    "v15/patches.json": "2f0b518ad98bedcd93473373f15aef67b708dae2afa39f48e7ecbcc47ba59c46"
}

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



def run_v15():
    global CACHE_DIR
    c = CONFIG15
    CACHE_DIR = os.path.join(work_dir(), ".mk15_cache")
    res = resources() if not EMSCRIPTEN else {"threads": 1, "quota": None, "ram_total": 0, "ram_avail": 0}
    say("MineKaggle v15 Helios II loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
    if not EMSCRIPTEN:
        say("governor: %d threads%s | RAM %.1f GB total, %.1f GB free | AUTO_WINDOW %s" % (res["threads"], (" (cgroup quota %.1f cores)" % res["quota"]) if res["quota"] else "", res["ram_total"] / 2.0 ** 30, res["ram_avail"] / 2.0 ** 30, "ON" if c.get("AUTO_WINDOW") else "off"))
        if c.get("AUTO_WINDOW") and "BAKE_CHUNKS" not in (c.get("V11") or {}):
            c.setdefault("V11", {})["BAKE_CHUNKS"] = plan_window(res)
            say("AUTO_WINDOW: pre-baked window = %dx%d chunks" % (c["V11"]["BAKE_CHUNKS"], c["V11"]["BAKE_CHUNKS"]))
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
            res_l = build_layer(layer, core, core_src, core_known)
        except Exception as e:
            say("%s layer failed (%s) -> next" % (layer, e))
            res_l = None
        if res_l:
            patched_src, pack_dict, note = res_l
            used = layer
            break
    page_name = "minekaggle_v13.html"
    if c.get("V14", True) and used == "v13":
        try:
            r15 = apply_v15(patched_src)
        except Exception as e:
            say("v14/v15 layers failed (%s) -> v13 stays" % e)
            r15 = None
        if r15:
            patched_src, v15_files, v15_ok = r15
            forge = make_forge15(v15_files)
            note = ("v15 Helios II layer over v14 Helios over " if v15_ok else "v14 Helios layer over ") + note
            page_name = "minekaggle_v15.html" if v15_ok else "minekaggle_v14.html"
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {}), "FORGE14": forge}
    code = compile(patched_src, "mc-v15", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), page_name)
            shutil.copyfile(gp, dst)
            say("saved a copy as %s  (download it, open in Chrome / Edge: best frame rate, full GPU)" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not (os.environ.get("MK15_NO_RUN") or os.environ.get("MK14_NO_RUN") or os.environ.get("MK13_NO_RUN") or os.environ.get("MK12_NO_RUN")):
    CACHE_DIR = os.path.join(work_dir(), ".mk15_cache")
    NS15 = run_v15()

