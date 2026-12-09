# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   v12  "Aether"   -   ONE small cell: paste into Kaggle (or the browser simulator) and press Run.
# -------------------------------------------------------------------------------------
#  The v11 core (file `mc` in the repo) stays BYTE-FOR-BYTE untouched: same world, saves, controls, multiplayer, recipes, shaders.
#  This cell streams everything else from GitHub - smoothly, verified, and with a fallback at every step:
#
#    1. mirrors   raw.githubusercontent.com -> jsDelivr (3 hosts) -> simulator mirror.  Parallel race is NOT used: the first
#                 healthy mirror wins, dead ones are remembered for the rest of the run (no repeated 20 s time-outs).
#    2. integrity manifest.json carries SHA-256 + size of every file.  A file that does not match is discarded (or taken from cache).
#    3. cache     /kaggle/working/.mk12_cache : a second Run - or a Run with Internet switched OFF - needs no network at all.
#    4. patches   v12/patches.json = exact-once anchors on the v11 source.  Missing / ambiguous anchor -> that patch is skipped.
#                 For the known core the patched text must hash to manifest.patched.sha256; for a core you edited yourself the
#                 patched Python must compile and (when node exists) the page script must pass `node --check`.  Otherwise: plain v11.
#    5. pack      packs/aurora.mkp (Rust-baked HD materials).  Optional C audit (packcheck.c) + optional Rust re-bake that must
#                 reproduce the published pack byte for byte (REGEN_CHECK).  The page re-checks FNV-1a + art identity per tile.
#
#  Languages: Python (this loader) | C (packcheck.c audit) | Rust (aurora.rs generator) | JavaScript (pack12.js runtime, in the page)
#             | TypeScript (browser simulator).     Needs: Python 3 only.  gcc / rustc / node are optional extras.
# =====================================================================================
import os, sys, re, time, json, zlib, base64, hashlib, shutil, struct, subprocess

CONFIG12 = {
    "REPO": "bizuming1-ui/111",   # GitHub "owner/name"
    "REF": "main",                # branch, tag or full commit SHA (pin a SHA for a frozen, reproducible build)
    "PACK": "aurora",             # material pack name (packs/<name>.mkp) or "" / "none" for the pure v11 look
    "CORE": "mc",                 # path of the v11 core inside the repo
    "OFFLINE": False,             # True = never touch the network, use the cache only
    "CACHE": True,
    "AUDIT_C": True,              # compile + run packcheck.c (needs gcc) as an independent audit of the pack
    "REGEN_CHECK": False,         # re-bake the pack with rustc on this machine and require the identical SHA-256 (needs rustc + node)
    "MIRRORS": [],                # extra base URLs ending with '/', tried first, e.g. ["https://my.host/repo/"]
    "TIMEOUT": 25,
    # overrides forwarded to the v11 CONFIG dict, e.g. {"SEED": 12345, "ROOM": "friends", "PLAYER_NAME": "Alex", "IFRAME_HEIGHT": 900}
    "V11": {},
}

_T0 = time.time()
EMSCRIPTEN = sys.platform == "emscripten"


def say(msg):
    print("[v12 %6.2fs] %s" % (time.time() - _T0, msg))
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
        return bytes(ord(c) & 255 for c in s)
    import urllib.request
    req = urllib.request.Request(url, headers={"User-Agent": "MineKaggle-v12-loader"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def mirror_urls(path):
    c = CONFIG12
    urls = []
    env_m = os.environ.get("MK12_MIRROR", "")
    for base in list(c["MIRRORS"]) + ([env_m] if env_m else []):
        urls.append(base.rstrip("/") + "/" + path)
    repo, ref = c["REPO"], c["REF"]
    urls += ["https://raw.githubusercontent.com/%s/%s/%s" % (repo, ref, path),
             "https://cdn.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, path),
             "https://fastly.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, path),
             "https://gcore.jsdelivr.net/gh/%s@%s/%s" % (repo, ref, path)]
    return urls


def cache_path(path, digest):
    return os.path.join(CACHE_DIR, (digest[:16] if digest else "nohash") + "_" + path.replace("/", "_"))


def fetch(path, want_sha=None, want_size=None, required=True):
    """bytes of repo file `path`; verified against want_sha when given; cache first when the hash is known."""
    t0 = time.time()
    if CONFIG12["CACHE"] and want_sha:
        cp = cache_path(path, want_sha)
        if os.path.isfile(cp):
            b = open(cp, "rb").read()
            if sha256(b) == want_sha:
                say("cache  %-28s %7.0f KB  sha256 ok" % (path, len(b) / 1024.0))
                return b
    if not CONFIG12["OFFLINE"]:
        for u in mirror_urls(path):
            host = u.split("/")[2]
            if host in _DEAD:
                continue
            try:
                b = http_get(u, CONFIG12["TIMEOUT"])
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
            if CONFIG12["CACHE"] and want_sha:
                try:
                    os.makedirs(CACHE_DIR, exist_ok=True)
                    open(cache_path(path, want_sha), "wb").write(b)
                except Exception:
                    pass
            say("fetch  %-28s %7.0f KB  %5.0f ms  via %s%s" % (path, len(b) / 1024.0, (time.time() - t0) * 1000, host, "  sha256 ok" if want_sha else ""))
            return b
    # last resort: the newest cached copy of this path, whatever its hash
    try:
        for fn in sorted(os.listdir(CACHE_DIR)):
            if fn.endswith("_" + path.replace("/", "_")):
                b = open(os.path.join(CACHE_DIR, fn), "rb").read()
                if not want_sha or sha256(b) == want_sha:
                    say("cache  %-28s (offline fallback)" % path)
                    return b
    except Exception:
        pass
    if required:
        raise IOError("cannot obtain %s (no mirror reachable, nothing cached)" % path)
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
        r = subprocess.run([cc, "-O2", "-o", os.path.join(d, "packcheck"), os.path.join(d, "packcheck.c"), "-lm"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, universal_newlines=True)
        if r.returncode != 0:
            return None
        r = subprocess.run([os.path.join(d, "packcheck"), os.path.join(d, "pack.raw")], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, universal_newlines=True)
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
        run = lambda c: subprocess.run(c, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=300, universal_newlines=True, cwd=d)
        run([node, "extract_art.js", "mc", "art16.bin"])
        r = run([rc, "-O", "--edition", "2021", "aurora.rs", "-o", "aurora"])
        if r.returncode != 0:
            return None
        run(["./aurora", "art16.bin", "out.raw"])
        z = zlib.compress(open(os.path.join(d, "out.raw"), "rb").read(), 9)
        ok = sha256(open(os.path.join(d, "out.raw"), "rb").read()) == want_sha
        say("Rust   aurora.rs re-bake on this machine: raw SHA-256 %s the published pack" % ("==" if ok else "!="))
        return ok
    except Exception as e:
        say("Rust re-bake skipped: %s" % e)
        return None


# ---------------------------------------------------------------------------------- main
def load_json(b):
    return json.loads(b.decode("utf-8"))


def run_v12():
    global CACHE_DIR
    c = CONFIG12
    CACHE_DIR = os.path.join(work_dir(), ".mk12_cache")
    say("MineKaggle v12 Aether loader | Python %s | %s | repo %s@%s | %s" % (sys.version.split()[0], "browser simulator (Pyodide)" if EMSCRIPTEN else sys.platform, c["REPO"], c["REF"], "OFFLINE (cache only)" if c["OFFLINE"] else "streaming from GitHub"))
    files, manifest = {}, None
    try:
        manifest = load_json(fetch("v12/manifest.json"))
    except Exception as e:
        say("manifest unavailable (%s) -> plain v11 core, no patches, no pack" % e)
    # ---- core
    core_meta = (manifest or {}).get("files", {}).get(c["CORE"], {})
    core = fetch(c["CORE"], core_meta.get("sha256"), core_meta.get("size"), required=False) if core_meta else None
    core_known = core is not None
    if core is None:
        core = fetch(c["CORE"])        # unverified (repo edited since the manifest) or manifest missing
    core_src = core.decode("utf-8")
    patched_src, pack_dict, note = core_src, None, "plain v11 core"
    if manifest:
        try:
            need = [k for k in manifest["files"] if k.startswith("v12/js/") or k == "v12/patches.json"]
            for k in need:
                m = manifest["files"][k]
                files[k] = fetch(k, m["sha256"], m.get("size"))
            spec = load_json(files["v12/patches.json"])
            cand, applied, skipped = apply_patches(core_src, spec, files)
            for s in skipped:
                say("patch skipped: " + s)
            good = True
            if core_known:
                exp = (manifest.get("patched") or {}).get("sha256")
                good = (sha256(cand.encode("utf-8")) == exp) if exp else True
                say("patched core SHA-256 %s the one validated by the author (%d patches)" % ("==" if good else "!=", len(applied)))
            else:
                say("core differs from the validated one (you edited it?) -> safety checks instead of the author's hash")
                try:
                    compile(cand, "mc-v12", "exec")
                except SyntaxError as e:
                    good = False
                    say("patched Python does not compile: %s" % e)
                if good:
                    good = js_syntax_ok(cand) is not False
                if good and skipped:
                    good = False   # a partially patched foreign core is not worth the risk
            if good and applied:
                patched_src, note = cand, "v11 core + %d v12 patches" % len(applied)
            elif not good:
                say("patch set rejected -> plain v11 core (nothing is lost)")
            # ---- pack
            name = (c["PACK"] or "").lower()
            if good and applied and name and name != "none":
                pm = manifest.get("packs", {}).get(name)
                if pm:
                    zbytes = fetch(pm["path"], pm["sha256"], pm.get("size"), required=False)
                    if zbytes:
                        raw = zlib.decompress(zbytes)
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
                else:
                    say("pack '%s' not listed in manifest -> v9 materials stay" % name)
        except Exception as e:
            patched_src, pack_dict, note = core_src, None, "plain v11 core (v12 layer failed: %s)" % e
            say("v12 layer failed (%s) -> plain v11 core" % e)
    say("running: %s%s" % (note, " + Aurora HD pack" if pack_dict else ""))
    ns = {"__name__": "__main__", "__file__": "mc", "V12_PACK": pack_dict, "V12_CONFIG": dict(c.get("V11") or {})}
    code = compile(patched_src, "mc-v12", "exec")
    exec(code, ns)
    gp = ns.get("GAME_PATH")
    try:
        if gp and os.path.isfile(gp):
            dst = os.path.join(os.path.dirname(gp), "minekaggle_v12.html")
            shutil.copyfile(gp, dst)
            say("saved a copy as %s" % dst)
    except Exception:
        pass
    say("done in %.1fs" % (time.time() - _T0))
    return ns


if not os.environ.get("MK12_NO_RUN"):
    CACHE_DIR = os.path.join(work_dir(), ".mk12_cache")
    NS12 = run_v12()
