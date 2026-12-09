// sim-e2e.mjs - runs a Kaggle cell in the REAL Pyodide with the SAME runtime files as the browser simulator (public/sim/*) and the SAME same-origin mirror
// (public/sim/repo), under Node. Reproduces the worker's synchronous XHR + x-user-defined byte mapping.
//   node tools/sim-e2e.mjs <pyodide-dir> [cell.py] [--out file.html]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const sim = path.join(root, 'public/sim'), repo = path.join(sim, 'repo');
const args = process.argv.slice(2);
const pyDir = path.resolve(args[0]);
const cellPath = args.find((a, i) => i > 0 && !a.startsWith('--') && args[i - 1] !== '--out') || path.join(root, 'public/kaggle/kaggle_cell_v17.py');
const outFile = args.includes('--out') ? args[args.indexOf('--out') + 1] : null;
const PREFIX = 'http://mk.local/repo/';
globalThis.XMLHttpRequest = class {
  open(m, url) { this.url = url; }
  overrideMimeType() {}
  send() {
    if (!this.url.startsWith(PREFIX)) throw new Error('network blocked in this test: ' + this.url.slice(0, 80));
    const p = path.join(repo, decodeURIComponent(this.url.slice(PREFIX.length).split('?')[0]));
    let buf = null, status = 404;
    if (p.startsWith(repo) && fs.existsSync(p) && fs.statSync(p).isFile()) { buf = fs.readFileSync(p); status = 200; }
    this.status = status;
    let s = '';
    if (buf) for (const b of buf) s += String.fromCharCode(b >= 0x80 ? 0xF700 + b : b);
    this.responseText = s;
  }
};
const { createRuntime } = await import(pathToFileURL(path.join(sim, 'mk-core.mjs')).href);
const { bakeAtlas } = await import(pathToFileURL(path.join(repo, 'v15/js/forge15.mjs')).href);
const { loadPyodide } = await import(pathToFileURL(path.join(pyDir, 'pyodide.mjs')).href);
const post = (type, d) => { if (type === 'out' || type === 'err') console.log(d.text); else if (type === 'status') console.log('· ' + d.text); };
const prelude = fs.readFileSync(path.join(sim, 'mk-prelude.py'), 'utf8');
const t0 = Date.now();
const rt = await createRuntime({ loadPyodide, indexURL: pyDir + '/', preludeText: prelude, post, bakeAtlas });
console.log('· Pyodide started in ' + (Date.now() - t0) + ' ms');
const code = fs.readFileSync(cellPath, 'utf8');
const res = await rt.run({ code, mirror: 'http://mk.local/repo', env: { MK16_CONFIG: JSON.stringify({ PROFILE: 'light' }), MK17_CONFIG: JSON.stringify({ V16: { V15: { FORGE_SECONDS: 6 } } }) } });
console.log('\n== RESULT', res.ok ? 'OK' : 'FAILED', res.ms + ' ms');
if (!res.ok) console.log(res.error.slice(-1800));
console.log('files:', res.files.map(([p, n]) => p.split('/').pop() + ' ' + Math.round(n / 1024) + 'KB').join(', '));
const page = res.files.filter(([p]) => /minekaggle_v\d+\.html$/.test(p)).sort()[0];
if (page && outFile) { fs.writeFileSync(outFile, rt.readFile(page[0])); console.log('wrote', outFile); }
process.exit(res.ok ? 0 : 1);
