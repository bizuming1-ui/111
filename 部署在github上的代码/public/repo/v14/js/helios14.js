/* ================= MineKaggle v14 "Helios" :: macro-light field =================
   The v11 shader lights a block from its flood-filled sky light and ONE shadow map that only reaches 46-72 blocks.  Nothing in it knows about
   MOUNTAINS: a valley floor 300 blocks below a ridge is as bright as the ridge, and a sunset never throws a mountain shadow over the plains.
   Helios adds that missing, large-scale term as ONE 256x256 two-channel texture that follows the player (1 texel = 2 blocks = 512 blocks wide):
       R  sky openness  - 1 - mean(sin(horizon elevation)) over ND azimuths (horizon-based ambient occlusion on the terrain height-field)
       G  sun visibility - fraction of SD jittered rays across the sun disc that clear the terrain (long, soft mountain shadows, 192 blocks reach)
   The same kernel exists twice, bit for bit:  helios.c (Kaggle CPU farm, any quality, all cores)  and  kernel() below (this tab, quality 1).
   Whichever answers first drives the shader; the farm keeps refining (q = 1 -> 2 -> 4 ... 32) and the page swaps the better tile in.
   Everything is behind  #ifdef HX14  in the shader and behind HX14.on() in JS: if anything fails the renderer keeps the exact v13 shaders. */
const HX14 = (() => {
  const N = 256, S = 2, P = 48, G = N + 2 * P, SEA = 22, SNAP = 64, TRIG = 80;
  const cfg = (typeof window !== 'undefined' && window.__MK && window.__MK.v14) || {};
  const st = {enabled: cfg.enabled !== false, live: false, proven: false, mode: 'idle', q: 0, ms: 0, bakes: 0, serverOk: !!cfg.url, serverFail: 0, note: ''};
  let seed = 0, gl = null, tex = null, pending = null, busy = false, lastT = 0, lastPoll = 0;
  let cur = null;                    /* {tx, tz (texture origin in blocks), sun:[x,y,z]} of the texture on the GPU */

  /* ---------- the kernel (twin of hx_bake in helios.c; FMA-free doubles, identical operation order) ---------- */
  function kernel(H, dirs, ND, NS, DS, sun, SD, NT, DT, out, r0, r1) {
    for (let j = r0; j < r1; j++) for (let i = 0; i < N; i++) {
      const gx = i + P, gz = j + P, h0 = H[gz * G + gx] + 1, v = (i & 1) | ((j & 1) << 1);
      let occ = 0; const db = v * ND * 2;
      for (let d = 0; d < ND; d++) {
        const dx = dirs[db + 2 * d], dz = dirs[db + 2 * d + 1]; let ms = 0;
        for (let k = 1; k <= NS; k++) {
          const dist = k * DS; let x = Math.floor(gx + (dx * dist) / S + 0.5), z = Math.floor(gz + (dz * dist) / S + 0.5);
          x = x < 0 ? 0 : (x >= G ? G - 1 : x); z = z < 0 ? 0 : (z >= G ? G - 1 : z);
          const sl = (H[z * G + x] - h0) / dist; if (sl > ms) ms = sl;
        }
        occ += ms / Math.sqrt(1 + ms * ms);
      }
      let r = Math.floor((1 - occ / ND) * 255 + 0.5); r = r < 0 ? 0 : (r > 255 ? 255 : r);
      let g = 255;
      if (SD > 0) {
        let cnt = 0; const sb = v * SD * 3;
        for (let s = 0; s < SD; s++) {
          const ux = sun[sb + 3 * s], uz = sun[sb + 3 * s + 1], te = sun[sb + 3 * s + 2]; let vis = 1;
          for (let k = 1; k <= NT; k++) {
            const dist = k * DT; let x = Math.floor(gx + (ux * dist) / S + 0.5), z = Math.floor(gz + (uz * dist) / S + 0.5);
            x = x < 0 ? 0 : (x >= G ? G - 1 : x); z = z < 0 ? 0 : (z >= G ? G - 1 : z);
            if (H[z * G + x] > h0 + te * dist) { vis = 0; break; }
          }
          cnt += vis;
        }
        g = Math.floor((cnt / SD) * 255 + 0.5); g = g < 0 ? 0 : (g > 255 ? 255 : g);
      }
      out[(j * N + i) * 2] = r; out[(j * N + i) * 2 + 1] = g;
    }
  }

  /* sample tables for quality q (the host language supplies the trig; the kernel itself uses none -> C == JS on identical tables) */
  function tables(q, sun) {
    const ND = Math.min(256, 12 * q), NS = Math.min(48, 12 + 4 * q), DS = 96 / NS, SD = sun[1] < 0.03 ? 0 : Math.min(256, 8 * q), NT = Math.min(96, 32 + 16 * q), DT = 192 / NT;
    const dirs = new Float64Array(4 * ND * 2), ss = new Float64Array(4 * Math.max(SD, 1) * 3);
    for (let v = 0; v < 4; v++) for (let d = 0; d < ND; d++) { const a = 6.283185307179586 * (d / ND + v / (4 * ND)); dirs[(v * ND + d) * 2] = Math.cos(a); dirs[(v * ND + d) * 2 + 1] = Math.sin(a); }
    if (SD > 0) {
      const sx = sun[0], sy = sun[1], sz = sun[2], l = Math.hypot(sx, sy, sz), fx = sx / l, fy = sy / l, fz = sz / l;
      let ux = 0, uy = 1, uz = 0; if (Math.abs(fy) > 0.95) { ux = 1; uy = 0; }
      let ax = uy * fz - uz * fy, ay = uz * fx - ux * fz, az = ux * fy - uy * fx; const al = Math.hypot(ax, ay, az); ax /= al; ay /= al; az /= al;
      const bx = fy * az - fz * ay, by = fz * ax - fx * az, bz = fx * ay - fy * ax;
      for (let v = 0; v < 4; v++) for (let s = 0; s < SD; s++) {
        const r = 0.05 * Math.sqrt((s + 0.5) / SD), an = s * 2.399963229728653 + v * 0.7853981633974483, c = Math.cos(an) * r, d = Math.sin(an) * r;
        let dx = fx + ax * c + bx * d, dy = fy + ay * c + by * d, dz = fz + az * c + bz * d; const hl = Math.hypot(dx, dz) || 1e-9;
        const o = (v * SD + s) * 3; ss[o] = dx / hl; ss[o + 1] = dz / hl; ss[o + 2] = Math.max(dy / hl, 0.004);
      }
    }
    return {dirs, ND, NS, DS, sun: ss, SD, NT, DT};
  }

  /* ---------- proof before use: flat ground is fully open + fully lit, a 40-block wall shades the foot of its lee side ---------- */
  function selftest() {
    try {
      const H = new Uint8Array(G * G).fill(30), out = new Uint8Array(N * N * 2), T = tables(1, [0.6, 0.5, 0.2]);
      kernel(H, T.dirs, T.ND, T.NS, T.DS, T.sun, T.SD, T.NT, T.DT, out, 0, 2);
      for (let i = 0; i < N * 2; i++) if (out[i] !== 255) return 'flat ground not fully open (' + out[i] + ')';
      for (let z = 0; z < G; z++) for (let x = P + 100; x < P + 106; x++) H[z * G + x] = 70;
      const out2 = new Uint8Array(N * N * 2), T2 = tables(1, [-1, 0.30, 0.0]);
      kernel(H, T2.dirs, T2.ND, T2.NS, T2.DS, T2.sun, T2.SD, T2.NT, T2.DT, out2, 120, 121);
      const foot = out2[(120 * N + 112) * 2 + 1], far = out2[(120 * N + 20) * 2 + 1], ao = out2[(120 * N + 99) * 2];
      if (!(foot < 40 && far > 250)) return 'wall shadow wrong (foot ' + foot + ', far ' + far + ')';
      if (!(ao < 235)) return 'wall AO wrong (' + ao + ')';
      return '';
    } catch (e) { return String(e); }
  }

  /* ---------- tile production: this tab (time-sliced, never blocks a frame for more than ~8 ms) ---------- */
  function slice(fn) { return new Promise(res => { const step = () => { const t0 = performance.now(); let more = true; while (more && performance.now() - t0 < 8) more = fn(); if (more) setTimeout(step, 0); else res(); }; step(); }); }
  async function bakeLocal(tx, tz, sun) {
    const X0 = tx - P * S, Z0 = tz - P * S, H = new Uint8Array(G * G), out = new Uint8Array(N * N * 2); let g = 0;
    await slice(() => { for (let n = 0; n < 1500 && g < G * G; n++, g++) { const gz = (g / G) | 0, gx = g - gz * G, ih = MKGEN.colAt(seed, X0 + gx * S, Z0 + gz * S) & 255; H[g] = ih < SEA ? SEA : ih; } return g < G * G; });
    const q = (typeof navigator !== 'undefined' && navigator.hardwareConcurrency >= 12) ? 2 : 1, T = tables(q, sun); let row = 0, rt = 8;
    await slice(() => { const n = Math.max(1, Math.min(N - row, Math.floor(7 / rt))), t0 = performance.now(); kernel(H, T.dirs, T.ND, T.NS, T.DS, T.sun, T.SD, T.NT, T.DT, out, row, row + n); row += n; rt = Math.max(0.05, (performance.now() - t0) / n); return row < N; });
    return {data: out, q};
  }

  /* ---------- tile production: the Kaggle CPU farm over the Cloudflare tunnel (or any reachable base URL) ---------- */
  async function fetchServer(tx, tz, sun, have) {
    const u = String(cfg.url || '').replace(/\/$/, '') + '/macro?seed=' + seed + '&tx=' + tx + '&tz=' + tz + '&sx=' + sun[0].toFixed(4) + '&sy=' + sun[1].toFixed(4) + '&sz=' + sun[2].toFixed(4) + '&have=' + have;
    const ctl = new AbortController(), to = setTimeout(() => ctl.abort(), 12000);
    try {
      const r = await fetch(u, {signal: ctl.signal, mode: 'cors', cache: 'no-store'});
      if (r.status === 204) return {same: true};
      if (!r.ok) throw new Error('HTTP ' + r.status);
      const b = new Uint8Array(await r.arrayBuffer()); if (b.length !== N * N * 2) throw new Error('bad size ' + b.length);
      return {data: b, q: +(r.headers.get('X-HX-Q') || 1), ms: +(r.headers.get('X-HX-Ms') || 0)};
    } finally { clearTimeout(to); }
  }

  async function job(tx, tz, sun, have) {
    busy = true; const t0 = performance.now();
    try {
      let res = null, mode = 'local';
      if (cfg.url && (st.serverOk || performance.now() - lastT > 60000)) {
        try { res = await fetchServer(tx, tz, sun, have || 0); st.serverOk = true; st.serverFail = 0; mode = 'farm'; }
        catch (e) { st.serverOk = false; st.serverFail++; st.note = 'farm unreachable (' + (e && e.message) + ') -> local kernel'; }
      }
      if (res && res.same) { lastPoll = performance.now(); busy = false; return; }
      if (!res) { res = await bakeLocal(tx, tz, sun); mode = 'local'; }
      pending = {data: res.data, tx, tz, sun: sun.slice()}; st.mode = mode; st.q = res.q; st.ms = Math.round(performance.now() - t0); st.bakes++;
      if (typeof console !== 'undefined') console.info('[v14] macro-light ' + mode + ' q' + res.q + ' ' + st.ms + ' ms @ ' + tx + ',' + tz);
    } catch (e) { st.note = String(e && e.message || e); console.warn('[v14] bake failed', e); }
    lastT = performance.now(); lastPoll = lastT; busy = false;
  }

  function upload(g) {
    if (!pending) return;
    if (!tex) { tex = g.createTexture(); }
    const p = pending, rgba = new Uint8Array(N * N * 4);
    for (let i = 0, n = N * N; i < n; i++) { rgba[i * 4] = p.data[i * 2]; rgba[i * 4 + 1] = p.data[i * 2 + 1]; rgba[i * 4 + 3] = 255; }
    g.bindTexture(g.TEXTURE_2D, tex); g.pixelStorei(g.UNPACK_ALIGNMENT, 1);
    g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, N, N, 0, g.RGBA, g.UNSIGNED_BYTE, rgba);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    cur = {tx: p.tx, tz: p.tz, sun: p.sun, born: performance.now()}; pending = null;
  }

  /* ---------- per-frame hook (called inside the world pass, right after the shadow uniforms) ---------- */
  function bind(g, W, r, eye, sun, w) {
    if (!W.uMacro || !st.enabled || !st.proven) return;
    gl = g; const ax = eye[0] + w.ox, az = eye[2] + w.oz, now = performance.now();
    if (!busy && now - lastT > 2500) {
      const sl = Math.hypot(sun[0], sun[1], sun[2]) || 1, s = [sun[0] / sl, sun[1] / sl, sun[2] / sl];
      let need = !cur && !pending, refine = false;
      if (cur && !pending) {
        const dc = Math.hypot(ax - (cur.tx + N * S / 2), az - (cur.tz + N * S / 2)), dot = s[0] * cur.sun[0] + s[1] * cur.sun[1] + s[2] * cur.sun[2];
        need = dc > TRIG || dot < 0.99966;
        if (!need && cfg.url && st.serverOk && now - lastPoll > 8000 && st.q < (cfg.qmax || 32)) { need = true; refine = true; }   /* the farm keeps refining the tile on the GPU: ask for a better one */
      }
      if (need && refine) job(cur.tx, cur.tz, cur.sun, st.q);
      else if (need) { const tx = Math.floor(ax / SNAP) * SNAP - N * S / 2, tz = Math.floor(az / SNAP) * SNAP - N * S / 2; job(tx, tz, s, 0); }
    }
    if (pending) upload(g);
    g.activeTexture(g.TEXTURE4); g.bindTexture(g.TEXTURE_2D, tex || r.dummy); g.uniform1i(W.uMacro, 4);
    const fade = cur ? Math.min(1, (now - cur.born) / 1200) : 0;
    g.uniform4f(W.uMacroP, cur ? cur.tx : 0, cur ? cur.tz : 0, 1 / (N * S), 0); g.uniform1f(W.uMacroK, cur ? fade * (cfg.strength == null ? 1 : +cfg.strength) : 0);
    g.activeTexture(g.TEXTURE0); st.live = !!cur;
  }

  return {
    N, S, P, G, kernel, tables, selftest, state: st,
    on() { return st.enabled && st.proven; },
    init(sd) {
      seed = sd >>> 0; const why = st.enabled ? selftest() : 'disabled by CONFIG';
      st.proven = st.enabled && why === ''; st.note = st.proven ? 'kernel proven (flat = open, wall = shadow)' : ('off: ' + why);
      return st;
    },
    bind
  };
})();
if (typeof module !== 'undefined' && module.exports) module.exports = HX14;
