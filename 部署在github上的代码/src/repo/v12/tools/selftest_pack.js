// selftest_pack.js - runs the page's REAL v9 synthesiser + the v12 pack applier in node (stub canvas) and checks / dumps the atlas.
// usage: node v12/tools/selftest_pack.js <patched_core.py> <pack.mkp> [cell=128] [out_prefix]
const fs = require('fs'), vm = require('vm'), zlib = require('zlib');
const src = fs.readFileSync(process.argv[2], 'utf8'), packZ = fs.readFileSync(process.argv[3]), cell = +(process.argv[4] || 128), outp = process.argv[5];
const a0 = src.indexOf("GAME_TEMPLATE = r'''") + 20, T = src.slice(a0, src.indexOf("'''", a0));
const cut = (s, e) => { const i = T.indexOf(s), j = T.indexOf(e, i + 1); if (i < 0 || j < 0) throw new Error('marker ' + s + ' / ' + e); return T.slice(i, j); };
const parts = [cut('/* ================= MineKaggle :: blocks, items, recipes ================= */', '/* ---- 02_stream.js ---- */'), cut('/* ---- 03_textures.js ---- */', '/* ---- 04_world.js ---- */'),
  cut('/* ---- v3: HD atlas synthesis', '/* ===================== GLSL (WebGL1)'), cut('/* ---- 12_pack.js ---- */', 'const MK12 = (() => {') + T.slice(T.indexOf('const MK12 = (() => {'), T.indexOf('/* ---- 05_render.js ---- */', T.indexOf('const MK12 = (() => {')) < 0 ? undefined : undefined)];
// the pack module ends right before the renderer's own banner comment
const pi = T.indexOf('/* ---- 12_pack.js ---- */'), pj = T.indexOf('/* ================= MineKaggle v4 :: WebGL renderer', pi);
parts[3] = T.slice(pi, pj);
function Canvas() { const d = new Uint8ClampedArray(256 * 256 * 4); return { width: 256, height: 256, getContext: () => ({ createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4), width: w, height: h }), putImageData: im => d.set(im.data), getImageData: (x, y, w, h) => { const o = new Uint8ClampedArray(w * h * 4); for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) for (let c = 0; c < 4; c++) o[(j * w + i) * 4 + c] = d[((y + j) * 256 + x + i) * 4 + c]; return { data: o }; } }) }; }
const raw = zlib.inflateSync(packZ);
const code = '(function(){\n' + parts.join('\n') + `
buildAtlas();
const t0 = Date.now(); const v9 = buildHD9(CELL), t1 = Date.now();
const v12 = {alb: v9.alb.slice(), nrm: v9.nrm.slice(), hgt: v9.hgt.slice(), N: v9.N, cell: v9.cell};
return MK12.ready().then(ok => { const t2 = Date.now(); const r = MK12.apply(v12, CELL); const t3 = Date.now(); const vb = buildHD9(CELL); MK12.apply(vb, CELL); const skipMs = Date.now() - t3; let same = vb.alb.length === v12.alb.length; for (let i = 0; same && i < vb.alb.length; i++) if (vb.alb[i] !== v12.alb[i] || vb.nrm[i] !== v12.nrm[i]) same = false; for (let i = 0; same && i < vb.hgt.length; i++) if (vb.hgt[i] !== v12.hgt[i]) same = false; return {same, skipMs, ok, info: MK12.info, v9, v12: r, ms9: t1 - t0, ms12: Date.now() - t2, ATLAS}; });
})()`;
const sb = { console, Math, Set, Map, Uint8Array, Uint8ClampedArray, Float32Array, Object, Array, JSON, TextDecoder, isFinite, window: { __MK: { v12: { b64: packZ.toString('base64') } } }, CELL: cell, performance: { now: () => Date.now() },
  document: { createElement: () => Canvas() }, inflateB64: async b64 => new Uint8Array(zlib.inflateSync(Buffer.from(b64, 'base64'))) };
vm.runInNewContext(code, sb)
  .then(r => {
    const N = r.v9.N; let diff = 0, tiles = new Set();
    for (let i = 0; i < r.v9.alb.length; i += 4) if (r.v9.alb[i] !== r.v12.alb[i] || r.v9.alb[i + 1] !== r.v12.alb[i + 1]) { diff++; tiles.add(((Math.floor(i / 4 / N / cell)) * 16) + Math.floor((i / 4 % N) / cell)); }
    if (!r.same) console.log('SKIP PATH DIFFERS from full path'); const nanN = [...r.v12.nrm].some(v => !(v >= 0 && v <= 255)), ok = r.same && r.ok && r.v12.v12 > 0 && !nanN;
    console.log(JSON.stringify({ ok, pack: r.info.note, replacedTiles: r.v12.v12, changedTilesInAtlas: tiles.size, v9ms: r.ms9, v12ms: r.ms12, skipPathMs: r.skipMs, skipPathIdentical: r.same, atlas: N }));
    if (outp) { // PNG dumps of both atlases (albedo)
      const png = (w, h, rgba) => { const crc = zlib.crc32 ? zlib.crc32 : null; const ch = (t, d) => { const b = Buffer.alloc(12 + d.length); b.writeUInt32BE(d.length, 0); b.write(t, 4); d.copy(b, 8); let c = 0xFFFFFFFF; for (let i = 4; i < 8 + d.length; i++) { c ^= b[i]; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xEDB88320 & -(c & 1)); } b.writeUInt32BE((c ^ 0xFFFFFFFF) >>> 0, 8 + d.length); return b; };
        const ih = Buffer.alloc(13); ih.writeUInt32BE(w, 0); ih.writeUInt32BE(h, 4); ih[8] = 8; ih[9] = 2; const rows = Buffer.alloc((w * 3 + 1) * h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) rows[y * (w * 3 + 1) + 1 + x * 3 + c] = rgba[(y * w + x) * 4 + c];
        return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), ch('IHDR', ih), ch('IDAT', zlib.deflateSync(rows)), ch('IEND', Buffer.alloc(0))]); };
      // crop: first 8 columns x 4 rows of tiles for compactness
      const crop = (a) => { const W = 8 * cell, H = 4 * cell, o = new Uint8Array(W * H * 4); for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let c = 0; c < 4; c++) o[(y * W + x) * 4 + c] = a[(y * N + x) * 4 + c]; return [W, H, o]; };
      let [W, H, o] = crop(r.v9.alb); fs.writeFileSync(outp + '_v9.png', png(W, H, o)); [W, H, o] = crop(r.v12.alb); fs.writeFileSync(outp + '_v12.png', png(W, H, o));
    }
    process.exit(ok ? 0 : 1);
  }).catch(e => { console.error('SELFTEST ERROR', e); process.exit(1); });
