'use strict';
/* harness.js - loads the page's own World / Renderer / generator out of the core `mc` into Node (no browser needed).
   usage: const H = require('./harness.js')('mc', ['v13/js/perf13.js']);  ->  {World, Renderer, MeshBuf, MKGEN, MK13, B} */
const fs = require('fs'), vm = require('vm');
module.exports = function load(corePath, extraFiles) {
  const src = fs.readFileSync(corePath, 'utf8');
  const a = src.indexOf("GAME_TEMPLATE = r'''") + "GAME_TEMPLATE = r'''".length, T = src.slice(a, src.indexOf("'''", a));
  const seg = (s, e) => T.slice(T.indexOf(s), T.indexOf(e));
  const gen = /<script id="mk-gen-src" type="text\/plain">([\s\S]*?)<\/script>/.exec(T)[1];
  const blocks = seg('/* ================= MineKaggle :: blocks, items, recipes ================= */', '/* ---- 02_stream.js ---- */');
  const world = seg('/* ---- 04_world.js ---- */', '/* ---- 05_render.js ---- */');
  const rpre = seg('/* ---- 05_render.js ---- */', '/* ---- v3: HD atlas synthesis').replace(/'use strict';/, '');
  const rend = T.slice(T.indexOf('class Renderer {'), T.indexOf('/* ---- v10 "Cinema"'));
  const module_ = {exports: {}};
  (new Function('module', 'self', gen + '\n;return module.exports;'))(module_, undefined);
  global.__MKGEN = module_.exports; global.self = global;
  const extra = (extraFiles || []).map(f => fs.readFileSync(f, 'utf8')).join('\n');
  const code = '(function(){ const window={__MK:{}}; const MKGEN=global.__MKGEN;\n' + blocks + '\nconst chunkKey = (cx, cz) => (cx + 33554432) * 67108864 + (cz + 33554432);\n' + world + '\n' + rpre + '\n' + rend + '\n' + extra +
    '\nreturn {World, Renderer, MeshBuf, MKGEN, B, tables: () => ({OPAQUE, LBLOCK, EMIT}), MK13: (typeof MK13 !== "undefined") ? MK13 : null};})()';
  const log = console.log; console.log = (...x) => { if (!/^\[recipes\]/.test(String(x[0]))) log(...x); };
  try { return vm.runInThisContext(code, {filename: 'game-core.js'}); } finally { console.log = log; }
};
