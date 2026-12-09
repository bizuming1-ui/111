# -*- coding: utf-8 -*-
"""build_cell16.py - assembles v16/kaggle_cell.py: loader template + the complete v15 cell (zlib+base64, SHA-256) + the v16 files.
   python3 v16/tools/make_patches16.py && python3 v16/tools/build_cell16.py"""
import base64, hashlib, json, os, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
V16 = os.path.normpath(os.path.join(HERE, ".."))
REPO = os.path.normpath(os.path.join(V16, ".."))


def sha(b):
    return hashlib.sha256(b).hexdigest()


def wrap(b, w=140):
    s = base64.b64encode(zlib.compress(b, 9)).decode("ascii")
    return "\n".join(s[i:i + w] for i in range(0, len(s), w))


v15 = open(os.path.join(REPO, "v15", "kaggle_cell.py"), "rb").read()
names = ["v16/patches.json", "v16/js/mk16.js", "v16/native/pulse16.c"]
files = {n: open(os.path.join(REPO, n), "rb").read() for n in names}
blob = json.dumps({n: base64.b64encode(b).decode("ascii") for n, b in files.items()}).encode("utf-8")
tpl = open(os.path.join(HERE, "cell_template16.py"), encoding="utf-8").read()
out = (tpl.replace("@@V15@@", wrap(v15)).replace("@@FILES@@", wrap(blob)).replace("@@V15_SHA@@", sha(v15))
          .replace("@@FILES_SHA@@", json.dumps({n: sha(b) for n, b in files.items()}, indent=4)))
dst = os.path.join(V16, "kaggle_cell.py")
open(dst, "w", encoding="utf-8", newline="\n").write(out)
print("wrote %s | %.1f KB | v15 cell %.1f KB embedded | files %s" % (dst, len(out.encode("utf-8")) / 1024, len(v15) / 1024, ", ".join(names)))
