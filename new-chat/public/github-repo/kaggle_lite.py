# MineKaggle v12 "Prism" - LITE cell.  Paste this (30 lines) instead of the 500 KB cell.  Needs Kaggle Internet ON; otherwise paste the file `mc` itself (fully offline).
# It downloads `mc` from GitHub (jsDelivr -> raw.githubusercontent.com), verifies its SHA-256 against manifest.json, caches it, and runs it.
import os, sys, json, hashlib, urllib.request
REPO, REF, ENTRY = "bizuming1-ui/111", "main", "mc"
MK_CONFIG_OVERRIDES = globals().get("MK_CONFIG_OVERRIDES", {})      # e.g. {"SEED": 7, "RESOURCE_PACK": "off", "GITHUB_REF": "main"}

def _get(url, t=8, accept="*/*"):
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "minekaggle-lite", "Accept": accept}), timeout=t) as r:
        return r.read()

def _bases(ref):
    b = [os.environ["MK_EXTRA_BASE"].rstrip("/")] if os.environ.get("MK_EXTRA_BASE") else []
    return b + ["https://cdn.jsdelivr.net/gh/%s@%s" % (REPO, ref), "https://raw.githubusercontent.com/%s/%s" % (REPO, ref)]

_out = next((d for d in ("/kaggle/working", os.getcwd(), "/tmp") if os.access(d, os.W_OK)), ".")
_cache = os.path.join(_out, ".minekaggle_cache"); os.makedirs(_cache, exist_ok=True)
ref = REF
try:    # with Internet, pin the branch to its commit so manifest and cell can never come from two different commits
    sha = _get("https://api.github.com/repos/%s/commits/%s" % (REPO, REF), 3, "application/vnd.github.sha").decode().strip()
    ref = sha if len(sha) == 40 else REF
except Exception:
    pass
code, want = None, None
for b in _bases(ref):
    try:
        want = {f["path"]: f["sha256"] for f in json.loads(_get(b + "/manifest.json"))["files"]}.get(ENTRY); break
    except Exception as e:
        print("[lite] manifest <-", b, type(e).__name__)
for b in _bases(ref):
    try:
        data = _get(b + "/" + ENTRY, 30); h = hashlib.sha256(data).hexdigest()
        if want and h != want: print("[lite] SHA-256 mismatch from", b, "(stale CDN?) - trying the next source"); continue
        if not want: print("[lite] manifest unreachable: cell downloaded UNVERIFIED from", b)
        code = data.decode("utf-8"); open(os.path.join(_cache, "mc-%s.py" % h[:12]), "w", encoding="utf-8").write(code); print("[lite] %s %d KB sha256 %s... from %s" % (ENTRY, len(data) // 1024, h[:12], b)); break
    except Exception as e:
        print("[lite] cell <-", b, type(e).__name__, e)
if code is None:    # offline: newest cached copy
    c = sorted((os.path.getmtime(os.path.join(_cache, f)), f) for f in os.listdir(_cache) if f.startswith("mc-"))
    if not c: raise SystemExit("[lite] GitHub unreachable and nothing cached. Turn Kaggle Internet ON, or paste the file `mc` (fully offline).")
    code = open(os.path.join(_cache, c[-1][1]), encoding="utf-8").read(); print("[lite] offline -> cached", c[-1][1])
exec(compile(code, ENTRY, "exec"), {"__name__": "__main__", "MK_CONFIG_OVERRIDES": MK_CONFIG_OVERRIDES})
