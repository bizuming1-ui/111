#!/usr/bin/env python3
"""build_manifest.py - author-side release tool.  Run from the repo root:   python3 v12/tools/build_manifest.py
   1. extracts the 16 px art from `mc` (node), bakes the Aurora pack with Rust (aurora.rs), compresses it  -> v12/packs/aurora.mkp
   2. hashes every file the loader fetches  -> v12/manifest.json
   3. applies v12/patches.json to `mc` exactly like the loader does and records the SHA-256 of the result (the loader requires
      the same hash for the known core, so a patched core that was never validated cannot run).
   4. audits the pack with packcheck.c and checks that two bakes are byte-identical."""
import os, sys, json, zlib, hashlib, subprocess, shutil, importlib.util

ROOT = os.getcwd()
sh = lambda b: hashlib.sha256(b).hexdigest()
rd = lambda p: open(os.path.join(ROOT, p), "rb").read()


def run(cmd, **kw):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True, **kw)
    if r.returncode != 0:
        print(r.stdout); sys.exit("FAILED: " + " ".join(cmd))
    return r.stdout


def main():
    tmp = os.path.join(ROOT, ".build12"); os.makedirs(tmp, exist_ok=True)
    rustc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    run(["node", "v12/tools/extract_art.js", "mc", os.path.join(tmp, "art16.bin")])
    run([rustc, "-O", "--edition", "2021", "v12/native/aurora.rs", "-o", os.path.join(tmp, "aurora")])
    for n in ("a", "b"):
        run([os.path.join(tmp, "aurora"), os.path.join(tmp, "art16.bin"), os.path.join(tmp, "out_%s.raw" % n)])
    a, b = open(os.path.join(tmp, "out_a.raw"), "rb").read(), open(os.path.join(tmp, "out_b.raw"), "rb").read()
    assert a == b, "bake is not deterministic"
    z = zlib.compress(a, 9)
    os.makedirs("v12/packs", exist_ok=True)
    open("v12/packs/aurora.mkp", "wb").write(z)
    cc = shutil.which("gcc") or shutil.which("cc")
    run([cc, "-O2", "-o", os.path.join(tmp, "packcheck"), "v12/native/packcheck.c", "-lm"])
    print(run([os.path.join(tmp, "packcheck"), os.path.join(tmp, "out_a.raw")]).strip())
    head = json.loads(a[8:8 + int.from_bytes(a[4:8], "little")])
    track = ["mc", "v12/patches.json", "v12/js/pack12.js", "v12/native/packcheck.c", "v12/native/aurora.rs", "v12/tools/extract_art.js"]
    files = {p: {"sha256": sh(rd(p)), "size": len(rd(p))} for p in track}
    # patched hash exactly as the loader computes it
    os.environ["MK12_NO_RUN"] = "1"
    spec = importlib.util.spec_from_file_location("cell", "v12/kaggle_cell.py"); cell = importlib.util.module_from_spec(spec); spec.loader.exec_module(cell)
    core = rd("mc").decode("utf-8")
    patched, applied, skipped = cell.apply_patches(core, json.loads(rd("v12/patches.json")), {p: rd(p) for p in track if p.startswith("v12/js/")})
    assert not skipped, skipped
    compile(patched, "mc-v12", "exec")
    manifest = {
        "schema": 1, "name": "MineKaggle v12 Aether", "core": "mc",
        "files": files,
        "patched": {"sha256": sh(patched.encode("utf-8")), "patches": applied},
        "packs": {"aurora": {"path": "v12/packs/aurora.mkp", "sha256": sh(z), "size": len(z), "raw_sha256": sh(a), "tiles": len(head["tiles"]), "core": head["core"],
                             "about": "Rust-baked HD materials (albedo + height + specular, 128 px / tile) for 32 opaque material tiles"}},
    }
    open("v12/manifest.json", "w").write(json.dumps(manifest, indent=1) + "\n")
    open(os.path.join(tmp, "patched_mc.py"), "w", encoding="utf-8").write(patched)
    print("manifest written: %d files, pack %d KB, patched core %s" % (len(files), len(z) // 1024, manifest["patched"]["sha256"][:16]))


main()
