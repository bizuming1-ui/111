# -*- coding: utf-8 -*-
"""Kaggle-in-a-tab harness.  Loaded once into Pyodide (WebAssembly CPython) by the simulator worker.

It gives pasted Kaggle code what a Kaggle kernel gives it:
  * /kaggle/working, /kaggle/input, /kaggle/temp directories (cwd = /kaggle/working)
  * IPython.display (display / HTML / Markdown / Image / clear_output) + get_ipython() that tolerate %magics
  * `!shell` lines and %%magics are handled (pip -> micropip, %%writefile works, the rest is skipped with a note)
  * Jupyter semantics: last expression is echoed, top-level await works, state persists between cells
  * urllib.request.urlopen over the browser's synchronous XHR (so GitHub downloads work inside the simulator)
  * imports are auto-loaded: Pyodide wheels (numpy, pandas, scipy, scikit-learn, matplotlib ...) then micropip (pure-Python PyPI)
  * matplotlib figures are captured as PNG after every cell
"""
import ast, base64, builtins, importlib, importlib.util, io, json, os, re, sys, time, traceback, types
import js

_emit = lambda kind, data: js.mk_emit(kind, data)

for _d in ("/kaggle/working", "/kaggle/input", "/kaggle/temp", "/kaggle/lib"):
    os.makedirs(_d, exist_ok=True)
os.chdir("/kaggle/working")
os.environ.setdefault("MPLBACKEND", "AGG")
os.environ.setdefault("KAGGLE_KERNEL_RUN_TYPE", "Interactive")
sys.path.insert(0, "/kaggle/working")


def mk_set_env(blob):
    os.environ.update(json.loads(blob))


# ------------------------------------------------------------------ IPython shim
class HTML:
    def __init__(self, data=None, url=None, **kw):
        self.data = data if data is not None else ""

    def _repr_html_(self):
        return self.data


class Markdown:
    def __init__(self, data=""):
        self.data = data

    def _repr_html_(self):
        import html as _h
        return "<pre style='white-space:pre-wrap;font:14px/1.5 system-ui'>%s</pre>" % _h.escape(self.data)


class Image:
    def __init__(self, data=None, url=None, filename=None, format=None, **kw):
        if filename and data is None:
            data = open(filename, "rb").read()
        self.data = data

    def _repr_png_(self):
        return self.data


class _Disp:
    def __init__(self, obj, display_id=None):
        self.obj = obj


def _show(o):
    if isinstance(o, (_Disp,)):
        o = o.obj
    for name in ("_repr_html_", "_repr_png_"):
        f = getattr(o, name, None)
        if callable(f):
            try:
                v = f()
            except Exception:
                continue
            if v is None:
                continue
            if name == "_repr_html_":
                _emit("html", v)
            else:
                _emit("png", base64.b64encode(v).decode() if isinstance(v, (bytes, bytearray)) else v)
            return
    print(repr(o) if not isinstance(o, str) else o)


def display(*objs, **kw):
    for o in objs:
        _show(o)
    return _Disp(objs[0]) if objs else None


def clear_output(wait=False):
    _emit("clear", "")


class _IP:
    def run_line_magic(self, *a, **k):
        return None

    run_cell_magic = run_line_magic
    magic = run_line_magic

    def system(self, cmd):
        print("[simulator] shell command skipped:", cmd)

    def getoutput(self, cmd):
        return []


_ip = _IP()
builtins.get_ipython = lambda: _ip
builtins.display = display
_ipy = types.ModuleType("IPython")
_ipy.display = types.ModuleType("IPython.display")
for _n, _v in dict(display=display, HTML=HTML, Markdown=Markdown, Image=Image, clear_output=clear_output, DisplayHandle=_Disp).items():
    setattr(_ipy.display, _n, _v)
_ipy.get_ipython = lambda: _ip
_ipy.__path__ = []
sys.modules["IPython"] = _ipy
sys.modules["IPython.display"] = _ipy.display
_core = types.ModuleType("IPython.core")
_core.display = _ipy.display
sys.modules["IPython.core"] = _core
sys.modules["IPython.core.display"] = _ipy.display

# kaggle_secrets / kagglehub placeholders (a tab has no secrets)
_ks = types.ModuleType("kaggle_secrets")


class UserSecretsClient:
    def get_secret(self, label):
        raise RuntimeError("Kaggle secrets do not exist in the browser simulator (asked for %r)" % label)


_ks.UserSecretsClient = UserSecretsClient
sys.modules["kaggle_secrets"] = _ks


# ------------------------------------------------------------------ urllib over synchronous XHR (worker only)
def _install_http():
    import urllib.request, urllib.error

    class _Resp(io.BytesIO):
        def __init__(self, body, status, url, headers):
            super().__init__(body)
            self.status, self.code, self._url, self.headers = status, status, url, headers

        def getcode(self):
            return self.status

        def geturl(self):
            return self._url

        def info(self):
            return self.headers

    def urlopen(url, data=None, timeout=None, **kw):
        req = url if isinstance(url, urllib.request.Request) else urllib.request.Request(url, data=data)
        hdrs = {k: v for k, v in req.header_items()}
        res = js.mk_http(req.full_url, req.get_method(), json.dumps(hdrs), (data if data is not None else req.data) or None)
        status = int(res.status)
        body = bytes(res.body.to_py()) if status else b""
        if status == 0:
            raise urllib.error.URLError("network error (blocked, offline or no CORS): " + req.full_url)
        if status >= 400:
            raise urllib.error.HTTPError(req.full_url, status, "HTTP %d" % status, {}, io.BytesIO(body))
        return _Resp(body, status, req.full_url, {})

    urllib.request.urlopen = urlopen


try:
    if hasattr(js, "mk_http"):
        _install_http()
except Exception as _e:
    print("[simulator] http shim unavailable:", _e)


# ------------------------------------------------------------------ cell pre-processing (%magics / !shell)
def _pip_args(line):
    m = re.match(r"\s*!?\s*(?:python\s+-m\s+)?pip3?\s+install\s+(.*)", line)
    if not m:
        return None
    return [a for a in m.group(1).split() if not a.startswith("-")]


def _preprocess(code):
    lines, out, i = code.replace("\r\n", "\n").split("\n"), [], 0
    notes = []
    first = next((l for l in lines if l.strip()), "")
    if first.startswith("%%"):
        magic = first.split()[0]
        body = [l for l in lines[lines.index(first) + 1:]]
        if magic == "%%writefile":
            path = first.split(None, 1)[1].strip() if len(first.split(None, 1)) > 1 else "out.txt"
            d = os.path.dirname(path)
            if d:
                os.makedirs(d, exist_ok=True)
            open(path, "w").write("\n".join(body) + "\n")
            return "print('[simulator] wrote %s')" % path, notes
        if magic in ("%%time", "%%timeit", "%%capture", "%%script", "%%html", "%%javascript", "%%bash", "%%sh"):
            if magic in ("%%bash", "%%sh", "%%script", "%%html", "%%javascript"):
                return "print('[simulator] %s cell skipped (no shell / DOM in the simulator)')" % magic, notes
            lines = body
        else:
            lines = body
    for l in lines:
        s = l.strip()
        if s.startswith("%") and not s.startswith("%%"):
            notes.append(s)
            out.append(re.match(r"\s*", l).group(0) + "pass  # " + s)
        elif s.startswith("!"):
            pa = _pip_args(s)
            ind = re.match(r"\s*", l).group(0)
            if pa is not None:
                out.append(ind + "await _mk_pip(%r)" % (pa,))
            else:
                out.append(ind + "print('[simulator] shell command skipped: ' + %r)" % s)
        else:
            out.append(l)
    return "\n".join(out), notes


# ------------------------------------------------------------------ imports -> packages
_ALIASES = {"sklearn": "scikit-learn", "cv2": "opencv-python", "PIL": "pillow", "yaml": "pyyaml", "bs4": "beautifulsoup4"}


def _top_imports(code):
    try:
        tree = compile(code, "<cell>", "exec", flags=ast.PyCF_ONLY_AST | ast.PyCF_ALLOW_TOP_LEVEL_AWAIT)
    except SyntaxError:
        return []
    names = set()
    for n in ast.walk(tree):
        if isinstance(n, ast.Import):
            names.update(a.name.split(".")[0] for a in n.names)
        elif isinstance(n, ast.ImportFrom) and n.module and n.level == 0:
            names.add(n.module.split(".")[0])
    def _missing(n):
        if n in sys.modules or n in sys.builtin_module_names:
            return False
        try:
            return importlib.util.find_spec(n) is None
        except (ValueError, ImportError, AttributeError):
            return False
    return sorted(n for n in names if _missing(n))


async def _mk_pip(pkgs):
    pkgs = [p for p in pkgs if p]
    if not pkgs:
        return
    missing = list(await js.mk_need(json.dumps([_ALIASES.get(p, p) for p in pkgs]), True))
    if missing:
        import micropip
        for p in missing:
            try:
                await micropip.install(p)
                print("[simulator] micropip installed", p)
            except Exception as e:
                print("[simulator] cannot install %r in the browser (%s)" % (p, str(e).splitlines()[0] if str(e) else type(e).__name__))


async def _autoload(code):
    need = _top_imports(code)
    if not need:
        return
    rest = list(await js.mk_need(json.dumps(need), False))
    if rest:
        try:
            import micropip
        except Exception:
            micropip = None
        for p in rest:
            if micropip is None:
                break
            try:
                await micropip.install(_ALIASES.get(p, p))
                print("[simulator] micropip installed", p)
            except Exception:
                print("[simulator] module %r is not available in a browser (WebAssembly) - the cell may fail at the import" % p)
    importlib.invalidate_caches()


def _flush_figs():
    plt = sys.modules.get("matplotlib.pyplot")
    if not plt:
        return
    for n in plt.get_fignums():
        try:
            buf = io.BytesIO()
            plt.figure(n).savefig(buf, format="png", dpi=100, bbox_inches="tight")
            _emit("png", base64.b64encode(buf.getvalue()).decode())
        except Exception as e:
            print("[simulator] figure %s not captured: %s" % (n, e))
    plt.close("all")


_G = {"__name__": "__main__", "__builtins__": builtins, "__doc__": None, "_mk_pip": _mk_pip}


async def mk_run(code):
    from pyodide.code import eval_code_async
    t0 = time.time()
    code, notes = _preprocess(code)
    try:
        await _autoload(code)
        res = await eval_code_async(code, globals=_G, return_mode="last_expr", quiet_trailing_semicolon=True)
        if res is not None:
            _show(res)
        _flush_figs()
        return json.dumps({"ok": True, "ms": int((time.time() - t0) * 1000), "notes": notes})
    except BaseException as e:
        tb = traceback.format_exc()
        # hide the harness frames, keep the user's
        tb = "\n".join(l for l in tb.splitlines() if "/lib/python" not in l or "site-packages" in l)
        print(tb, file=sys.stderr)
        _flush_figs()
        return json.dumps({"ok": False, "ms": int((time.time() - t0) * 1000), "error": "%s: %s" % (type(e).__name__, e), "notes": notes})
