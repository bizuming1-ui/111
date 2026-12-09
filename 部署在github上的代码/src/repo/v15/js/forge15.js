/* ---- forge15.js ---- MineKaggle v15 "Helios II": the JavaScript twin of forge15.c / forge15.rs (INTEGER-ONLY maths -> identical bytes).
   Used by (1) the browser Forge lab (Web Workers = every core of the tab), (2) tests (node), (3) any tab that has no native toolchain.
   Plain script (no import / export): `Forge15` is a global, and module.exports under node. */
const Forge15 = (() => {
  'use strict';
  const NSUN = 12, NDIR = 1024, AODIRS = 8, WDIRS = 4, RADIUS = 144, AO_R = 64, SEA = 22, MAXSTEP = 96, SLOPE_LO = -512, SLOPE_HI = 4096;
  const M_SUN = 0, M_AO = 1, M_WIDE = 2;
  let TAB = null;

  function isqrt(v) { let r = Math.floor(Math.sqrt(v)); while (r * r > v) r--; while ((r + 1) * (r + 1) <= v) r++; return r; }
  function tables() {
    if (TAB) return TAB;
    const dx = new Int32Array(NDIR), dz = new Int32Array(NDIR);
    let x = 1n << 30n, z = 0n; const C = 1073721611n, S = 6588356n;               /* BigInt: the C code uses int64 here */
    for (let i = 0; i < NDIR; i++) {
      dx[i] = Number((x + 8192n) >> 14n); dz[i] = Number((z + 8192n) >> 14n);
      const nx = (x * C - z * S) >> 30n, nz = (x * S + z * C) >> 30n; x = nx; z = nz;
    }
    const dist = [], rq = [], falln = [], fallw = []; let nao = 0, d = 1;
    while (d <= RADIUS && dist.length < MAXSTEP) {
      dist.push(d); rq.push(Math.floor((1 << 20) / d));
      falln.push(d < AO_R ? 4096 - d * d : 0);
      fallw.push(Math.floor(((RADIUS * RADIUS - d * d) * 4096) / (RADIUS * RADIUS)));
      if (d < AO_R) nao = dist.length;
      const nd = Math.floor(d * 17 / 16); d = nd > d ? nd : d + 1;
    }
    const sin256 = new Uint16Array(8193);
    for (let s = 0; s <= 8192; s++) { const s2 = s * s; sin256[s] = isqrt(Math.floor((s2 * 65536) / (1048576 + s2))); }
    return (TAB = {dx, dz, dist: Int32Array.from(dist), rq: Int32Array.from(rq), falln: Int32Array.from(falln), fallw: Int32Array.from(fallw), sin256, nao, nstep: dist.length, NSUN, NDIR, AODIRS, WDIRS});
  }
  function hmix(p, x, z) {
    let h = (Math.imul(p, 0x9E3779B1) ^ Math.imul(x, 0x85EBCA6B) ^ Math.imul(z, 0xC2B2AE35)) >>> 0;
    h ^= h >>> 15; h = Math.imul(h, 0x2C1B3C6D) >>> 0; h ^= h >>> 12; h = Math.imul(h, 0x297A2D39) >>> 0; h ^= h >>> 15;
    return h >>> 0;
  }
  function fnv1a(u8) { let h = 0x811C9DC5; for (let i = 0; i < u8.length; i++) { h ^= u8[i]; h = Math.imul(h, 16777619); } return h >>> 0; }
  function heights(cols, w) { const hs = new Uint8Array(w * w); for (let i = 0; i < w * w; i++) { const h = cols[i * 3]; hs[i] = h < SEA ? SEA : h; } return hs; }

  /* one ray direction for a whole texel row: best[tz] = running horizon (the hot loop; V8 compiles it to tight scalar code) */
  function march(T, hs, w, pad, size, px, dir, nsteps, mode, best) {
    const dx = T.dx[dir], dz = T.dz[dir], h0o = px * w + pad, init = mode === M_SUN ? SLOPE_LO : 0;
    best.fill(init, 0, size);
    for (let k = 0; k < nsteps; k++) {
      const d = T.dist[k], ox = (dx * d) >> 16, oz = (dz * d) >> 16, sx = px + ox;
      if (sx < 0 || sx >= w) break;
      let lo = -pad - oz; if (lo < 0) lo = 0;
      let hi = w - pad - oz; if (hi > size) hi = size;
      if (lo >= hi) break;
      const so = sx * w + pad + oz, rq = T.rq[k];
      if (mode === M_SUN) {
        for (let tz = lo; tz < hi; tz++) { const s = ((hs[so + tz] - hs[h0o + tz]) * rq) >> 10; if (s > best[tz]) best[tz] = s; }
      } else {
        const fall = mode === M_AO ? T.falln[k] : T.fallw[k];
        for (let tz = lo; tz < hi; tz++) { let s = ((hs[so + tz] - hs[h0o + tz]) * rq) >> 10; s = (s * fall) >> 12; if (s > best[tz]) best[tz] = s; }
      }
    }
  }
  /* static maps of texel row tx: writes into sun (size*NSUN), h0, cav (size) */
  function staticRow(hs, w, pad, size, tx, sun, h0o, cav, best) {
    const T = tables(), px = tx + pad;
    for (let tz = 0; tz < size; tz++) {
      const pz = tz + pad, h0 = hs[px * w + pz];
      h0o[tz] = h0 * 4 > 255 ? 255 : h0 * 4;
      const nb = hs[(px + 1) * w + pz] + hs[(px - 1) * w + pz] + hs[px * w + pz + 1] + hs[px * w + pz - 1];
      const c = 128 + (4 * h0 - nb) * 24; cav[tz] = c < 0 ? 0 : c > 255 ? 255 : c;
    }
    for (let k = 0; k < NSUN; k++) {
      march(T, hs, w, pad, size, px, Math.floor((k * NDIR) / NSUN), T.nstep, M_SUN, best);
      for (let tz = 0; tz < size; tz++) { let s = best[tz]; if (s > SLOPE_HI) s = SLOPE_HI; sun[tz * NSUN + k] = Math.floor(((s - SLOPE_LO) * 255) / (SLOPE_HI - SLOPE_LO)); }
    }
  }
  /* one Monte-Carlo pass over texel row tx: adds into acc / accw (Uint32Array of `size`) */
  function aoRow(hs, w, pad, size, tx, pass, acc, accw, best) {
    const T = tables(), px = tx + pad, sin = T.sin256;
    const base = hmix(pass, tx, 0x51) & (NDIR - 1);
    for (let j = 0; j < AODIRS; j++) {
      march(T, hs, w, pad, size, px, (base + j * (NDIR / AODIRS)) & (NDIR - 1), T.nao, M_AO, best);
      for (let tz = 0; tz < size; tz++) { const s = best[tz] > 8192 ? 8192 : best[tz], sn = sin[s]; acc[tz] += 256 - ((sn * sn) >> 8); }
    }
    const basew = hmix(pass, tx, 0x77) & (NDIR - 1);
    for (let j = 0; j < WDIRS; j++) {
      march(T, hs, w, pad, size, px, (basew + j * (NDIR / WDIRS)) & (NDIR - 1), T.nstep, M_WIDE, best);
      for (let tz = 0; tz < size; tz++) { const s = best[tz] > 8192 ? 8192 : best[tz], sn = sin[s]; accw[tz] += 256 - ((sn * sn) >> 8); }
    }
  }
  const aoByte = (acc, passes, dirs) => { if (!passes) return 255; const v = Math.floor(acc * 255 / (256 * dirs * passes)); return v > 255 ? 255 : v; };
  /* RGBA atlas (2T x 2T), NOT yet delta-coded */
  function atlas(size, sun, h0, cav, acc, accw, passes) {
    const Tn = size, A = 2 * Tn, img = new Uint8Array(A * A * 4);
    for (let tx = 0; tx < Tn; tx++) for (let tz = 0; tz < Tn; tz++) {
      const t = tx * Tn + tz;
      for (let q = 0; q < 3; q++) { const p = (((q >> 1) * Tn + tz) * A + (q & 1) * Tn + tx) * 4; for (let c = 0; c < 4; c++) img[p + c] = sun[t * NSUN + q * 4 + c]; }
      const p = ((Tn + tz) * A + Tn + tx) * 4;
      img[p] = h0[t]; img[p + 1] = aoByte(acc[t], passes, AODIRS); img[p + 2] = cav[t]; img[p + 3] = aoByte(accw[t], passes, WDIRS);
    }
    return img;
  }
  /* single-threaded convenience (tests, small windows); rows are independent, so a worker pool just splits them */
  function bake(cols, w, pad, size, passes) {
    const hs = heights(cols, w), n = size * size, sun = new Uint8Array(n * NSUN), h0 = new Uint8Array(n), cav = new Uint8Array(n);
    const acc = new Uint32Array(n), accw = new Uint32Array(n), best = new Int32Array(size);
    const s1 = new Uint8Array(size * NSUN), h1 = new Uint8Array(size), c1 = new Uint8Array(size);
    for (let tx = 0; tx < size; tx++) { staticRow(hs, w, pad, size, tx, s1, h1, c1, best); sun.set(s1, tx * size * NSUN); h0.set(h1, tx * size); cav.set(c1, tx * size); }
    for (let p = 0; p < passes; p++) for (let tx = 0; tx < size; tx++) aoRow(hs, w, pad, size, tx, p, acc.subarray(tx * size, tx * size + size), accw.subarray(tx * size, tx * size + size), best);
    return atlas(size, sun, h0, cav, acc, accw, passes);
  }
  function fixture(w) {
    const c = new Uint8Array(w * w * 3);
    for (let x = 0; x < w; x++) for (let z = 0; z < w; z++) {
      const a = hmix(7, x >> 3, z >> 3) & 31, b = hmix(9, x >> 4, z >> 4) & 31;
      const h = 14 + ((a + b) >> 1) + (((x * 5 + z * 3) >> 2) & 7) + (x > 20 && x < 26 ? 22 : 0);
      c[(x * w + z) * 3] = h > 63 ? 63 : h;
    }
    return c;
  }
  const selftest = () => fnv1a(bake(fixture(76), 76, 18, 40, 3)).toString(16).padStart(8, '0');
  return {tables, hmix, fnv1a, heights, march, staticRow, aoRow, atlas, bake, fixture, selftest, aoByte, NSUN, AODIRS, WDIRS, SEA};
})();
if (typeof module !== 'undefined' && module.exports) module.exports = Forge15;
