# -*- coding: utf-8 -*-
"""make_patches16.py - writes v16/patches.json. Usage: python3 make_patches16.py [patched_core_or_html_to_verify_against]
Every patch is an exact-once anchor (same engine as v13 / v14 / v15): a missing or ambiguous anchor is skipped, never forced."""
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

# ---- gameplay (page JavaScript) ----------------------------------------------------------------------------------------------------------
add("v16-js-module", "/* ---- 06_entities.js ---- */", "before", lang="js", file="v16/js/mk16.js", suffix="\n")
add("v16-drop-delay", "this.age = 0; this.delay = 0.5; this.dead = false;", "replace", lang="js",
    text="this.age = 0; this.delay = MK16.on ? MK16.C.delay : 0.5; this.dead = false;")
add("v16-drop-pickup", "if (this.delay <= 0 && !p.dead) {", "before", lang="js", text="if (MK16.pickup(this, dt)) return;\n    ")
add("v16-drop-tick", "for (const d of G.drops) d.update(dt); G.drops = G.drops.filter(d => !d.dead);", "replace", lang="js",
    text="MK16.tick(dt); for (const d of G.drops) d.update(dt); G.drops = G.drops.filter(d => !d.dead);")
add("v16-drop-draw", "for (const d of G.drops) d.draw(rr);", "replace", lang="js", text="MK16.drawDrops(rr);")
add("v16-drop-cap", "if (G.drops.length > 250) G.drops.shift();", "replace", lang="js", text="if (G.drops.length > (MK16.on ? MK16.C.dropCap : 250)) G.drops.shift();")
add("v16-key-q", "if (c === 'KeyQ') { const s = G.inv.heldStack();", "replace", lang="js",
    text="if (c === 'KeyQ' && e.ctrlKey && MK16.on) { e.preventDefault(); MK16.throwStack(); } else if (c === 'KeyQ') { const s = G.inv.heldStack();")

# ---- picture quality (data only: the v5 / v10 frame governor still sheds resolution -> POM -> rays -> bloom when the GPU is short of head-room) -----
add("v16-quality-high",
    "{name: '高', scaleMax: 1.5, scale: 1.0, min: 0.6, shadow: true, shE: 46, shRes: 2048, bloom: true, fxaa: true, rays: true, cell: 128, pom: 1, bump: 1, hdr: true, aniso: 8, sharp: 0.5, bev: 0.6},",
    "replace", lang="js", group="quality", optional=True,
    text="{name: '高', scaleMax: 1.75, scale: 1.0, min: 0.6, shadow: true, shE: 52, shRes: 3072, bloom: true, fxaa: true, rays: true, cell: 128, pom: 1, bump: 1, hdr: true, aniso: 16, sharp: 0.6, bev: 0.8},")

# ---- banner ------------------------------------------------------------------------------------------------------------------------------
add("v16-py-banner",
    "<b style='color:#7CFC9A'>MineKaggle v15 Meridian</b> <span style='opacity:.7'>(v11 core untouched + v13 kernels + Aurora HD pack + Forge terrain-light atlas 2.7x faster + Helios shader)</span>",
    "replace", lang="python", optional=True,
    text="<b style='color:#7CFC9A'>MineKaggle v16 Vanguard</b> <span style='opacity:.7'>(v15 Meridian + hold-Q drop, 7.5-block magnet pickup, drop merging, HD quality headroom)</span>")

spec = {"schema": 1,
        "about": "v16 'Vanguard' patches, applied on top of the v15-patched core. Page JavaScript only (+ banner): hold-Q drop, pickup, entity budget, quality head-room. "
                 "World generation, saves, recipes, multiplayer and every shader stay v11 / v14. Exact-once anchors: missing / ambiguous = skipped, never forced.",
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
