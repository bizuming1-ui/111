# -*- coding: utf-8 -*-
"""Release tool:  python3 v15/tools/build_cell15.py
  fills tools/cell_template15.py + tools/layer15.inc with the embedded payload (v14 patches + Helios JS + Rust twin + v15 forge15.c + patches + the 66-tile art table)
  ->  v15/kaggle_cell.py (the ONE cell to paste)   and   v15/manifest.json (SHA-256 of every v15 file)."""
import base64, hashlib, json, os, textwrap, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
V15 = os.path.normpath(os.path.join(HERE, ".."))
ROOT = os.path.dirname(V15)
EMBED = ["v14/patches.json", "v14/js/helios14.js", "v14/native/forge.rs", "v15/native/forge15.c", "v15/patches.json", "v15/data/art16.bin", "v15/data/art16.bin.json"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def main():
    blob, shas = {}, {}
    for k in EMBED:
        b = open(os.path.join(ROOT, k), "rb").read()
        blob[k] = base64.b64encode(b).decode("ascii")
        shas[k] = sha(b)
    z = base64.b64encode(zlib.compress(json.dumps(blob, sort_keys=True).encode("ascii"), 9)).decode("ascii")
    wrapped = "\n" + "\n".join(textwrap.wrap(z, 118)) + "\n"
    layer = open(os.path.join(HERE, "layer15.inc"), encoding="utf-8").read().replace("@@EMBED15@@", wrapped).replace("@@EMBED15_SHA@@", json.dumps(shas, indent=4, sort_keys=True))
    cell = open(os.path.join(HERE, "cell_template15.py"), encoding="utf-8").read().replace("@@LAYER15@@", layer)
    cell = cell.replace('"[v14 %6.2fs] %s"', '"[v15 %6.2fs] %s"').replace("MineKaggle-v14-loader", "MineKaggle-v15-loader")
    assert "@@" not in cell
    compile(cell, "kaggle_cell.py", "exec")
    open(os.path.join(V15, "kaggle_cell.py"), "w", encoding="utf-8", newline="\n").write(cell)
    core = open(os.path.join(ROOT, "mc"), "rb").read()
    files = {k: {"sha256": shas[k], "size": len(open(os.path.join(ROOT, k), "rb").read())} for k in EMBED}
    extra = ["v15/js/forge15.mjs", "v15/tools/build_cell15.py"]
    for k in extra:
        b = open(os.path.join(ROOT, k), "rb").read()
        files[k] = {"sha256": sha(b), "size": len(b)}
    mf = {"schema": 1, "name": "MineKaggle v15 Meridian", "core": "mc", "core_sha256": sha(core), "files": files, "cell_sha256": sha(cell.encode("utf-8")),
          "languages": ["Python", "C", "Rust", "GLSL", "JavaScript", "TypeScript"]}
    json.dump(mf, open(os.path.join(V15, "manifest.json"), "w", encoding="utf-8"), indent=1)
    print("kaggle_cell.py  %d bytes, %d lines | embedded payload %d bytes" % (len(cell.encode()), cell.count("\n"), len(z)))


if __name__ == "__main__":
    main()
