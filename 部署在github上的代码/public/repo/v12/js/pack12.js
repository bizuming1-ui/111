/* ---- 12_pack.js ---- */
/* ================= MineKaggle v12 "Aether" :: GitHub material pack (Aurora) =================
   The pack (albedo + height + specular, 128 px per tile) is fetched from GitHub by the Python loader at BUILD time,
   SHA-256 verified there, and embedded in the page (MK.v12.b64) - so the running game never needs the network and works
   inside Kaggle's sandboxed output frame.  Everything below is additive and fail-safe:
     * a tile is replaced ONLY if the pack was baked from the exact 16 px art that is live in this page (FNV-1a of the 1024 art bytes),
     * the replaced tile must keep the art's mean colour (<= 24 / 255) and be finite, otherwise it keeps its v9 pixels,
     * any exception leaves the v9 atlas untouched (callers wrap apply() in try / catch as well). */
const MK12 = (() => {
  let pack = null, info = {ok: false, note: 'no pack'}, okSet = null, okFor = null;
  const fnv = (u8, o, n) => { let h = 0x811C9DC5; for (let i = 0; i < n; i++) { h ^= u8[o + i]; h = Math.imul(h, 16777619); } return h >>> 0; };
  /* tiles of the pack whose 16 px art is byte-identical to the art live in this page (cached per ATLAS) */
  function artSet() {
    if (okFor === ATLAS && okSet) return okSet;
    okFor = ATLAS; okSet = new Set(); if (!pack) return okSet;
    const src = ATLAS.getContext('2d').getImageData(0, 0, 256, 256).data, art = new Uint8Array(1024);
    for (const t of pack.tiles) {
      if (TILE_NAMES[t.i] !== t.n) continue;
      const sx0 = (t.i % 16) * 16, sy0 = (t.i >> 4) * 16;
      for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const o = ((sy0 + y) * 256 + sx0 + x) * 4, q = (y * 16 + x) * 4; art[q] = src[o]; art[q + 1] = src[o + 1]; art[q + 2] = src[o + 2]; art[q + 3] = src[o + 3]; }
      if (fnv(art, 0, 1024) === (t.f >>> 0)) okSet.add(t.i);
    }
    return okSet;
  }
  /* true -> the pack owns this tile, so buildHD9 does not waste time synthesising it */
  function has(ti) { try { return !!pack && artSet().has(ti); } catch (e) { return false; } }
  async function ready() {
    const D = typeof window !== 'undefined' && window.__MK && window.__MK.v12;
    if (!D || !D.b64) { info = {ok: false, note: 'no pack embedded'}; return false; }
    const t0 = performance.now();
    try {
      const raw = await inflateB64(D.b64);
      if (raw[0] !== 0x4D || raw[1] !== 0x4B || raw[2] !== 0x50 || raw[3] !== 0x31) throw new Error('bad magic');
      const jl = raw[4] | (raw[5] << 8) | (raw[6] << 16) | (raw[7] << 24), head = JSON.parse(new TextDecoder().decode(raw.subarray(8, 8 + jl)));
      const body = raw.subarray(8 + jl);
      if (body.length !== head.body) throw new Error('size mismatch');
      if (fnv(body, 0, body.length) !== (head.fnv >>> 0)) throw new Error('FNV-1a mismatch');
      const K0 = head.core, S0 = K0 * K0, good = [];
      for (const t of head.tiles) {   /* header mean vs real mean of the pixels (same screening the C audit does, <= 3/255) */
        let a = 0, b = 0, c = 0; for (let k = 0; k < S0; k++) { a += body[t.o + k * 3]; b += body[t.o + k * 3 + 1]; c += body[t.o + k * 3 + 2]; }
        if (t.o + 5 * S0 <= body.length && Math.abs(a / S0 - t.m[0]) < 3 && Math.abs(b / S0 - t.m[1]) < 3 && Math.abs(c / S0 - t.m[2]) < 3) good.push(t);
      }
      pack = {name: head.pack, core: head.core, tiles: good, body}; okFor = null;
      info = {ok: true, name: head.pack, tiles: good.length, ms: performance.now() - t0, note: head.pack + ' · ' + good.length + ' 个材质 · ' + (raw.length / 1048576).toFixed(1) + ' MB · FNV-1a 通过'};
      return true;
    } catch (e) { pack = null; info = {ok: false, note: 'pack rejected: ' + (e && e.message || e)}; return false; }
  }
  /* separable resampling tables: box-prefiltered bilinear when shrinking, Catmull-Rom when growing (cached per size / wrap) */
  const FT = new Map();
  function filt(K, C, wr) {
    const key = K + '/' + C + '/' + wr; let f = FT.get(key); if (f) return f;
    const sc = K / C, taps = sc > 1.001 ? Math.min(4, Math.ceil(sc)) : 0, M = taps ? taps * 2 : 4, idx = new Int32Array(C * M), w = new Float32Array(C * M);
    const wrapI = i => wr ? ((i % K) + K) % K : Math.min(K - 1, Math.max(0, i));
    for (let x = 0; x < C; x++) {
      if (taps) { for (let i = 0; i < taps; i++) { const fx = (x + (i + 0.5) / taps) * sc - 0.5, x0 = Math.floor(fx), t = fx - x0; idx[x * M + i * 2] = wrapI(x0); w[x * M + i * 2] = (1 - t) / taps; idx[x * M + i * 2 + 1] = wrapI(x0 + 1); w[x * M + i * 2 + 1] = t / taps; } }
      else { const fx = (x + 0.5) * sc - 0.5, x0 = Math.floor(fx), t = fx - x0, t2 = t * t, t3 = t2 * t, c = [0.5 * (-t3 + 2 * t2 - t), 0.5 * (3 * t3 - 5 * t2 + 2), 0.5 * (-3 * t3 + 4 * t2 + t), 0.5 * (t3 - t2)]; for (let i = 0; i < 4; i++) { idx[x * M + i] = wrapI(x0 + i - 1); w[x * M + i] = c[i]; } }
    }
    f = {idx, w, M}; FT.set(key, f); return f;
  }
  const rowTmp = {a: null};
  function resample(src, K, C, wx, wy, out) {
    const fx = filt(K, C, wx), fy = filt(K, C, wy);
    if (!rowTmp.a || rowTmp.a.length < K * C) rowTmp.a = new Float32Array(K * C);
    const tmp = rowTmp.a, Mx = fx.M, My = fy.M;
    for (let ky = 0; ky < K; ky++) for (let x = 0; x < C; x++) { let s = 0; for (let m = 0; m < Mx; m++) s += src[ky * K + fx.idx[x * Mx + m]] * fx.w[x * Mx + m]; tmp[ky * C + x] = s; }
    for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { let s = 0; for (let m = 0; m < My; m++) s += tmp[fy.idx[y * My + m] * C + x] * fy.w[y * My + m]; out[y * C + x] = s; }
  }
  function apply(hd, cell) {
    if (!pack || !hd || !hd.hgt) return hd;
    const t0 = performance.now(), K = pack.core, C = (cell * 3) >> 2, G = (cell - C) >> 1, N = hd.N, S = C * C, S0 = K * K;
    const src = ATLAS.getContext('2d').getImageData(0, 0, 256, 256).data;
    const pR = new Float32Array(S), pG = new Float32Array(S), pB = new Float32Array(S), tmpH = new Float32Array(S), tmpS = new Float32Array(S), H = new Float32Array(S);
    const cR = new Float32Array(S0), cG = new Float32Array(S0), cB = new Float32Array(S0), cH = new Float32Array(S0), cS = new Float32Array(S0);
    const skippedNames = [];
    const oa = new Uint8Array(S * 4), on = new Uint8Array(S * 4), oh = new Uint8Array(S), art = new Uint8Array(1024);
    let done = 0, skipped = 0;
    for (const t of pack.tiles) {
      const name = TILE_NAMES[t.i];
      if (name !== t.n) { skipped++; skippedNames.push(t.n); continue; }
      if (!artSet().has(t.i)) { skipped++; skippedNames.push(t.n); continue; }
      const sx0 = (t.i % 16) * 16, sy0 = (t.i >> 4) * 16;
      let ar = 0, ag = 0, ab = 0;
      for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const o = ((sy0 + y) * 256 + sx0 + x) * 4, q = (y * 16 + x) * 4; art[q] = src[o]; art[q + 1] = src[o + 1]; art[q + 2] = src[o + 2]; art[q + 3] = src[o + 3]; ar += src[o]; ag += src[o + 1]; ab += src[o + 2]; }
      const o0 = t.o, body = pack.body;
      for (let k = 0; k < S0; k++) { cR[k] = body[o0 + k * 3]; cG[k] = body[o0 + k * 3 + 1]; cB[k] = body[o0 + k * 3 + 2]; cH[k] = body[o0 + 3 * S0 + k]; cS[k] = body[o0 + 4 * S0 + k]; }
      const wx = !!(t.w & 1), wy = !!(t.w & 2);
      resample(cR, K, C, wx, wy, pR); resample(cG, K, C, wx, wy, pG); resample(cB, K, C, wx, wy, pB); resample(cH, K, C, wx, wy, tmpH); resample(cS, K, C, wx, wy, tmpS);
      const ice = name === 'ice', D = t.d / 1000, B = Math.max(2, C * 0.05), cl = i => Math.min(C - 1, Math.max(0, i));
      const xm = new Int32Array(C), xp = new Int32Array(C), ym = new Int32Array(C), yp = new Int32Array(C);
      for (let i = 0; i < C; i++) { xm[i] = wx ? (i + C - 1) % C : cl(i - 1); xp[i] = wx ? (i + 1) % C : cl(i + 1); ym[i] = wy ? (i + C - 1) % C : cl(i - 1); yp[i] = wy ? (i + 1) % C : cl(i + 1); }
      for (let k = 0; k < S; k++) H[k] = tmpH[k] / 255;
      let sr = 0, sg = 0, sb = 0, bad = false;
      for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) {
        const k = y * C + x;
        let nx = -(H[y * C + xp[x]] - H[y * C + xm[x]]) * 0.5 * C * D, ny = -(H[yp[y] * C + x] - H[ym[y] * C + x]) * 0.5 * C * D;
        if (!ice) { const ex = x < B ? -(1 - x / B) : x > C - 1 - B ? (1 - (C - 1 - x) / B) : 0, ey = y < B ? -(1 - y / B) : y > C - 1 - B ? (1 - (C - 1 - y) / B) : 0; nx += ex * Math.abs(ex) * 0.55; ny += ey * Math.abs(ey) * 0.55; }
        const l = Math.sqrt(nx * nx + ny * ny + 1), o = k * 4;
        const r = Math.max(0, Math.min(255, pR[k])), g = Math.max(0, Math.min(255, pG[k])), b = Math.max(0, Math.min(255, pB[k]));
        oa[o] = r; oa[o + 1] = g; oa[o + 2] = b; oa[o + 3] = 255;
        on[o] = (nx / l * 0.5 + 0.5) * 255; on[o + 1] = (ny / l * 0.5 + 0.5) * 255; on[o + 2] = (1 / l * 0.5 + 0.5) * 255; on[o + 3] = Math.max(0, Math.min(255, tmpS[k]));
        oh[k] = ice ? 128 : Math.max(0, Math.min(255, tmpH[k]));
        sr += r; sg += g; sb += b;
      }
      if (!isFinite(sr + sg + sb) || Math.abs(sr / S - ar / 256) > 24 || Math.abs(sg / S - ag / 256) > 24 || Math.abs(sb / S - ab / 256) > 24) { bad = true; }
      if (bad) { skipped++; skippedNames.push(t.n); if (typeof console !== 'undefined') console.warn('[v12] tile ' + name + ' kept as v9 (colour check)'); continue; }
      const tx = t.i % 16, ty = t.i >> 4;
      for (let Y = 0; Y < cell; Y++) {
        const cy = Math.min(C - 1, Math.max(0, Y - G));
        for (let X = 0; X < cell; X++) {
          const cx = Math.min(C - 1, Math.max(0, X - G)), s = (cy * C + cx) * 4, d = ((ty * cell + Y) * N + tx * cell + X) * 4;
          hd.alb[d] = oa[s]; hd.alb[d + 1] = oa[s + 1]; hd.alb[d + 2] = oa[s + 2]; hd.alb[d + 3] = 255;
          hd.nrm[d] = on[s]; hd.nrm[d + 1] = on[s + 1]; hd.nrm[d + 2] = on[s + 2]; hd.nrm[d + 3] = on[s + 3];
          hd.hgt[(ty * cell + Y) * N + tx * cell + X] = oh[cy * C + cx];
        }
      }
      done++;
    }
    hd.v12 = done; info.applied = done; info.skipped = skipped; info.skippedNames = skippedNames; info.applyMs = performance.now() - t0;
    if (typeof console !== 'undefined') console.info('[v12] ' + pack.name + ' pack: ' + done + ' tiles replaced, ' + skipped + ' kept as v9, cell ' + cell + ', ' + (performance.now() - t0).toFixed(0) + ' ms');
    return hd;
  }
  return {ready, apply, has, get info() { return info; }, get loaded() { return !!pack; }};
})();
