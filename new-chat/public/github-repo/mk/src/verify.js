// verify.js: node runs the JavaScript twin (gen.js) and prints FNV-1a of probe chunks for the Python side to compare with C / Rust
const G = require('./gen.js');
const [seed, cx0, cz0, decor, probes] = process.argv.slice(2);
const out = probes.split(',').map(s => { const [i, j] = s.split(':').map(Number); return G.fnv1a(G.genChunk(Number(seed) >>> 0, Number(cx0) + i, Number(cz0) + j, decor === '1').blocks); });
console.log(JSON.stringify(out));
