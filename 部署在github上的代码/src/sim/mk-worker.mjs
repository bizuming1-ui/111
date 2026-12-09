// mk-worker.mjs - the browser "Kaggle": a module Web Worker that runs a pasted Kaggle notebook cell with Pyodide (CPython on WebAssembly).
// Emulated: /kaggle/working | /kaggle/input | /kaggle/temp, Kaggle env vars, IPython.display, `!` / `%` lines (ignored with a notice), '# %%' cells and
// synchronous HTTP (XMLHttpRequest is legal inside a worker) which the MineKaggle loader uses to stream the repo (same-origin mirror /repo first, GitHub / jsDelivr next).
// No subprocess / gcc / rustc / node inside a tab: the v11 core and the loader detect sys.platform == 'emscripten' and use their bit-identical JS twins.
import { loadPyodide } from './pyodide/pyodide.mjs';
import { createRuntime } from './mk-core.mjs';
import { bakeAtlas } from './repo/v15/js/forge15.mjs';

const post = (type, data, transfer) => self.postMessage(Object.assign({ type }, data || {}), transfer || []);
let rt = null;
let busy = false;

async function ensureRuntime() {
  if (rt) return rt;
  const base = new URL('./', import.meta.url).href;
  const prelude = await (await fetch(base + 'mk-prelude.py', { cache: 'no-store' })).text();
  if (!prelude.includes('IPython.display')) throw new Error('cannot load mk-prelude.py (HTTP error?)');
  // the self-hosted Pyodide must be complete; otherwise the very same npm release comes from jsDelivr
  let indexURL = base + 'pyodide/';
  try {
    const h = await fetch(indexURL + 'pyodide.asm.wasm', { method: 'HEAD' });
    const z = await fetch(indexURL + 'python_stdlib.zip', { method: 'HEAD' });
    if (!h.ok || !z.ok) throw new Error('missing');
  } catch (e) {
    indexURL = 'https://cdn.jsdelivr.net/npm/pyodide@314.0.8/';
    post('out', { text: '[simulator] local Pyodide files incomplete -> using ' + indexURL });
  }
  rt = await createRuntime({ loadPyodide, indexURL, preludeText: prelude, post, bakeAtlas });
  return rt;
}

async function run(msg) {
  if (busy) return;
  busy = true;
  try {
    const r = await ensureRuntime();
    const res = await r.run({ code: msg.code, mirror: msg.mirror, env: msg.env });
    // the finished game page (a standalone .html in /kaggle/working) goes to the page as bytes -> blob URL -> a real, fullscreen-capable iframe
    const ver = p => Number((p.match(/minekaggle_v(\d+)\.html$/) || [0, 0])[1]);
    const pages = res.files.filter(([p]) => /minekaggle_v\d+\.html$/.test(p)).sort((a, b) => ver(b[0]) - ver(a[0]));
    if (pages.length) {
      try {
        const u8 = r.readFile(pages[0][0]);
        post('game', { name: pages[0][0].split('/').pop(), data: u8.buffer }, [u8.buffer]);
      } catch (e) { /* ignore */ }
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
    // a file dropped into the page becomes part of /kaggle/input/<dataset>/ (a Kaggle "dataset" for the pasted code)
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
