/* MineKaggle Lab - simulator worker.  Runs CPython (Pyodide / WebAssembly) off the UI thread.
 * Synchronous XHR (legal in workers) backs urllib, so pasted Kaggle code can download from GitHub. */
'use strict';
let py = null, lock = null, base = '/pyodide/';
const loaded = new Set();
const CDN = 'https://cdn.jsdelivr.net/pyodide/v0.26.4/full/';
const post = (type, o) => self.postMessage(Object.assign({type}, o || {}));

self.mk_emit = (kind, data) => post('out', {kind, data: String(data)});
self.mk_http = (url, method, headersJson, body) => {
  try {
    const x = new XMLHttpRequest(); x.open(method || 'GET', url, false); x.responseType = 'arraybuffer';
    try { const h = JSON.parse(headersJson || '{}'); for (const k of Object.keys(h)) { if (/^accept$/i.test(k)) x.setRequestHeader(k, h[k]); } } catch (e) {}
    x.send(body || null);
    return {status: x.status, body: new Uint8Array(x.response || new ArrayBuffer(0))};
  } catch (e) { return {status: 0, body: new Uint8Array(0)}; }
};
self.mk_need = async (namesJson, byPackageName) => {
  const names = JSON.parse(namesJson);
  if (!lock) lock = await (await fetch(base + 'pyodide-lock.json')).json();
  const imap = {};
  for (const [k, p] of Object.entries(lock.packages)) { imap[k.toLowerCase()] = k; for (const i of (p.imports || [])) imap[i] = k; }
  const missing = [], want = new Set(), stack = [];
  for (const n of names) { const k = imap[n] || imap[String(n).toLowerCase().replace(/_/g, '-')]; if (k) stack.push(k); else missing.push(n); }
  while (stack.length) { const k = stack.pop(); if (want.has(k)) continue; want.add(k); for (const d of (lock.packages[k].depends || [])) stack.push(d); }
  const todo = [...want].filter(k => !loaded.has(k));
  if (todo.length) {
    post('status', {msg: 'loading Python packages: ' + todo.filter(k => !lock.packages[k].shared_library).join(', ')});
    await py.loadPackage(todo.map(k => CDN + lock.packages[k].file_name), {messageCallback: m => post('status', {msg: m}), errorCallback: m => post('stderr', {text: m + '\n'})});
    todo.forEach(k => loaded.add(k));
  }
  return missing;
};

async function init(m) {
  base = m.pyodideBase;
  post('status', {msg: 'loading the Python runtime (WebAssembly) ...'});
  importScripts(base + 'pyodide.js');
  py = await loadPyodide({indexURL: base});
  py.setStdout({batched: s => post('stdout', {text: s + '\n'})});
  py.setStderr({batched: s => post('stderr', {text: s + '\n'})});
  const h = await (await fetch(m.harnessUrl)).text();
  py.runPython(h);
  py.globals.get('mk_set_env')(JSON.stringify(m.env || {}));
  post('ready', {python: py.runPython('import sys; sys.version.split()[0]'), pyodide: py.version});
}
async function run(m) {
  const r = await py.globals.get('mk_run')(m.code);
  post('done', {id: m.id, result: JSON.parse(r)});
}
self.onmessage = async e => {
  const m = e.data;
  try {
    if (m.type === 'init') await init(m);
    else if (m.type === 'run') await run(m);
    else if (m.type === 'putfile') {   /* dataset upload -> /kaggle/input/<name> */
      const p = '/kaggle/input/' + String(m.name).replace(/^\/+/, ''), d = p.slice(0, p.lastIndexOf('/'));
      py.FS.mkdirTree(d); py.FS.writeFile(p, new Uint8Array(m.data)); post('status', {msg: 'uploaded ' + p + ' (' + m.data.byteLength + ' bytes)'});
    }
  }
  catch (err) { post('fatal', {id: m.id, message: String((err && err.stack) || err)}); }
};
