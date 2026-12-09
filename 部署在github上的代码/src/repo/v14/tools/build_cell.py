# -*- coding: utf-8 -*-
"""Release tool:  python3 v14/tools/build_cell.py
  1. regenerates v14/patches.json (make_patches.py)
  2. fills tools/cell_template.py + tools/layer14.inc with the embedded v14 payload  ->  v14/kaggle_cell.py   (the ONE cell to paste)
  3. writes v14/manifest.json (SHA-256 of every v14 file; the cell can also read the v14/ folder of the repo as a second source)
Run it again after editing anything in v14/ and commit the changed files."""
import base64, hashlib, json, os, subprocess, sys, textwrap, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
V14 = os.path.normpath(os.path.join(HERE, ".."))
EMBED = ["v14/patches.json", "v14/js/helios14.js", "v14/native/forge.c", "v14/native/forge.rs"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def main():
    subprocess.check_call([sys.executable, os.path.join(HERE, "make_patches.py")])
    root = os.path.dirname(V14)
    blob, shas = {}, {}
    for k in EMBED:
        b = open(os.path.join(root, k), "rb").read()
        blob[k] = base64.b64encode(b).decode("ascii")
        shas[k] = sha(b)
    z = base64.b64encode(zlib.compress(json.dumps(blob, sort_keys=True).encode("ascii"), 9)).decode("ascii")
    wrapped = "\n" + "\n".join(textwrap.wrap(z, 118)) + "\n"
    layer = open(os.path.join(HERE, "layer14.inc"), encoding="utf-8").read().replace("@@EMBED14@@", wrapped).replace("@@EMBED14_SHA@@", json.dumps(shas, indent=4, sort_keys=True))
    cell = open(os.path.join(HERE, "cell_template.py"), encoding="utf-8").read().replace("@@LAYER14@@", layer)
    assert "@@" not in cell
    compile(cell, "kaggle_cell.py", "exec")
    open(os.path.join(V14, "kaggle_cell.py"), "w", encoding="utf-8", newline="\n").write(cell)
    files = {}
    for k in EMBED + ["v14/tools/build_cell.py"]:
        b = open(os.path.join(root, k), "rb").read()
        files[k] = {"sha256": sha(b), "size": len(b)}
    core = open(os.path.join(root, "mc"), "rb").read()
    mf = {"schema": 1, "name": "MineKaggle v14 Helios", "core": "mc", "core_sha256": sha(core), "files": {k: v for k, v in files.items() if k in EMBED}, "cell_sha256": sha(cell.encode("utf-8")),
          "languages": ["Python", "C", "Rust", "GLSL", "JavaScript", "TypeScript"]}
    json.dump(mf, open(os.path.join(V14, "manifest.json"), "w", encoding="utf-8"), indent=1)
    print("kaggle_cell.py  %d bytes, %d lines | embedded payload %d bytes" % (len(cell.encode()), cell.count("\n"), len(z)))


if __name__ == "__main__":
    main()
