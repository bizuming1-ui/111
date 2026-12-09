#!/usr/bin/env python3
"""build_manifest.py (v13) - author-side release tool.  Run from the repo root (the folder that holds `mc`):   python3 v13/tools/build_manifest.py
   1. release gate: node v13/tools/selftest13.js (in-page proof + randomized old==new stress + fluid bursts) and the light fixture
   2. C audit:      lightcheck.c must reproduce the fixture's light FNV-1a on its own
   3. pack:         re-bake Aurora with Rust (aurora.rs) twice (must be identical) when rustc exists, audit with packcheck.c;
                    otherwise keep the published pack file
   4. manifest:     SHA-256 + size of every fetched file, the validated hash of the patched core (all patches, and the base group only)."""
import os, sys, json, zlib, hashlib, subprocess, shutil, importlib.util, re

ROOT = os.getcwd()
sh = lambda b: hashlib.sha256(b).hexdigest()
rd = lambda p: open(os.path.join(ROOT, p), "rb").read()


def run(cmd, **kw):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, **kw)
    if r.returncode != 0:
        print(r.stdout); sys.exit("FAILED: " + " ".join(cmd))
    return r.stdout


def main():
    tmp = os.path.join(ROOT, ".build13"); os.makedirs(tmp, exist_ok=True)
    out = run(["node", "v13/tools/selftest13.js", "mc", "--fixture", "v13/native/light_fixture.bin"]); print(out.strip())
    m = re.search(r"FIXTURE sky=([0-9a-f]{8}) blk=([0-9a-f]{8})", out); assert m and "SELFTEST OK" in out
    want = "sky=%s blk=%s" % (m.group(1), m.group(2))
    cc = shutil.which("gcc") or shutil.which("cc")
    run([cc, "-O2", "-Wall", "-o", os.path.join(tmp, "lightcheck"), "v13/native/lightcheck.c"])
    got = run([os.path.join(tmp, "lightcheck"), "v13/native/light_fixture.bin"]).strip(); print(got)
    assert want in got, "C light solver disagrees with the JS kernel: %s vs %s" % (got, want)
    # ---- Aurora pack (Rust) : keep the published file unless rustc can re-bake it identically
    rustc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    old = json.loads(rd("v12/manifest.json"))["packs"]["aurora"]
    os.makedirs("v12/packs", exist_ok=True)
    if os.path.isfile(rustc):
        run(["node", "v12/tools/extract_art.js", "mc", os.path.join(tmp, "art16.bin")])
        run([rustc, "-O", "--edition", "2021", "v12/native/aurora.rs", "-o", os.path.join(tmp, "aurora")])
        for n in "ab":
            run([os.path.join(tmp, "aurora"), os.path.join(tmp, "art16.bin"), os.path.join(tmp, "out_%s.raw" % n)])
        a, b = open(os.path.join(tmp, "out_a.raw"), "rb").read(), open(os.path.join(tmp, "out_b.raw"), "rb").read()
        assert a == b, "bake is not deterministic"
        print("Rust bake raw SHA-256 %s the published v12 pack" % ("==" if sh(a) == old["raw_sha256"] else "!="))
        z = zlib.compress(a, 9); open("v12/packs/aurora.mkp", "wb").write(z)
        run([cc, "-O2", "-o", os.path.join(tmp, "packcheck"), "v12/native/packcheck.c", "-lm"])
        print(run([os.path.join(tmp, "packcheck"), os.path.join(tmp, "out_a.raw")]).strip())
        head = json.loads(a[8:8 + int.from_bytes(a[4:8], "little")])
        pack = {"path": "v12/packs/aurora.mkp", "sha256": sh(z), "size": len(z), "raw_sha256": sh(a), "tiles": len(head["tiles"]), "core": head["core"],
                "about": old.get("about")}
    else:
        z = rd("v12/packs/aurora.mkp"); pack = dict(old, sha256=sh(z), size=len(z))
    track = ["mc", "v13/patches.json", "v13/js/perf13.js", "v12/js/pack12.js", "v13/native/lightcheck.c", "v13/native/light_fixture.bin",
             "v12/native/packcheck.c", "v12/native/aurora.rs", "v12/tools/extract_art.js"]
    files = {p: {"sha256": sh(rd(p)), "size": len(rd(p))} for p in track}
    os.environ["MK13_NO_RUN"] = "1"
    spec = importlib.util.spec_from_file_location("cell", "v13/kaggle_cell.py"); cell = importlib.util.module_from_spec(spec); spec.loader.exec_module(cell)
    core = rd("mc").decode("utf-8"); js = {p: rd(p) for p in track if "/js/" in p}; ps = json.loads(rd("v13/patches.json"))
    full, applied, skipped = cell.apply_patches(core, ps, js); assert not skipped, skipped
    base, ap_b, sk_b = cell.apply_patches(core, ps, js, {"base"}); assert not sk_b, sk_b
    compile(full, "mc-v13", "exec"); compile(base, "mc-v13-base", "exec")
    manifest = {"schema": 1, "name": "MineKaggle v13 Zenith", "core": "mc", "files": files,
                "patched": {"sha256": sh(full.encode("utf-8")), "patches": applied},
                "patched_base": {"sha256": sh(base.encode("utf-8")), "patches": ap_b},
                "light": {"fnv": want, "about": "FNV-1a of sky / block light of v13/native/light_fixture.bin: JS kernel == lightcheck.c (independent C flood)"},
                "packs": {"aurora": pack}}
    open("v13/manifest.json", "w").write(json.dumps(manifest, indent=1) + "\n")
    open(os.path.join(tmp, "patched_mc.py"), "w", encoding="utf-8").write(full)
    print("manifest written: %d files, %d patches (%d base), pack %d KB, patched core %s" % (len(files), len(applied), len(ap_b), pack["size"] // 1024, manifest["patched"]["sha256"][:16]))


main()
