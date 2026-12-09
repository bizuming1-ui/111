// mk-core.mjs - the runtime of the browser "Kaggle" (Pyodide = CPython on WebAssembly). Used by mk-worker.mjs (browser) and tools/sim-e2e.mjs (Node).
// Pure logic, no DOM: everything that can fail is reported through `post`, nothing is thrown at the page.

/** '# %%' (and '#%%') separate notebook cells; the text before the first marker is a cell too */
export function splitCells(code) {
  const parts = code.replace(/\r\n?/g, '\n').split(/^[ \t]*#[ \t]*%%.*$/m);
  const cells = parts.filter(c => c.trim().length);
  return cells.length ? cells : [code];
}

/** `!pip install x` / `%pip install x` run through micropip (pure-Python wheels and the Pyodide package set); every other `!cmd` / `%magic` line cannot run in a tab and becomes
 *  `pass  # ...` (indentation kept, so blocks stay valid) */
export function cleanMagics(src, say) {
  const out = [];
  let inStr = null;                       // do not touch lines that are inside a triple-quoted string
  for (const ln of src.split('\n')) {
    if (!inStr && /^\s*[!%]/.test(ln)) {
      const t = ln.trim(), ind = ln.match(/^\s*/)[0];
      const pip = t.match(/^[!%]\s*(?:python\d*\s+-m\s+)?pip\d*\s+install\s+(.*)$/);
      if (pip) {
        say && say('[simulator] pip install ' + pip[1].slice(0, 80) + '  (micropip)');
        out.push(ind + 'await __mk_pip(' + JSON.stringify(pip[1]) + ')  # ' + t.slice(0, 60));
      } else {
        say && say('[simulator] ignored notebook command: ' + t.slice(0, 90));
        out.push(ind + 'pass  # ' + t);
      }
      continue;
    }
    out.push(ln);
    const q = ln.match(/'\'\'|"""/g);
    if (q) for (const m of q) inStr = inStr === m ? null : (inStr || m);
  }
  return out.join('\n');
}

export async function createRuntime({ loadPyodide, indexURL, preludeText, post, bakeAtlas, packageBaseUrl }) {
  post('status', { text: '正在启动 Python (Pyodide / WebAssembly)…' });
  const py = await loadPyodide({
    indexURL,
    packageBaseUrl: packageBaseUrl || 'https://cdn.jsdelivr.net/pyodide/v314.0.8/full/',   // wheels (numpy, pandas ...) come from the CDN, the interpreter is self-hosted
    stdout: s => post('out', { text: s }),
    stderr: s => post('err', { text: s }),
  });
  globalThis.mk_emit = (kind, payload) => post(kind === 'html' ? 'display' : kind, { html: String(payload) });
  // v15: the JavaScript twin of Forge (forge15.mjs, byte-identical to forge15.c) - the Python loader calls it synchronously from inside the game's build
  if (bakeAtlas) {
    globalThis.mk_forge = (cols, w, pad, size, minPasses, maxPasses, seconds) =>
      bakeAtlas({ cols, w, pad, size, minPasses, maxPasses, seconds, onLog: t => post('out', { text: t }) });
  }
  py.runPython(preludeText);

  async function run({ code, mirror, env }) {
    const t0 = Date.now();
    const say = t => post('out', { text: t });
    let ok = true, error = '';
    try {
      py.globals.get('os') || py.runPython('import os');
      const envJson = JSON.stringify(Object.assign({ MK15_MIRROR: mirror || '', MK14_MIRROR: mirror || '', MK13_MIRROR: mirror || '', MK12_MIRROR: mirror || '' }, env || {}));
      py.runPython('import os, json\nos.environ.update(json.loads(' + JSON.stringify(envJson) + '))');
      const cells = splitCells(code);
      post('status', { text: '运行中…' });
      const g = py.globals.get('dict')();
      g.set('__name__', '__main__');
      g.set('__mk_pip', py.globals.get('__mk_pip'));
      let n = 0;
      for (const cell of cells) {
        n++;
        if (cells.length > 1) say('── In [' + n + '/' + cells.length + '] ──');
        const src = cleanMagics(cell, say);
        // generic Kaggle code: `import numpy / pandas / scipy / sklearn ...` -> the matching Pyodide package is fetched first
        try { if (/__mk_pip/.test(src)) await py.loadPackage('micropip'); await py.loadPackagesFromImports(src, { messageCallback: t => say('[simulator] ' + t), errorCallback: t => say('[simulator] ' + t) }); } catch (e) { say('[simulator] package preload: ' + String((e && e.message) || e).slice(0, 120)); }
        await py.runPythonAsync(src, { globals: g });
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
