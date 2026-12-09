/// <reference lib="webworker" />
/* The browser "Kaggle": a Web Worker that runs a pasted Kaggle notebook cell with Pyodide (CPython on WebAssembly).
   Emulated: /kaggle/working | /kaggle/input | /kaggle/temp, Kaggle env vars, IPython.display, `!pip install` (micropip), '# %%' cells, auto-loading of
   NumPy / pandas / SciPy / ... from the imports, and synchronous HTTP (served from the bundled repo mirror first, the real network next). */
import { createRuntime, installMirror, type Post } from './runtime';
import preludeText from './prelude.py?raw';

declare function importScripts(...urls: string[]): void;
declare const loadPyodide: (o: Record<string, unknown>) => Promise<never>;

const CDN = 'https://cdn.jsdelivr.net/npm/pyodide@314.0.8/';
const ctx = self as unknown as DedicatedWorkerGlobalScope;
const post: Post = (type, data, transfer) => ctx.postMessage({ type, ...(data || {}) }, transfer || []);

type RT = Awaited<ReturnType<typeof createRuntime>>;
let rt: RT | null = null;
let busy = false;
let mirrorReady = false;
const pending: [string, Uint8Array][] = [];

async function ensureRuntime(): Promise<RT> {
  if (rt) return rt;
  post('status', { text: '正在下载 Pyodide (首次约 10 MB,之后由浏览器缓存)…' });
  try {
    importScripts(CDN + 'pyodide.js');
  } catch (e) {
    throw new Error('无法从 CDN 加载 Pyodide(请检查网络 / 是否屏蔽 cdn.jsdelivr.net): ' + String((e as Error).message || e));
  }
  rt = await createRuntime({ loadPyodide: loadPyodide as never, indexURL: CDN, preludeText, post });
  for (const [n, d] of pending.splice(0)) rt.writeInput(n, d);
  return rt;
}

async function run(code: string, env: Record<string, string>) {
  if (busy) return;
  busy = true;
  try {
    const r = await ensureRuntime();
    const res = await r.run({ code, env });
    // the finished game page (a standalone .html in /kaggle/working) goes to the page as bytes -> blob URL -> a real, fullscreen-capable iframe
    const ver = (p: string) => Number((p.match(/minekaggle_v(\d+)\.html$/) || [0, 0])[1]);
    const pages = res.files.filter(([p]) => /minekaggle_v\d+\.html$/.test(p)).sort((a, b) => ver(b[0]) - ver(a[0]));
    if (pages.length) {
      try {
        const u8 = r.readFile(pages[0][0]);
        post('game', { name: pages[0][0].split('/').pop(), data: u8.buffer }, [u8.buffer]);
      } catch { /* ignore */ }
    }
    post('files', { list: res.files });
    post('done', { ok: res.ok, ms: res.ms, error: res.error });
  } catch (e) {
    post('done', { ok: false, ms: 0, error: String((e as Error).message || e) });
  }
  busy = false;
}

ctx.onmessage = (ev: MessageEvent) => {
  const m = ev.data;
  if (m.type === 'init') {
    const files = new Map<string, Uint8Array>();
    const enc = new TextEncoder();
    for (const [k, v] of Object.entries(m.texts as Record<string, string>)) files.set(k, enc.encode(v));
    for (const [k, v] of Object.entries(m.bins as Record<string, ArrayBuffer>)) files.set(k, new Uint8Array(v));
    installMirror(files);
    mirrorReady = true;
    post('ready', { files: files.size });
  } else if (m.type === 'run') {
    if (!mirrorReady) post('err', { text: '[simulator] mirror not ready' });
    void run(m.code as string, (m.env || {}) as Record<string, string>);
  } else if (m.type === 'upload') {
    const d = new Uint8Array(m.data as ArrayBuffer);
    if (rt) rt.writeInput(m.name as string, d);
    else pending.push([m.name as string, d]);
  } else if (m.type === 'file') {
    try {
      const u8 = (rt as RT).readFile(m.path as string);
      post('filedata', { path: m.path, data: u8.buffer }, [u8.buffer]);
    } catch {
      post('err', { text: 'cannot read ' + m.path });
    }
  }
};
