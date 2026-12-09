// extract_art.js - dumps the exact 16x16 RGBA art of every tile of MineKaggle (v8 PAINT functions) to a flat binary
// usage: node extract_art.js <path-to-mc> <out.bin>   -> out.bin = 256-slot table, each slot = 16*16*4 bytes (slot index = tile index), plus out.bin.json = names
const fs = require('fs'), vm = require('vm');
const src = fs.readFileSync(process.argv[2], 'utf8');
const t0 = src.indexOf("GAME_TEMPLATE = r'''") + 20, t1 = src.indexOf("'''", t0), T = src.slice(t0, t1);
const mark = s => { const i = T.indexOf(s); if (i < 0) throw new Error('marker missing: ' + s); return i; };
const a = mark('/* ================= MineKaggle :: blocks, items, recipes ================= */'), b = mark('/* ---- 02_stream.js ---- */');
const c = mark('/* ---- 03_textures.js ---- */'), d = mark('/* ---- 04_world.js ---- */');
const code = '(function(){\n' + T.slice(a, b) + '\n' + T.slice(c, d) + "\nreturn {TILE_NAMES, PAINT};\n})()";
const sb = { console, Math, Set, Map, Uint8Array, Float32Array, Object, Array, document: { createElement: () => ({ getContext: () => ({}) }) }, window: {}, performance: { now: () => 0 } };
const r = vm.runInNewContext(code, sb);
const out = new Uint8ClampedArray(256 * 1024);   // same rounding as canvas ImageData (Uint8ClampedArray) -> identical bytes to what the page sees
r.TILE_NAMES.forEach((name, i) => {
  const f = r.PAINT[name]; if (!f) return;
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const p = f(x, y); const o = i * 1024 + (y * 16 + x) * 4; out[o] = p[0]; out[o + 1] = p[1]; out[o + 2] = p[2]; out[o + 3] = p[3]; }
});
fs.writeFileSync(process.argv[3], Buffer.from(out.buffer));
fs.writeFileSync(process.argv[3] + '.json', JSON.stringify(r.TILE_NAMES));
console.log('tiles', r.TILE_NAMES.length, 'with art', r.TILE_NAMES.filter(n => r.PAINT[n]).length);
