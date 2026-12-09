/* The runtime of the browser "Kaggle": CPython on WebAssembly (Pyodide). Pure logic, no DOM: shared by the Web Worker (browser)
   and the Node end-to-end test, so what is tested is exactly what runs in the tab. */

export type Post = (type: string, data?: Record<string, unknown>, transfer?: Transferable[]) => void;

export const MIRROR = 'http://mk.local/';

/** '# %%' (and '#%%') separate notebook cells; the text before the first marker is a cell too */
export function splitCells(code: string): string[] {
  const parts = code.replace(/\r\n?/g, '\n').split(/^[ \t]*#[ \t]*%%.*$/m);
  const cells = parts.filter((c) => c.trim().length);
  return cells.length ? cells : [code];
}

/** `!pip install x` becomes a micropip request; every other `!cmd` / `%magic` line becomes `pass  # ...` (indentation kept, blocks stay valid).
    Lines inside triple-quoted strings are never touched. */
export function cleanMagics(src: string, say: (t: string) => void, pips: string[]): string {
  const out: string[] = [];
  let inStr: string | null = null;
  for (const ln of src.split('\n')) {
    if (!inStr && /^\s*[!%]/.test(ln)) {
      const t = ln.trim();
      const m = t.match(/^[!%]\s*pip3?\s+install\s+(.*)$/i);
      if (m) {
        const pk = m[1].split(/\s+/).filter((x) => x && !x.startsWith('-'));
        pips.push(...pk);
        say('[simulator] ' + t.slice(0, 90) + '  ->  micropip');
      } else say('[simulator] ignored notebook command: ' + t.slice(0, 90));
      out.push((ln.match(/^\s*/) as RegExpMatchArray)[0] + 'pass  # ' + t);
      continue;
    }
    out.push(ln);
    const q = ln.match(/'''|"""/g);
    if (q) for (const m of q) inStr = inStr === m ? null : inStr || m;
  }
  return out.join('\n');
}

/** bytes -> the string a browser returns for overrideMimeType('text/plain; charset=x-user-defined'): 0x80-0xFF arrive as U+F780-U+F7FF */
export function toUserDefined(b: Uint8Array): string {
  const parts: string[] = [];
  const CH = 8192;
  for (let i = 0; i < b.length; i += CH) {
    const sl = b.subarray(i, i + CH);
    const a = new Array<number>(sl.length);
    for (let k = 0; k < sl.length; k++) a[k] = sl[k] >= 0x80 ? 0xf700 + sl[k] : sl[k];
    parts.push(String.fromCharCode.apply(null, a));
  }
  return parts.join('');
}

/** synchronous XMLHttpRequest is legal inside a worker, and it is what the MineKaggle loader uses. This shim serves
    http://mk.local/<path> from memory (the repo files bundled with this page) and hands everything else to the real XHR. */
export function installMirror(files: Map<string, Uint8Array>, log?: (s: string) => void): void {
  const g = globalThis as unknown as { XMLHttpRequest: unknown };
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const Real = g.XMLHttpRequest as (new () => any) | undefined;
  const cache = new Map<string, string>();
  class MirrorXHR {
    url = '';
    status = 0;
    responseText = '';
    timeout = 0;
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    private real: any = null;
    open(m: string, u: string, async?: boolean) {
      this.url = u;
      if (!u.startsWith(MIRROR)) {
        if (!Real) throw new Error('no network XMLHttpRequest in this runtime');
        this.real = new Real();
        this.real.open(m, u, async === undefined ? true : async);
      }
    }
    overrideMimeType(t: string) {
      if (this.real) this.real.overrideMimeType(t);
    }
    send(body?: unknown) {
      if (this.real) {
        try { if (this.timeout) this.real.timeout = this.timeout; } catch { /* a window's sync XHR cannot take a timeout */ }
        this.real.send(body);
        this.status = this.real.status;
        this.responseText = this.real.responseText;
        return;
      }
      const path = decodeURIComponent(this.url.slice(MIRROR.length).split('?')[0]);
      const b = files.get(path);
      if (!b) { this.status = 404; this.responseText = ''; log?.('mirror 404 ' + path); return; }
      let s = cache.get(path);
      if (s === undefined) { s = toUserDefined(b); cache.set(path, s); }
      this.status = 200;
      this.responseText = s;
    }
  }
  g.XMLHttpRequest = MirrorXHR;
}

/* eslint-disable @typescript-eslint/no-explicit-any */
interface PyodideLike {
  runPython(code: string, opts?: unknown): unknown;
  runPythonAsync(code: string, opts?: unknown): Promise<unknown>;
  loadPackage(names: string | string[], opts?: unknown): Promise<unknown>;
  loadPackagesFromImports(code: string, opts?: unknown): Promise<unknown>;
  globals: { get(n: string): any };
  FS: any;
  pyimport(n: string): any;
}
/* eslint-enable @typescript-eslint/no-explicit-any */

export interface RunResult {
  ok: boolean;
  error: string;
  ms: number;
  files: [string, number][];
}

export async function createRuntime(o: {
  loadPyodide: (opts: Record<string, unknown>) => Promise<PyodideLike>;
  indexURL: string;
  preludeText: string;
  post: Post;
}) {
  const { post } = o;
  post('status', { text: '正在启动 Python (Pyodide / WebAssembly)…' });
  const py = await o.loadPyodide({
    indexURL: o.indexURL,
    stdout: (s: string) => post('out', { text: s }),
    stderr: (s: string) => post('err', { text: s }),
  });
  (globalThis as unknown as { mk_emit: unknown }).mk_emit = (kind: string, payload: unknown) =>
    post(kind === 'html' ? 'display' : kind, { html: String(payload) });
  py.runPython(o.preludeText);

  async function run(opts: { code: string; env?: Record<string, string> }): Promise<RunResult> {
    const t0 = Date.now();
    const say = (t: string) => post('out', { text: t });
    let ok = true;
    let error = '';
    try {
      const env = Object.assign(
        { MK15_MIRROR: MIRROR, MK14_MIRROR: MIRROR, MK13_MIRROR: MIRROR, MK12_MIRROR: MIRROR },
        opts.env || {},
      );
      py.runPython('import os, json\nos.environ.update(json.loads(' + JSON.stringify(JSON.stringify(env)) + '))');
      const cells = splitCells(opts.code);
      post('status', { text: '运行中…' });
      const g = py.globals.get('dict')();
      g.set('__name__', '__main__');
      let n = 0;
      for (const cell of cells) {
        n++;
        if (cells.length > 1) say('── In [' + n + '/' + cells.length + '] ──');
        const pips: string[] = [];
        const cleaned = cleanMagics(cell, say, pips);
        if (pips.length) {
          try {
            await py.loadPackage('micropip');
            const mp = py.pyimport('micropip');
            for (const p of pips) { say('[simulator] micropip install ' + p); await mp.install(p); }
          } catch (e) { say('[simulator] micropip failed: ' + String((e as Error).message || e).slice(0, 200)); }
        }
        // scan a copy without hashlib / ssl / lzma / sqlite3: Pyodide's built-in modules are enough and the optional packages would cost several MB of download
        try { await py.loadPackagesFromImports(cleaned.replace(/\b(hashlib|ssl|lzma|sqlite3)\b/g, '_x')); } catch (e) { say('[simulator] package preload skipped: ' + String((e as Error).message || e).slice(0, 120)); }
        await py.runPythonAsync(cleaned, { globals: g });
      }
    } catch (e) {
      ok = false;
      error = String((e as Error).message || e);
    }
    let files: [string, number][] = [];
    try {
      files = JSON.parse(
        py.runPython(`
import os, json
out = []
for root, dirs, fs in os.walk("/kaggle/working"):
    dirs[:] = [d for d in dirs if not d.startswith(".") and d != "minekaggle_build"]
    for f in fs:
        p = os.path.join(root, f); out.append([p, os.path.getsize(p)])
json.dumps(out)`) as string,
      );
    } catch { /* ignore */ }
    return { ok, error, ms: Date.now() - t0, files };
  }

  function readFile(path: string): Uint8Array {
    return (py.FS.readFile(path) as Uint8Array).slice();
  }
  function writeInput(name: string, data: Uint8Array) {
    const p = '/kaggle/input/' + name.replace(/^\/+/, '');
    py.FS.mkdirTree(p.slice(0, p.lastIndexOf('/')));
    py.FS.writeFile(p, data);
    return p;
  }
  return { py, run, readFile, writeInput };
}
