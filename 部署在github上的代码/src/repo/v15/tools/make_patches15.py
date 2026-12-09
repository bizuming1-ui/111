# -*- coding: utf-8 -*-
"""Source of truth of v15/patches.json.  Run:  python3 v15/tools/make_patches15.py
The v15 patches sit ON TOP of the v14-patched core (v11 `mc`, v12, v13, v14 layers are untouched).  Every patch is an exact-once anchor; a missing / ambiguous
anchor is skipped (optional ones silently), never forced.  The GLSL edit is neutral on a v14 atlas (alpha = 255 there): `mix(0.80, 1.0, smoothstep(.., 1.0))` = 1.0."""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))

patches = [
    # wide (144 block) sky visibility, stored in the alpha of atlas tile 3, multiplies the sky-ambient term `sk` next to the 64-block AO of v14: valleys up to -20 %, ridges untouched
    {"id": "v15-glsl-wide-ao", "lang": "glsl", "find": "sk*=mix(1.0,tg.g,k*uT15.x);", "mode": "replace",
     "text": "sk*=mix(1.0,tg.g*mix(0.80,1.0,smoothstep(0.30,0.95,tg.a)),k*uT15.x);"},
    {"id": "v15-js-note", "lang": "js", "optional": True,
     "find": "轮蒙特卡洛 AO · 12 方位地平线阴影 · ' + (D.engine || 'C')", "mode": "replace",
     "text": "轮蒙特卡洛 AO · 12 方位地平线阴影 · ' + (D.wide ? '144 格远程天空遮蔽 · ' : '') + (D.engine || 'C')"},
    {"id": "v15-py-banner", "lang": "python", "optional": True,
     "find": "<b style='color:#7CFC9A'>MineKaggle v14 Helios</b> <span style='opacity:.7'>(v11 core untouched + v13 kernels + Aurora pack + Forge terrain-light atlas + Helios shader)</span>",
     "mode": "replace",
     "text": "<b style='color:#7CFC9A'>MineKaggle v15 Helios II</b> <span style='opacity:.7'>(v11 core untouched + v13 kernels + Aurora pack + Forge II vectorised light atlas + wide sky occlusion + Helios shader)</span>"},
]

spec = {"schema": 1, "about": "v15 'Helios II' patches, applied on top of the v14-patched core: wide sky occlusion in the world shader + labels. Exact-once anchors.", "patches": patches}

if __name__ == "__main__":
    out = os.path.join(HERE, "..", "patches.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
    print("wrote", os.path.normpath(out), len(patches), "patches")
