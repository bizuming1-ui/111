# -*- coding: utf-8 -*-
"""build_cell17.py - assembles v17/kaggle_cell.py: loader template + the complete v16 cell (zlib+base64, SHA-256) + the v17 files.
   python3 kaggle/v17/tools/make_patches17.py && python3 kaggle/v17/tools/build_cell17.py <path-to-v16-cell> [out]"""
import base64, hashlib, json, os, sys, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
V17 = os.path.normpath(os.path.join(HERE, ".."))


def sha(b):
    return hashlib.sha256(b).hexdigest()


def wrap(b, w=140):
    s = base64.b64encode(zlib.compress(b, 9)).decode("ascii")
    return "\n".join(s[i:i + w] for i in range(0, len(s), w))


v16 = open(sys.argv[1], "rb").read()
dst = sys.argv[2] if len(sys.argv) > 2 else os.path.join(V17, "kaggle_cell.py")
names = ["v17/patches.json", "v17/js/mk17.js", "v17/glsl/lumen17_post.glsl"]
files = {n: open(os.path.join(V17, n[len("v17/"):]), "rb").read() for n in names}
blob = json.dumps({n: base64.b64encode(b).decode("ascii") for n, b in files.items()}).encode("utf-8")
tpl = open(os.path.join(HERE, "cell_template17.py"), encoding="utf-8").read()
out = (tpl.replace("@@V16@@", wrap(v16)).replace("@@FILES@@", wrap(blob)).replace("@@V16_SHA@@", sha(v16))
          .replace("@@FILES_SHA@@", json.dumps({n: sha(b) for n, b in files.items()}, indent=4)))
open(dst, "w", encoding="utf-8", newline="\n").write(out)
print("wrote %s | %.1f KB | v16 cell %.1f KB embedded | files %s" % (dst, len(out.encode("utf-8")) / 1024, len(v16) / 1024, ", ".join(names)))
