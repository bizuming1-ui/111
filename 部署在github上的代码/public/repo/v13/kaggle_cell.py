# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v13  "Zenith"   -   ONE small cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  Deeper, not bigger.  The v11 core (file `mc` in the repo) stays BYTE-FOR-BYTE untouched: same world, saves, controls,
#  multiplayer, recipes, shaders.  v13 only swaps hot code paths for faster ones - and each swap is PROVEN identical first:
#
#    mesher      Renderer.meshChunk   zero garbage per face (v11 allocated ~30 small arrays per quad): ~1.3x faster, ~45 % fewer GC pauses.
#                                     Output is compared byte for byte with the v11 mesher on a deterministic world before it is enabled.
#    light       World.relight        typed-array BFS queue, run-based column seeding: ~25 % less time per streamed chunk, same fix-point.
#    tick bursts water / sand / plant ticks: ONE merged relight per burst instead of one 31^3 relight per block
#                                     (pouring water, node benchmark: worst tick 13-31 ms -> ~2 ms, total 4-5x, identical blocks + identical light).
#    all three   are installed by MK13.ready() at boot ONLY if the in-page proof passes; any doubt -> the exact v11 code keeps running.
#
#  The loader (same safety net as v12, extended):
#    1. mirrors   raw.githubusercontent.com -> jsDelivr (3 hosts) -> simulator mirror; BOTH repo layouts are understood
#                 (files at the repo root, or inside "部署在github的代码/public/repo/"); a dead host is remembered, never retried.
#    2. integrity manifest.json carries SHA-256 + size of every file; a file that does not match is discarded (or taken from cache).
#    3. cache     /kaggle/working/.mk12_cache : a second Run - or a Run with Internet OFF - needs no network at all.
#    4. patches   v13/patches.json = exact-once anchors on the v11 source.  Known core -> the patched text must hash to the
#                 author's SHA-256; foreign core -> must compile + `node --check`; anything else -> the plain v11 core.
#    5. layers    v13 -> (manifest missing?) v12 -> (manifest missing?) plain v11.  There is always something that runs.
#    6. pack      Aurora (Rust-baked HD materials), optional C audit (packcheck.c) and optional Rust re-bake (REGEN_CHECK).
#    7. C audit   lightcheck.c: an independent C light solver must reproduce the FNV-1a of the JS kernel on a shipped fixture.
#
#  Languages: Python (this loader) | C (packcheck.c, lightcheck.c) | Rust (aurora.rs) | JavaScript (pack12.js, perf13.js in the page)
#             | TypeScript (browser simulator).     Needs: Python 3 only.  gcc / rustc / node are optional extras.
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, subprocess
from urllib.parse import quote

CONFIG13 = {
    "REPO": "bizuming1-ui/111",   # GitHub "owner/name"
    "REF": "main",                # branch, tag or full commit SHA (pin a SHA for a frozen, reproducible build)
    "PACK": "aurora",             # material pack name (packs/<name>.mkp) or "" / "none" for the pure v11 look
    "CORE": "mc",                 # path of the v11 core inside the repo
    "PERF": True,                 # v13 kernels (mesher / light / tick bursts).  False = v12 behaviour exactly
    "OFFLINE": False,             # True = never touch the network, use the cache only
    "CACHE": True,
    "AUDIT_C": True,              # compile + run packcheck.c / lightcheck.c (needs gcc) as independent audits
    "REGEN_CHECK": False,         # re-bake the pack with rustc on this machine and require the identical SHA-256 (needs rustc + node)
    "MIRRORS": [],                # extra base URLs ending with '/', tried first, e.g. ["https://my.host/repo/"]
    "BASES": ["", "部署在github的代码/public/repo/"],   # where the repo files live inside the GitHub repository
    "TIMEOUT": 25,
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
}

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"
CACHE_DIR = "."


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
_GOOD_BASE = [None]


def http_get(url, timeout):
    """binary GET. Pyodide (browser simulator): synchronous XHR (legal inside a worker). Elsewhere: urllib."""
    if EMSCRIPTEN:
        from js import XMLHttpRequest
        x = XMLHttpRequest.new()
        x.open("GET", url, False)
        x.overrideMimeType("text/plain; charset=x-user-defined")
        x.send()
        if int(x.status) != 200:
            raise IOError("HTTP %s" % x.status)
        s = str(x.responseText)
        return bytes(ord(c) & 255 for c in s)
    import urllib.request
    req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v13-loader"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def mirror_urls(path):
    c = CONFIG13
    urls = []
    env_m = os.environ.get("MK13_MIRROR", "") or os.environ.get("MK12_MIRROR", "")
    for base in list(c["MIRRORS"]) + ([env_m] if env_m else []):
        urls.append(base.rstrip("/") + "/" + path)
    repo, ref = c["REPO"], c["REF"]
    bases = list(c["BASES"]) or [""]
    if _GOOD_BASE[0] in bases:                       # the layout that already worked goes first
        bases.remove(_GOOD_BASE[0])
        bases.insert(0, _GOOD_BASE[0])
    for b in bases:
        p = quote(b + path, safe="/")
        urls += ["https://raw.githubusercontent.com/%s/%s/%s" % (repo, ref, p),
                 "https://cdn.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p),
                 "https://fastly.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p),
                 "https://gcore.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, p)]
    return urls


def cache_path(path, digest):
    return os.path.join(CACHE_DIR, (digest[:16] if digest else "nohash") + "_" + path.replace("/", "_"))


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
        for u in mirror_urls(path):
            host = u.split("/")[2]
            if host in _DEAD:
                continue
            try:
                b = http_get(u, CONFIG13["TIMEOUT"])
            except Exception as e:
                if "404" not in str(e):      # a 404 only means "file not there"; the host itself is fine
                    _DEAD.add(host)
                    say("mirror %s: %s -> next" % (host, str(e)[:60]))
                continue
            if want_sha and sha256(b) != want_sha:
                say("mirror %s served a file with a different SHA-256 for %s (stale CDN?) -> next" % (host, path))
                continue
            if want_size and len(b) != want_size:
                continue
            for bb in CONFIG13["BASES"]:
                if bb and quote(bb, safe="/") in u:
                    _GOOD_BASE[0] = bb
            if CONFIG13["CACHE"] and want_sha:
                try:
                    os.makedirs(CACHE_DIR, exist_ok=True)
                    open(cache_path(path, want_sha), "wb").write(b)
                except Exception:
                    pass
            say("fetch  %-30s %7.0f KB  %5.0f ms  via %s%s" % (path, len(b) / 1024.0, (time.time() - t0) * 1000, host, "  sha256 ok" if want_sha else ""))
            return b
    # last resort: the newest cached copy of this path, whatever its hash
    try:
        for fn in sorted(os.listdir(CACHE_DIR)):
            if fn.endswith("_" + path.replace("/", "_")):
                b = open(os.path.join(CACHE_DIR, fn), "rb").read()
                if not want_sha or sha256(b) == want_sha:
                    say("cache  %-30s (offline fallback)" % path)
                    return b
    except Exception:
        pass
    if required:
        raise IOError("cannot obtain %s (no mirror reachable, nothing cached)" % path)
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
            r = subprocess.run([node, "--check", p], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60, universal_newlines=True)
            if r.returncode != 0:
                say("node --check failed: " + r.stdout[:300])
                return False
        return True
    except Exception as e:
        say("js syntax check unavailable: %s" % e)
        return None


# ---------------------------------------------------------------------------------- C audits and Rust re-bake
def _cc():
    return None if EMSCRIPTEN else (shutil.which("gcc") or shutil.which("cc"))


def _c_run(name, src_bytes, args_files):
    cc = _cc()
    if not cc:
        return None
    d = os.path.join(CACHE_DIR, "audit")
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, name + ".c"), "wb").write(src_bytes)
    exe = os.path.join(d, name)
    r = subprocess.run([cc, "-O2", "-o", exe, os.path.join(d, name + ".c"), "-lm"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, universal_newlines=True)
    if r.returncode != 0:
        return None
    paths = []
    for fn, data in args_files:
        open(os.path.join(d, fn), "wb").write(data)
        paths.append(os.path.join(d, fn))
    return subprocess.run([exe] + paths, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, universal_newlines=True)


def audit_c(raw, files):
    k = next((x for x in files if x.endswith("packcheck.c")), None)
    if not k:
        return None
    try:
        r = _c_run("packcheck", files[k], [("pack.raw", raw)])
        if r is None:
            return None
        say("C      packcheck.c  " + (r.stdout.strip().splitlines() or ["(no output)"])[-1][:160])
        return r.returncode == 0
    except Exception as e:
        say("C audit skipped: %s" % e)
        return None


def audit_light(files, manifest):
    """lightcheck.c solves the light of a shipped fixture world on its own; the FNV-1a must equal the one the JS kernel produced at release."""
    k = next((x for x in files if x.endswith("lightcheck.c")), None)
    fx = next((x for x in files if x.endswith("light_fixture.bin")), None)
    want = (manifest.get("light") or {}).get("fnv")
    if not k or not fx or not want:
        return None
    try:
        r = _c_run("lightcheck", files[k], [("light_fixture.bin", files[fx])])
        if r is None:
            return None
        last = (r.stdout.strip().splitlines() or [""])[-1]
        ok = r.returncode == 0 and want in last
        say("C      lightcheck.c  independent light solver %s the JS kernel  (%s)" % ("==" if ok else "!=", last[:90]))
        return ok
    except Exception as e:
        say("C light audit skipped: %s" % e)
        return None


def regen_rust(core_src, files, want_sha):
    rc = None if EMSCRIPTEN else (shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc"))
    node = shutil.which("node")
    ka = next((x for x in files if x.endswith("aurora.rs")), None)
    ke = next((x for x in files if x.endswith("extract_art.js")), None)
    if EMSCRIPTEN or not (rc and os.path.isfile(rc) and node) or not ka or not ke:
        say("Rust   re-bake skipped (needs rustc + node)")
        return None
    try:
        d = os.path.join(CACHE_DIR, "regen")
        os.makedirs(d, exist_ok=True)
        for k, fn in ((ka, "aurora.rs"), (ke, "extract_art.js")):
            open(os.path.join(d, fn), "wb").write(files[k])
        open(os.path.join(d, "mc"), "w", encoding="utf-8").write(core_src)
        run = lambda c: subprocess.run(c, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=300, universal_newlines=True, cwd=d)
        run([node, "extract_art.js", "mc", "art16.bin"])
        r = run([rc, "-O", "--edition", "2021", "aurora.rs", "-o", "aurora"])
        if r.returncode != 0:
            return None
        run(["./aurora", "art16.bin", "out.raw"])
        ok = sha256(open(os.path.join(d, "out.raw"), "rb").read()) == want_sha
        say("Rust   aurora.rs re-bake on this machine: raw SHA-256 %s the published pack" % ("==" if ok else "!="))
        return ok
    except Exception as e:
        say("Rust re-bake skipped: %s" % e)
        return None


# ---------------------------------------------------------------------------------- main
def load_json(b):
    return json.loads(b.decode("utf-8"))


def v13_layer(core_src, core_known):
    """returns (patched_source, pack_dict, note).  Raises when no layer manifest can be obtained."""
    c = CONFIG13
    manifest, layer = None, None
    for lay in ("v13", "v12"):
        try:
            manifest = load_json(fetch(lay + "/manifest.json"))
            layer = lay
            break
        except Exception as e:
            say("%s/manifest.json unavailable (%s)" % (lay, str(e)[:70]))
    if not manifest:
        raise IOError("no manifest in the repo")
    files = {}
    for k, m in manifest["files"].items():
        if "/js/" in k or k.endswith("patches.json"):
            files[k] = fetch(k, m["sha256"], m.get("size"))
    spec = load_json(files[layer + "/patches.json"])
    perf = bool(c["PERF"]) and layer == "v13"
    groups = None if perf else {"base"}
    cand, applied, skipped = apply_patches(core_src, spec, files, groups)
    for s in skipped:
        say("patch skipped: " + s)
    good = True
    if core_known:
        key = "patched" if perf or layer == "v12" else "patched_base"
        exp = (manifest.get(key) or {}).get("sha256")
        good = (sha256(cand.encode("utf-8")) == exp) if exp else True
        say("patched core SHA-256 %s the one validated by the author (%d patches, layer %s%s)" % ("==" if good else "!=", len(applied), layer, "" if perf or layer == "v12" else ", PERF off"))
    else:
        say("core differs from the validated one (you edited it?) -> safety checks instead of the author's hash")
        try:
            compile(cand, "mc-v13", "exec")
        except SyntaxError as e:
            good = False
            say("patched Python does not compile: %s" % e)
        if good:
            good = js_syntax_ok(cand) is not False
        if good and skipped:
            good = False   # a partially patched foreign core is not worth the risk
    if not (good and applied):
        say("patch set rejected -> plain v11 core (nothing is lost)")
        return core_src, None, "plain v11 core"
    patched_src, note, pack_dict = cand, "v11 core + %d %s patches%s" % (len(applied), layer, " (perf kernels armed)" if perf else ""), None
    # ---- pack
    name = (c["PACK"] or "").lower()
    pm = manifest.get("packs", {}).get(name) if name and name != "none" else None
    if name and name != "none" and not pm:
        say("pack '%s' not listed in manifest -> v9 materials stay" % name)
    if pm:
        zbytes = fetch(pm["path"], pm["sha256"], pm.get("size"), required=False)
        if not zbytes:
            say("pack %s not obtainable (not pushed to GitHub yet?) -> v9 materials stay" % name)
        else:
            raw = zlib.decompress(zbytes)
            if raw[:4] == b"MKP1" and sha256(raw) == pm.get("raw_sha256", sha256(raw)):
                pack_dict = {"b64": base64.b64encode(zbytes).decode("ascii"), "name": name, "sha256": pm["sha256"], "core": pm.get("core", 128)}
                say("pack %s: %d tiles, %.1f MB raw -> %.0f KB embedded" % (name, pm.get("tiles", 0), len(raw) / 1048576.0, len(zbytes) / 1024.0))
                if c["AUDIT_C"] and _cc():
                    for k in [x for x in manifest["files"] if x.endswith("packcheck.c")]:
                        files[k] = fetch(k, manifest["files"][k]["sha256"], required=False) or b""
                    files = {k: v for k, v in files.items() if v}
                    if audit_c(raw, files) is False:
                        say("C audit FAILED -> pack not used")
                        pack_dict = None
                if pack_dict and c["REGEN_CHECK"]:
                    for k in [x for x in manifest["files"] if x.endswith("aurora.rs") or x.endswith("extract_art.js")]:
                        files[k] = fetch(k, manifest["files"][k]["sha256"], required=False) or b""
                    files = {k: v for k, v in files.items() if v}
                    if regen_rust(core_src, files, pm.get("raw_sha256")) is False:
                        say("re-bake differs -> pack not used")
                        pack_dict = None
            else:
                say("pack content invalid -> v9 materials stay")
    if perf and c["AUDIT_C"] and _cc():
        try:
            for k in [x for x in manifest["files"] if x.endswith("lightcheck.c") or x.endswith("light_fixture.bin")]:
                files[k] = fetch(k, manifest["files"][k]["sha256"], manifest["files"][k].get("size"), required=False) or b""
            files = {k: v for k, v in files.items() if v}
            if audit_light(files, manifest) is False:
                say("C light audit FAILED -> v13 kernels disarmed, running the v12 patch set")
                cand2, ap2, _ = apply_patches(core_src, spec, files, {"base"})
                patched_src, note = cand2, "v11 core + %d %s patches (kernels disarmed by the C audit)" % (len(ap2), layer)
        except Exception as e:
            say("C light audit skipped: %s" % e)
    return patched_src, pack_dict, note


def run_v13():
    global CACHE_DIR
    c = CONFIG13
    CACHE_DIR = os.path.join(work_dir(), ".mk12_cache")
    say("MineKaggle v13 Zenith loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
    # ---- core: verified when a manifest knows it, otherwise taken as is
    core, core_known = None, False
    for lay in ("v13", "v12"):
        try:
            mm = load_json(fetch(lay + "/manifest.json")).get("files", {}).get(c["CORE"], {})
            if mm:
                core = fetch(c["CORE"], mm.get("sha256"), mm.get("size"), required=False)
                core_known = core is not None
                break
        except Exception:
            continue
    if core is None:
        core = fetch(c["CORE"])        # unverified (repo edited since the manifest) or manifest missing
    core_src = core.decode("utf-8")
    patched_src, pack_dict, note = core_src, None, "plain v11 core"
    try:
        patched_src, pack_dict, note = v13_layer(core_src, core_known)
    except Exception as e:
        patched_src, pack_dict, note = core_src, None, "plain v11 core (v13 layer failed: %s)" % e
        say("v13 layer failed (%s) -> plain v11 core" % e)
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {})}
    exec(compile(patched_src, "mc-v13", "exec"), ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v13.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not os.environ.get("MK12_NO_RUN") and not os.environ.get("MK13_NO_RUN"):
    NS13 = run_v13()
