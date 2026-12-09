// sim-worker.mjs - the browser "Kaggle": a module Web Worker that runs a pasted notebook cell with Pyodide (CPython on WebAssembly).
// Synchronous XMLHttpRequest is legal inside a worker, which is how the cell's loader streams the repo (same code path as the real loader).
// No subprocess / sockets / gcc here: the v11 core, the v13 loader and v14 detect sys.platform == "emscripten" and use their bit-identical JS twins.
import { loadPyodide } from 'https://cdn.jsdelivr.net/pyodide/v0.27.7/full/pyodide.mjs';

const INDEX = 'https://cdn.jsdelivr.net/pyodide/v0.27.7/full/';
const post = (type, data, transfer) => self.postMessage(Object.assign({ type }, data || {}), transfer || []);
let py = null, busy = false;

async function ensure() {
  if (py) return py;
  post('status', { text: '正在下载 Pyodide (WebAssembly 上的 Python, 约 10 MB, 仅首次) …' });
  py = await loadPyodide({ indexURL: INDEX });
  py.setStdout({ batched: s => post('out', { text: s }) });
  py.setStderr({ batched: s => post('out', { text: s, err: true }) });
  const pre = await (await fetch(new URL('./sim-prelude.py', import.meta.url), { cache: 'no-store' })).text();
  py.runPython(pre);
  post('status', { text: 'Pyodide 就绪: Python ' + py.runPython('import sys; sys.version.split()[0]') });
  return py;
}

async function run(msg) {
  if (busy) return;
  busy = true;
  const t0 = performance.now();
  try {
    const p = await ensure();
    p.globals.set('__mk_env', p.toPy(Object.assign({ MK13_MIRROR: msg.mirror, MK12_MIRROR: msg.mirror }, msg.env || {})));
    p.runPython('import os\nos.environ.update({k: str(v) for k, v in dict(__mk_env).items()})');
    // Jupyter-only lines: "!pip ..." / "%magic" cannot run in a browser
    const skipped = [];
    const code = String(msg.code).split('\n').map(l => { if (/^\s*[!%]/.test(l) && !/^\s*%%\s*$/.test(l)) { skipped.push(l.trim()); return '# (simulator skipped) ' + l; } return l; }).join('\n');
    if (skipped.length) post('out', { text: '[simulator] skipped Jupyter-only lines: ' + skipped.slice(0, 5).join(' | ') });
    post('status', { text: '运行中 …' });
    let ok = true, error = '';
    try { await p.runPythonAsync(code, { globals: p.toPy({ __name__: '__main__' }) }); }
    catch (e) { ok = false; error = String((e && e.message) || e); }
    const displays = JSON.parse(p.runPython('_take_displays()'));
    for (const h of displays) post('display', { html: h });
    post('files', { list: JSON.parse(p.runPython('_list_files()')) });
    post('done', { ok, ms: Math.round(performance.now() - t0), error });
  } catch (e) {
    post('done', { ok: false, ms: Math.round(performance.now() - t0), error: String((e && e.message) || e) });
  }
  busy = false;
}

self.onmessage = ev => {
  const m = ev.data;
  if (m.type === 'run') run(m);
  else if (m.type === 'file') {
    try { const u8 = py.FS.readFile(m.path); const b = u8.slice().buffer; post('filedata', { path: m.path, data: b }, [b]); }
    catch (e) { post('out', { text: 'cannot read ' + m.path, err: true }); }
  }
};
post('ready');
