# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v13  "Zenith"   -   ONE small cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core (file `mc`) stays BYTE-FOR-BYTE untouched: same world, saves, controls, multiplayer, recipes, shaders.
#  Same 5-step safety chain as v12 (mirrors -> SHA-256 manifest -> cache -> exact-once patches -> verified material pack), plus what v13 adds:
#
#    * smoother game   zero-allocation mesher, 4-frame minimap, idle-time autosave, frame meter (F3).  Every one of them is a bit-identical twin of the
#                      v11 code and is PROVEN (node at release time, the page itself at start-up, node again here when it exists) before it is switched on.
#    * finds the files wherever you put them on GitHub:  <repo root>/  |  public/repo/  |  部署在github的代码/public/repo/   (the previous loader only knew the first one)
#    * layer ladder    v13 layer -> v12 layer -> plain v11 core.  A layer that does not validate is dropped, never forced; the game always starts.
#    * Kaggle Input    no Internet?  Attach any dataset that contains the file `mc`  (or `mc.py`)  and it is used as the core.
#    * browser simulator: runs unchanged in Pyodide (sync XHR, no subprocess) - gcc / rustc / node are optional extras here, absent there.
#
#  Languages: Python (this loader) | JavaScript (zenith13.js in the page + node proof) | C (meshhash.c audit) | Rust (aurora.rs pack + meshhash.rs audit) | TypeScript (simulator)
#  Needs: Python 3 only.
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, struct, subprocess
from urllib.parse import quote

CONFIG13 = {
    "REPO": "bizuming1-ui/111",   # GitHub "owner/name"
    "REF": "main",                # branch, tag or full commit SHA (pin a SHA for a frozen, reproducible build)
    "LAYERS": ["v13", "v12"],     # tried in this order; [] = plain v11 core.  v13 = Zenith (smoothness) + Aurora pack, v12 = Aurora pack only
    "PACK": "aurora",             # material pack name (packs/<name>.mkp) or "" / "none" for the pure v11 look
    "CORE": "mc",                 # path of the v11 core inside the repo
    "ROOTS": ["", "public/repo/", "部署在github的代码/public/repo/"],   # where the repo keeps `mc` and v12/ v13/ (first hit is remembered)
    "OFFLINE": False,             # True = never touch the network, use the cache / Kaggle Input only
    "CACHE": True,
    "AUDIT_C": True,              # compile + run packcheck.c / meshhash.c (needs gcc) as independent audits
    "NODE_PROOF": True,           # run v13/tools/selftest13.js with node (when node exists): the patched JS must prove itself bit-identical
    "REGEN_CHECK": False,         # re-bake the pack with rustc on this machine and require the identical SHA-256 (needs rustc + node)
    "MIRRORS": [],                # extra base URLs ending with '/', tried first, e.g. ["https://my.host/repo/"]
    "TIMEOUT": 25,
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
}

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
CACHE_DIR = "/tmp/.mk13_cache"


def say(msg):
    print("[v13 %6.2fs] %s" % (time.time() - _T0, msg))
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
    req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v13-loader"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def _wide(s):
    # x-user-defined decoding maps raw bytes 0x80-0xFF to U+F780-U+F7FF in real browsers: those need the & 255 path
    for c in s:
        if ord(c) > 255:
            return True
    return False


def roots_order():
    rs = list(CONFIG13["ROOTS"])
    if _ROOT_OK[0] is not None and _ROOT_OK[0] in rs:
        rs.remove(_ROOT_OK[0])
        rs.insert(0, _ROOT_OK[0])
    return rs


def mirror_urls(path):
    """(url, root) pairs: simulator mirror first, then raw.githubusercontent and the three jsDelivr hosts, for every repo layout we know."""
    c = CONFIG13
    out = []
    env_m = os.environ.get("MK13_MIRROR", "") or os.environ.get("MK12_MIRROR", "")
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


def kaggle_input(path):
    """a file with the same base name inside any attached Kaggle dataset (works with Internet OFF)"""
    base = os.path.basename(path)
    if path != CONFIG13["CORE"]:
        return None
    for top in ("/kaggle/input",):
        if not os.path.isdir(top):
            continue
        for dp, dn, fn in os.walk(top):
            for cand in (base, base + ".py"):
                if cand in fn:
                    return os.path.join(dp, cand)
    return None


def fetch(path, want_sha=None, want_size=None, required=True):
    """bytes of repo file `path`; verified against want_sha when given; cache first when the hash is known."""
    t0 = time.time()
    if CONFIG13["CACHE"] and want_sha:
        cp = cache_path(path, want_sha)
        if os.path.isfile(cp):
            b = open(cp, "rb").read()
            if sha256(b) == want_sha:
                say("cache  %-30s %7.0f KB  sha256 ok" % (path, len(b) / 1024.0))
                return b
    if not CONFIG13["OFFLINE"]:
        tried = set()
        for u, root in mirror_urls(path):
            host = u.split("/")[2]
            if host in _DEAD or (host, root) in tried:
                continue
            try:
                b = http_get(u, CONFIG13["TIMEOUT"])
            except Exception as e:
                if "404" not in str(e):      # a 404 only means "file not there"; the host itself is fine
                    _DEAD.add(host)
                    say("mirror %s: %s -> next" % (host, str(e)[:60]))
                else:
                    tried.add((host, root))
                continue
            if want_sha and sha256(b) != want_sha:
                say("mirror %s served a file with a different SHA-256 for %s (stale CDN?) -> next" % (host, path))
                continue
            if want_size and len(b) != want_size:
                continue
            if root and _ROOT_OK[0] is None:
                _ROOT_OK[0] = root
                say("repo layout found: %s" % root)
            if CONFIG13["CACHE"] and want_sha:
                try:
                    os.makedirs(CACHE_DIR, exist_ok=True)
                    open(cache_path(path, want_sha), "wb").write(b)
                except Exception:
                    pass
            say("fetch  %-30s %7.0f KB  %5.0f ms  via %s%s" % (path, len(b) / 1024.0, (time.time() - t0) * 1000, host, "  sha256 ok" if want_sha else ""))
            return b
    ki = kaggle_input(path)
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
        raise IOError("cannot obtain %s (no mirror reachable, nothing cached, no Kaggle Input)" % path)
    return None


# ---------------------------------------------------------------------------------- patch engine
def apply_patches(src, spec, files):
    """exact-once anchors. returns (patched_source, applied_ids, skipped_ids)"""
    applied, skipped = [], []
    for p in spec.get("patches", []):
        text = p.get("text", "")
        if p.get("file"):
            text = p.get("prefix", "") + files[p["file"]].decode("utf-8") + p.get("suffix", "")
        n = src.count(p["find"])
        if n != 1:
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
    if not node or EMSCRIPTEN or not CONFIG13["NODE_PROOF"] or "v13/tools/selftest13.js" not in files:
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
    c = CONFIG13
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
    cand, applied, skipped = apply_patches(core_src, spec, files)
    for s in skipped:
        say("patch skipped: " + s)
    good = True
    if core_known:
        exp = (manifest.get("patched") or {}).get("sha256")
        good = (sha256(cand.encode("utf-8")) == exp) if exp else True
        say("%s patched core SHA-256 %s the one validated by the author (%d patches)" % (layer, "==" if good else "!=", len(applied)))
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
    if good and applied and layer == "v13":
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
        if not zbytes:
            say("pack %s not reachable -> v9 materials stay (everything else is unaffected)" % name)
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
    return cand, pack_dict, "v11 core + %d %s patches" % (len(applied), layer)


def run_v13():
    global CACHE_DIR
    c = CONFIG13
    CACHE_DIR = os.path.join(work_dir(), ".mk13_cache")
    say("MineKaggle v13 Zenith loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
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
    for layer in c["LAYERS"]:
        try:
            res = build_layer(layer, core, core_src, core_known)
        except Exception as e:
            say("%s layer failed (%s) -> next" % (layer, e))
            res = None
        if res:
            patched_src, pack_dict, note = res
            break
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {})}
    code = compile(patched_src, "mc-v13", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v13.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s  (download it, open in Chrome / Edge: best frame rate, full GPU)" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not (os.environ.get("MK13_NO_RUN") or os.environ.get("MK12_NO_RUN")):
    CACHE_DIR = os.path.join(work_dir(), ".mk13_cache")
    NS13 = run_v13()
