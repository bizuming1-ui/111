// forge15.mjs - MineKaggle v15 "Meridian": the JavaScript twin of forge15.c / forge.rs (integer-only maths -> the very same bytes).
// Used by the browser simulator (a tab has no gcc / rustc): the Pyodide worker calls bakeAtlas() synchronously from the Python loader.
// Verified against the C build by scripts/selftest15.mjs: identical FNV-1a on a fixture AND on a real window.
//
// Terrain light atlas (RGBA, 2T x 2T):  tiles 0..2 = horizon slope towards 12 sun azimuths | tile 3 = ground height, sky visibility (Monte-Carlo AO), convexity.

const NSUN = 12, NDIR = 1024, AODIRS = 8, RADIUS = 144, AO_R = 64, SEA = 22, MAXSTEP = 96, SLOPE_LO = -512, SLOPE_HI = 4096;

let TB = null;   // lazily built shared tables

function tables() {
  if (TB) return TB;
  const DX = new Int32Array(NDIR), DZ = new Int32Array(NDIR);
  const ROT_C = 1073721611n, ROT_S = 6588356n;
  let x = 1n << 30n, z = 0n;
  for (let i = 0; i < NDIR; i++) {
    DX[i] = Number((x + 8192n) >> 14n); DZ[i] = Number((z + 8192n) >> 14n);
    const nx = (x * ROT_C - z * ROT_S) >> 30n, nz = (x * ROT_S + z * ROT_C) >> 30n; x = nx; z = nz;
  }
  const DIST = new Int32Array(MAXSTEP); let NSTEP = 0, d = 1;
  while (d <= RADIUS && NSTEP < MAXSTEP) { DIST[NSTEP++] = d; const nd = Math.floor(d * 17 / 16); d = nd > d ? nd : d + 1; }
  let NAO = 0; const FALL = new Int32Array(MAXSTEP);
  for (let k = 0; k < NSTEP; k++) { if (DIST[k] < AO_R) NAO = k + 1; FALL[k] = AO_R * AO_R - DIST[k] * DIST[k]; }
  const OFX = new Int16Array(NDIR * MAXSTEP), OFZ = new Int16Array(NDIR * MAXSTEP);
  for (let q = 0; q < NDIR; q++) for (let k = 0; k < NSTEP; k++) {
    OFX[q * MAXSTEP + k] = Number((BigInt(DX[q]) * BigInt(DIST[k])) >> 16n);
    OFZ[q * MAXSTEP + k] = Number((BigInt(DZ[q]) * BigInt(DIST[k])) >> 16n);
  }
  const SIN256 = new Uint16Array(8193);
  for (let s = 0; s <= 8192; s++) {            // 256 * sin(atan(s / 1024)), integer sqrt
    const s2 = s * s, v = Math.floor((s2 * 65536) / (1048576 + s2));
    let r = Math.floor(Math.sqrt(v)); while (r * r > v) r--; while ((r + 1) * (r + 1) <= v) r++;
    SIN256[s] = r;
  }
  TB = { DX, DZ, DIST, NSTEP, NAO, FALL, OFX, OFZ, SIN256 };
  return TB;
}

function hmix(p, x, z) {
  let h = (Math.imul(p, 0x9E3779B1) ^ Math.imul(x, 0x85EBCA6B) ^ Math.imul(z, 0xC2B2AE35)) >>> 0;
  h ^= h >>> 15; h = Math.imul(h, 0x2C1B3C6D) >>> 0; h ^= h >>> 12; h = Math.imul(h, 0x297A2D39) >>> 0; h ^= h >>> 15;
  return h >>> 0;
}

export function fnv1a(u8) {
  let h = 0x811C9DC5;
  for (let i = 0; i < u8.length; i++) { h ^= u8[i]; h = Math.imul(h, 16777619); }
  return h >>> 0;
}

/** deterministic synthetic terrain, the twin of fixture() in forge15.c (selftest) */
export function fixture(w) {
  const c = new Uint8Array(w * w * 3);
  for (let x = 0; x < w; x++) for (let z = 0; z < w; z++) {
    const a = hmix(7, x >> 3, z >> 3) & 31, b = hmix(9, x >> 4, z >> 4) & 31;
    const h = 14 + ((a + b) >> 1) + (((x * 5 + z * 3) >> 2) & 7) + ((x > 20 && x < 26) ? 22 : 0);
    c[(x * w + z) * 3] = h > 63 ? 63 : h;
  }
  return c;
}

/**
 * bakeAtlas({cols, w, pad, size, minPasses, maxPasses, seconds, onLog})
 *   cols: Uint8Array w*w*3 ([ground height, biome, top block], index (x*w+z)*3).
 *   Returns { atlas (PNG-Sub delta-coded, ready for the page), fnv (of the un-coded atlas), passes, ms, passMs }
 */
export function bakeAtlas(o) {
  const t0 = Date.now(), log = o.onLog || (() => {});
  const { DIST, NSTEP, NAO, FALL, OFX, OFZ, SIN256 } = tables();
  const w = o.w | 0, pad = o.pad | 0, size = o.size | 0, n = size * size;
  if (!(size > 0 && pad >= 1 && w >= size + 2 * pad && o.cols.length >= w * w * 3)) throw new Error('forge15.mjs: bad input (cols/w/pad/size)');
  const hs = new Uint8Array(w * w);
  for (let i = 0; i < w * w; i++) { const h = o.cols[i * 3]; hs[i] = h < SEA ? SEA : h; }
  const sun = new Uint8Array(n * NSUN), h0a = new Uint8Array(n), cav = new Uint8Array(n), acc = new Uint32Array(n);
  const OFL = new Int32Array(NDIR * MAXSTEP);
  for (let q = 0; q < NDIR; q++) for (let k = 0; k < NSTEP; k++) OFL[q * MAXSTEP + k] = OFX[q * MAXSTEP + k] * w + OFZ[q * MAXSTEP + k];

  // ---- phase 0: static maps (12 horizon maps, ground height, convexity)
  for (let tx = 0; tx < size; tx++) {
    for (let tz = 0; tz < size; tz++) {
      const px = tx + pad, pz = tz + pad, t = tx * size + tz, h0 = hs[px * w + pz];
      h0a[t] = h0 * 4 > 255 ? 255 : h0 * 4;
      for (let k = 0; k < NSUN; k++) {
        const dir = Math.floor((k * NDIR) / NSUN), base = dir * MAXSTEP;
        let best = SLOPE_LO;
        for (let j = 0; j < NSTEP; j++) {
          const sx = px + OFX[base + j], sz = pz + OFZ[base + j];
          if (sx < 0 || sz < 0 || sx >= w || sz >= w) break;
          const s = Math.trunc(((hs[sx * w + sz] - h0) * 1024) / DIST[j]);
          if (s > best) best = s;
        }
        if (best > SLOPE_HI) best = SLOPE_HI;
        sun[t * NSUN + k] = Math.trunc(((best - SLOPE_LO) * 255) / (SLOPE_HI - SLOPE_LO));
      }
      const nb = hs[(px + 1) * w + pz] + hs[(px - 1) * w + pz] + hs[px * w + pz + 1] + hs[px * w + pz - 1];
      const c = 128 + (4 * h0 - nb) * 24; cav[t] = c < 0 ? 0 : c > 255 ? 255 : c;
    }
  }

  // ---- phase 1: Monte-Carlo sky visibility passes (8 jittered azimuths per texel each)
  const aoPass = (pass) => {
    for (let tx = 0; tx < size; tx++) {
      for (let tz = 0; tz < size; tz++) {
        const px = tx + pad, pz = tz + pad, t = tx * size + tz, h0 = hs[px * w + pz];
        const base = hmix(pass, tx, tz) & (NDIR - 1);
        const interior = px >= AO_R && pz >= AO_R && px < w - AO_R && pz < w - AO_R;
        const c0 = px * w + pz;
        let a = 0;
        for (let j = 0; j < AODIRS; j++) {
          const db = ((base + j * (NDIR / AODIRS)) & (NDIR - 1)) * MAXSTEP;
          let best = 0;
          for (let k = 0; k < NAO; k++) {
            let idx;
            if (interior) idx = c0 + OFL[db + k];
            else { const sx = px + OFX[db + k], sz = pz + OFZ[db + k]; if (sx < 0 || sz < 0 || sx >= w || sz >= w) break; idx = sx * w + sz; }
            const diff = hs[idx] - h0;
            if (diff <= 0) continue;
            let s = Math.trunc((diff * 1024) / DIST[k]);
            s = Math.trunc((s * FALL[k]) / 4096);
            if (s > best) best = s;
          }
          if (best > 8192) best = 8192;
          const sn = SIN256[best];
          a += 256 - ((sn * sn) >>> 8);
        }
        acc[t] = (acc[t] + a) >>> 0;
      }
    }
  };

  const minp = Math.max(1, o.minPasses | 0), maxp = Math.max(minp, o.maxPasses | 0), secs = +o.seconds || 0;
  let passes = 0, lastLog = 0; const tp0 = Date.now();
  for (;;) {
    if (passes >= maxp) break;
    if (secs > 0 && passes >= minp && (Date.now() - t0) / 1000 > secs) break;
    const tp = Date.now(); aoPass(passes); passes++;
    if (passes === 1 || Date.now() - lastLog > 2500) { lastLog = Date.now(); log('  forge(js): pass ' + passes + '  ' + (Date.now() - tp) + ' ms  (1 thread, JavaScript twin of forge15.c)'); }
  }
  const passMs = passes ? (Date.now() - tp0) / passes : 0;

  // ---- atlas
  const A = 2 * size, img = new Uint8Array(A * A * 4), den = 256 * AODIRS * (passes || 1);
  for (let tx = 0; tx < size; tx++) for (let tz = 0; tz < size; tz++) {
    const t = tx * size + tz;
    for (let q = 0; q < 3; q++) {
      const p = ((((q >> 1) * size + tz) * A) + ((q & 1) * size + tx)) * 4;
      for (let c = 0; c < 4; c++) img[p + c] = sun[t * NSUN + q * 4 + c];
    }
    const p = (((size + tz) * A) + (size + tx)) * 4;
    let ao = passes ? Math.floor((acc[t] * 255) / den) : 255; if (ao > 255) ao = 255;
    img[p] = h0a[t]; img[p + 1] = ao; img[p + 2] = cav[t]; img[p + 3] = 255;
  }
  const fnv = fnv1a(img);
  for (let r = 0; r < A; r++) { const row = r * A * 4; for (let i = A * 4 - 1; i >= 4; i--) img[row + i] = (img[row + i] - img[row + i - 4]) & 255; }
  return { atlas: img, fnv, passes, ms: Date.now() - t0, passMs };
}

/** the selftest fixture of forge15.c: must print the same FNV as `forge selftest` (w=76 pad=18 size=40, 3 passes) */
export function selftest() {
  const r = bakeAtlas({ cols: fixture(76), w: 76, pad: 18, size: 40, minPasses: 3, maxPasses: 3, seconds: 0 });
  return r.fnv.toString(16).padStart(8, '0');
}
