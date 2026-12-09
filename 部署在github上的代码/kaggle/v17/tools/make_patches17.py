# -*- coding: utf-8 -*-
"""make_patches17.py - writes v17/patches.json (exact-once anchors, same engine as v13..v16: a missing / ambiguous anchor is skipped, never forced).
   python3 kaggle/v17/tools/make_patches17.py [core_file_to_verify_against]"""
import json, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "patches.json")
P = []


def add(id, find, mode, text=None, **kw):
    d = {"id": id, "find": find, "mode": mode}
    if text is not None:
        d["text"] = text
    d.update(kw)
    P.append(d)


# ---- page JavaScript: the Lumen module + the program picker ----------------------------------------------------------------------------
add("v17-js-module", "/* ---- 06_entities.js ---- */", "before", lang="js", file="v17/js/mk17.js", suffix="\n")
add("v17-js-post",
    "const p = r.prog(VS_POST, FS_POST, ['aP'], V6D + '#define V10 1\\n'); r.v10p = true; return p;",
    "replace", lang="js",
    text="{ const p17 = (typeof MK17 !== 'undefined') ? MK17.post(r, V6D) : null; if (p17) { r.v10p = true; return p17; } } "
         "const p = r.prog(VS_POST, FS_POST, ['aP'], V6D + '#define V10 1\\n'); r.v10p = true; return p;")

# ---- GLSL: the Lumen block inside the existing post shader (compiled only when the V17 define is present) -----------------------------
add("v17-glsl-post", " col=(col-0.5)*1.05+0.5;\n", "after", lang="glsl", file="v17/glsl/lumen17_post.glsl")

# ---- banner ----------------------------------------------------------------------------------------------------------------------------
add("v17-py-banner",
    "<b style='color:#7CFC9A'>MineKaggle v16 Vanguard</b> <span style='opacity:.7'>(v15 Meridian + hold-Q drop, 7.5-block magnet pickup, drop merging, HD quality headroom)</span>",
    "replace", lang="python", optional=True,
    text="<b style='color:#7CFC9A'>MineKaggle v17 Lumen</b> <span style='opacity:.7'>(v16 Vanguard + Lumen grade: local contrast, vibrance, filmic shoulder on every preset; F8 = A/B)</span>")

spec = {"schema": 1,
        "about": "v17 'Lumen' patches, applied on top of the v16-patched core. One extra GLSL block in the post shader (compiled only for the V17 variant, "
                 "validated by glslangValidator at build time and by the driver at run time) + a small page module (F8 A/B). World generation, saves, "
                 "recipes, multiplayer, gameplay and every other shader stay as in v11..v16. Exact-once anchors: missing / ambiguous = skipped, never forced.",
        "patches": P}
with open(OUT, "w", encoding="utf-8") as f:
    json.dump(spec, f, ensure_ascii=False, indent=1)
print("wrote", os.path.normpath(OUT), len(P), "patches")

if len(sys.argv) > 1:
    src = open(sys.argv[1], encoding="utf-8").read()
    bad = 0
    for p in P:
        n = src.count(p["find"])
        print("%-18s anchors x%d %s" % (p["id"], n, "" if n == 1 else ("(optional)" if p.get("optional") else "<-- PROBLEM")))
        bad += (n != 1 and not p.get("optional"))
    sys.exit(1 if bad else 0)
