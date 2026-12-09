#!/usr/bin/env node
/* test_pack.js - end-to-end test of the v12 resource-pack path, using the page's OWN loader code (cut out of the template):
 *   1. good pack over real HTTP        -> every tile comes from the pack, mean colour == procedural mean colour (+-8/255)
 *   2. corrupted bundle (1 byte)       -> rejected (SHA-256 / FNV), game keeps procedural materials
 *   3. pack baked for other art        -> manifest ignored
 *   4. unreachable base, then a good one -> falls through to the second base
 *   5. nothing reachable               -> PACK.want() resolves null, never throws */
'use strict';
const fs = require('fs'), path = require('path'), http = require('http');
const ROOT = path.resolve(__dirname, '..'), PACKS = path.join(ROOT, 'mk', 'packs');
const tpl = fs.readFileSync(path.join(ROOT, 'mk', 'web', 'game.template.html'), 'utf8');
const between = (a, b) => tpl.slice(tpl.indexOf(a) + a.length, tpl.indexOf(b));
const TN = tpl.match(/^const TILE_NAMES = \[.*\];$/m)[0];
const ART = between('/*MK12-ART-BEGIN*/', '/*MK12-ART-END*/'), HD = between('/*MK12-HD-BEGIN*/', '/*MK12-HD-END*/');
const PK = tpl.slice(tpl.indexOf('/*MK12-PACK-BEGIN*/'), tpl.indexOf('/*MK12-PACK-END*/'));

function boot(cfg) {   /* a fresh page: window.__MK.pack = cfg, real buildHD9, real PACK */
  globalThis.__MK = {pack: cfg};
  const body = `'use strict';\n${TN}\n${ART}\nlet ATLAS = null;\n` +
    `const img = new Uint8ClampedArray(256 * 256 * 4);\nTILE_NAMES.forEach((name, i) => { const tx = (i % 16) * 16, ty = (i >> 4) * 16, f = PAINT[name]; for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const p = f ? f(x, y) : [255, 0, 255, 255], o = ((ty + y) * 256 + tx + x) * 4; img[o] = p[0]; img[o + 1] = p[1]; img[o + 2] = p[2]; img[o + 3] = p[3]; } });\n` +
    `ATLAS = {getContext: () => ({getImageData: () => ({data: img})})};\n${PK}\n${HD}\nreturn {PACK, buildHD9, TILE_NAMES};`;
  return new Function(body)();
}
const mean = (hd, cell, ti) => { const C = (cell * 3) >> 2, G = (cell - C) >> 1, N = cell * 16, tx = ti % 16, ty = ti >> 4; let r = 0, g = 0, b = 0;
  for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { const o = ((ty * cell + G + y) * N + tx * cell + G + x) * 4; r += hd.alb[o]; g += hd.alb[o + 1]; b += hd.alb[o + 2]; } return [r / C / C, g / C / C, b / C / C]; };

let fails = 0; const ok = (c, m) => { console.log((c ? 'PASS ' : 'FAIL ') + m); if (!c) fails++; };
const server = http.createServer((q, s) => {
  let p = decodeURIComponent(q.url.split('?')[0]), bad = false, other = false;
  if (p.startsWith('/bad')) { bad = true; p = p.slice(4); } if (p.startsWith('/other')) { other = true; p = p.slice(6); }
  const f = path.join(PACKS, p); if (!f.startsWith(PACKS) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { s.writeHead(404); return s.end(); }
  let buf = fs.readFileSync(f);
  if (bad && f.endsWith('.mkp')) { buf = Buffer.from(buf); buf[buf.length >> 1] ^= 0xff; }
  if (other && f.endsWith('pack.json')) { const m = JSON.parse(buf); m.art = (m.art ^ 1) >>> 0; buf = Buffer.from(JSON.stringify(m)); }
  s.writeHead(200, {'Access-Control-Allow-Origin': '*', 'Content-Type': 'application/octet-stream'}); s.end(buf);
});
server.listen(0, '127.0.0.1', async () => {
  const base = 'http://127.0.0.1:' + server.address().port, quiet = console.info; console.info = () => {};
  try {
    { const g = boot({enabled: true, bases: [base]}); const t0 = Date.now(); const proc = g.buildHD9(128); const tProc = Date.now() - t0;
      const L = await g.PACK.want(96); const t1 = Date.now(); const hd = g.buildHD9(128); const tPack = Date.now() - t1;
      ok(!!L && L.tiles.size === 31, 'good pack: 31 tiles verified (' + (L && L.tiles.size) + ')');
      ok(hd.v9 === 0, 'good pack: 0 tiles synthesised, all from the pack (v9=' + hd.v9 + ')');
      let worst = 0; for (const ti of L.tiles.keys()) { const a = mean(proc, 128, ti), b = mean(hd, 128, ti); worst = Math.max(worst, ...a.map((v, i) => Math.abs(v - b[i]))); }
      ok(worst < 8, 'good pack: mean colour matches the procedural tile (worst ' + worst.toFixed(2) + '/255)');
      ok(g.PACK.rev === 1, 'rev bumped once -> Renderer re-initialises the atlas'); console.log('     procedural ' + tProc + ' ms -> pack ' + tPack + ' ms (cell 128, node)');
      const L2 = await g.PACK.want(192); ok(!!L2 && L2.tiles.size === 31, '192 px tier loads too'); const L3 = await g.PACK.want(48); ok(!!L3, '48 px tier loads too'); }
    { const g = boot({enabled: true, bases: [base + '/bad']}); const L = await g.PACK.want(96); ok(L === null, 'corrupted bundle rejected'); ok(g.buildHD9(128).v9 === 31, 'corrupted bundle: game stays on procedural materials'); }
    { const g = boot({enabled: true, bases: [base + '/other']}); const L = await g.PACK.want(96); ok(L === null && g.PACK.log().some(x => /other 16 px art/.test(x)), 'pack for other art ignored'); }
    { const g = boot({enabled: true, bases: ['http://127.0.0.1:1', base]}); const L = await g.PACK.want(96); ok(!!L && g.PACK.S.base === base, 'dead first base -> second base used'); }
    { const g = boot({enabled: true, bases: ['http://127.0.0.1:1']}); const L = await g.PACK.want(96); ok(L === null, 'nothing reachable -> null, no throw'); }
    { const g = boot({enabled: false, bases: [base]}); ok((await g.PACK.want(96)) === null && !g.PACK.enabled, 'disabled -> no network at all'); }
  } catch (e) { console.info = quiet; console.error(e); fails++; }
  console.info = quiet; server.close(); console.log(fails ? fails + ' FAILED' : 'ALL PACK TESTS PASSED'); process.exit(fails ? 1 : 0);
});
