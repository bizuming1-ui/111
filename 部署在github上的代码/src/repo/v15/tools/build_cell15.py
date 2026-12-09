# -*- coding: utf-8 -*-
"""Release tool:  python3 v15/tools/build_cell15.py
  1. regenerates v15/patches.json (make_patches15.py)
  2. fills tools/cell_template.py + layer15.inc + run15.inc with the embedded v14 + v15 payload  ->  v15/kaggle_cell.py   (the ONE cell to paste)
  3. writes v15/manifest.json (SHA-256 of every v15 file; the cell can also read the v15/ + v14/ folders of the repo as a second source)
Run it again after editing anything in v14/ or v15/ and commit the changed files."""
import base64, hashlib, json, os, subprocess, sys, textwrap, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
V15 = os.path.normpath(os.path.join(HERE, ".."))
EMBED = ["v14/patches.json", "v14/js/helios14.js", "v15/patches.json", "v15/js/forge15.js", "v15/native/forge15.c", "v15/native/forge15.rs"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def main():
    subprocess.check_call([sys.executable, os.path.join(HERE, "make_patches15.py")])
    root = os.path.dirname(V15)
    blob, shas = {}, {}
    for k in EMBED:
        b = open(os.path.join(root, k), "rb").read()
        blob[k] = base64.b64encode(b).decode("ascii")
        shas[k] = sha(b)
    z = base64.b64encode(zlib.compress(json.dumps(blob, sort_keys=True).encode("ascii"), 9)).decode("ascii")
    wrapped = "\n" + "\n".join(textwrap.wrap(z, 118)) + "\n"
    rd = lambda n: open(os.path.join(HERE, n), encoding="utf-8").read()
    layer = rd("layer15.inc").replace("@@EMBED15@@", wrapped).replace("@@EMBED15_SHA@@", json.dumps(shas, indent=4, sort_keys=True))
    cell = rd("cell_template.py").replace("@@LAYER15@@", layer).replace("@@RUN15@@", rd("run15.inc"))
    assert "@@" not in cell
    compile(cell, "kaggle_cell.py", "exec")
    open(os.path.join(V15, "kaggle_cell.py"), "w", encoding="utf-8", newline="\n").write(cell)
    files = {}
    for k in EMBED:
        b = open(os.path.join(root, k), "rb").read()
        files[k] = {"sha256": sha(b), "size": len(b)}
    core = open(os.path.join(root, "mc"), "rb").read()
    mf = {"schema": 1, "name": "MineKaggle v15 Helios II", "core": "mc", "core_sha256": sha(core), "files": files, "cell_sha256": sha(cell.encode("utf-8")),
          "languages": ["Python", "C", "Rust", "GLSL", "JavaScript", "TypeScript"]}
    json.dump(mf, open(os.path.join(V15, "manifest.json"), "w", encoding="utf-8"), indent=1)
    print("kaggle_cell.py  %d bytes, %d lines | embedded payload %d bytes" % (len(cell.encode()), cell.count("\n"), len(z)))


if __name__ == "__main__":
    main()
