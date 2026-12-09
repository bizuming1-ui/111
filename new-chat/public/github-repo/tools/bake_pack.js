#!/usr/bin/env node
/* bake_pack.js - MineKaggle v12 "Prism" resource-pack baker (JavaScript / node >= 18).
 *
 * It does NOT re-implement the materials.  It cuts the game's OWN synthesiser (buildHD9: tile art -> albedo / tangent normal+specular /
 * height) out of mk/web/game.template.html between the MK12-ART / MK12-HD markers, runs it at SSAA x the target resolution
 * (default 2x: 384 px content for the 192 px tier), box-filters every tile down and writes one deflate bundle per tier:
 *
 *      L192.mkp  (4K / 8K tiers, cell 256)      L96.mkp  (High tier, cell 128)      L48.mkp  (Low / Medium, cell 64)
 *
 * Why this is better than the on-the-fly synthesis: detail is anti-aliased (Voronoi cracks, grain, blades no longer shimmer),
 * normals are averaged over 4-64 sub-texels (no sparkle on slopes), the page loads in a fraction of the time (no per-texel noise
 * on the player's CPU) and the baker can afford what a browser start-up cannot.
 *
 * bundle layout (all little-endian):  u32 headerLength | header JSON | tiles...   -> whole file zlib-deflated
 *   header = {v:1, C, art, tiles:[[tileIndex, fnv1a32], ...]}     (art = FNV-1a of the 256x256 16 px art atlas)
 *   tile   = albedo RGBA (C*C*4) | normal RGB + specular A (C*C*4) | height (C*C)       fnv1a32 is taken over those 9*C*C bytes
 */
'use strict';
const fs = require('fs'), path = require('path'), zlib = require('zlib'), crypto = require('crypto');

const ROOT = path.resolve(__dirname, '..');
const arg = (k, d) => { const i = process.argv.indexOf('--' + k); return i > 0 && process.argv[i + 1] ? process.argv[i + 1] : d; };
const SSAA = Math.max(1, Math.min(3, parseInt(arg('ssaa', '2'), 10)));
const NAME = arg('name', 'prism-ssaa'), VERSION = arg('version', '1.0.0');
const OUT = path.resolve(arg('out', path.join(ROOT, 'mk', 'packs', NAME)));
const TEMPLATE = path.resolve(arg('template', path.join(ROOT, 'mk', 'web', 'game.template.html')));
const CELLS = [256, 128, 64];                 /* the three atlas tiers of the game: content = 3/4 of a cell */

const fnv1a = (u8, h = 0x811c9dc5) => { for (let i = 0; i < u8.length; i++) h = Math.imul(h ^ u8[i], 16777619); return h >>> 0; };

/* ---- 1. cut the synthesiser out of the template ---- */
const tpl = fs.readFileSync(TEMPLATE, 'utf8');
const between = (a, b) => { const i = tpl.indexOf(a), j = tpl.indexOf(b); if (i < 0 || j < i) throw new Error('marker missing: ' + a); return tpl.slice(i + a.length, j); };
const TN = (tpl.match(/^const TILE_NAMES = \[.*\];$/m) || [])[0];
if (!TN) throw new Error('TILE_NAMES not found');
const ART = between('/*MK12-ART-BEGIN*/', '/*MK12-ART-END*/'), HD = between('/*MK12-HD-BEGIN*/', '/*MK12-HD-END*/');
const body = `'use strict';\n${TN}\n${ART}\nlet ATLAS = null;\nconst PACK = {get: () => null, want: () => {}, rev: 0};\nfunction packApply() { return false; }\n${HD}\n` +
  `const img = new Uint8ClampedArray(256 * 256 * 4);\n` +
  `TILE_NAMES.forEach((name, i) => { const tx = (i % 16) * 16, ty = (i >> 4) * 16, f = PAINT[name];\n` +
  `  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const p = f ? f(x, y) : [255, 0, 255, 255], o = ((ty + y) * 256 + tx + x) * 4; img[o] = p[0]; img[o + 1] = p[1]; img[o + 2] = p[2]; img[o + 3] = p[3]; } });\n` +
  `ATLAS = {getContext: () => ({getImageData: () => ({data: img})})};\nreturn {buildHD9, img, TILE_NAMES};`;
const game = new Function(body)();
const art = fnv1a(game.img);

/* ---- 2. bake at SSAA x ---- */
const cellHi = 256 * SSAA, C0 = (cellHi * 3) >> 2, G0 = (cellHi - C0) >> 1, N0 = cellHi * 16;
let t0 = Date.now();
console.log(`[bake] art FNV ${art.toString(16)} | synthesising ${cellHi} px cells (content ${C0}^2, atlas ${N0}^2) ...`);
const hd = game.buildHD9(cellHi);
const tiles = (hd.v9t || []).slice().sort((a, b) => a - b);
console.log(`[bake] ${tiles.length} materials synthesised in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
if (!tiles.length) throw new Error('synthesiser produced no tiles');

/* ---- 3. box-filter to every tier ---- */
function reduce(ti, f) {
  const C = C0 / f, n2 = C * C, tx = ti % 16, ty = ti >> 4, out = new Uint8Array(n2 * 9), w = 1 / (f * f);
  const oa = out.subarray(0, n2 * 4), on = out.subarray(n2 * 4, n2 * 8), oh = out.subarray(n2 * 8);
  for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) {
    let r = 0, g = 0, b = 0, a = 0, nx = 0, ny = 0, nz = 0, sp = 0, h = 0;
    for (let j = 0; j < f; j++) for (let i = 0; i < f; i++) {
      const X = tx * cellHi + G0 + x * f + i, Y = ty * cellHi + G0 + y * f + j, p = (Y * N0 + X) * 4, al = hd.alb[p + 3] / 255;
      r += hd.alb[p] * al; g += hd.alb[p + 1] * al; b += hd.alb[p + 2] * al; a += al;
      nx += hd.nrm[p] / 127.5 - 1; ny += hd.nrm[p + 1] / 127.5 - 1; nz += hd.nrm[p + 2] / 127.5 - 1; sp += hd.nrm[p + 3]; h += hd.hgt[Y * N0 + X];
    }
    const k = (y * C + x) * 4;
    if (a > 1e-6) { oa[k] = Math.round(r / a); oa[k + 1] = Math.round(g / a); oa[k + 2] = Math.round(b / a); }
    oa[k + 3] = Math.round(a * w * 255);
    const l = Math.hypot(nx, ny, nz) || 1;
    on[k] = Math.round((nx / l * 0.5 + 0.5) * 255); on[k + 1] = Math.round((ny / l * 0.5 + 0.5) * 255); on[k + 2] = Math.round((nz / l * 0.5 + 0.5) * 255); on[k + 3] = Math.round(sp * w);
    oh[y * C + x] = Math.round(h * w);
  }
  return out;
}

fs.mkdirSync(OUT, {recursive: true});
const manifest = {v: 1, name: NAME, version: VERSION, art, ssaa: SSAA, generator: 'tools/bake_pack.js (game buildHD9 @ ' + cellHi + ' px, box filter)', levels: {}};
const baked = {};
for (const cell of CELLS) {
  const C = (cell * 3) >> 2, f = C0 / C; if (!Number.isInteger(f)) continue;
  t0 = Date.now();
  const parts = [], head = [];
  for (const ti of tiles) { const t = reduce(ti, f); head.push([ti, fnv1a(t)]); parts.push(t); }
  baked[C] = {tiles: new Map(tiles.map((ti, i) => [ti, parts[i]])), C};
  const hjson = Buffer.from(JSON.stringify({v: 1, C, art, tiles: head})), hl = Buffer.alloc(4); hl.writeUInt32LE(hjson.length);
  const raw = Buffer.concat([hl, hjson, ...parts.map(p => Buffer.from(p.buffer, p.byteOffset, p.length))]);
  const z = zlib.deflateSync(raw, {level: 9}), file = `L${C}.mkp`;
  fs.writeFileSync(path.join(OUT, file), z);
  manifest.levels[C] = {file, cell, bytes: z.length, raw: raw.length, tiles: tiles.length, sha256: crypto.createHash('sha256').update(z).digest('hex')};
  console.log(`[bake] ${file}: ${tiles.length} tiles x ${C}^2 -> ${(raw.length / 1048576).toFixed(1)} MB raw, ${(z.length / 1048576).toFixed(2)} MB deflated (${((Date.now() - t0) / 1000).toFixed(1)} s)`);
}
fs.writeFileSync(path.join(OUT, 'pack.json'), JSON.stringify(manifest, null, 1) + '\n');

/* ---- 4. previews (PNG): contact sheet of the 96 px tier + procedural-vs-baked comparison ---- */
const crcT = new Int32Array(256).map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; return c; });
const crc32 = b => { let c = -1; for (let i = 0; i < b.length; i++) c = crcT[(c ^ b[i]) & 255] ^ (c >>> 8); return (c ^ -1) >>> 0; };
function png(w, h, rgba) {
  const rows = Buffer.alloc((w * 4 + 1) * h); for (let y = 0; y < h; y++) { rows[y * (w * 4 + 1)] = 0; Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(rows, y * (w * 4 + 1) + 1); }
  const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]), c = Buffer.alloc(4); c.writeUInt32BE(crc32(td)); return Buffer.concat([l, td, c]); };
  const ih = Buffer.alloc(13); ih.writeUInt32BE(w, 0); ih.writeUInt32BE(h, 4); ih[8] = 8; ih[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ih), chunk('IDAT', zlib.deflateSync(rows, {level: 9})), chunk('IEND', Buffer.alloc(0))]);
}
function sheet(tilesList, size, getTile, cols) {          /* composes tiles (RGBA, size^2) on a dark checker */
  const rowsN = Math.ceil(tilesList.length / cols), W = cols * size, H = rowsN * size, o = new Uint8ClampedArray(W * H * 4);
  tilesList.forEach((t, i) => { const px = getTile(t), ox = (i % cols) * size, oy = Math.floor(i / cols) * size;
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) { const s = (y * size + x) * 4, d = ((oy + y) * W + ox + x) * 4, a = px[s + 3] / 255, bg = ((x >> 3) + (y >> 3)) & 1 ? 44 : 30;
      o[d] = px[s] * a + bg * (1 - a); o[d + 1] = px[s + 1] * a + bg * (1 - a); o[d + 2] = px[s + 2] * a + bg * (1 - a); o[d + 3] = 255; } });
  return {W, H, o};
}
{ const C = 96, B = baked[C];
  if (B) { const s = sheet(tiles, C, ti => B.tiles.get(ti).subarray(0, C * C * 4), 10); fs.writeFileSync(path.join(OUT, 'preview_albedo_96.png'), png(s.W, s.H, s.o)); } }
{ const C = 96, B = baked[C], proc = game.buildHD9(128), cell = 128, G = (cell - C) >> 1, N = cell * 16;
  const want = ['stone', 'dirt', 'grass_top', 'grass_side', 'sand', 'gravel', 'log_side', 'leaves', 'coal_ore', 'diamond_ore', 'cobble', 'snow'], ids = want.map(n => game.TILE_NAMES.indexOf(n)).filter(i => i >= 0 && B && B.tiles.has(i));
  if (B && ids.length) {
    const procTile = ti => { const o = new Uint8ClampedArray(C * C * 4), tx = ti % 16, ty = ti >> 4; for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) for (let c = 0; c < 4; c++) o[(y * C + x) * 4 + c] = proc.alb[((ty * cell + G + y) * N + tx * cell + G + x) * 4 + c]; return o; };
    const a = sheet(ids, C, procTile, ids.length), b = sheet(ids, C, ti => B.tiles.get(ti).subarray(0, C * C * 4), ids.length), o = new Uint8ClampedArray(a.W * (a.H + b.H) * 4); o.set(a.o, 0); o.set(b.o, a.W * a.H * 4);
    fs.writeFileSync(path.join(OUT, 'preview_compare.png'), png(a.W, a.H + b.H, o)); } }
console.log('[bake] done ->', OUT);
