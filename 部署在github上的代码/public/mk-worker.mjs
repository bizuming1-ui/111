// mk-worker.mjs - the browser "Kaggle" : a module Web Worker that runs a pasted Kaggle notebook cell with Pyodide (CPython on WebAssembly).
// Emulated: /kaggle/working | /kaggle/input | /kaggle/temp, Kaggle env vars, IPython.display (display / HTML / Markdown / Image / IFrame ...),
//           !pip / % magics (ignored with a notice), '# %%' cell separators, and synchronous HTTP (XMLHttpRequest, legal inside a worker)
//           which the v12 loader uses to stream the repo from GitHub.  subprocess / gcc / rustc / node do not exist here: the notebook code
//           detects sys.platform == 'emscripten' and falls back to its pure-JS twin.
import { loadPyodide } from './pyodide/pyodide.mjs';

let py = null;
const post = (type, data) => self.postMessage(Object.assign({ type }, data || {}));

const PRELUDE = String.raw`
import sys, os, types, base64, html as _h
for _d in ("/kaggle/working", "/kaggle/input", "/kaggle/temp", "/kaggle/lib"):
    os.makedirs(_d, exist_ok=True)
os.chdir("/kaggle/working")
os.environ.update({"KAGGLE_KERNEL_RUN_TYPE": "Interactive", "KAGGLE_URL_BASE": "https://www.kaggle.com", "MK_SIMULATOR": "1", "MK_AUTO_INSTALL": "0"})
import js
def _emit(kind, payload=""):
    js.mk_emit(kind, payload)
class HTML:
    def __init__(self, data=None, url=None, **kw):
        self.data = data if data is not None else ""
    def _repr_html_(self): return self.data
class Markdown:
    def __init__(self, data=""): self.data = data
    def _repr_html_(self): return "<pre style='font:14px/1.5 system-ui;white-space:pre-wrap'>%s</pre>" % _h.escape(self.data)
class Javascript:
    def __init__(self, data=""): self.data = data
    def _repr_html_(self): return "<script>%s</script>" % self.data
class IFrame:
    def __init__(self, src, width="100%", height=400, **kw): self.src, self.w, self.h = src, width, height
    def _repr_html_(self): return "<iframe src='%s' width='%s' height='%s' style='border:0'></iframe>" % (self.src, self.w, self.h)
class Image:
    def __init__(self, data=None, filename=None, url=None, format=None, **kw):
        if filename: data = open(filename, "rb").read()
        self.data, self.url, self.format = data, url, (format or "png")
    def _repr_html_(self):
        if self.url: return "<img src='%s'>" % self.url
        return "<img src='data:image/%s;base64,%s'>" % (self.format, base64.b64encode(self.data).decode())
class Video(IFrame): pass
class Audio(IFrame): pass
def display(*objs, **kw):
    for o in objs:
        f = getattr(o, "_repr_html_", None)
        h = f() if f else None
        if h: _emit("html", h)
        else: print(o if isinstance(o, str) else repr(o))
def display_html(data, raw=False, **kw): _emit("html", data if raw else str(data))
def clear_output(wait=False): _emit("clear", "")
_ip = types.ModuleType("IPython"); _ipd = types.ModuleType("IPython.display")
for _n, _v in dict(HTML=HTML, Markdown=Markdown, Javascript=Javascript, IFrame=IFrame, Image=Image, Video=Video, Audio=Audio, display=display, display_html=display_html, clear_output=clear_output).items():
    setattr(_ipd, _n, _v)
_ip.display = _ipd; _ip.get_ipython = lambda: None
sys.modules["IPython"] = _ip; sys.modules["IPython.display"] = _ipd
`;

function cleanMagics(src, say) {
  const out = [];
  for (const ln of src.split('\n')) {
    if (/^\s*[!%]/.test(ln)) {   // !pip install ..., %matplotlib inline, %%time ... : no shell / magics in a browser tab
      const t = ln.trim();
      say('[simulator] ignored notebook command: ' + t.slice(0, 80));
      out.push(ln.match(/^\s*/)[0] + 'pass  # ' + t.replace(/\r/g, ''));
    } else out.push(ln);
  }
  return out.join('\n');
}

async function init(msg) {
  if (py) return;
  post('status', { text: '正在启动 Python (Pyodide / WebAssembly)…' });
  /* the local copy needs pyodide.asm.wasm + python_stdlib.zip next to pyodide.mjs; when they are missing (a deploy that dropped the big files) the same npm release is taken from jsDelivr */
  let indexURL = msg.indexURL || new URL('./pyodide/', import.meta.url).href;
  try { const h = await fetch(indexURL + 'python_stdlib.zip', { method: 'HEAD' }); if (!h.ok) throw new Error('HTTP ' + h.status); }
  catch (e) { indexURL = 'https://cdn.jsdelivr.net/npm/pyodide@314.0.8/'; post('out', { text: '[simulator] local Pyodide files incomplete -> using ' + indexURL }); }
  py = await loadPyodide({ indexURL, stdout: s => post('out', { text: s }), stderr: s => post('err', { text: s }) });
  self.mk_emit = (kind, payload) => post(kind === 'html' ? 'display' : kind, { html: String(payload) });
  py.runPython(PRELUDE);
}

async function run(msg) {
  const t0 = Date.now();
  try {
    await init(msg);
    py.runPython('import os\nos.environ["MK12_MIRROR"] = ' + JSON.stringify(msg.mirror || ''));
    const say = t => post('out', { text: t });
    const cells = msg.code.split(/^[ \t]*#[ \t]*%%.*$/m).filter(c => c.trim().length);
    post('status', { text: '运行中…' });
    const g = py.globals.get('dict')();
    g.set('__name__', '__main__');
    let n = 0;
    for (const cell of cells) {
      n++;
      if (cells.length > 1) say('── In [' + n + '/' + cells.length + '] ──');
      await py.runPythonAsync(cleanMagics(cell, say), { globals: g });
    }
    post('done', { ok: true, ms: Date.now() - t0 });
  } catch (e) {
    post('done', { ok: false, ms: Date.now() - t0, error: String((e && e.message) || e) });
  }
  try {
    const list = JSON.parse(py.runPython(`
import os, json
out = []
for root, dirs, files in os.walk("/kaggle/working"):
    dirs[:] = [d for d in dirs if not d.startswith(".") and d != "minekaggle_build"]
    for f in files:
        p = os.path.join(root, f); out.append([p, os.path.getsize(p)])
json.dumps(out)`));
    post('files', { list });
  } catch (e) { /* ignore */ }
}

self.onmessage = async ev => {
  const m = ev.data;
  if (m.type === 'run') await run(m);
  else if (m.type === 'file') {
    try { const u8 = py.FS.readFile(m.path); const copy = u8.slice(); self.postMessage({ type: 'filedata', path: m.path, data: copy.buffer }, [copy.buffer]); } catch (e) { post('err', { text: 'cannot read ' + m.path }); }
  }
};
post('ready');
