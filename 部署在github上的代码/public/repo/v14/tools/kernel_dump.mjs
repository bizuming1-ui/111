// node kernel_dump.mjs H.bin outdir q   -> runs the page's own kernel on the height-field H.bin and dumps tables + output (used by check_kernel.py)
import fs from 'fs'; import { createRequire } from 'module';
const require = createRequire(import.meta.url); const HX = require('../js/helios14.js');
const [,, hf, dir, qs] = process.argv, q = +qs || 3, H = new Uint8Array(fs.readFileSync(hf));
const sun = [-0.62, 0.21, 0.41], T = HX.tables(q, sun), out = new Uint8Array(HX.N * HX.N * 2);
const t0 = Date.now(); HX.kernel(H, T.dirs, T.ND, T.NS, T.DS, T.sun, T.SD, T.NT, T.DT, out, 0, HX.N);
fs.writeFileSync(dir + '/js_out.bin', out); fs.writeFileSync(dir + '/dirs.bin', Buffer.from(T.dirs.buffer)); fs.writeFileSync(dir + '/sun.bin', Buffer.from(T.sun.buffer));
fs.writeFileSync(dir + '/params.json', JSON.stringify({ND: T.ND, NS: T.NS, DS: T.DS, SD: T.SD, NT: T.NT, DT: T.DT, ms: Date.now() - t0, selftest: HX.selftest()}));
