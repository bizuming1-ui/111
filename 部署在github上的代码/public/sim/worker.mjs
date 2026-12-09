// worker.mjs - the browser "Kaggle": a module Web Worker that runs a pasted Kaggle notebook cell inside Pyodide (CPython on WebAssembly).
// Emulated: /kaggle/working | /kaggle/input | /kaggle/temp, Kaggle env vars, IPython.display, `!pip` (micropip), `!` / `%` lines (ignored with a notice),
// '# %%' cells, synchronous HTTP (legal inside a worker) and the MineKaggle repo as a same-origin mirror (http://mk.local/repo/<p> -> /sim/repo/<p>).
// A tab has no subprocess / gcc / rustc / node: the v11 core and the loaders detect sys.platform == 'emscripten' and use their bit-identical JS twins.
import { createRuntime } from './mk-core.mjs';
import { bakeAtlas } from './repo/v15/js/forge15.mjs';

const post = (type, data, transfer) => self.postMessage(Object.assign({ type }, data || {}), transfer || []);
const PY_VER = '314.0.8';
const PY_BASES = [`https://cdn.jsdelivr.net/pyodide/v${PY_VER}/full/`, `https://cdn.jsdelivr.net/npm/pyodide@${PY_VER}/`, `https://unpkg.com/pyodide@${PY_VER}/`];
const PKG_BASE = PY_BASES[0];
const MIRROR_PREFIX = 'http://mk.local/repo/';
const REPO_BASE = new URL('./repo/', import.meta.url).href;
let rt = null, busy = false;

// Python's urllib/XMLHttpRequest of the loaders is synchronous; in a worker that is allowed. The mirror URL is rewritten to the same-origin copy, everything else
// goes to the real network (GitHub / jsDelivr / PyPI ...) exactly as in Kaggle.
const RealXHR = self.XMLHttpRequest;
self.XMLHttpRequest = class MkXHR {
  constructor() { this.status = 0; this.responseText = ''; this.timeout = 0; }
  open(m, url) { this.url = String(url); }
  overrideMimeType() { }
  send() {
    const url = this.url.startsWith(MIRROR_PREFIX) ? REPO_BASE + this.url.slice(MIRROR_PREFIX.length) : this.url;
    const r = new RealXHR();
    r.open('GET', url, false);
    r.overrideMimeType('text/plain; charset=x-user-defined');
    try { if (this.timeout) r.timeout = this.timeout; } catch (e) { /* ignore */ }
    try { r.send(); this.status = r.status; this.responseText = r.responseText; }
    catch (e) { this.status = 0; this.responseText = ''; throw e; }
  }
};

async function loadPy() {
  let last = null;
  for (const base of PY_BASES) {
    try {
      const m = await import(/* webpackIgnore: true */ base + 'pyodide.mjs');
      return { loadPyodide: m.loadPyodide, indexURL: base };
    } catch (e) {
      last = e;
      post('out', { text: '[simulator] Pyodide from ' + base.split('/')[2] + ' failed (' + String((e && e.message) || e).slice(0, 80) + ') -> next CDN' });
    }
  }
  throw new Error('无法从 CDN 加载 Pyodide（网络被拦截？）: ' + String((last && last.message) || last));
}

async function ensureRuntime() {
  if (rt) return rt;
  const prelude = await (await fetch(new URL('./mk-prelude.py', import.meta.url), { cache: 'no-store' })).text();
  if (!prelude.includes('IPython.display')) throw new Error('cannot load mk-prelude.py');
  const { loadPyodide, indexURL } = await loadPy();
  rt = await createRuntime({ loadPyodide, indexURL, preludeText: prelude, post, bakeAtlas, packageBaseUrl: PKG_BASE });
  return rt;
}

async function run(msg) {
  if (busy) return;
  busy = true;
  try {
    const r = await ensureRuntime();
    const res = await r.run({ code: msg.code, mirror: 'http://mk.local/repo', env: msg.env });
    // the finished game page (standalone .html in /kaggle/working) is handed to the page as bytes -> blob URL -> a real, fullscreen-capable iframe
    const ver = p => Number((p.match(/minekaggle_v(\d+)\.html$/) || [0, 0])[1]);
    const pages = res.files.filter(([p]) => /minekaggle_v\d+\.html$/.test(p)).sort((a, b) => ver(b[0]) - ver(a[0]));
    if (pages.length) {
      try { const u8 = r.readFile(pages[0][0]); post('game', { name: pages[0][0].split('/').pop(), data: u8.buffer }, [u8.buffer]); } catch (e) { /* ignore */ }
    }
    post('files', { list: res.files });
    post('done', { ok: res.ok, ms: res.ms, error: res.error });
  } catch (e) {
    post('done', { ok: false, ms: 0, error: String((e && e.message) || e) });
  }
  busy = false;
}

self.onmessage = ev => {
  const m = ev.data;
  if (m.type === 'run') run(m);
  else if (m.type === 'upload') {
    ensureRuntime().then(r => {
      const dir = '/kaggle/input/' + (m.dataset || 'uploads');
      r.py.runPython('import os\nos.makedirs(' + JSON.stringify(dir) + ', exist_ok=True)');
      r.py.FS.writeFile(dir + '/' + m.name, new Uint8Array(m.data));
      post('out', { text: '[simulator] uploaded ' + dir + '/' + m.name + ' (' + m.data.byteLength + ' bytes)' });
    }).catch(e => post('err', { text: 'upload failed: ' + String((e && e.message) || e) }));
  } else if (m.type === 'file') {
    try { const u8 = rt.readFile(m.path); post('filedata', { path: m.path, data: u8.buffer }, [u8.buffer]); } catch (e) { post('err', { text: 'cannot read ' + m.path }); }
  }
};
post('ready');
