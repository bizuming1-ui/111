/* ---- 14_helios.js ---- */
/* ================= MineKaggle v14 "Helios" :: terrain light atlas + shader upgrade =================
   The Kaggle cell bakes (forge.c, all cores) one RGBA atlas for the pre-baked window and embeds it as MK.v14.b64:
     tiles 0-2  horizon slope toward 12 sun azimuths  -> mountain shadows far beyond the shadow map (and on Low / Medium, which have no shadow map)
     tile  3    ground height, sky visibility (horizon AO), convexity
   This module: inflates + un-filters + FNV-1a-verifies the atlas, uploads it as a texture and compiles the V14 variant of the world shader.
   Everything is fail-safe: no atlas / a mismatching FNV / a shader the driver refuses  ->  the renderer keeps the exact v13 shader and look. */
const MK14 = (() => {
  let map = null, info = {ok: false, note: 'no light atlas embedded'}, off = false;
  const fnv = (u8) => { let h = 0x811C9DC5; for (let i = 0; i < u8.length; i++) { h ^= u8[i]; h = Math.imul(h, 16777619); } return h >>> 0; };
  async function ready() {
    const D = typeof window !== 'undefined' && window.__MK && window.__MK.v14;
    if (!D || !D.b64) { info = {ok: false, note: 'no light atlas (no native toolchain here) - V14 shader without terrain bake'}; return info; }
    const t0 = performance.now();
    try {
      const raw = await inflateB64(D.b64), T = D.size | 0, A = 2 * T;
      if (!(T >= 64 && T <= 1024) || raw.length !== A * A * 4) throw new Error('bad atlas size');
      for (let r = 0; r < A; r++) { const o = r * A * 4; for (let i = o + 4; i < o + A * 4; i++) raw[i] = raw[i] + raw[i - 4]; }   /* undo the PNG-Sub filter (Uint8Array wraps mod 256) */
      const got = fnv(raw);
      if (got !== (D.fnv >>> 0)) throw new Error('FNV-1a mismatch ' + got.toString(16) + ' != ' + (D.fnv >>> 0).toString(16));
      map = {T, A, x0: D.x0, z0: D.z0, data: raw, passes: D.passes | 0, tex: null, owner: null};
      info = {ok: true, ms: performance.now() - t0, note: T + '×' + T + ' 光照图 · ' + (D.passes | 0) + ' 轮蒙特卡洛 AO · 12 方位地平线阴影 · ' + (D.engine || 'C') + ' · FNV-1a 通过'};
    } catch (e) { map = null; info = {ok: false, note: 'light atlas rejected: ' + (e && e.message || e)}; }
    return info;
  }
  /* compile the V14 world shader (with the atlas when we have one); null -> caller compiles the untouched v13 shader */
  function pick(r, build) {
    const D = window.__MK && window.__MK.v14;
    if (off || (D && D.shader === false)) return null;
    const gl = r.gl;
    if (map && !(gl.getParameter(gl.MAX_TEXTURE_SIZE) >= map.A)) { console.warn('[v14] atlas larger than MAX_TEXTURE_SIZE -> shader only'); map = null; }
    const tries = map ? ['#define V14 1\n#define V14T 1\n', '#define V14 1\n'] : ['#define V14 1\n'];
    for (const d of tries) {
      try { const p = build(d); r.v14 = true; r.v14t = d.indexOf('V14T') >= 0; info.shader = r.v14t ? 'V14T' : 'V14'; return p; }
      catch (e) { console.warn('[v14] shader variant rejected (' + d.replace(/\n/g, ' ') + ') -> next', e); }
    }
    return null;
  }
  function upload(r) {
    const gl = r.gl;
    if (map.tex && map.owner === gl) return;
    const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, map.A, map.A, 0, gl.RGBA, gl.UNSIGNED_BYTE, map.data);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    map.tex = t; map.owner = gl;
  }
  /* per frame: texture unit 4 + the window / strength uniforms of the world program */
  function bind(r, W, useSh) {
    if (!r.v14t || !map || !W.uTerr) return;
    const gl = r.gl;
    try {
      if (off) throw new Error('off');
      upload(r);
      gl.activeTexture(gl.TEXTURE4); gl.bindTexture(gl.TEXTURE_2D, map.tex); gl.uniform1i(W.uTerr, 4); gl.activeTexture(gl.TEXTURE0);
      const sh = r.shE || 46;
      gl.uniform4f(W.uT14, map.x0, map.z0, 1 / map.T, map.T);
      gl.uniform4f(W.uT15, 0.78, useSh ? sh * 0.62 : 0, useSh ? sh * 1.08 : 1, 1.0);
    } catch (e) { off = true; gl.activeTexture(gl.TEXTURE0); gl.uniform4f(W.uT14, 0, 0, 1, 1); gl.uniform4f(W.uT15, 0, 0, 1, 0); }   /* strengths 0 -> the shader is neutral even with the sampler unbound */
  }
  function fail(e) { off = true; console.warn('[v14] disabled after an error', e); }
  /* CPU twin of the shader's lookups (tests, F3 meter): sun visibility + sky visibility at a world position, from the atlas */
  function sample(x, y, z, sun) {
    if (!map) return null;
    const T = map.T, A = map.A, u = x - map.x0, v = z - map.z0;
    if (u < 0 || v < 0 || u >= T || v >= T) return null;
    const px = Math.min(T - 1, u | 0), pz = Math.min(T - 1, v | 0);
    const at = (q, c) => map.data[(((q >> 1) * T + pz) * A + (q & 1) * T + px) * 4 + c];
    const g = at(3, 0) / 4, ao = at(3, 1) / 255, cav = (at(3, 2) - 128) / 127;
    let sv = 1;
    if (sun && sun[1] > 0) {
      let az = Math.atan2(sun[2], sun[0]); if (az < 0) az += Math.PI * 2;
      const f = az / (Math.PI / 6); let sl = 0;
      for (let k = 0; k < 12; k++) { let d = Math.abs(f - k); d = Math.min(d, Math.abs(f - k + 12), Math.abs(f - k - 12)); const w = Math.max(0, 1 - d); if (w > 0) sl += w * (at(k >> 2, k & 3) / 255 * 4.5 - 0.5); }
      const te = sun[1] / Math.max(Math.hypot(sun[0], sun[2]), 1e-4), a = te - 0.04, b = te + 0.10, t = Math.min(1, Math.max(0, (sl - a) / (b - a)));
      sv = 1 - t * t * (3 - 2 * t);
    }
    return {ground: g, ao, cavity: cav, sun: sv};
  }
  return {ready, pick, bind, fail, sample, get info() { return info; }, get map() { return map; }};
})();
