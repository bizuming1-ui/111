# sim-prelude.py - what a Kaggle notebook has that Pyodide lacks: /kaggle/* folders, IPython.display, kaggle_secrets, Kaggle env vars.
import sys, os, types, json

for _d in ("/kaggle/working", "/kaggle/input", "/kaggle/temp", "/tmp"):
    os.makedirs(_d, exist_ok=True)
os.chdir("/kaggle/working")
os.environ.setdefault("KAGGLE_KERNEL_RUN_TYPE", "Interactive")
os.environ.setdefault("KAGGLE_URL_BASE", "https://www.kaggle.com")
os.environ.setdefault("KAGGLE_SIMULATOR", "1")

DISPLAYS = []


class HTML:
    def __init__(self, data=""):
        self.data = data

    def _repr_html_(self):
        return self.data


def display(*objs, **kw):
    for o in objs:
        h = o.data if isinstance(o, HTML) else (o._repr_html_() if hasattr(o, "_repr_html_") else None)
        if h is None:
            print(repr(o))
        else:
            DISPLAYS.append(str(h))


def clear_output(*a, **k):
    pass


class IFrame(HTML):
    def __init__(self, src, width="100%", height=600, **kw):
        HTML.__init__(self, '<iframe src="%s" width="%s" height="%s" style="border:0"></iframe>' % (src, width, height))


_ip = types.ModuleType("IPython")
_ipd = types.ModuleType("IPython.display")
_ipd.HTML, _ipd.display, _ipd.clear_output, _ipd.IFrame = HTML, display, clear_output, IFrame
_ipd.Markdown = HTML
_ip.display = _ipd
sys.modules["IPython"], sys.modules["IPython.display"] = _ip, _ipd

_ks = types.ModuleType("kaggle_secrets")


class UserSecretsClient:
    def get_secret(self, label):
        v = os.environ.get(label)
        if not v:
            raise Exception("Secret '%s' not found: fill it in the 'Secrets' box of the simulator" % label)
        return v


_ks.UserSecretsClient = UserSecretsClient
sys.modules["kaggle_secrets"] = _ks


def _take_displays():
    out = json.dumps(DISPLAYS)
    DISPLAYS.clear()
    return out


def _list_files():
    res = []
    for root in ("/kaggle/working",):
        for dp, dn, fn in os.walk(root):
            if dp.count("/") > 3 or "/." in dp:
                continue
            for f in fn:
                p = os.path.join(dp, f)
                try:
                    res.append([p, os.path.getsize(p)])
                except Exception:
                    pass
    return json.dumps(res)
