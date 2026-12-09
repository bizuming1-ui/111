# -*- coding: utf-8 -*-
"""Source of truth of v14/patches.json.  Run:  python3 v14/tools/make_patches.py
The v14 patches sit ON TOP of the v13-patched core (the v11 core `mc` is still byte-for-byte untouched).  Every patch is an exact-once anchor:
a missing / ambiguous anchor is skipped (optional ones silently), never forced.  All GLSL is behind #ifdef V14 / V14T, and the page only
compiles that variant after the plain one has proven it can be replaced (MK14.pick) - a driver that refuses it keeps the v13 shader."""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))

GLSL_DECL = r"""
#ifdef V14
uniform vec4 uT14, uT15;
#ifdef V14T
uniform sampler2D uTerr;
vec4 terrTile(float q, vec2 uv){ float T=uT14.w; vec2 tc=clamp(uv*T,vec2(0.5),vec2(T-0.5)); vec2 o=vec2(mod(q,2.0),floor(q*0.5))*T; return texture2D(uTerr,(tc+o)/(2.0*T)); }
vec4 cdist14(vec4 d){ return min(abs(d),min(abs(d+12.0),abs(d-12.0))); }
float terrSunVis(vec2 uv){
  vec4 a0=terrTile(0.0,uv), a1=terrTile(1.0,uv), a2=terrTile(2.0,uv);
  float az=atan(uSunDir.z,uSunDir.x); az+=step(az,0.0)*6.2831853; float f=az*1.9098593;
  vec4 wa=max(1.0-cdist14(vec4(f)-vec4(0.0,1.0,2.0,3.0)),0.0), wb=max(1.0-cdist14(vec4(f)-vec4(4.0,5.0,6.0,7.0)),0.0), wc=max(1.0-cdist14(vec4(f)-vec4(8.0,9.0,10.0,11.0)),0.0);
  float sl=(dot(a0,wa)+dot(a1,wb)+dot(a2,wc))*4.5-0.5;
  float te=uSunDir.y/max(length(uSunDir.xz),0.0001);
  return 1.0-smoothstep(te-0.04,te+0.10,sl);
}
#endif
#endif"""

GLSL_TERRAIN = r"""
#ifdef V14T
 float tv14=1.0, tcv14=0.0;
 { vec2 tuv=(vW.xz-uT14.xy)*uT14.z; float ef=smoothstep(0.0,0.04,min(min(tuv.x,1.0-tuv.x),min(tuv.y,1.0-tuv.y)));
   if(ef>0.0&&uT15.x>0.0){ vec4 tg=terrTile(3.0,tuv); float gh=tg.r*63.75; float k=ef*(1.0-clamp((vW.y-gh-1.5)/12.0,0.0,1.0));
     sk*=mix(1.0,tg.g,k*uT15.x); tcv14=(tg.b-0.502)*2.0*k*uT15.x*step(uPass,0.5);
     if(uSunI>0.05&&uSunDir.y>0.02) tv14=mix(1.0,terrSunVis(tuv),k*uT15.w); } }
#endif"""

GLSL_SHADOW = r"""
#ifdef V14T
 sh*=mix(1.0,tv14,(uSh>0.5)?smoothstep(uT15.y,uT15.z,vDist):1.0);
#endif"""

GLSL_HEMI = r"""
#ifdef V14
 if(uPass<0.5){ vec3 hm=mix(uHorC,uZenC,clamp(N.y*0.5+0.5,0.0,1.0)); hm/=max(dot(hm,vec3(0.299,0.587,0.114)),0.05); lc*=mix(vec3(1.0),clamp(hm,vec3(0.7),vec3(1.5)),0.30*clamp(sk*2.2,0.0,1.0)*(1.0-0.7*clamp(ndl,0.0,1.0))); }
#endif"""

GLSL_FOG = r"""
#ifdef V14
 if(uUnder<0.5){ float mu=max(dot(vd,uSunDir),0.0); float ph=(pow(mu,6.0)*0.4+pow(mu,40.0)*0.5)*uSunI; vec3 fg3=vec3(fg,pow(fg,0.94),pow(fg,0.86)); c=mix(c,fogC+uSunCol*ph*0.5,fg3); gl_FragColor=vec4(c,a); }
 else { c=mix(c,fogC+uSunCol*sc*0.5,fg); gl_FragColor=vec4(c,a); }
#else
 c=mix(c,fogC+uSunCol*sc*0.5,fg); gl_FragColor=vec4(c,a);
#endif
 }"""

PICK_OLD = r"this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\n');"
PICK_NEW = (r"this.pWorld = (typeof MK14 !== 'undefined' && MK14.pick(this, d14 => this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\n' + d14))) || "
            r"this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL'], (this.hq ? HQD : '') + V6D + '#define V9 1\n');")

BOOT = ("try { const t14 = performance.now(); loadStatus('v14: 校验光照图并编译 Helios 着色器…', 0.176); const i14 = (typeof MK14 !== 'undefined') ? await MK14.ready() : {ok: false, note: 'module missing'}; "
        "G.meta.stages.push({lang: 'JS', name: 'v14 Helios 光照图 (Forge: C/Rust 逐字节一致, FNV-1a 校验)', ms: Math.round(performance.now() - t14), ok: !!i14.ok, note: i14.note}); } catch (e14) { console.warn('[v14] light atlas skipped', e14); }\n    ")

PY_FORGE = ('    FORGE14 = globals().get("FORGE14")\n'
            '    if FORGE14:\n'
            '        try:\n'
            '            globals()["V14_PAYLOAD"] = FORGE14(c, seed, n, threads, log)\n'
            '        except Exception as e14:\n'
            '            log.say("v14 forge skipped: %s" % e14)\n')

patches = [
    {"id": "v14-glsl-decl", "lang": "glsl", "find": "uniform vec3 uSkyTint, uFog, uSunDir, uSunCol, uCam, uHorC, uZenC; uniform vec2 uFogR, uShTexel;", "mode": "after", "text": GLSL_DECL},
    {"id": "v14-glsl-terrain", "lang": "glsl", "find": " float sk=pow(vL.x,1.55)*uDay; float bl=pow(vL.y,1.9);", "mode": "after", "text": GLSL_TERRAIN},
    {"id": "v14-glsl-sunshadow", "lang": "glsl", "find": "float sh=1.0; if(uSh>0.5&&ndlG>0.0&&open>0.0) sh=shadowAt(vSM,ndlG);", "mode": "after", "text": GLSL_SHADOW},
    {"id": "v14-glsl-hemisphere", "lang": "glsl", "find": " lc*=mix(0.84,1.04,rel);", "mode": "after", "text": GLSL_HEMI},
    {"id": "v14-glsl-cavity", "lang": "glsl", "find": "vec3 c=alb*lc*vL.z*(1.0-bevA*0.12)*pomAO; float a=1.0;", "mode": "after", "text": "\n#ifdef V14T\n c*=1.0+tcv14*0.07;\n#endif"},
    {"id": "v14-glsl-aerial", "lang": "glsl", "find": "c=mix(c,fogC+uSunCol*sc*0.5,fg); gl_FragColor=vec4(c,a); }", "mode": "replace", "text": GLSL_FOG},
    {"id": "v14-js-pick", "lang": "js", "find": PICK_OLD, "mode": "replace", "text": PICK_NEW},
    {"id": "v14-js-bind", "lang": "js", "find": "gl.uniform1f(W.uSh, useSh ? 1 : 0); const ss = this.sh ? 1 / this.sh.size : 0; gl.uniform2f(W.uShTexel, ss, ss);", "mode": "after",
     "text": " try { if (this.v14 && typeof MK14 !== 'undefined') MK14.bind(this, W, useSh); } catch (e14) { MK14.fail(e14); }"},
    {"id": "v14-js-module", "lang": "js", "find": "/* ---- 06_entities.js ---- */", "mode": "before", "file": "v14/js/helios14.js", "suffix": "\n"},
    {"id": "v14-js-boot", "lang": "js", "find": "loadStatus('创建 WebGL 渲染器…', 0.18);", "mode": "before", "text": BOOT},
    {"id": "v14-py-payload", "lang": "python", "find": '"net": {"enabled": bool(CONFIG.get("MULTIPLAYER", True)),', "mode": "before", "text": '"v14": globals().get("V14_PAYLOAD"),\n                    '},
    {"id": "v14-py-forge", "lang": "python", "find": '    photo_js = side_get("ts") or ""', "mode": "before", "text": PY_FORGE},
    {"id": "v14-py-banner", "lang": "python", "optional": True,
     "find": "<b style='color:#7CFC9A'>MineKaggle v13 Zenith</b> <span style='opacity:.7'>(v11 core + Aurora pack + proven zero-alloc mesher / light / fluid-burst kernels)</span>",
     "mode": "replace",
     "text": "<b style='color:#7CFC9A'>MineKaggle v14 Helios</b> <span style='opacity:.7'>(v11 core untouched + v13 kernels + Aurora pack + Forge terrain-light atlas + Helios shader)</span>"},
]

spec = {"schema": 1,
        "about": "v14 'Helios' patches, applied on top of the v13-patched core: terrain light atlas (Forge) + V14 world shader + payload hook. Exact-once anchors.",
        "patches": patches}

if __name__ == "__main__":
    out = os.path.join(HERE, "..", "patches.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
    print("wrote", os.path.normpath(out), len(patches), "patches")
