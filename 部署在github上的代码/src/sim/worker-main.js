// worker-main.js - the browser "Kaggle" (module Web Worker built at run time from a Blob, so the whole simulator is ONE html file).
// It is concatenated AFTER forge15.mjs (bakeAtlas) and mk-core.mjs (createRuntime) with their `export` keywords stripped, and after `const PRELUDE = "..."`.
// Pyodide (CPython on WebAssembly) comes from a CDN; the MineKaggle repo (mc, v12..v16) is a VIRTUAL MIRROR held in memory:
// Python's synchronous XMLHttpRequest to http://mk.local/repo/<path> is answered from that map, every other URL goes to the real network.
const post = (type, data, transfer) => self.postMessage(Object.assign({ type }, data || {}), transfer || []);
const PY_BASES = ['https://cdn.jsdelivr.net/pyodide/v314.0.8/full/', 'https://unpkg.com/pyodide@314.0.8/'];
const PKG_BASE = 'https://cdn.jsdelivr.net/pyodide/v314.0.8/full/';
const MIRROR_PREFIX = 'http://mk.local/repo/';
let MIRROR = { files: {}, bin: {} };
const MCACHE = new Map();
let rt = null, busy = false;

function toLatin1(u8) {
  let s = '';
  for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000));
  return s;
}
function mirrorGet(key) {
  if (MCACHE.has(key)) return MCACHE.get(key);
  let s = null;
  if (MIRROR.bin[key]) s = toLatin1(new Uint8Array(MIRROR.bin[key]));
  else if (typeof MIRROR.files[key] === 'string') s = toLatin1(new TextEncoder().encode(MIRROR.files[key]));
  if (s !== null) MCACHE.set(key, s);
  return s;
}
const RealXHR = self.XMLHttpRequest;
self.XMLHttpRequest = class MkXHR {
  constructor() { this.status = 0; this.responseText = ''; this.timeout = 0; }
  open(m, url) { this.url = String(url); }
  overrideMimeType() { }
  send() {
    if (this.url.startsWith(MIRROR_PREFIX)) {
      const s = mirrorGet(decodeURIComponent(this.url.slice(MIRROR_PREFIX.length).split('?')[0]));
      this.status = s === null ? 404 : 200; this.responseText = s === null ? '' : s;
      return;
    }
    const r = new RealXHR();
    r.open('GET', this.url, false);
    r.overrideMimeType('text/plain; charset=x-user-defined');
    try { if (this.timeout) r.timeout = this.timeout; } catch (e) { /* ignore */ }
    r.send();
    this.status = r.status; this.responseText = r.responseText;
  }
};

async function loadPy() {
  let last = null;
  for (const base of PY_BASES) {
    try {
      const m = await import(base + 'pyodide.mjs');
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
  const { loadPyodide, indexURL } = await loadPy();
  rt = await createRuntime({ loadPyodide, indexURL, preludeText: PRELUDE, post, bakeAtlas, packageBaseUrl: PKG_BASE });
  return rt;
}

async function run(msg) {
  if (busy) return;
  busy = true;
  try {
    const r = await ensureRuntime();
    const res = await r.run({ code: msg.code, mirror: 'http://mk.local/repo', env: msg.env });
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
  if (m.type === 'init') { MIRROR = { files: m.files || {}, bin: m.bin || {} }; MCACHE.clear(); post('mirror', { n: Object.keys(MIRROR.files).length + Object.keys(MIRROR.bin).length }); }
  else if (m.type === 'run') run(m);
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
