// sim-e2e.mjs - runs a Kaggle cell in the REAL Pyodide with the SAME runtime files as the browser simulator (src/sim/mk-core.mjs + mk-prelude.py + forge15.mjs)
// and the SAME virtual mirror (src/repo), under Node.  Browser behaviours reproduced exactly: synchronous XMLHttpRequest and the x-user-defined byte mapping.
//   node tools/sim-e2e.mjs <pyodide-dir> [cell.py] [--net]      (--net: unknown URLs go to the real Internet via curl; default: they fail like a blocked CDN)
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const repo = path.join(root, 'src/repo');
const args = process.argv.slice(2);
const pyDir = path.resolve(args[0]);
const cellPath = args.find((a, i) => i > 0 && !a.startsWith('--')) || path.join(repo, 'v16/kaggle_cell.py');
const useNet = args.includes('--net');
const PREFIX = 'http://mk.local/repo/';

const hits = [];
globalThis.XMLHttpRequest = class {
  open(m, url) { this.url = url; }
  overrideMimeType() {}
  send() {
    let buf = null, status = 404;
    if (this.url.startsWith(PREFIX)) {
      const p = path.join(repo, decodeURIComponent(this.url.slice(PREFIX.length).split('?')[0]));
      if (p.startsWith(repo) && fs.existsSync(p) && fs.statSync(p).isFile()) { buf = fs.readFileSync(p); status = 200; }
    } else if (useNet) {
      try {
        const out = execFileSync('curl', ['-sL', '-m', '40', '-w', '\n%{http_code}', this.url], { maxBuffer: 1 << 28 });
        const nl = out.lastIndexOf(10);
        status = Number(out.subarray(nl + 1).toString()); buf = out.subarray(0, nl);
      } catch (e) { throw new Error('network error'); }
    } else throw new Error('network blocked in this test: ' + this.url.slice(0, 80));
    hits.push(status + ' ' + this.url.slice(0, 100));
    this.status = status;
    let s = '';
    if (buf) for (const b of buf) s += String.fromCharCode(b >= 0x80 ? 0xF700 + b : b);   // what a browser does for x-user-defined
    this.responseText = s;
  }
};

const { createRuntime } = await import(pathToFileURL(path.join(root, 'src/sim/mk-core.mjs')).href);
const { bakeAtlas } = await import(pathToFileURL(path.join(repo, 'v15/js/forge15.mjs')).href);
const { loadPyodide } = await import(pathToFileURL(path.join(pyDir, 'pyodide.mjs')).href);
const lines = [];
const post = (type, d) => {
  if (type === 'out' || type === 'err') { lines.push(d.text); console.log(d.text); }
  else if (type === 'display') console.log('[display html ' + d.html.length + ' chars]');
  else if (type === 'status') console.log('· ' + d.text);
};
const prelude = fs.readFileSync(path.join(root, 'src/sim/mk-prelude.py'), 'utf8');
const t0 = Date.now();
const rt = await createRuntime({ loadPyodide, indexURL: pyDir + '/', preludeText: prelude, post, bakeAtlas });
console.log('· Pyodide started in ' + (Date.now() - t0) + ' ms');
const code = fs.readFileSync(cellPath, 'utf8');
const res = await rt.run({ code, mirror: 'http://mk.local/repo', env: { MK16_CONFIG: JSON.stringify({ PROFILE: 'max', GAME: { magnet: 7.5 } }) } });
console.log('\n== RESULT', res.ok ? 'OK' : 'FAILED', res.ms + ' ms');
if (!res.ok) console.log(res.error.slice(-1800));
const page = res.files.find(([p]) => /minekaggle_v15\.html$/.test(p));
console.log('files:', res.files.map(([p, n]) => p.split('/').pop() + ' ' + Math.round(n / 1024) + 'KB').join(', '));
const joined = lines.join('\n');
const checks = {
  'cell finished': res.ok,
  'game page written (>1 MB)': !!page && page[1] > 1_000_000,
  'v13 layer armed': /v13 patched core SHA-256 == /.test(joined),
  'v15 layer applied': /v15 Meridian layer: 13 Helios patches \+ 1 v15 patches applied/.test(joined),
  'v16 layer applied (9 patches)': /v16 Vanguard layer: 9 patches applied/.test(joined),
  'Aurora HD pack from the mirror': /pack\s+aurora: 32 tiles/.test(joined),
  'engine skipped cleanly in a tab': /engine: not available inside a browser tab/.test(joined),
  'Forge skips cleanly in a tab (world is generated in the page)': /forge15\.c\s+\(terrain light atlas\)\s+SKIP/.test(joined),
  'numpy not preloaded needlessly': !/Loading numpy/.test(joined),
};
if (page) {
  const html = Buffer.from(rt.readFile(page[0])).toString('utf8');
  checks['page has MK16 module'] = html.includes('const MK16 = (() =>') && html.includes('MK16.pickup(this, dt)');
  checks['page has hold-Q + Ctrl+Q hook'] = html.includes("c === 'KeyQ' && e.ctrlKey && MK16.on");
  checks['page has MK16 config injected'] = /"magnet": 7\.5/.test(html) || /\{"magnet": 7\.5\}/.test(html);
  checks['page has v14 shader switch'] = /"v14":\{"shader": ?true\}/.test(html);
  checks['page has pack payload'] = html.includes('"v12":{"b64"');
  fs.writeFileSync('/tmp/sim_page.html', html);
}
let bad = 0;
for (const [k, v] of Object.entries(checks)) { console.log((v ? 'PASS ' : 'FAIL ') + k); if (!v) bad++; }
console.log('requests:', hits.length, '| first:', hits.slice(0, 3).join(' | '));
process.exit(bad || !res.ok ? 1 : 0);
