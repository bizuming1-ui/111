# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v14  "Helios"   -   ONE cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core (file `mc`) is still BYTE-FOR-BYTE untouched, and so are the v12 / v13 layers: same world, saves, controls, multiplayer, recipes.
#  The loader is v13.1 (mirrors -> SHA-256 -> cache -> exact-once patches -> audits -> run, ladder v14 -> v13 -> v12 -> plain v11, /kaggle/input, AUTO_ROOT).  What v14 adds:
#
#    * Forge (C + Rust)   forge.c bakes a RGBA light atlas of the whole pre-baked window on EVERY core: 12-azimuth horizon maps (mountain shadows far beyond the shadow map -
#                         and on Low / Medium, which have no shadow map at all), horizon-based sky occlusion refined by Monte-Carlo passes, ground convexity.  INTEGER-ONLY maths:
#                         forge.rs (Rust) must produce the identical bytes (checked on a fixture AND on the real window) before the atlas is trusted; the page re-checks FNV-1a.
#    * Helios shader      V14 variant of the world fragment shader behind #ifdef: terrain AO + long-range sun shadows + cavity from the atlas, sky-chroma hemispheric ambient
#                         (blue shadows, warm dusk), sun-aware aerial perspective with wavelength-dependent extinction.  Compiled AFTER the plain shader; a driver that refuses it
#                         keeps the v13 look.  With the atlas missing (no gcc, simulator) the shader still gives the aerial perspective + hemispheric ambient.
#    * CPU                Forge runs on all cores at ~100% (measured and printed) until FORGE_PASSES / FORGE_SECONDS; then a nice-10 daemon keeps refining the atlas at CPU_TARGET
#                         utilisation (state persisted + resumed on the next Run).  Real work, not a spin loop; it never touches the game logic.  stop_forge() ends it.
#    * Self-contained     the v14 files are embedded here (zlib + base64, SHA-256 per file): no extra upload to GitHub, a truncated paste is detected, v13.1 behaviour is the fallback.
#
#  Switches: CONFIG14["V14"] = False -> exactly v13.1 | ["HELIOS"] = False -> v13 shader | ["FORGE"] = False -> no native bake | ["KEEPALIVE"] = False -> no daemon.
#  Languages: Python (loader) | C (forge.c + terrain) | Rust (forge.rs audit + aurora pack) | GLSL / JavaScript (Helios in the page) | TypeScript (simulator).  Needs: Python 3 only.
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
    "FORGE_PASSES": 160,          # max Monte-Carlo passes (8 jittered azimuths per texel each) ...
    "FORGE_SECONDS": 20,          # ... or this many wall-clock seconds, whichever comes first (min 8 passes). Every core runs at ~100% for that time
    "FORGE_THREADS": 0,           # 0 = every core of the notebook (cgroup quota respected)
    "KEEPALIVE": True,            # after the game is shown, a low-priority daemon keeps refining the atlas on all cores (resumed by the next Run). stop_forge() ends it
    "CPU_TARGET": 0.95,           # fraction of the daemon's cores it keeps busy (duty-cycle governor); 1.0 = no sleeping at all
    "KEEPALIVE_NICE": 10,         # scheduling priority of the daemon: your own notebook work always wins
    "KEEPALIVE_HOURS": 11,        # the daemon stops by itself after this long (Kaggle sessions end at 12 h)
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
}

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
    env_m = os.environ.get("MK14_MIRROR", "") or os.environ.get("MK13_MIRROR", "") or os.environ.get("MK12_MIRROR", "")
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


# ---------------------------------------------------------------------------------- v14 "Helios": embedded layer + Forge (C / Rust, all cores)
# The v14 files travel INSIDE this cell (zlib + base64, SHA-256 checked): nothing has to be pushed to GitHub for them, a truncated paste is detected, and the layer is
# applied on top of the v13-patched core - the v11 core `mc` and the v12 / v13 layers are still byte-for-byte what the repo publishes.
EMBED14 = """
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
5nqGCQKL5ffiqR3JMkT0YUd8TDbnFeXpT1zWk67DBl8pbXrX9W2ymDpqEB7y+Xn696cy9PI+U0SJs2f21K7dIJ17toNnclTk/GwIk9sK5J44Qod0wkfWX3
dooI8e56VhfMHflC+yJB/hleGU9ALHb+HIQ/AhxzFk62ARfnD7sL3VIJJ+IY69yZ99jYQfTcYBVJxd+PJ17srzHtnUZ9jzH4segahesz2lMYljRrP3Afti
79aMUDoZeUvlcsnU1k4z795LutqInOHEm678LeFDUWuK44iJZ7r73KdVit06W2njtl6FyUrohawmlcdxOCRrLeRLrzDXrYjb6XDZvb+y9jRWjmP9S/xi10
R/10umUeScRl95Sf215qMyo4M1r+zWwr55UW9udxrqjcnM+fG1bpzuwQeCmKG3TjN4C1q/kKNol9qhd4saNfPkZKTOD224vuozsaeJPcnJykzps4/90XX1
wDH6JOeqKPH5HtO9NDtupn20Vtg/VZFbRLLWTdwO4hetg7uMwvFypDg7caSEg6NZh/qe+nRzaF7entHvbhQ5gyu98xlP/ytzUeiAf2kuhiZiqhSx54t4NL
qXtj+t1egEe/KbuZL7vsXe8Hj5uDd8KHTTkP2akROEv8Y147Je1n9I+ayp/Yr2Mfnv//7H//P/AnJRGME=
"""
EMBED14_SHA = {
    "v14/js/helios14.js": "babafa88bbd8a2a7a08ec98e347e4756e7164418ca226f33988b153c071f8bbd",
    "v14/native/forge.c": "5fd017cb1ec1bc2ed4222e3568b776c301314a906286da396d9394e81fdcf200",
    "v14/native/forge.rs": "349d8ac12831a0591222f2090ce7a7043b62fe6855c2151508fe4c26b8cde797",
    "v14/patches.json": "30982ba75e82c53ff917a707968babd5fd1ab620cd2fb96f1a46a13f81fb46f8"
}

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



def run_v14():
    global CACHE_DIR
    c = CONFIG14
    CACHE_DIR = os.path.join(work_dir(), ".mk14_cache")
    say("MineKaggle v14 Helios loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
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
            r14 = apply_v14(patched_src)
        except Exception as e:
            say("v14 layer failed (%s) -> v13 stays" % e)
            r14 = None
        if r14:
            patched_src, v14_files = r14
            forge = make_forge14(v14_files)
            note = "v14 Helios layer over " + note
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {}), "FORGE14": forge}
    code = compile(patched_src, "mc-v14", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v14.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s  (download it, open in Chrome / Edge: best frame rate, full GPU)" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not (os.environ.get("MK14_NO_RUN") or os.environ.get("MK13_NO_RUN") or os.environ.get("MK12_NO_RUN")):
    CACHE_DIR = os.path.join(work_dir(), ".mk14_cache")
    NS14 = run_v14()
