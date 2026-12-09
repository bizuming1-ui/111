'use strict';
/* selftest13.js - release gate for the v13 kernels.  node v13/tools/selftest13.js mc [--fixture v13/native/light_fixture.bin]
   1. in-page proof (the same MK13.proof the game runs at boot)   2. randomized stress: old == new (light + every vertex byte), 4 seeds, 400 edits each
   3. fluid burst: old == merged, blocks + light     4. micro-benchmarks     5. optional: dump the fixture the C audit (lightcheck.c) solves */
const fs = require('fs'), path = require('path');
const core = process.argv[2] || 'mc', fxArg = process.argv.indexOf('--fixture');
const H = require('./harness.js')(core, [path.join(__dirname, '..', 'js', 'perf13.js')]);
const {World, Renderer, MeshBuf, MKGEN, MK13, B} = H;
const origRelight = World.prototype.relight, origUpdate = World.prototype.update, origMesh = Renderer.prototype.meshChunk;
const fnv = (a, n) => { n = n === undefined ? a.length : n; let h = 0x811c9dc5; for (let i = 0; i < n; i++) { h ^= a[i]; h = Math.imul(h, 16777619) >>> 0; } return h >>> 0; };
const hex = v => ('00000000' + v.toString(16)).slice(-8);
let bad = 0; const fail = m => { bad++; console.log('FAIL ' + m); };
MK13.initTables();
const gen = (cx, cz) => MKGEN.genChunk(20240607, cx, cz, true);
const pr = MK13.proof(gen, 3); console.log('proof', JSON.stringify(pr)); if (!(pr.light && pr.mesh && pr.flow)) fail('in-page proof');
let tot = 0;
for (const seed of [1, 777, 20240607, 424242]) {
  const mk = rl => {
    const W = new World(3, 64); W.relight = rl; W.record = false;
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { const d = MKGEN.genChunk(seed, i - 1, j + 2, true); W.installChunk(i, j, {blocks: d.blocks, biomes: d.biomes}); }
    let s = seed; const rnd = () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
    const ids = [0, 0, 0, 1, 2, 3, 4, 5, 7, 8, 9, 12, 13, 17, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51];
    for (let n = 0; n < 400; n++) W.set(Math.floor(rnd() * 48), Math.floor(rnd() * 64), Math.floor(rnd() * 48), ids[Math.floor(rnd() * ids.length)] % 64, Math.floor(rnd() * 4));
    return W;
  };
  const A = mk(origRelight), N = mk(MK13.relight13);
  if (fnv(A.sky) !== fnv(N.sky) || fnv(A.blk) !== fnv(N.blk)) fail('light seed ' + seed);
  const ra = Object.create(Renderer.prototype), rb = Object.create(Renderer.prototype);
  ra.w = A; rb.w = N; for (const r of [ra, rb]) { r.mb = new MeshBuf(); r.mw = new MeshBuf(); }
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) {
    const X = origMesh.call(ra, i, j), Y = MK13.meshChunk13.call(rb, i, j); tot += X.on + X.wn;
    if (X.on !== Y.on || X.wn !== Y.wn || fnv(new Uint8Array(X.o.buffer), X.on * 24) !== fnv(new Uint8Array(Y.o.buffer), Y.on * 24) || fnv(new Uint8Array(X.wt.buffer), X.wn * 24) !== fnv(new Uint8Array(Y.wt.buffer), Y.wn * 24)) fail('mesh seed ' + seed + ' chunk ' + i + ',' + j);
  }
}
console.log('stress: 4 seeds x 400 random edits, ' + tot + ' vertices compared byte for byte');
{ /* fluid */
  const CC = 4, mkw = co => { const W = new World(CC, 64); W.record = false; for (let i = 0; i < CC; i++) for (let j = 0; j < CC; j++) { const d = MKGEN.genChunk(20240607, i + 5, j - 3, true); W.installChunk(i, j, {blocks: d.blocks, biomes: d.biomes}); } if (co) { W.relight = co.relight; W.update = co.update; } return W; };
  const res = [];
  for (const co of [null, MK13.makeCoalesced(origUpdate, MK13.relight13)]) {
    const W = mkw(co), top = W.hmap[32 * W.nz + 32]; for (let k = 0; k < 4; k++) for (let a = 0; a < 6; a++) World.prototype.set.call(W, 28 + a, top + 3, 28 + k, B.WATER, 0);
    let worst = 0, t = process.hrtime.bigint(); for (let i = 0; i < 60; i++) { const t1 = process.hrtime.bigint(); (co ? co.update : origUpdate).call(W, 0.1); worst = Math.max(worst, Number(process.hrtime.bigint() - t1) / 1e6); }
    res.push({b: fnv(W.blocks), s: fnv(W.sky), l: fnv(W.blk), worst, total: Number(process.hrtime.bigint() - t) / 1e6});
  }
  if (res[0].b !== res[1].b || res[0].s !== res[1].s || res[0].l !== res[1].l) fail('fluid burst'); 
  console.log('fluid: worst tick v11 %s ms -> v13 %s ms | total %s -> %s ms | identical %s', res[0].worst.toFixed(1), res[1].worst.toFixed(1), res[0].total.toFixed(0), res[1].total.toFixed(0), res[0].b === res[1].b && res[0].s === res[1].s);
}
{ /* benchmarks */
  const CC = 10, chunks = []; for (let i = 0; i < CC; i++) for (let j = 0; j < CC; j++) chunks.push([i, j, MKGEN.genChunk(20240607, i, j, true)]);
  const inst = rl => { const W = new World(CC, 64); W.relight = rl; const t = process.hrtime.bigint(); for (const [i, j, d] of chunks) W.installChunk(i, j, {blocks: d.blocks, biomes: d.biomes}); return [W, Number(process.hrtime.bigint() - t) / 1e6 / chunks.length]; };
  inst(origRelight); inst(MK13.relight13); const [W0, a] = inst(origRelight), [W1, b] = inst(MK13.relight13);
  if (fnv(W0.sky) !== fnv(W1.sky) || fnv(W0.blk) !== fnv(W1.blk)) fail('bench light');
  console.log('installChunk: v11 %s ms -> v13 %s ms per chunk (light fnv %s / %s)', a.toFixed(2), b.toFixed(2), hex(fnv(W0.sky)), hex(fnv(W0.blk)));
  const R = Object.create(Renderer.prototype); R.w = W1; R.mb = new MeshBuf(); R.mw = new MeshBuf();
  const tm = fn => { let best = 1e9; for (let rep = 0; rep < 4; rep++) { const t = process.hrtime.bigint(); let m = 0; for (let i = 1; i < CC - 1; i++) for (let j = 1; j < CC - 1; j++) { fn.call(R, i, j); m++; } best = Math.min(best, Number(process.hrtime.bigint() - t) / 1e6 / m); } return best; };
  console.log('meshChunk:    v11 %s ms -> v13 %s ms per chunk', tm(origMesh).toFixed(2), tm(MK13.meshChunk13).toFixed(2));
}
if (fxArg > 0) { /* fixture for lightcheck.c: window 3x3 chunks, torches + lava, solved from scratch by the JS kernel */
  const out = process.argv[fxArg + 1], W = new World(3, 64); W.record = false;
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { const d = MKGEN.genChunk(20240607, i + 2, j - 1, true); W.installChunk(i, j, {blocks: d.blocks, biomes: d.biomes}); }
  for (let k = 0; k < 14; k++) { const x = 5 + k * 3, z = 6 + k * 3 % 40, y = W.hmap[x * W.nz + z] + 1; W.set(x, y, z, k % 3 === 0 ? B.LAVA : B.TORCH, 0); }
  for (let y = 60; y > 14; y--) W.set(24, y, 24, 0, 0);
  W.relight = MK13.relight13; W.fullRelight(); const sky = fnv(W.sky), blk = fnv(W.blk);
  W.relight = origRelight; W.fullRelight(); if (sky !== fnv(W.sky) || blk !== fnv(W.blk)) fail('fixture: v11 vs v13 full relight');
  const tab = n => { const t = new Uint8Array(256); for (let i = 0; i < 256; i++) t[i] = n[i]; return t; };
  const g = global.__MKTABLES; const head = Buffer.alloc(16); head.write('MKL1', 0, 'latin1'); head.writeInt32LE(W.nx, 4); head.writeInt32LE(W.ny, 8); head.writeInt32LE(W.nz, 12);
  const T = H.tables();
  fs.writeFileSync(out, Buffer.concat([head, Buffer.from(tab(T.OPAQUE)), Buffer.from(tab(T.LBLOCK)), Buffer.from(tab(T.EMIT)), Buffer.from(W.blocks.buffer, 0, W.blocks.length)]));
  console.log('FIXTURE sky=' + hex(sky) + ' blk=' + hex(blk)); void g;
}
console.log(bad ? 'SELFTEST FAILED (' + bad + ')' : 'SELFTEST OK');
process.exit(bad ? 1 : 0);
