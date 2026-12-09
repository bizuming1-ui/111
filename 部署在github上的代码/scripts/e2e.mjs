// e2e.mjs - runs a Kaggle cell in the REAL Pyodide (same runtime.ts + prelude.py as the browser worker), under Node.
//   npx esbuild src/sim/runtime.ts --bundle --platform=node --format=esm --outfile=/tmp/e2e/runtime.mjs && node scripts/e2e.mjs [cell.py]
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = process.cwd();
const repo = path.join(root, 'src/repo');
const cellPath = process.argv[2] || path.join(root, 'src/examples/kaggle_v15_cell.py');
const files = new Map();
(function walk(d, rel) {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name), r = rel ? rel + '/' + e.name : e.name;
    if (e.isDirectory()) walk(p, r); else files.set(r, new Uint8Array(fs.readFileSync(p)));
  }
})(repo, '');
const { createRuntime, installMirror } = await import(pathToFileURL('/tmp/e2e/runtime.mjs').href);
const { loadPyodide } = await import(pathToFileURL(path.join(root, 'node_modules/pyodide/pyodide.mjs')).href);
installMirror(files, (s) => console.log('  [mirror]', s));
const lines = [];
const post = (type, d) => {
  if (type === 'out') { lines.push(d.text); console.log(d.text); }
  else if (type === 'err') { lines.push(d.text); console.error(d.text); }
  else if (type === 'display') console.log('[display html ' + d.html.length + ' chars]');
  else if (type === 'status') console.log('· ' + d.text);
};
const t0 = Date.now();
const rt = await createRuntime({ loadPyodide, indexURL: path.join(root, 'node_modules/pyodide') + '/', preludeText: fs.readFileSync(path.join(root, 'src/sim/prelude.py'), 'utf8'), post });
console.log('· Pyodide started in ' + (Date.now() - t0) + ' ms');
const code = fs.readFileSync(cellPath, 'utf8');
const res = await rt.run({ code });
console.log('\n== RESULT', res.ok ? 'OK' : 'FAILED', res.ms + ' ms');
if (!res.ok) console.log(res.error.slice(-1500));
const pages = res.files.filter(([p]) => /minekaggle_v\d+\.html$/.test(p));
console.log('files:', res.files.map(([p, n]) => p.split('/').pop() + ' ' + Math.round(n / 1024) + 'KB').join(', '));
const joined = lines.join('\n');
const checks = {
  'cell finished': res.ok,
  'game page written (>1 MB)': pages.some(([, n]) => n > 1_000_000),
  'v13 layer armed': /v13 patched core SHA-256 == /.test(joined),
  'v14 layer applied': /v14 layer: 13 patches applied/.test(joined) || /v14 Helios layer: 13 patches applied/.test(joined),
  'Aurora pack embedded': /pack\s+aurora: 32 tiles/.test(joined),
};
if (/v15/.test(cellPath) || /v15 Helios II loader/.test(joined)) {
  checks['v15 layer applied'] = /v15 layer: 3 patches applied/.test(joined);
  checks['forge skipped cleanly (no native in a tab)'] = /forge15.c\s+\(terrain light atlas\)/.test(joined);
}
if (pages.length) {
  const best = pages.sort((a, b) => b[0].localeCompare(a[0]))[0][0];
  const html = Buffer.from(rt.readFile(best)).toString('utf8');
  checks['page has pack payload'] = html.includes('"v12":{"b64"');
  checks['page has MK14 module + wide-AO shader'] = html.includes('MK14') && (!/v15/.test(cellPath) || html.includes('smoothstep(0.30,0.95,tg.a)'));
}
let bad = 0;
for (const [k, v] of Object.entries(checks)) { console.log((v ? 'PASS ' : 'FAIL ') + k); if (!v) bad++; }
process.exit(bad || !res.ok ? 1 : 0);
