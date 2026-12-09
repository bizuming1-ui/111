# -*- coding: utf-8 -*-
# mk-prelude.py - the Kaggle environment of the browser simulator (runs inside Pyodide, before the pasted code).
# Shared by public/mk-worker.mjs (the browser) and tools/sim-e2e.mjs (Node): what is tested is what runs in the tab.
#   * /kaggle/working | /kaggle/input | /kaggle/temp, the Kaggle environment variables
#   * IPython.display (display / HTML / Markdown / IFrame / Image / Javascript / ...), get_ipython()
#   * `!cmd` / `%magic` lines are neutralised by the worker; this module only supplies the objects they would have used
import sys, os, types, base64, html as _h

for _d in ("/kaggle/working", "/kaggle/input", "/kaggle/temp", "/kaggle/lib"):
    os.makedirs(_d, exist_ok=True)
os.chdir("/kaggle/working")
os.environ.update({
    "KAGGLE_KERNEL_RUN_TYPE": "Interactive", "KAGGLE_URL_BASE": "https://www.kaggle.com", "KAGGLE_DATA_PROXY_TOKEN": "",
    "MK_SIMULATOR": "1", "MK_AUTO_INSTALL": "0", "PYTHONUNBUFFERED": "1",
})
import js


def _emit(kind, payload=""):
    js.mk_emit(kind, payload)


class _Disp:
    def _repr_html_(self):
        return ""


class HTML(_Disp):
    def __init__(self, data=None, url=None, **kw):
        self.data = data if data is not None else ""

    def _repr_html_(self):
        return self.data


class Markdown(_Disp):
    def __init__(self, data=""):
        self.data = data

    def _repr_html_(self):
        return "<pre style='font:14px/1.5 system-ui;white-space:pre-wrap'>%s</pre>" % _h.escape(self.data)


Latex = Pretty = Code = Markdown


class Javascript(_Disp):
    def __init__(self, data="", **kw):
        self.data = data

    def _repr_html_(self):
        return "<script>%s</script>" % self.data


class IFrame(_Disp):
    def __init__(self, src, width="100%", height=400, **kw):
        self.src, self.w, self.h = src, width, height

    def _repr_html_(self):
        return "<iframe src='%s' width='%s' height='%s' style='border:0'></iframe>" % (self.src, self.w, self.h)


class Image(_Disp):
    def __init__(self, data=None, filename=None, url=None, format=None, **kw):
        if filename:
            data = open(filename, "rb").read()
        self.data, self.url, self.format = data, url, (format or "png")

    def _repr_html_(self):
        if self.url:
            return "<img src='%s' style='max-width:100%%'>" % self.url
        return "<img src='data:image/%s;base64,%s' style='max-width:100%%'>" % (self.format, base64.b64encode(self.data).decode())


class Video(IFrame):
    pass


class Audio(IFrame):
    pass


def display(*objs, **kw):
    for o in objs:
        f = getattr(o, "_repr_html_", None)
        h = f() if f else None
        if h:
            _emit("html", h)
        else:
            print(o if isinstance(o, str) else repr(o))


def display_html(data, raw=False, **kw):
    _emit("html", data if raw else str(data))


display_markdown = display_javascript = display_html


def update_display(obj, display_id=None, **kw):
    display(obj)


def clear_output(wait=False):
    _emit("clear", "")


class _Shell:
    """what get_ipython() returns: enough for code that probes it, nothing that could fork a process"""
    def system(self, cmd):
        print("[simulator] shell command ignored (a browser tab has no shell): " + str(cmd)[:80])
        return 0

    def run_line_magic(self, name, line=""):
        print("[simulator] %%%s ignored" % name)

    run_cell_magic = lambda self, name, line="", cell="": self.run_line_magic(name)

    def __getattr__(self, n):
        return lambda *a, **k: None


_shell = _Shell()
_ip = types.ModuleType("IPython")
_ipd = types.ModuleType("IPython.display")
for _n, _v in dict(HTML=HTML, Markdown=Markdown, Latex=Latex, Pretty=Pretty, Code=Code, Javascript=Javascript, IFrame=IFrame, Image=Image, Video=Video,
                   Audio=Audio, display=display, display_html=display_html, display_markdown=display_markdown, display_javascript=display_javascript,
                   update_display=update_display, clear_output=clear_output).items():
    setattr(_ipd, _n, _v)
_ip.display = _ipd
_ip.get_ipython = lambda: _shell
sys.modules["IPython"] = _ip
sys.modules["IPython.display"] = _ipd


async def __mk_pip(args):
    """`!pip install ...` of a pasted notebook: micropip (pure-Python wheels + the Pyodide package set)"""
    try:
        import micropip
        pk = [a for a in str(args).replace(",", " ").split() if not a.startswith("-")]
        if pk:
            await micropip.install(pk)
            print("[simulator] pip: installed " + ", ".join(pk))
    except Exception as e:
        print("[simulator] pip install skipped: %s" % str(e)[:200])
