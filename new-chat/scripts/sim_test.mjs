// End-to-end test of the browser simulator, run in node: the REAL public/sim/worker.js + harness.py on the REAL Pyodide,
// executing (1) Jupyter semantics, (2) IPython shim, (3) numpy via CDN (soft), (4) the FULL v12 cell, (5) the lite cell through the http shim.
import fs from 'node:fs'; import path from 'node:path'; import http from 'node:http'; import { createRequire } from 'node:module'; import { execFileSync } from 'node:child_process';
const require = createRequire(import.meta.url), PUB = path.resolve('public');
// static server in a CHILD process: the test shim for sync XHR (curl) blocks this process, so it must not host the files itself
import { spawn } from 'node:child_process';
const PORT = 38000 + Math.floor(Math.random() * 1000), child = spawn('python3', ['-m', 'http.server', String(PORT), '--bind', '127.0.0.1', '--directory', PUB], { stdio: 'ignore' });
const srv = { close: () => child.kill() }; const ORIGIN = 'http://127.0.0.1:' + PORT;
for (let i = 0; i < 50; i++) { try { await fetch(ORIGIN + '/sim/harness.py'); break; } catch (e) { await new Promise(r => setTimeout(r, 100)); } }

const msgs = []; let waiters = [];
globalThis.self = globalThis;
globalThis.postMessage = m => { msgs.push(m); waiters.forEach(w => w()); };
globalThis.importScripts = () => { const m = require(path.join(PUB, 'pyodide', 'pyodide.js')); const real = m.loadPyodide; globalThis.loadPyodide = o => real({ ...o, indexURL: path.join(PUB, 'pyodide') + '/' }); };
(0, eval)(fs.readFileSync(path.join(PUB, 'sim', 'worker.js'), 'utf8'));
globalThis.mk_http = (url, method, hj) => { try { const b = execFileSync('curl', ['-sfL', '-m', '20', url], { maxBuffer: 1 << 28 }); return { status: 200, body: new Uint8Array(b) }; } catch (e) { return { status: e.status === 22 ? 404 : 0, body: new Uint8Array(0) }; } };  // node has no sync XHR

const wait = (pred, ms = 170000) => new Promise((res, rej) => { const t = setTimeout(() => rej(new Error('timeout')), ms); const chk = () => { const i = msgs.findIndex(pred); if (i >= 0) { clearTimeout(t); res(msgs.splice(i, 1)[0]); } }; waiters.push(chk); chk(); });
let id = 0, fails = 0; const ok = (c, m) => { console.log((c ? 'PASS ' : 'FAIL ') + m); if (!c) fails++; };
async function cell(code) { const my = ++id; msgs.length = 0; globalThis.onmessage({ data: { type: 'run', id: my, code } }); const d = await wait(m => (m.type === 'done' || m.type === 'fatal') && m.id === my); const out = msgs.filter(m => m.type === 'stdout' || m.type === 'stderr').map(m => m.text).join(''), outs = msgs.filter(m => m.type === 'out'); return { d, out, outs }; }

globalThis.onmessage({ data: { type: 'init', pyodideBase: ORIGIN + '/pyodide/', harnessUrl: ORIGIN + '/sim/harness.py', env: { MK_EXTRA_BASE: ORIGIN + '/github-repo', MK_AUTO_INSTALL: '0', MK_CONFIG: JSON.stringify({ PACK_BASES: [ORIGIN + '/github-repo/mk/packs'] }) } } });
const rdy = await wait(m => m.type === 'ready' || m.type === 'fatal'); ok(rdy.type === 'ready', 'Pyodide ready (python ' + rdy.python + ')');

let r = await cell('x = 21 * 2\nx'); ok(r.d.result?.ok && /42/.test(r.out), 'last expression echoed like Jupyter');
r = await cell('%matplotlib inline\nfrom IPython.display import display, HTML\ndisplay(HTML("<b>hi</b>"))\nawait __import__("asyncio").sleep(0)\nprint("ok")'); ok(r.d.result?.ok && r.outs.some(o => o.kind === 'html' && o.data === '<b>hi</b>') && /ok/.test(r.out), 'IPython.display + %magic + top-level await');
r = await cell('%%writefile t.txt\nhello kaggle'); r = await cell('open("/kaggle/working/t.txt").read()'); ok(/hello kaggle/.test(r.out), '%%writefile + /kaggle/working');
r = await cell('1/0'); ok(r.d.result && r.d.result.ok === false && /ZeroDivisionError/.test(r.out), 'errors are reported, session survives');
r = await cell('import numpy as np\nint(np.arange(5).sum())'); console.log(r.d.result?.ok ? 'PASS numpy from CDN: ' + r.out.trim().split('\n').pop() : 'INFO numpy unavailable here (' + (r.d.result?.error || r.d.message || '').slice(0, 90) + ') - needs the CDN, not fatal');

const full = fs.readFileSync(path.join(PUB, 'github-repo', 'mc'), 'utf8');
let t0 = Date.now(); r = await cell(full); const html = r.outs.filter(o => o.kind === 'html').map(o => o.data).join('');
console.log(r.out.split('\n').filter(l => /MineKaggle v12|simulator|Pack|JS twin|pipeline|standalone/.test(l)).map(l => '     ' + l.slice(0, 200)).join('\n'));
ok(r.d.result?.ok, 'FULL v12 cell ran inside Pyodide in ' + (Date.now() - t0) + ' ms' + (r.d.result?.ok ? '' : ': ' + r.d.result?.error));
ok(html.includes('MineKaggle v12') && html.includes('<iframe') && html.length > 300000, 'game page produced (' + (html.length / 1024 | 0) + ' KB, "pack" bases: ' + /"pack":\{[^}]*\}/.test(html) + ')');

r = await cell('MK_CONFIG_OVERRIDES = {"SEED": 7, "SHOW": False}\n' + fs.readFileSync(path.join(PUB, 'github-repo', 'kaggle_lite.py'), 'utf8').replace('REPO, REF, ENTRY = "bizuming1-ui/111", "main", "mc"', 'REPO, REF, ENTRY = "x/y", "main", "mc"'));
ok(r.d.result?.ok && /\[lite\] mc \d+ KB sha256 \w+\.\.\./.test(r.out) && /seed 7/.test(r.out), 'LITE cell: downloaded via urllib shim, SHA-256 verified, ran with MK_CONFIG_OVERRIDES (seed 7)');
if (!r.d.result?.ok) console.log(r.out.slice(-1500));
srv.close(); console.log(fails ? fails + ' FAILED' : 'SIMULATOR TESTS PASSED'); process.exit(fails ? 1 : 0);
