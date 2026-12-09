// selftest15.mjs - the JavaScript twin of Forge (public/repo/v15/js/forge15.mjs) must write the very same bytes as forge15.c.
//   node scripts/selftest15.mjs <forge15 binary> [cols.bin w pad size passes]
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';
import { bakeAtlas, selftest } from '../public/repo/v15/js/forge15.mjs';
const bin = process.argv[2];
const c = execFileSync(bin, ['selftest']).toString().match(/fnv=([0-9a-f]{8})/)[1];
const j = selftest();
console.log('selftest  C', c, ' JS', j, c === j ? 'PASS' : 'FAIL');
let bad = c === j ? 0 : 1;
if (process.argv[3]) {
  const [cols, w, pad, size, passes] = [process.argv[3], +process.argv[4], +process.argv[5], +process.argv[6], +process.argv[7] || 2];
  const out = '/tmp/selftest15_c.bin';
  execFileSync(bin, ['bake', 'cols=' + cols, 'w=' + w, 'pad=' + pad, 'size=' + size, 'threads=4', 'passes=' + passes, 'minpasses=' + passes, 'seconds=0', 'out=' + out]);
  const t0 = Date.now();
  const r = bakeAtlas({ cols: fs.readFileSync(cols), w, pad, size, minPasses: passes, maxPasses: passes, seconds: 0 });
  const cb = fs.readFileSync(out);
  const same = Buffer.compare(cb, Buffer.from(r.atlas)) === 0;
  console.log('window', size + 'x' + size, 'passes', passes, 'JS', (Date.now() - t0) + ' ms (' + Math.round(r.passMs) + ' ms/pass)', same ? 'BYTE-IDENTICAL to C' : 'MISMATCH');
  if (!same) bad++;
}
process.exit(bad);
