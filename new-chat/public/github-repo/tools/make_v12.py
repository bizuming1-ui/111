#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""make_v12.py - builds MineKaggle v12 "Prism" from the untouched v11 cell (legacy/mc_v11).

   * every change is a text patch that must match EXACTLY ONCE (assert) - if v11 ever changes, the build fails loudly instead of silently drifting
   * nothing is rewritten: the v11 pipeline, world generator, recipes, saves, shaders and network code are byte-for-byte the same
   * outputs:  mc                       the v12 Kaggle cell (still ONE self-contained, offline-capable file)
               mk/web/game.template.html, mk/src/*   the embedded C / C++ / Rust / TS / JS sources, split out for review, diff and CI
               manifest.json            sha256 of every published file (the lite cell verifies against it)
   usage: python3 tools/make_v12.py            (run from anywhere)
"""
import ast, hashlib, json, os, re, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
P = lambda *a: os.path.join(ROOT, *a)


def rd(path):
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


def wr(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def sub(s, old, new, count=1):
    n = s.count(old)
    assert n == count, "patch anchor matched %d times (want %d): %r" % (n, count, old[:90])
    return s.replace(old, new)


src = rd(P("legacy", "mc_v11"))
assert "M I N E K A G G L E   v11" in src, "legacy/mc_v11 is not the v11 cell"

# ------------------------------------------------------------------------------------------------ header
V12_HEADER = '''#  v12 "Prism": SAME world, SAME saves, SAME controls, SAME multiplayer, SAME recipes, SAME shaders, SAME pipeline - the materials move to GitHub and get anti-aliased (deeper, not bigger).
#     * resource pack: the ~80 photoreal v9 materials were synthesised texel by texel on the player's CPU at every start.  They are now BAKED OFFLINE (tools/bake_pack.js runs the game's own
#       synthesiser at 2x supersampling, box-filters it down to the 192 / 96 / 48 px tiers) and published in the GitHub repo as three small deflate bundles (mk/packs/prism-ssaa).
#       Result: anti-aliased cracks / grain / blades, smoother normals (no sparkle), and the atlas is ready in a fraction of the time.
#     * the BROWSER downloads the pack (jsDelivr -> raw.githubusercontent.com), not the kernel - so it works even when Kaggle Internet is off, as long as the player's browser can reach GitHub.
#       Inside Kaggle the kernel only looks (and, with Internet, pins the branch to its commit SHA so manifest and bundle can never be from different commits).
#     * safety (same philosophy as v6..v11): the pack must be baked from the identical 16 px art (FNV-1a), bundle size + SHA-256 + a FNV-1a per tile are verified, the v9 colour-identity test
#       is applied to every pack tile, the game never waits longer than PACK_WAIT_MS and a late pack swaps the atlas in live.  Offline / blocked / tampered / missing -> the exact v11 materials.
#     * CONFIG["RESOURCE_PACK"] = "off" restores v11 pixel for pixel.  New keys: RESOURCE_PACK, PACK_NAME, GITHUB_REPO, GITHUB_REF, PACK_PIN, PACK_BASES, PACK_WAIT_MS.
#     * lite cell: kaggle_lite.py (30 lines) downloads THIS cell from GitHub, verifies SHA-256, caches it, and runs it.  Overrides: MK_CONFIG_OVERRIDES = {"SEED": 7} or env MK_CONFIG (JSON).
#     * browser simulator: this cell still runs unchanged in Pyodide (WebAssembly).
# -------------------------------------------------------------------------------------
'''
src = sub(src, "#  M I N E K A G G L E   v11   -   infinite voxel world, NO height ceiling, for a CPU-only Kaggle notebook",
          "#  M I N E K A G G L E   v12   -   infinite voxel world, NO height ceiling, GitHub resource pack, for a CPU-only Kaggle notebook")
src = sub(src, '#  v11 "Apex": SAME world, SAME saves', V12_HEADER + '#  v11 "Apex": SAME world, SAME saves')

# ------------------------------------------------------------------------------------------------ CONFIG + overrides
CFG_ADD = '''    # ---- v12 "Prism": GitHub resource pack (downloaded by the player's BROWSER, so it works even when the Kaggle kernel has no Internet)
    "RESOURCE_PACK": "auto",     # "auto" = pack from GITHUB_REPO | "off" = procedural v9 materials exactly as v11 | "https://host/path" = your own mirror (folder holding <PACK_NAME>/pack.json)
    "PACK_NAME": "prism-ssaa",   # folder under mk/packs/ in the repo
    "GITHUB_REPO": "bizuming1-ui/111",
    "GITHUB_REF": "main",        # branch / tag / commit.  With Internet the kernel pins a branch to its commit SHA, so manifest and bundle always match
    "PACK_PIN": True,
    "PACK_BASES": [],            # extra mirrors tried FIRST (folders that contain <PACK_NAME>/pack.json)
    "PACK_WAIT_MS": 3500,        # the game never waits longer than this for the pack; a late pack swaps the atlas in live
'''
CFG_OVR = '''try:   # v12: the lite cell / simulator can override CONFIG without editing this file
    _ov = dict(globals().get("MK_CONFIG_OVERRIDES") or {})
    if os.environ.get("MK_CONFIG"):
        _ov.update(json.loads(os.environ["MK_CONFIG"]))
    CONFIG.update(_ov)
except Exception as _e:
    print("MK_CONFIG ignored:", _e)
'''
i = src.index('    "ICE": []')
j = src.index("\n", i) + 1
assert src[j] == "}", "CONFIG end not where expected"
src = src[:j] + CFG_ADD + "}\n" + CFG_OVR + src[j + 2:]

# ------------------------------------------------------------------------------------------------ version strings
for a, b in [("minekaggle_v11", "minekaggle_v12"), ("MineKaggle_v11", "MineKaggle_v12")]:
    src = src.replace(a, b)
src = sub(src, "MineKaggle v11 Apex - Windows Ultra launcher", "MineKaggle v12 Prism - Windows Ultra launcher")
src = sub(src, "title MineKaggle v11 Apex - Windows Ultra", "title MineKaggle v12 Prism - Windows Ultra")
src = sub(src, "return `MineKaggle v11  ${G.fps | 0} FPS", "return `MineKaggle v12  ${G.fps | 0} FPS")
src = sub(src, "无限高度 v11 Apex", "无限高度 v12 Prism")
src = sub(src, 'log.say("MineKaggle v11  |  Python', 'log.say("MineKaggle v12  |  Python')
src = sub(src, 'log.say("v11 wall-clock', 'log.say("v12 wall-clock')
src = sub(src, "<b style='color:#7CFC9A'>MineKaggle v11 Apex</b>", "<b style='color:#7CFC9A'>MineKaggle v12 Prism</b>")

# ------------------------------------------------------------------------------------------------ JS: markers + pack loader + hooks
pack_js = rd(P("mk", "web", "pack_loader.js"))
assert "'''" not in pack_js
src = sub(src, "const hsh = (x, y, s) => { let h = Math.imul((x | 0) * 73856093", "/*MK12-ART-BEGIN*/\nconst hsh = (x, y, s) => { let h = Math.imul((x | 0) * 73856093")
src = sub(src, "let ATLAS = null;\nfunction buildAtlas() {", "/*MK12-ART-END*/\nlet ATLAS = null;\nfunction buildAtlas() {")
src = sub(src, "/* ---- v3: HD atlas synthesis (16 px art", pack_js + "\n/* ---- v3: HD atlas synthesis (16 px art")
src = sub(src, "const SHINY = /ore|diamond|gold|iron|ice|glass|obsidian|snow/;", "/*MK12-HD-BEGIN*/\nconst SHINY = /ore|diamond|gold|iron|ice|glass|obsidian|snow/;")
src = sub(src, "/* ===================== GLSL (WebGL1).", "/*MK12-HD-END*/\n/* ===================== GLSL (WebGL1).")
# buildHD9: use verified pack tiles instead of synthesising; remember which tiles WERE synthesised (the baker reads it)
src = sub(src, "const rad = Math.max(2, Math.round(C * .045)); let done = 0, reverted = 0;",
          "const rad = Math.max(2, Math.round(C * .045)); let done = 0, reverted = 0, packed = 0;\n  const pk = PACK.get(C); if (!pk) PACK.want(C);   /* v12: GitHub resource pack (null until downloaded + verified) */")
src = sub(src, "if (!an) continue; ar /= an; ag /= an; ab /= an; const avgL = .299 * ar + .587 * ag + .114 * ab;",
          "if (!an) continue; ar /= an; ag /= an; ab /= an; const avgL = .299 * ar + .587 * ag + .114 * ab;\n"
          "    if (pk) { const pt = pk.tiles.get(ti); if (pt && packApply(pt, C, G, cell, N, tx, ty, alb, nrm, hgt, ar, ag, ab)) { packed++; continue; } }")
src = sub(src, "    done++;\n  }\n  if (typeof console !== 'undefined') console.info('[v9] photoreal materials: ' + done + ' tiles synthesised, ' + reverted + ' kept as v8",
          "    done++; (base.v9t || (base.v9t = [])).push(ti);\n  }\n  if (typeof console !== 'undefined') console.info('[v9] photoreal materials: ' + done + ' tiles synthesised, ' + packed + ' from the GitHub pack, ' + reverted + ' kept as v8")
# Renderer: rebuild the atlas when a pack arrives (fast: pack tiles are copied, not synthesised)
src = sub(src, "if (this.cell !== cell || !this.tex) {", "if (this.cell !== cell || !this.tex || this.packRev !== PACK.rev) {")
src = sub(src, "this.tex = mk(hd.alb); this.nrm = mk(hd.nrm); this.cell = cell;", "this.tex = mk(hd.alb); this.nrm = mk(hd.nrm); this.cell = cell; this.packRev = PACK.rev;")
src = sub(src, "    this.setQuality(2);\n    V10.attach(this);\n  }",
          "    this.setQuality(2);\n    V10.attach(this);\n    PACK.listen(C => { try { if (((this.cell * 3) >> 2) === C) this.initAtlas(this.cell, this.qp.aniso); } catch (e) { console.warn('[pack] atlas refresh failed', e); } });   /* v12 */\n  }")
# boot(): start the manifest request as early as possible, wait (bounded) just before the renderer is created
src = sub(src, "let t0 = performance.now(); buildAtlas(); HUD.init();", "let t0 = performance.now(); buildAtlas(); PACK.warm(); HUD.init();")
src = sub(src, "    loadStatus('创建 WebGL 渲染器…', 0.18);\n",
          "    if (PACK.enabled) {   /* v12 Prism: never blocks longer than waitMs; a late pack is swapped in by Renderer.listen */\n"
          "      t0 = performance.now(); loadStatus('GitHub 资源包 (Prism)…', 0.17);\n"
          "      const qi = Math.max(0, Math.min(QUALITY.length - 1, (G.settings.quality === undefined ? 2 : G.settings.quality) | 0)), C0 = (QUALITY[qi].cell * 3) >> 2;\n"
          "      const L = await Promise.race([PACK.want(C0), new Promise(res => setTimeout(() => res(null), (MK && MK.pack && MK.pack.waitMs) || 3500))]);\n"
          "      G.meta.stages.push({lang: 'JS', name: 'GitHub 资源包 Prism (SSAA 烘焙材质 → 图集)', ms: Math.round(performance.now() - t0), ok: !!L, note: L ? L.tiles.size + ' 个材质 · ' + C0 + ' px · ' + PACK.S.base : '暂用程序化 v9 材质 (后台继续下载) · ' + (PACK.log().slice(-1)[0] || '未配置')});\n"
          "    }\n    loadStatus('创建 WebGL 渲染器…', 0.18);\n")

# ------------------------------------------------------------------------------------------------ Python: pack stage + page data + overlap
PY_PACK = '''# ---------------------------------------------------------------------- v12 "Prism": GitHub resource pack (the BROWSER downloads it; the kernel only resolves + probes)
PACK_STATE = {"enabled": False, "name": "prism-ssaa", "bases": [], "waitMs": 3500, "ref": ""}


def _http_get(url, timeout=3.0, accept="*/*"):
    import urllib.request
    req = urllib.request.Request(url, headers={"User-Agent": "minekaggle-v12", "Accept": accept})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def stage_pack(log):
    t0 = time.time()
    mode = CONFIG.get("RESOURCE_PACK", "auto")
    PACK_STATE.update({"name": str(CONFIG.get("PACK_NAME") or "prism-ssaa"), "waitMs": int(CONFIG.get("PACK_WAIT_MS", 3500))})
    if mode in (False, None) or str(mode).lower() in ("off", "false", "0", "no"):
        log.stage("Pack", "GitHub resource pack (disabled)", 0, False, "RESOURCE_PACK=off -> procedural v9 materials, exactly as v11")
        return None
    repo, ref = str(CONFIG.get("GITHUB_REPO")), str(CONFIG.get("GITHUB_REF"))
    bases, notes = [str(b).rstrip("/") for b in (CONFIG.get("PACK_BASES") or [])], []
    if isinstance(mode, str) and mode.lower().startswith("http"):
        bases.append(mode.rstrip("/"))
    else:
        if CONFIG.get("PACK_PIN", True) and not re.fullmatch(r"[0-9a-f]{40}", ref):
            try:
                sha = _http_get("https://api.github.com/repos/%s/commits/%s" % (repo, ref), 3.0, "application/vnd.github.sha").decode().strip()
                if re.fullmatch(r"[0-9a-f]{40}", sha):
                    ref = sha
                    notes.append("pinned to commit " + sha[:8])
            except Exception as e:
                notes.append("not pinned (%s)" % type(e).__name__)
        bases += ["https://cdn.jsdelivr.net/gh/%s@%s/mk/packs" % (repo, ref), "https://raw.githubusercontent.com/%s/%s/mk/packs" % (repo, ref)]
    seen = ""
    for b in bases:     # the kernel only LOOKS (it may have no Internet at all); the player's browser downloads the real bundle
        try:
            m = json.loads(_http_get(b + "/" + PACK_STATE["name"] + "/pack.json", 3.0).decode())
            seen = "pack %s v%s, tiers %s px" % (m.get("name"), m.get("version"), "/".join(sorted(m.get("levels", {}), key=int)))
            break
        except Exception:
            pass
    PACK_STATE.update({"enabled": True, "bases": bases, "ref": ref})
    note = (seen or "kernel cannot see the pack (Internet off or not published yet) - the browser tries on its own") + ((" | " + " | ".join(notes)) if notes else "") + " | any failure -> procedural v9 materials"
    log.stage("Pack", "GitHub resource pack (browser downloads + verifies)", (time.time() - t0) * 1000, True, note)
    return PACK_STATE


def pack_config():
    return {"enabled": bool(PACK_STATE["enabled"]), "name": PACK_STATE["name"], "bases": list(PACK_STATE["bases"]), "waitMs": PACK_STATE["waitMs"]}


'''
src = sub(src, "def build_page(meta, world_b64, biomes_b64, bake, flags, photo_js=\"\"):", PY_PACK + "def build_page(meta, world_b64, biomes_b64, bake, flags, photo_js=\"\"):")
src = sub(src, '"v10": {"fnv": V10_STATE["fnv"]},', '"v10": {"fnv": V10_STATE["fnv"]}, "pack": pack_config(),')
src = sub(src, '("v10", lambda: stage_v10(log, work, tools, out)), ("v11", lambda: stage_v11(log, work, tools))]',
          '("v10", lambda: stage_v10(log, work, tools, out)), ("v11", lambda: stage_v11(log, work, tools)), ("pack", lambda: stage_pack(log))]')
src = sub(src, 'for k in ("recipes", "v9", "v10", "v11"):\n        side_get(k)', 'for k in ("recipes", "v9", "v10", "v11", "pack"):\n        side_get(k)')
src = sub(src, "5 audit stages (TS / recipes / noise / extruder / height) run beside", "6 side stages (TS / recipes / noise / extruder / height / GitHub pack) run beside")

ast.parse(src)          # the patched cell must still be valid Python
wr(P("mc"), src)

# ------------------------------------------------------------------------------------------------ split the embedded sources (read via ast: nothing is executed)
tree = ast.parse(src)
consts = {}
for node in tree.body:
    if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name) and isinstance(node.value, ast.Constant) and isinstance(node.value.value, str):
        consts[node.targets[0].id] = node.value.value
NAMES = {"GAME_TEMPLATE": "mk/web/game.template.html", "C_SOURCE": "mk/src/terrain.c", "CPP_SOURCE": "mk/src/relief.cpp", "RUST_SOURCE": "mk/src/decor.rs",
         "PHOTO_TS": "mk/src/photo.ts", "RECIPE_C_SOURCE": "mk/src/recipes_check.c", "V9_C_SOURCE": "mk/src/noise_check.c", "V9_JS_TAIL": "mk/src/noise_check_tail.js",
         "VERIFY_JS": "mk/src/verify.js", "V10_C_SOURCE": "mk/src/item_check.c", "BUILD_SH": "mk/src/build.sh", "WIN_BAT": "mk/src/windows.bat"}
for var, rel in NAMES.items():
    assert var in consts, "embedded source %s not found" % var
    wr(P(*rel.split("/")), consts[var])
for var, text in consts.items():
    if var not in NAMES and len(text) > 800:
        print("note: module-level string %-18s (%d bytes) is not exported" % (var, len(text)))

# ------------------------------------------------------------------------------------------------ manifest
files = []
for base, dirs, names in os.walk(ROOT):
    dirs[:] = sorted(d for d in dirs if d not in (".git", "node_modules", "__pycache__"))
    for n in sorted(names):
        full = os.path.join(base, n)
        rel = os.path.relpath(full, ROOT).replace(os.sep, "/")
        if rel in ("manifest.json",) or rel.endswith(".zip"):
            continue
        data = open(full, "rb").read()
        files.append({"path": rel, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()})
man = {"name": "minekaggle", "version": "12.0.0", "codename": "Prism", "entry": "mc", "lite": "kaggle_lite.py", "legacy": "legacy/mc_v11", "files": files}
wr(P("manifest.json"), json.dumps(man, indent=1) + "\n")
print("v12 cell: %d bytes, %d lines | %d files in manifest" % (len(src.encode("utf-8")), src.count("\n") + 1, len(files)))
