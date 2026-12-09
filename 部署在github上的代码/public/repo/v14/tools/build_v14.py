#!/usr/bin/env python3
"""Release tool: assembles v14/kaggle_cell.py (readable Python + one compressed payload) and v14/manifest.json.
   usage: python3 v14/tools/build_v14.py     (run from anywhere; needs nothing but python3; run check_kernel.py first)"""
import os, json, zlib, base64, hashlib
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); repo = os.path.dirname(root)
rd = lambda *p: open(os.path.join(*p), encoding="utf-8").read()

SHADER_DECL = "\n#ifdef HX14\nuniform sampler2D uMacro; uniform vec4 uMacroP; uniform float uMacroK;\n#endif"
SHADER_SKY = """
#ifdef HX14
 vec3 mac=vec3(1.0);
 { vec2 mu=(vW.xz-uMacroP.xy)*uMacroP.z; vec2 ed=abs(mu-0.5); float mw=uMacroK*(1.0-smoothstep(0.40,0.49,max(ed.x,ed.y))); vec4 mt=texture2D(uMacro,mu);
   float oc=pow(mt.r,1.6); mac=vec3(mix(1.0,mix(0.62,1.0,oc),mw), mix(1.0,mt.g,mw), mw);   /* v14: x ambient openness, y sun visibility, z weight */
   sk*=mix(1.0,mac.x,smoothstep(0.5,1.0,vL.x)); }
#endif
"""
SHADER_SUN = """
#ifdef HX14
 if(ndlG>0.0) sh*=mix(1.0,mac.y,smoothstep(0.35,0.9,vL.x)*(uSh>0.5?smoothstep(26.0,58.0,vDist):1.0));   /* v14: mountain shadows beyond the shadow map */
#endif
"""
PROG_FIND = "try { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\\n'); this.v9 = true; }"
PROG_NEW = ("try { this.pWorld = null; if (HX14.on()) { try { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\\n#define HX14 1\\n'); this.v9 = true; }"
            " catch (eh) { console.warn('[v14] macro-light shader rejected -> exact v13 shaders', eh); this.pWorld = null; HX14.state.enabled = false; } }"
            " if (!this.pWorld) { this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\\n'); this.v9 = true; } }")
BOOT = ("try { const t14 = performance.now(); const s14 = HX14.init(seed); const u14 = (window.__MK && window.__MK.v14 && window.__MK.v14.url) || '';"
        " G.meta.stages.push({lang: 'JS', name: 'v14 Helios 宏观光照 (地形级天空遮蔽 + 远距山影; C / JS 逐字节一致, 先自检再启用)', ms: Math.round(performance.now() - t14), ok: !!s14.proven, note: s14.note + (u14 ? ' | Kaggle CPU farm ' + u14 : ' | local kernel')}); }"
        " catch (e14) { console.warn('[v14] skipped', e14); }\n    ")
P = [
 {"id": "py-v14-cfg", "lang": "python", "find": "\"v12\": globals().get(\"V12_PACK\"),", "mode": "after", "text": " \"v14\": globals().get(\"V14_CFG\"),"},
 {"id": "js-hx-module", "lang": "js", "find": "/* ---- 06_entities.js ---- */", "mode": "before", "text": rd(root, "js", "helios14.js") + "\n"},
 {"id": "js-hx-boot", "lang": "js", "find": "loadStatus('创建 WebGL 渲染器…', 0.18);", "mode": "before", "text": BOOT},
 {"id": "js-hx-decl", "lang": "glsl", "find": "uniform sampler2D uTex, uShadow, uNrm;", "mode": "after", "text": SHADER_DECL},
 {"id": "js-hx-sky", "lang": "glsl", "find": "float sk=pow(vL.x,1.55)*uDay; float bl=pow(vL.y,1.9);", "mode": "after", "text": SHADER_SKY},
 {"id": "js-hx-sun", "lang": "glsl", "find": "if(uSh>0.5&&ndlG>0.0&&open>0.0) sh=shadowAt(vSM,ndlG);", "mode": "after", "text": SHADER_SUN},
 {"id": "js-hx-prog", "lang": "js", "find": PROG_FIND, "mode": "replace", "text": PROG_NEW},
 {"id": "js-hx-bind", "lang": "js", "find": "gl.uniform2f(W.uShTexel, ss, ss);", "mode": "after",
  "text": " try { HX14.bind(gl, W, this, eye, sp.sun, w); } catch (e14) { HX14.state.enabled = false; console.warn('[v14] bind off', e14); }"},
 {"id": "boost-sh-high", "group": "boost", "lang": "js", "find": "shE: 46, shRes: 2048", "mode": "replace", "text": "shE: 46, shRes: 3072"},
 {"id": "boost-sh-4k", "group": "boost", "lang": "js", "find": "shE: 64, shRes: 3072", "mode": "replace", "text": "shE: 64, shRes: 4096"},
]
payload = {"cell13": rd(repo, "v13", "kaggle_cell.py"), "helios_js": rd(root, "js", "helios14.js"), "helios_c": rd(root, "native", "helios.c"), "patches": P}
raw = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
b64 = base64.b64encode(zlib.compress(raw, 9)).decode("ascii")
blob = "\n".join(b64[i:i + 110] for i in range(0, len(b64), 110))
cell = rd(root, "cell_template.py").replace("__BLOB__", blob)
open(os.path.join(root, "kaggle_cell.py"), "w", encoding="utf-8").write(cell)
json.dump({"schema": 1, "name": "MineKaggle v14 Helios", "payload_sha256": hashlib.sha256(raw).hexdigest(), "cell_bytes": len(cell.encode("utf-8")),
           "patches": [p["id"] for p in P], "files": {k: hashlib.sha256(open(os.path.join(root, k), "rb").read()).hexdigest() for k in ("js/helios14.js", "native/helios.c", "cell_template.py")}},
          open(os.path.join(root, "manifest.json"), "w"), indent=1)
print("v14/kaggle_cell.py: %d bytes (payload %d -> %d bytes zlib), %d patches" % (len(cell.encode("utf-8")), len(raw), len(b64), len(P)))
