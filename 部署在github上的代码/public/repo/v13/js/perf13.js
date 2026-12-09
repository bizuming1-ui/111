/* ---- v13 "Zenith" runtime (JavaScript): zero-allocation mesher + typed-queue light, each one PROVEN identical before it is used ---- */
const MK13 = (function () {
  'use strict';
  const info = {mesh: false, light: false, flow: false, note: 'off', ms: 0};
  const hasW = typeof World === 'function' && typeof Renderer === 'function' && typeof MeshBuf === 'function';
  const oldMesh = hasW ? Renderer.prototype.meshChunk : null, oldRelight = hasW ? World.prototype.relight : null;

  /* ------------------------------------------------------------------ mesher: same vertices, same order, same bytes, no per-face garbage */
  const FN = new Int8Array(18), FC = new Int8Array(72), FSH = new Float64Array(6), FAX = new Int8Array(6), FT1 = new Int8Array(6), FT2 = new Int8Array(6);
  const EUNIT = new Int8Array([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  const FUVA = new Float64Array(8);
  const FLIP = [[0, 1, 2, 0, 2, 3], [1, 2, 3, 1, 3, 0]];
  function initTables() {
    for (let f = 0; f < 6; f++) {
      const F = FACES[f], n = F.n; FN[f * 3] = n[0]; FN[f * 3 + 1] = n[1]; FN[f * 3 + 2] = n[2]; FSH[f] = F.sh;
      const ax = n[0] ? 0 : n[1] ? 1 : 2; FAX[f] = ax; FT1[f] = ax === 0 ? 1 : 0; FT2[f] = ax === 2 ? 1 : 2;
      for (let k = 0; k < 4; k++) for (let a = 0; a < 3; a++) FC[f * 12 + k * 3 + a] = F.c[k][a];
    }
    for (let k = 0; k < 4; k++) { FUVA[k * 2] = FUV[k][0]; FUVA[k * 2 + 1] = FUV[k][1]; }
  }
  const ao = new Int32Array(4), px = new Float64Array(4), py = new Float64Array(4), pz = new Float64Array(4), uu = new Float64Array(4), vv = new Float64Array(4), lp = new Uint32Array(4);   /* scratch, reused by every call */
  const clamp255 = v => { v = v | 0; return v < 0 ? 0 : v > 255 ? 255 : v; };
  const packL = (s, b, sh, fl) => ((clamp255(s)) | (clamp255(b) << 8) | (clamp255(sh) << 16) | (fl << 24)) >>> 0;

  function meshChunk13(cx, cz) {
    const w = this.w, nx = w.nx, ny = w.ny, nz = w.nz, blocks = w.blocks, sky = w.sky, blk = w.blk, meta = w.meta, mb = this.mb, mw = this.mw;
    mb.reset(); mw.reset();
    const x0 = cx * 16, z0 = cz * 16, ytop = Math.min(ny, w.topY[cx * w.ccz + cz] + 1);
    mb.ox = x0; mb.oz = z0; mw.ox = x0; mw.oz = z0;
    const get = (x, y, z) => { if (y < 0) return B.BEDROCK; if (y >= ny) return 0; if (x < 0 || z < 0 || x >= nx || z >= nz) return B.BEDROCK; return blocks[(x * nz + z) * ny + y]; };
    const LS = (x, y, z) => (y >= ny) ? 15 : (y < 0 || x < 0 || z < 0 || x >= nx || z >= nz) ? (y >= 0 ? 15 : 0) : sky[(x * nz + z) * ny + y];
    const LB = (x, y, z) => (y >= ny) ? 0 : (y < 0 || x < 0 || z < 0 || x >= nx || z >= nz) ? 0 : blk[(x * nz + z) * ny + y];
    const emit = (buf, flip) => {
      const o = FLIP[flip ? 1 : 0];
      for (let j = 0; j < 6; j++) {
        const k = o[j]; if ((buf.n + 1) * 24 > buf.buf.byteLength) buf.grow();
        const q = buf.n * 6; buf.f[q] = px[k] - buf.ox; buf.f[q + 1] = py[k]; buf.f[q + 2] = pz[k] - buf.oz; buf.f[q + 3] = uu[k]; buf.f[q + 4] = vv[k]; buf.u[q + 5] = lp[k]; buf.n++;
      }
    };
    const cubeFace = (buf, x, y, z, f, tile, hh, flag, fullbright, topWater) => {
      const n0 = FN[f * 3], n1 = FN[f * 3 + 1], n2 = FN[f * 3 + 2], t1 = FT1[f], t2 = FT2[f], fsh = FSH[f];
      const cx0 = x + n0, cy0 = y + n1, cz0 = z + n2;
      const s0 = LS(cx0, cy0, cz0), b0 = LB(cx0, cy0, cz0);
      const e1x = EUNIT[t1 * 3], e1y = EUNIT[t1 * 3 + 1], e1z = EUNIT[t1 * 3 + 2], e2x = EUNIT[t2 * 3], e2y = EUNIT[t2 * 3 + 1], e2z = EUNIT[t2 * 3 + 2];
      for (let k = 0; k < 4; k++) {
        const cb = f * 12 + k * 3, c0 = FC[cb], c1 = FC[cb + 1], c2 = FC[cb + 2], ct1 = t1 === 0 ? c0 : t1 === 1 ? c1 : c2, ct2 = t2 === 0 ? c0 : t2 === 1 ? c1 : c2;
        const sg1 = ct1 ? 1 : -1, sg2 = ct2 ? 1 : -1;
        const p1x = cx0 + e1x * sg1, p1y = cy0 + e1y * sg1, p1z = cz0 + e1z * sg1;
        const p2x = cx0 + e2x * sg2, p2y = cy0 + e2y * sg2, p2z = cz0 + e2z * sg2;
        const pcx = p1x + e2x * sg2, pcy = p1y + e2y * sg2, pcz = p1z + e2z * sg2;
        const o1 = OPAQUE[get(p1x, p1y, p1z)], o2 = OPAQUE[get(p2x, p2y, p2z)], oc = OPAQUE[get(pcx, pcy, pcz)];
        const a = (o1 && o2) ? 0 : 3 - (o1 + o2 + oc);
        let ss = s0, bb = b0, cnt = 1;
        if (!o1) { ss += LS(p1x, p1y, p1z); bb += LB(p1x, p1y, p1z); cnt++; }
        if (!o2) { ss += LS(p2x, p2y, p2z); bb += LB(p2x, p2y, p2z); cnt++; }
        if (!(o1 && o2) && !oc) { ss += LS(pcx, pcy, pcz); bb += LB(pcx, pcy, pcz); cnt++; }
        ss /= cnt; bb /= cnt;
        ao[k] = a;
        px[k] = x + c0; py[k] = y + (c1 ? hh : 0); pz[k] = z + c2;
        uu[k] = tileUV(tile, FUVA[k * 2]);
        const fv = FUVA[k * 2 + 1];
        vv[k] = tileV(tile, (f >= 2 && f <= 3) ? fv : (fv === 0 ? 1 - hh : 1));
        const shade = fullbright ? 255 : AOV[a] * fsh * 255;
        lp[k] = packL(ss / 15 * 255, bb / 15 * 255, shade, ((flag && (topWater ? (c1 ? 1 : 0) : flag)) | 0) | (f << 4));
      }
      emit(buf, ao[0] + ao[2] < ao[1] + ao[3]);
    };
    const setQ = (X0, Y0, Z0, X1, Y1, Z1, X2, Y2, Z2, X3, Y3, Z3, u0, u1, u2, u3, v0, v1, v2, v3, l0, l1, l2, l3) => {
      px[0] = X0; py[0] = Y0; pz[0] = Z0; px[1] = X1; py[1] = Y1; pz[1] = Z1; px[2] = X2; py[2] = Y2; pz[2] = Z2; px[3] = X3; py[3] = Y3; pz[3] = Z3;
      uu[0] = u0; uu[1] = u1; uu[2] = u2; uu[3] = u3; vv[0] = v0; vv[1] = v1; vv[2] = v2; vv[3] = v3; lp[0] = l0; lp[1] = l1; lp[2] = l2; lp[3] = l3;
    };
    for (let x = x0; x < x0 + 16; x++) for (let z = z0; z < z0 + 16; z++) {
      const base = (x * nz + z) * ny;
      for (let y = 0; y < ytop; y++) {
        const id = blocks[base + y]; if (id === 0) continue;
        const sh = SHAPE[id], b = BL[id];
        if (sh === SH.CUBE || sh === SH.SLAB) {
          const hh = sh === SH.SLAB ? HH[id] : 1, lava = id === B.LAVA;
          for (let f = 0; f < 6; f++) {
            const nid = get(x + FN[f * 3], y + FN[f * 3 + 1], z + FN[f * 3 + 2]);
            if (OPAQUE[nid] && hh === 1) continue;
            if (hh < 1 && f !== 2 && OPAQUE[nid]) continue;
            if (nid === id && (TCUBE[id] || lava)) continue;
            if (TCUBE[id] && (id === B.LEAVES || id === B.PINE_LEAVES) && (nid === B.LEAVES || nid === B.PINE_LEAVES)) continue;
            let tile = b.t[f];
            if (b.front >= 0 && f !== 2 && f !== 3) { const m = meta[base + y], front = [4, 5, 0, 1][m & 3]; if (f === front) tile = b.front; }
            cubeFace(mb, x, y, z, f, tile, hh, lava ? 2 : 0, lava, false);
          }
        } else if (sh === SH.LIQ) {
          const m = meta[base + y], above = get(x, y + 1, z), wh = above !== 0 && isWater(above) ? 1 : w.waterHeight(id, m);
          for (let f = 0; f < 6; f++) {
            const nid = get(x + FN[f * 3], y + FN[f * 3 + 1], z + FN[f * 3 + 2]);
            if (isWater(nid) || OPAQUE[nid] || f === 3) continue;
            cubeFace(mw, x, y, z, f, T.water, wh, 1, false, true);
            if (f === 2) {
              const sky0 = LS(x, y + 1, z) / 15 * 255, P = packL(sky0, 0, 255, 1 | (3 << 4)), u0 = tileUV(T.water, 0), u1 = tileUV(T.water, 1), v0 = tileV(T.water, 0), v1 = tileV(T.water, 1), yy = y + wh;
              setQ(x, yy, z, x + 1, yy, z, x + 1, yy, z + 1, x, yy, z + 1, u0, u1, u1, u0, v1, v1, v0, v0, P, P, P, P); emit(mw, false);
            }
          }
        } else if (sh === SH.CROSS) {
          const s0 = LS(x, y, z) / 15 * 255, b0 = LB(x, y, z) / 15 * 255, t = b.t[0];
          const u0 = tileUV(t, 0), u1 = tileUV(t, 1), v0 = tileV(t, 0), v1 = tileV(t, 1);
          const Pb = packL(s0, b0, 235, 96), Pt = packL(s0, b0, 255, 3 | 96);
          const q = (ax, az, bx, bz) => {
            setQ(x + ax, y, z + az, x + bx, y, z + bz, x + bx, y + 1, z + bz, x + ax, y + 1, z + az, u0, u1, u1, u0, v1, v1, v0, v0, Pb, Pb, Pt, Pt); emit(mb, false);
            setQ(x + bx, y, z + bz, x + ax, y, z + az, x + ax, y + 1, z + az, x + bx, y + 1, z + bz, u0, u1, u1, u0, v1, v1, v0, v0, Pb, Pb, Pt, Pt); emit(mb, false);
          };
          q(0.12, 0.12, 0.88, 0.88); q(0.88, 0.12, 0.12, 0.88);
        } else if (sh === SH.TORCH) {
          const m = meta[base + y], ox = [0, -1, 1, 0, 0][m], oz = [0, 0, 0, -1, 1][m];
          const cxx = x + 0.5 + ox * 0.36, czz = z + 0.5 + oz * 0.36, yb = y + (m ? 0.18 : 0), hw = 1 / 16, hgt = 10 / 16;
          const s0 = LS(x, y, z) / 15 * 255, b0 = 255, t = b.t[0];
          const ua = tileUV(t, 7 / 16), ub = tileUV(t, 9 / 16), va = tileV(t, 6 / 16), vb = tileV(t, 1);
          const P1 = packL(s0, b0, 255, 96);
          const X0 = cxx - hw, X1 = cxx + hw, Z0 = czz - hw, Z1 = czz + hw, Y0 = yb, Y1 = yb + hgt;
          setQ(X1, Y0, Z1, X1, Y0, Z0, X1, Y1, Z0, X1, Y1, Z1, ua, ub, ub, ua, vb, vb, va, va, P1, P1, P1, P1); emit(mb, false);
          setQ(X0, Y0, Z0, X0, Y0, Z1, X0, Y1, Z1, X0, Y1, Z0, ua, ub, ub, ua, vb, vb, va, va, P1, P1, P1, P1); emit(mb, false);
          setQ(X0, Y0, Z1, X1, Y0, Z1, X1, Y1, Z1, X0, Y1, Z1, ua, ub, ub, ua, vb, vb, va, va, P1, P1, P1, P1); emit(mb, false);
          setQ(X1, Y0, Z0, X0, Y0, Z0, X0, Y1, Z0, X1, Y1, Z0, ua, ub, ub, ua, vb, vb, va, va, P1, P1, P1, P1); emit(mb, false);
          const ut = tileUV(t, 7 / 16), ut2 = tileUV(t, 9 / 16), vt = tileV(t, 6 / 16), vt2 = tileV(t, 8 / 16);
          setQ(X0, Y1, Z1, X1, Y1, Z1, X1, Y1, Z0, X0, Y1, Z0, ut, ut2, ut2, ut, vt2, vt2, vt, vt, P1, P1, P1, P1); emit(mb, false);
        }
      }
    }
    return {o: mb.take(), on: mb.n, wt: mw.take(), wn: mw.n};
  }

  /* ------------------------------------------------------------------ light: same fix-point, Int32Array queue, run-based column seeding */
  function relight13(x0, y0, z0, x1, y1, z1, track) {
    const nx = this.nx, ny = this.ny, nz = this.nz, blocks = this.blocks, sky = this.sky, blk = this.blk, hmap = this.hmap;
    x0 = Math.max(0, x0); y0 = Math.max(0, y0); z0 = Math.max(0, z0); x1 = Math.min(nx - 1, x1); y1 = Math.min(ny - 1, y1); z1 = Math.min(nz - 1, z1);
    const sx = x1 - x0 + 1, sy = y1 - y0 + 1, sz = z1 - z0 + 1, NY = ny, NZY = nz * ny;
    let snapS = null, snapB = null;
    if (track) {
      snapS = new Uint8Array(sx * sy * sz); snapB = new Uint8Array(sx * sy * sz); let k = 0;
      for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++, k += sy) { const base = (x * nz + z) * ny + y0; snapS.set(sky.subarray(base, base + sy), k); snapB.set(blk.subarray(base, base + sy), k); }
    }
    let q = this.q13; if (!q) q = this.q13 = new Int32Array(1 << 17); let qn = 0;
    const push = i => { if (qn >= q.length) { const nq = new Int32Array(q.length * 2); nq.set(q); q = this.q13 = nq; } q[qn++] = i; };
    const bfs = arr => {
      for (let qi = 0; qi < qn; qi++) {
        if (qn + 6 > q.length) { const nq = new Int32Array(q.length * 2); nq.set(q); q = this.q13 = nq; }
        const i = q[qi], L = arr[i]; if (L <= 1) continue;
        const y = i % NY, t = (i - y) / NY | 0, z = t % nz, x = (t - z) / nz | 0, nl = L - 1; let n;
        if (x > x0) { n = i - NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
        if (x < x1) { n = i + NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
        if (z > z0) { n = i - NY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
        if (z < z1) { n = i + NY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
        if (y > y0) { n = i - 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
        if (y < y1) { n = i + 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q[qn++] = n; } }
      }
      qn = 0;
    };
    /* sky seeds: whole columns by run (fill) instead of cell by cell */
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) {
      const col = x * nz + z, base = col * ny, h = hmap[col];
      blk.fill(0, base + y0, base + y1 + 1);
      const hs = h < y0 ? y0 : h > y1 + 1 ? y1 + 1 : h;
      if (hs > y0) sky.fill(0, base + y0, base + hs);
      if (hs <= y1) {
        sky.fill(15, base + hs, base + y1 + 1);
        let m = 0, v;
        if (x > 0) { v = hmap[col - nz]; if (v > m) m = v; } if (x < nx - 1) { v = hmap[col + nz]; if (v > m) m = v; }
        if (z > 0) { v = hmap[col - 1]; if (v > m) m = v; } if (z < nz - 1) { v = hmap[col + 1]; if (v > m) m = v; }
        const top = m - 1 < y1 ? m - 1 : y1;
        for (let y = hs; y <= top; y++) push(base + y);
      }
    }
    const inflow = (arr, i, ni) => { const v = arr[ni] - 1; if (v > arr[i] && !OPAQUE[blocks[i]]) { arr[i] = v; return true; } return false; };
    const bnd = (arr, direct) => {
      for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) {
        if (x !== x0 && x !== x1 && z !== z0 && z !== z1 && y !== y0 && y !== y1) { if (y !== y0 + 1) { y = y1 - 1; } continue; }
        const i = base + y; if (OPAQUE[blocks[i]]) continue;
        let hit = false;
        if (x === x0 && x0 > 0 && inflow(arr, i, i - NZY)) hit = true; if (x === x1 && x1 < nx - 1 && inflow(arr, i, i + NZY)) hit = true;
        if (z === z0 && z0 > 0 && inflow(arr, i, i - NY)) hit = true; if (z === z1 && z1 < nz - 1 && inflow(arr, i, i + NY)) hit = true;
        if (y === y0 && y0 > 0 && inflow(arr, i, i - 1)) hit = true; if (y === y1 && y1 < ny - 1 && inflow(arr, i, i + 1)) hit = true;
        if (hit) { push(i); }
      } }
    };
    /* the original pushes a boundary cell once per improving face; one entry carries the final value, which is all the BFS reads -> same fix-point */
    bnd(sky); bfs(sky);
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) { const i = base + y, e = EMIT[blocks[i]]; if (e) { blk[i] = e; push(i); } } }
    bnd(blk); bfs(blk);
    if (!track) return null;
    let bx0 = 1e9, by0 = 1e9, bz0 = 1e9, bx1 = -1, by1 = -1, bz1 = -1, k = 0;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny;
      for (let y = y0; y <= y1; y++, k++) {
        if (snapS[k] !== sky[base + y] || snapB[k] !== blk[base + y]) { if (x < bx0) bx0 = x; if (x > bx1) bx1 = x; if (y < by0) by0 = y; if (y > by1) by1 = y; if (z < bz0) bz0 = z; if (z > bz1) bz1 = z; }
      } }
    return bx1 < 0 ? null : {x0: bx0, y0: by0, z0: bz0, x1: bx1, y1: by1, z1: bz1};
  }

  /* ------------------------------------------------------------------ tick bursts (water / sand / plants): ONE merged relight per burst instead of one 31^3 relight per block.
     Nothing inside the tick loop reads light, and World.batch() (explosions) already relights a merged box the same way, so the final light field is the same fix-point. */
  const boxVol = b => (b[3] - b[0] + 1) * (b[4] - b[1] + 1) * (b[5] - b[2] + 1);
  function mergeBoxes(dl) {
    const B = []; for (let i = 0; i < dl.length; i += 6) B.push([dl[i], dl[i + 1], dl[i + 2], dl[i + 3], dl[i + 4], dl[i + 5]]);
    let again = B.length > 1;
    while (again) {
      again = false;
      for (let i = 0; i < B.length; i++) for (let j = B.length - 1; j > i; j--) {
        const a = B[i], b = B[j];
        if (a[0] > b[3] || b[0] > a[3] || a[1] > b[4] || b[1] > a[4] || a[2] > b[5] || b[2] > a[5]) continue;
        const u = [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.min(a[2], b[2]), Math.max(a[3], b[3]), Math.max(a[4], b[4]), Math.max(a[5], b[5])];
        if (boxVol(u) <= (boxVol(a) + boxVol(b)) * 1.6) { B[i] = u; B.splice(j, 1); again = true; }
      }
    }
    return B;
  }
  function makeCoalesced(updOrig, base) {
    const relight = function (x0, y0, z0, x1, y1, z1, track) {
      const dl = this._dl13; if (dl && track) { dl.push(x0, y0, z0, x1, y1, z1); return null; }
      return base.call(this, x0, y0, z0, x1, y1, z1, track);
    };
    const update = function (dt) {
      if (!(this.tickAcc + dt >= 0.1 && this.ticks.size > 0)) return updOrig.call(this, dt);
      const dl = this._dl13 = [];
      try { updOrig.call(this, dt); }
      finally {
        this._dl13 = null;
        if (dl.length) for (const b of mergeBoxes(dl)) { const ch = base.call(this, b[0], b[1], b[2], b[3], b[4], b[5], true); if (ch) this.markChunks(ch.x0 - 1, ch.z0 - 1, ch.x1 + 1, ch.z1 + 1, false); }
      }
    };
    return {relight, update};
  }
  const oldUpdate = hasW ? World.prototype.update : null, oldTake = hasW ? MeshBuf.prototype.take : null;
  function take13() { return this.f.slice(0, this.n * 6); }

  /* ------------------------------------------------------------------ proof: old vs new on a deterministic mini world (both light and mesh) */
  const fnv = (a, n) => { let h = 0x811c9dc5; for (let i = 0; i < n; i++) { h ^= a[i]; h = Math.imul(h, 16777619) >>> 0; } return h >>> 0; };
  function proof(gen, sizeCC) {
    initTables(); const CC = sizeCC || 3, res = {light: false, mesh: false, flow: false, n: 0};
    const mk = (relight) => {
      const W = new World(CC, 64); W.relight = relight; W.record = false;
      for (let i = 0; i < CC; i++) for (let j = 0; j < CC; j++) { const d = gen(i + 5, j - 3); W.installChunk(i, j, {blocks: d.blocks, biomes: d.biomes}); }
      /* edits: torch, slab, water, glass, plants and a pit, so every shape / light path is exercised */
      const ed = [[20, 40, 20, B.AIR], [21, 40, 20, B.TORCH, 0], [22, 40, 22, B.GLASS], [23, 41, 23, B.WATER], [24, 40, 24, B.GLOWSTONE === undefined ? B.LAVA : B.LAVA], [25, 39, 25, B.AIR], [26, 40, 26, B.PLANKS], [27, 41, 27, B.LEAVES]];
      for (const e of ed) if (e[3] !== undefined) W.set(e[0], e[1], e[2], e[3], e[4] || 0);
      for (let y = 45; y > 20; y--) W.set(30, y, 30, B.AIR, 0);
      return W;
    };
    try {
      /* fluid burst: the same pour simulated with the v11 per-block relight and with the merged one must end in the same blocks and light */
      const sim = (co) => {
        const W = mk(co ? co.relight : oldRelight); if (co) { W.relight = co.relight; W.update = co.update; }
        const top = W.hmap[25 * W.nz + 25]; for (let k = 0; k < 3; k++) for (let a = 0; a < 3; a++) W.set(24 + a, top + 2 + k, 24 + k, B.WATER, 0);
        W.set(24, top + 1, 26, B.SAND, 0); W.set(26, top + 5, 25, B.GRAVEL, 0);
        for (let i = 0; i < 40; i++) { const f = co ? co.update : oldUpdate; f.call(W, 0.1); }
        return W;
      };
      const fa = sim(null), fb = sim(makeCoalesced(oldUpdate, relight13));
      res.flow = fnv(fa.blocks, fa.blocks.length) === fnv(fb.blocks, fb.blocks.length) && fnv(fa.sky, fa.sky.length) === fnv(fb.sky, fb.sky.length) && fnv(fa.blk, fa.blk.length) === fnv(fb.blk, fb.blk.length);
      const wa = mk(oldRelight), wb = mk(relight13);
      res.light = fnv(wa.sky, wa.sky.length) === fnv(wb.sky, wb.sky.length) && fnv(wa.blk, wa.blk.length) === fnv(wb.blk, wb.blk.length);
      const ra = Object.create(Renderer.prototype), rb = Object.create(Renderer.prototype);
      ra.w = wa; rb.w = wb; ra.mb = new MeshBuf(); ra.mw = new MeshBuf(); rb.mb = new MeshBuf(); rb.mw = new MeshBuf();
      let same = true;
      for (let i = 0; i < CC && same; i++) for (let j = 0; j < CC && same; j++) {
        const A = oldMesh.call(ra, i, j), Bm = meshChunk13.call(rb, i, j); res.n += A.on + A.wn;
        { const t1 = oldTake.call(rb.mb), t2 = take13.call(rb.mb); if (t1.length !== t2.length || fnv(new Uint8Array(t1.buffer), t1.length * 4) !== fnv(new Uint8Array(t2.buffer), t2.length * 4)) same = false; }
        same = same && A.on === Bm.on && A.wn === Bm.wn && fnv(new Uint8Array(A.o.buffer), A.on * 24) === fnv(new Uint8Array(Bm.o.buffer), Bm.on * 24) && fnv(new Uint8Array(A.wt.buffer), A.wn * 24) === fnv(new Uint8Array(Bm.wt.buffer), Bm.wn * 24);
      }
      res.mesh = same && res.n > 0;
    } catch (e) { res.err = String(e && e.message || e); }
    return res;
  }

  /* ready(gen): called once at boot (gen = MKGEN.genChunk bound to a seed); installs only what it could prove */
  function ready(gen) {
    const t0 = performance.now();
    if (!hasW || !gen) { info.note = 'engine classes not found -> v11 code paths'; return info; }
    try {
      initTables();
      const r = proof(gen, 3);
      if (r.light) { World.prototype.relight = relight13; info.light = true; }
      if (r.mesh) { Renderer.prototype.meshChunk = meshChunk13; MeshBuf.prototype.take = take13; info.mesh = true; }
      if (r.light && r.flow) { const co = makeCoalesced(oldUpdate, relight13); World.prototype.relight = co.relight; World.prototype.update = co.update; info.flow = true; }
      info.note = 'mesh ' + (r.mesh ? 'ON' : 'off') + ' | light ' + (r.light ? 'ON' : 'off') + ' | tick-burst ' + (info.flow ? 'ON' : 'off') + ' | proof: ' + r.n + ' vertices byte-identical' + (r.err ? ' | ' + r.err : '');
    } catch (e) { info.note = 'proof failed (' + (e && e.message) + ') -> v11 code paths'; }
    info.ms = Math.round(performance.now() - t0);
    return info;
  }
  return {info, ready, meshChunk13, relight13, proof, initTables, makeCoalesced, take13};
})();
