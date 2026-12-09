// sim-e2e.mjs - runs a Kaggle cell in the REAL Pyodide of the simulator (same mk-core.mjs + mk-prelude.py as the browser worker), under Node.
//   node tools/sim-e2e.mjs [cell.py] [--no-mirror]
// Browser behaviours reproduced exactly: synchronous XMLHttpRequest, overrideMimeType('x-user-defined') (bytes 0x80-0xFF arrive as U+F780-U+F7FF).
// "http://mk.local/" is served from ./public (this is what `location.origin` is in the browser); every other URL goes to the real Internet via curl.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const pub = path.join(root, 'public');
const args = process.argv.slice(2);
const cellPath = args.find(a => !a.startsWith('--')) || path.join(pub, 'repo/v15/kaggle_cell.py');
const useMirror = !args.includes('--no-mirror');
const MIRROR = 'http://mk.local/repo/';

const hits = [];
globalThis.XMLHttpRequest = class {
  open(m, url) { this.url = url; }
  overrideMimeType() {}
  send() {
    let buf = null, status = 404;
    if (this.url.startsWith('http://mk.local/')) {
      const p = path.join(pub, decodeURIComponent(this.url.slice('http://mk.local/'.length).split('?')[0]));
      if (p.startsWith(pub) && fs.existsSync(p) && fs.statSync(p).isFile()) { buf = fs.readFileSync(p); status = 200; }
    } else {
      try {
        const out = execFileSync('curl', ['-sL', '-m', '40', '-w', '\n%{http_code}', this.url], { maxBuffer: 1 << 28 });
        const nl = out.lastIndexOf(10);
        status = Number(out.subarray(nl + 1).toString()); buf = out.subarray(0, nl);
      } catch (e) { throw new Error('network error ' + String(e.message).slice(0, 60)); }
    }
    hits.push(status + ' ' + this.url.slice(0, 110));
    this.status = status;
    let s = '';
    if (buf) for (const b of buf) s += String.fromCharCode(b >= 0x80 ? 0xF700 + b : b);   // what a browser does for x-user-defined
    this.responseText = s;
  }
};

const { createRuntime } = await import(pathToFileURL(path.join(pub, 'mk-core.mjs')).href);
const { bakeAtlas } = await import(pathToFileURL(path.join(pub, 'repo/v15/js/forge15.mjs')).href);
const { loadPyodide } = await import(pathToFileURL(path.join(pub, 'pyodide/pyodide.mjs')).href);
const lines = [];
const post = (type, d) => {
  if (type === 'out') { lines.push(d.text); console.log(d.text); }
  else if (type === 'err') { lines.push(d.text); console.error(d.text); }
  else if (type === 'display') { console.log('[display html ' + d.html.length + ' chars]'); }
  else if (type === 'status') console.log('· ' + d.text);
};
const prelude = fs.readFileSync(path.join(pub, 'mk-prelude.py'), 'utf8');
const t0 = Date.now();
const rt = await createRuntime({ loadPyodide, indexURL: path.join(pub, 'pyodide') + '/', preludeText: prelude, post, bakeAtlas });
console.log('· Pyodide started in ' + (Date.now() - t0) + ' ms');
const code = fs.readFileSync(cellPath, 'utf8');
const res = await rt.run({ code, mirror: useMirror ? MIRROR : '', env: {} });
console.log('\n== RESULT', res.ok ? 'OK' : 'FAILED', res.ms + ' ms');
if (!res.ok) console.log(res.error.slice(-1500));
const page = res.files.find(([p]) => /minekaggle_v15\.html$/.test(p));
console.log('files:', res.files.map(([p, n]) => p.split('/').pop() + ' ' + Math.round(n / 1024) + 'KB').join(', '));
const joined = lines.join('\n');
const checks = {
  'cell finished': res.ok,
  'game page written (>1 MB)': !!page && page[1] > 1_000_000,
  'v13 layer armed': /v13 patched core SHA-256 == /.test(joined),
  'v15 layer applied': /v15 Meridian layer: 13 Helios patches \+ 1 v15 patches applied/.test(joined),
  'forge skips cleanly in a tab (world is generated in the page)': /forge15\.c\s+\(terrain light atlas\)\s+SKIP/.test(joined),
  'Aurora pack from the mirror': /pack\s+aurora: 32 tiles/.test(joined),
  'running line': /running: v15 Meridian layer over v11 core \+ 9 v13 patches.*Aurora HD pack/.test(joined),
};
if (page) {
  const html = Buffer.from(rt.readFile(page[0])).toString('utf8');
  checks['page has pack payload'] = html.includes('"v12":{"b64"');
  checks['page has MK13 perf module'] = html.includes('MK13') && html.includes('MK14');
  checks['page carries the V14 shader switch'] = /"v14":\{"shader": ?true\}/.test(html);
}
let bad = 0;
for (const [k, v] of Object.entries(checks)) { console.log((v ? 'PASS ' : 'FAIL ') + k); if (!v) bad++; }
console.log('requests:', hits.length, '| first:', hits.slice(0, 4).join(' | '));
process.exit(bad || !res.ok ? 1 : 0);
