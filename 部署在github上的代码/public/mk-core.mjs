// mk-core.mjs - the runtime of the browser "Kaggle" (Pyodide = CPython on WebAssembly). Used by mk-worker.mjs (browser) and tools/sim-e2e.mjs (Node).
// Pure logic, no DOM: everything that can fail is reported through `post`, nothing is thrown at the page.

/** '# %%' (and '#%%') separate notebook cells; the text before the first marker is a cell too */
export function splitCells(code) {
  const parts = code.replace(/\r\n?/g, '\n').split(/^[ \t]*#[ \t]*%%.*$/m);
  const cells = parts.filter(c => c.trim().length);
  return cells.length ? cells : [code];
}

/** `!pip ...`, `%matplotlib inline`, `%%time` ... cannot run in a tab: they become `pass  # ...` (indentation kept, so blocks stay valid) */
export function cleanMagics(src, say) {
  const out = [];
  let inStr = null;                       // do not touch lines that are inside a triple-quoted string
  for (const ln of src.split('\n')) {
    if (!inStr && /^\s*[!%]/.test(ln)) {
      const t = ln.trim();
      say && say('[simulator] ignored notebook command: ' + t.slice(0, 90));
      out.push(ln.match(/^\s*/)[0] + 'pass  # ' + t);
      continue;
    }
    out.push(ln);
    const q = ln.match(/'''|"""/g);
    if (q) for (const m of q) inStr = inStr === m ? null : (inStr || m);
  }
  return out.join('\n');
}

export async function createRuntime({ loadPyodide, indexURL, preludeText, post }) {
  post('status', { text: '正在启动 Python (Pyodide / WebAssembly)…' });
  const py = await loadPyodide({
    indexURL,
    stdout: s => post('out', { text: s }),
    stderr: s => post('err', { text: s }),
  });
  globalThis.mk_emit = (kind, payload) => post(kind === 'html' ? 'display' : kind, { html: String(payload) });
  py.runPython(preludeText);

  async function run({ code, mirror, env }) {
    const t0 = Date.now();
    const say = t => post('out', { text: t });
    let ok = true, error = '';
    try {
      py.globals.get('os') || py.runPython('import os');
      const envJson = JSON.stringify(Object.assign({ MK13_MIRROR: mirror || '', MK12_MIRROR: mirror || '' }, env || {}));
      py.runPython('import os, json\nos.environ.update(json.loads(' + JSON.stringify(envJson) + '))');
      const cells = splitCells(code);
      post('status', { text: '运行中…' });
      const g = py.globals.get('dict')();
      g.set('__name__', '__main__');
      let n = 0;
      for (const cell of cells) {
        n++;
        if (cells.length > 1) say('── In [' + n + '/' + cells.length + '] ──');
        await py.runPythonAsync(cleanMagics(cell, say), { globals: g });
      }
    } catch (e) {
      ok = false;
      error = String((e && e.message) || e);
    }
    // what the notebook left in /kaggle/working
    let files = [];
    try {
      files = JSON.parse(py.runPython(`
import os, json
out = []
for root, dirs, fs in os.walk("/kaggle/working"):
    dirs[:] = [d for d in dirs if not d.startswith(".") and d != "minekaggle_build"]
    for f in fs:
        p = os.path.join(root, f); out.append([p, os.path.getsize(p)])
json.dumps(out)`));
    } catch (e) { /* ignore */ }
    return { ok, error, ms: Date.now() - t0, files };
  }

  function readFile(path) {
    return py.FS.readFile(path).slice();
  }
  return { py, run, readFile };
}
